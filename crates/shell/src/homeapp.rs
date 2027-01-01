//! The launcher role (RFC-0007): the shell starts the component that fills
//! it (ours is `phoneos-launcher`), keeps it running, and shows its window
//! in the app area whenever no app is on screen.
//!
//! If the component ends, it is started again after a short wait; after 3
//! crashes in a row a component the user chose is set aside and the default
//! takes over (RFC-0001). While the launcher has no window (starting, or
//! crashing), the shell draws its own app grid, so home is never empty.

use phoneos_compd::{load, CrashOutcome, Registry};
use phoneos_roles::{InterfaceVersion, Role};
use std::process::{Child, Command};
use std::time::{Duration, Instant};

/// The launcher interface version this shell offers (RFC-0007).
pub const LAUNCHER_INTERFACE: InterfaceVersion = InterfaceVersion::new(1, 0);

/// Wait before starting the launcher again after it ended.
const RESTART_DELAY: Duration = Duration::from_secs(2);

/// Launcher state. `W` is the window type (smithay's `Window` in the
/// shell, a plain number in tests).
#[derive(Debug)]
pub struct HomeApp<W> {
    /// Where the program comes from; `None` when the role is not used.
    registry: Option<Registry>,
    child: Option<Child>,
    window: Option<W>,
    last_start: Option<Instant>,
}

impl<W> Default for HomeApp<W> {
    fn default() -> Self {
        HomeApp {
            registry: None,
            child: None,
            window: None,
            last_start: None,
        }
    }
}

impl<W: PartialEq + Clone> HomeApp<W> {
    /// Start the component that fills the launcher role on this system.
    pub fn start_from_system(&mut self) {
        let (reg, warnings) = load::load_registry(&load::Paths::system(), crate::OFFERED_ROLES);
        for w in warnings {
            tracing::warn!("components: {w}");
        }
        self.start(reg);
    }

    /// Start the role's active component from this registry.
    pub fn start(&mut self, registry: Registry) {
        self.registry = Some(registry);
        self.spawn();
    }

    fn argv(&self) -> Option<Vec<String>> {
        let reg = self.registry.as_ref()?;
        match reg.active(Role::Launcher) {
            Ok(m) => {
                tracing::info!(component = %m.id, "launcher component");
                m.exec.clone()
            }
            Err(e) => {
                tracing::warn!("no launcher component: {e}");
                None
            }
        }
    }

    fn spawn(&mut self) {
        self.last_start = Some(Instant::now());
        let Some(argv) = self.argv() else {
            return;
        };
        let Some((program, args)) = argv.split_first() else {
            return;
        };
        let mut cmd = Command::new(program);
        cmd.args(args);
        cmd.env("QT_QPA_PLATFORM", "wayland");
        cmd.env("QT_WAYLAND_DISABLE_WINDOWDECORATION", "1");
        // Test-only switches must not leak in from our own environment.
        for key in [
            "PHONEOS_LAUNCHER_APPS",
            "PHONEOS_LAUNCHER_PAGE",
            "PHONEOS_LAUNCHER_SNAPSHOT",
        ] {
            cmd.env_remove(key);
        }
        match cmd.spawn() {
            Ok(child) => {
                tracing::info!(pid = child.id(), program, "launcher started");
                self.child = Some(child);
            }
            Err(e) => tracing::warn!("could not start the launcher {program}: {e}"),
        }
    }

    /// Whether a client with this process id is the launcher.
    pub fn owns_pid(&self, pid: i32) -> bool {
        self.child.as_ref().is_some_and(|c| c.id() as i32 == pid)
    }

    /// The launcher opened its window. Only the first one counts; returns
    /// false for any other (the launcher has a single window).
    pub fn set_window(&mut self, w: W) -> bool {
        if self.window.is_some() {
            return false;
        }
        self.window = Some(w);
        true
    }

    /// The launcher's window, if it has one.
    pub fn window(&self) -> Option<&W> {
        self.window.as_ref()
    }

    /// A window closed; true when it was the launcher's.
    pub fn window_closed(&mut self, w: &W) -> bool {
        if self.window.as_ref() != Some(w) {
            return false;
        }
        self.window = None;
        true
    }

    /// Check on the launcher program (call often). Returns the window it
    /// had when it ended, to take off screen.
    pub fn poll(&mut self) -> Option<W> {
        self.registry.as_ref()?;
        let mut gone = None;
        if let Some(child) = self.child.as_mut() {
            match child.try_wait() {
                Ok(None) => return None,
                Ok(Some(status)) => tracing::warn!(%status, "launcher ended"),
                Err(e) => tracing::warn!("launcher status unknown ({e})"),
            }
            self.child = None;
            gone = self.window.take();
            self.crashed();
        }
        let due = self.last_start.is_none_or(|t| t.elapsed() >= RESTART_DELAY);
        if self.child.is_none() && due {
            self.spawn();
        }
        gone
    }

    fn crashed(&mut self) {
        if let Some(reg) = self.registry.as_mut() {
            if let CrashOutcome::FellBackToDefault { disabled } = reg.record_crash(Role::Launcher) {
                tracing::warn!(component = %disabled,
                    "launcher kept crashing; set aside, the default takes over");
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn registry(program: &str) -> Registry {
        let mut reg = Registry::new();
        reg.offer(Role::Launcher, LAUNCHER_INTERFACE);
        let text = format!(
            "id = \"org.phoneos.launcher\"\nname = \"x\"\nversion = \"1.0.0\"\nprovides = [\"role:launcher@1\"]\nexec = [\"{program}\"]"
        );
        reg.install(phoneos_roles::Manifest::from_toml(&text).unwrap_or_else(|e| panic!("{e}")));
        reg.set_default(Role::Launcher, "org.phoneos.launcher")
            .unwrap_or_else(|e| panic!("{e}"));
        reg
    }

    #[test]
    fn one_window_only() {
        let mut h: HomeApp<u32> = HomeApp::default();
        h.start(registry("/bin/sleep"));
        assert!(h.child.is_some());
        assert!(h.set_window(1));
        assert!(!h.set_window(2), "a second window is not the launcher");
        assert_eq!(h.window(), Some(&1));
        assert!(!h.window_closed(&2));
        assert!(h.window_closed(&1));
        assert_eq!(h.window(), None);
    }

    #[test]
    fn ended_launcher_is_started_again_and_its_window_dropped() {
        let mut h: HomeApp<u32> = HomeApp::default();
        h.start(registry("/bin/false"));
        assert!(h.set_window(7));
        let mut dropped = None;
        let mut restarted = false;
        for _ in 0..300 {
            if let Some(w) = h.poll() {
                dropped = Some(w);
            }
            if dropped.is_some() && h.child.is_some() {
                restarted = true;
                break;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        assert_eq!(dropped, Some(7));
        assert!(restarted);
        assert_eq!(h.window(), None);
    }

    #[test]
    fn no_component_means_no_launcher() {
        let mut h: HomeApp<u32> = HomeApp::default();
        h.start(Registry::new());
        assert!(h.child.is_none());
        let mut unused: HomeApp<u32> = HomeApp::default();
        assert_eq!(unused.poll(), None, "role not used");
    }
}
