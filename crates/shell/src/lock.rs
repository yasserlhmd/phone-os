//! The lock role: the shell starts the lock screen app and keeps the phone
//! locked until that app says the right PIN was entered.
//!
//! Fail closed: the only way to unlock is the lock screen app ending with
//! success (it does that only after PAM accepted the PIN). If it crashes,
//! is killed or closes its window, the phone stays locked, the shell covers
//! the screen and starts the lock screen again.
//!
//! Still to come: the ext-session-lock protocol, so a lock screen from
//! another vendor can take this role.

use std::process::{Child, Command};
use std::time::{Duration, Instant};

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
#[derive(Debug, Default)]
pub struct Lock<W> {
    /// Set while locked: the lock screen program.
    command: Option<String>,
    child: Option<Child>,
    window: Option<W>,
    last_start: Option<Instant>,
}

impl<W: PartialEq + Clone> Lock<W> {
    /// Not locked.
    pub fn new() -> Self {
        Lock {
            command: None,
            child: None,
            window: None,
            last_start: None,
        }
    }

    /// Lock the phone with this lock screen program.
    pub fn start(&mut self, command: &str) {
        self.command = Some(command.to_string());
        self.spawn();
    }

    fn spawn(&mut self) {
        let Some(command) = self.command.as_deref() else {
            return;
        };
        self.last_start = Some(Instant::now());
        let mut cmd = Command::new(command);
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
                self.child = Some(child);
            }
            // Stay locked: the screen stays covered and we try again later.
            Err(e) => tracing::error!("could not start the lock screen {command}: {e}"),
        }
    }

    /// Locked: nothing but the lock screen may show or get input.
    pub fn is_locked(&self) -> bool {
        self.command.is_some()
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
        if self.command.is_none() {
            return Event::None;
        }
        if let Some(child) = self.child.as_mut() {
            match child.try_wait() {
                Ok(None) => return Event::None,
                Ok(Some(status)) if status.success() => {
                    tracing::info!("lock screen accepted the PIN");
                    self.command = None;
                    self.child = None;
                    self.window = None;
                    return Event::Unlocked;
                }
                Ok(Some(status)) => {
                    tracing::warn!(%status, "lock screen ended without unlocking; staying locked");
                    self.child = None;
                }
                Err(e) => {
                    tracing::warn!("lock screen status unknown ({e}); staying locked");
                    self.child = None;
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
        l.start("true");
        let pid = l.child.as_ref().map(|c| c.id() as i32).unwrap_or(-1);
        assert!(l.is_locked() && l.owns_pid(pid));
        assert!(poll_until(&mut l, Event::Unlocked));
        assert!(!l.is_locked());
    }

    #[test]
    fn closing_the_window_does_not_unlock() {
        let mut l: Lock<u32> = Lock::new();
        l.start("sleep");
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
        l.start("false");
        assert!(poll_until(&mut l, Event::Restarted));
        assert!(l.is_locked());
    }

    #[test]
    fn missing_program_stays_locked() {
        let mut l: Lock<u32> = Lock::new();
        l.start("/nonexistent/phoneos-lockscreen");
        assert!(l.is_locked());
        assert_ne!(l.poll(), Event::Unlocked);
        assert!(l.is_locked());
    }
}
