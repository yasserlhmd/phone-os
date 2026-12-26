//! The lock role: the shell starts the lock screen app and keeps the phone
//! locked until that app says the right PIN was entered.
//!
//! Fail closed: the only way to unlock is the lock screen app ending with
//! success (it does that only after PAM accepted the PIN). If it crashes,
//! is killed or closes its window, the phone stays locked, the shell covers
//! the screen and starts the lock screen again.
//!
//! Which program is the lock screen comes from the component manager
//! (RFC-0002): the component active for the `lock-screen` role. Each time it
//! ends without unlocking counts as a crash; after 3 in a row a chosen
//! component is set aside and our default takes over. The phone stays locked
//! throughout.
//!
//! Interface 1.1 adds the standard ext-session-lock-v1 protocol, so lock
//! screens made for other Linux systems (swaylock, gtklock, ...) can fill
//! the role. Only the lock screen program the shell started may use it
//! (see [`Lock::pid_cell`]); for it, `unlock_and_destroy` counts the same as
//! ending with success. Anything else still keeps the phone locked.

use phoneos_compd::{load, CrashOutcome, Registry};
use phoneos_roles::{InterfaceVersion, Role};
use std::process::{Child, Command};
use std::sync::atomic::{AtomicI32, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

/// The lock-screen interface version this shell offers (RFC-0002, section 4).
pub const LOCK_INTERFACE: InterfaceVersion = InterfaceVersion::new(1, 1);

/// Used when the role gives us nothing to run, so the phone still locks
/// (fail closed) with our own lock screen.
const BUILT_IN: &str = "/usr/bin/phoneos-lockscreen";

/// Where the lock screen program comes from.
#[derive(Debug)]
pub enum Source {
    /// A fixed program and arguments (`--lock-command`, for development).
    Fixed(Vec<String>),
    /// The component active for the lock-screen role.
    Role(Registry),
}

impl Source {
    /// Read the system's components and choices (logs any problems).
    pub fn from_system() -> Self {
        let (reg, warnings) = load::load_registry(&load::Paths::system(), crate::OFFERED_ROLES);
        for w in warnings {
            tracing::warn!("components: {w}");
        }
        Source::Role(reg)
    }

    /// The program and arguments to start now.
    fn argv(&self) -> Vec<String> {
        match self {
            Source::Fixed(argv) => argv.clone(),
            Source::Role(reg) => match reg.active(Role::LockScreen) {
                Ok(m) => match &m.exec {
                    Some(exec) => {
                        tracing::info!(component = %m.id, "lock screen component");
                        exec.clone()
                    }
                    None => {
                        tracing::error!(component = %m.id, "lock screen component has no exec; using {BUILT_IN}");
                        vec![BUILT_IN.to_string()]
                    }
                },
                Err(e) => {
                    tracing::error!("no lock screen component ({e}); using {BUILT_IN}");
                    vec![BUILT_IN.to_string()]
                }
            },
        }
    }

    fn crashed(&mut self) {
        if let Source::Role(reg) = self {
            match reg.record_crash(Role::LockScreen) {
                CrashOutcome::Restart { count } => {
                    tracing::warn!(count, "lock screen crashes in a row")
                }
                CrashOutcome::FellBackToDefault { disabled } => tracing::warn!(
                    component = %disabled,
                    "lock screen kept crashing; set aside, the default takes over"
                ),
            }
        }
    }

    fn healthy(&mut self) {
        if let Source::Role(reg) = self {
            reg.record_healthy(Role::LockScreen);
        }
    }
}

/// Wait before starting the lock screen again after it ended badly.
const RESTART_DELAY: Duration = Duration::from_secs(2);

/// What [`Lock::poll`] noticed.
#[derive(Debug, PartialEq, Eq)]
pub enum Event {
    /// Nothing changed.
    None,
    /// The right PIN was entered: unlocked.
    Unlocked,
    /// The lock screen ended without unlocking and was started again.
    Restarted,
}

/// Lock state. `W` is the window type (smithay's `Window` in the shell, a
/// plain number in tests).
#[derive(Debug)]
pub struct Lock<W> {
    /// Where the lock screen program comes from.
    source: Option<Source>,
    /// True while locked.
    locked: bool,
    child: Option<Child>,
    window: Option<W>,
    last_start: Option<Instant>,
    /// Process id of the running lock screen program (0 when none), shared
    /// with the ext-session-lock global's filter.
    pid: Arc<AtomicI32>,
}

impl<W: PartialEq + Clone> Lock<W> {
    /// Not locked.
    pub fn new() -> Self {
        Lock {
            source: None,
            locked: false,
            child: None,
            window: None,
            last_start: None,
            pid: Arc::new(AtomicI32::new(0)),
        }
    }

    /// The lock screen program's process id, kept up to date (0 when none).
    /// Only that process may use ext-session-lock.
    pub fn pid_cell(&self) -> Arc<AtomicI32> {
        self.pid.clone()
    }

    fn set_child(&mut self, child: Option<Child>) {
        let pid = child.as_ref().map_or(0, |c| c.id() as i32);
        self.pid.store(pid, Ordering::SeqCst);
        self.child = child;
    }

    /// The lock screen program said `unlock_and_destroy` over
    /// ext-session-lock (the shell checked it is our lock screen's lock).
    /// Counts the same as the program ending with success.
    pub fn unlocked_by_protocol(&mut self) -> Event {
        if !self.locked {
            return Event::None;
        }
        tracing::info!("lock screen unlocked the session");
        if let Some(s) = self.source.as_mut() {
            s.healthy();
        }
        self.locked = false;
        self.window = None;
        // The program may go on a moment before it exits; reaped in poll.
        Event::Unlocked
    }

    /// Lock the phone with the lock screen from this source.
    pub fn start(&mut self, source: Source) {
        self.source = Some(source);
        self.locked = true;
        self.spawn();
    }

    fn spawn(&mut self) {
        let Some(source) = self.source.as_ref() else {
            return;
        };
        let argv = source.argv();
        let Some((command, args)) = argv.split_first() else {
            tracing::error!("empty lock screen command; staying locked");
            return;
        };
        self.last_start = Some(Instant::now());
        let mut cmd = Command::new(command);
        cmd.args(args);
        cmd.env("QT_QPA_PLATFORM", "wayland");
        // Without this Qt draws its own title bar with minimise/maximise/close
        // buttons on top of the lock screen (we offer no server-side decorations).
        cmd.env("QT_WAYLAND_DISABLE_WINDOWDECORATION", "1");
        // Test-only switches must not leak in from our own environment.
        cmd.env_remove("PHONEOS_LOCKSCREEN_SNAPSHOT");
        cmd.env_remove("PHONEOS_LOCKSCREEN_SHOW");
        match cmd.spawn() {
            Ok(child) => {
                tracing::info!(pid = child.id(), command, "lock screen started");
                self.set_child(Some(child));
            }
            // Stay locked: the screen stays covered and we try again later.
            Err(e) => tracing::error!("could not start the lock screen {command}: {e}"),
        }
    }

    /// Locked: nothing but the lock screen may show or get input.
    pub fn is_locked(&self) -> bool {
        self.locked
    }

    /// Whether a client with this process id is our lock screen.
    pub fn owns_pid(&self, pid: i32) -> bool {
        self.child.as_ref().is_some_and(|c| c.id() as i32 == pid)
    }

    /// The lock screen's window, if it is showing.
    pub fn window(&self) -> Option<&W> {
        self.window.as_ref()
    }

    /// The lock screen opened its window.
    pub fn set_window(&mut self, w: W) {
        self.window = Some(w);
    }

    /// A window closed; true when it was the lock screen's. Closing the
    /// window does not unlock: only the program's successful exit does.
    pub fn window_closed(&mut self, w: &W) -> bool {
        if self.window.as_ref() != Some(w) {
            return false;
        }
        self.window = None;
        true
    }

    /// Check on the lock screen program (call often, and when its window
    /// closes).
    pub fn poll(&mut self) -> Event {
        if !self.locked {
            // Reap a lock screen that unlocked over the protocol.
            if let Some(Ok(Some(_))) = self.child.as_mut().map(|c| c.try_wait()) {
                self.set_child(None);
            }
            return Event::None;
        }
        if let Some(child) = self.child.as_mut() {
            match child.try_wait() {
                Ok(None) => return Event::None,
                Ok(Some(status)) if status.success() => {
                    tracing::info!("lock screen accepted the PIN");
                    if let Some(s) = self.source.as_mut() {
                        s.healthy();
                    }
                    self.locked = false;
                    self.set_child(None);
                    self.window = None;
                    return Event::Unlocked;
                }
                Ok(Some(status)) => {
                    tracing::warn!(%status, "lock screen ended without unlocking; staying locked");
                    self.set_child(None);
                    if let Some(s) = self.source.as_mut() {
                        s.crashed();
                    }
                }
                Err(e) => {
                    tracing::warn!("lock screen status unknown ({e}); staying locked");
                    self.set_child(None);
                    if let Some(s) = self.source.as_mut() {
                        s.crashed();
                    }
                }
            }
        }
        let due = self.last_start.is_none_or(|t| t.elapsed() >= RESTART_DELAY);
        if self.child.is_none() && due {
            self.spawn();
            return Event::Restarted;
        }
        Event::None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixed(cmd: &str) -> Source {
        Source::Fixed(vec![cmd.to_string()])
    }

    fn poll_until(l: &mut Lock<u32>, want: Event) -> bool {
        for _ in 0..300 {
            if l.poll() == want {
                return true;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        false
    }

    #[test]
    fn unlocked_by_default() {
        let mut l: Lock<u32> = Lock::new();
        assert!(!l.is_locked());
        assert!(!l.owns_pid(1));
        assert_eq!(l.poll(), Event::None);
    }

    #[test]
    fn success_exit_unlocks() {
        let mut l: Lock<u32> = Lock::new();
        l.start(fixed("true"));
        let pid = l.child.as_ref().map(|c| c.id() as i32).unwrap_or(-1);
        assert!(l.is_locked() && l.owns_pid(pid));
        assert!(poll_until(&mut l, Event::Unlocked));
        assert!(!l.is_locked());
    }

    #[test]
    fn closing_the_window_does_not_unlock() {
        let mut l: Lock<u32> = Lock::new();
        l.start(fixed("sleep"));
        l.set_window(7);
        assert_eq!(l.window(), Some(&7));
        assert!(!l.window_closed(&8), "another app's window");
        assert!(l.window_closed(&7));
        assert!(l.is_locked());
        assert_eq!(l.window(), None);
    }

    #[test]
    fn crash_keeps_it_locked_and_restarts() {
        let mut l: Lock<u32> = Lock::new();
        l.start(fixed("false"));
        assert!(poll_until(&mut l, Event::Restarted));
        assert!(l.is_locked());
    }

    #[test]
    fn missing_program_stays_locked() {
        let mut l: Lock<u32> = Lock::new();
        l.start(fixed("/nonexistent/phoneos-lockscreen"));
        assert!(l.is_locked());
        assert_ne!(l.poll(), Event::Unlocked);
        assert!(l.is_locked());
    }

    /// A registry with our default lock screen and a chosen one.
    fn role_source(default: &str, chosen: &str) -> Source {
        let mut reg = Registry::new();
        reg.offer(Role::LockScreen, LOCK_INTERFACE);
        for (id, program) in [
            ("org.phoneos.lockscreen", default),
            ("org.example.lock", chosen),
        ] {
            let text = format!(
                "id = \"{id}\"\nname = \"x\"\nversion = \"1.0.0\"\nprovides = [\"role:lock-screen@1\"]\nexec = [\"{program}\"]"
            );
            reg.install(
                phoneos_roles::Manifest::from_toml(&text).unwrap_or_else(|e| panic!("{e}")),
            );
        }
        reg.set_default(Role::LockScreen, "org.phoneos.lockscreen")
            .unwrap_or_else(|e| panic!("{e}"));
        reg.choose(Role::LockScreen, "org.example.lock")
            .unwrap_or_else(|e| panic!("{e}"));
        Source::Role(reg)
    }

    fn active(l: &Lock<u32>) -> String {
        match &l.source {
            Some(Source::Role(reg)) => reg
                .active(Role::LockScreen)
                .map(|m| m.id.clone())
                .unwrap_or_default(),
            _ => String::new(),
        }
    }

    #[test]
    fn role_runs_the_chosen_component() {
        let mut l: Lock<u32> = Lock::new();
        l.start(role_source("/bin/false", "/bin/true"));
        assert!(poll_until(&mut l, Event::Unlocked));
        assert_eq!(active(&l), "org.example.lock");
    }

    #[test]
    fn crashing_choice_falls_back_to_default_and_stays_locked() {
        // The chosen lock screen always fails; ours (here `sleep`, which never
        // unlocks by itself) must take over after 3 crashes.
        let mut l: Lock<u32> = Lock::new();
        l.start(role_source("/bin/sleep", "/bin/false"));
        for _ in 0..3 {
            assert!(poll_until(&mut l, Event::Restarted));
            assert!(l.is_locked());
        }
        assert_eq!(active(&l), "org.phoneos.lockscreen");
        assert!(l.is_locked());
    }

    #[test]
    fn empty_role_uses_the_built_in_lock_screen() {
        let reg = Registry::new();
        assert_eq!(Source::Role(reg).argv(), vec![BUILT_IN.to_string()]);
    }
}
