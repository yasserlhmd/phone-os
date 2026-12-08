//! The lock role: the shell starts the lock screen app and, while it runs,
//! keeps it on top and keeps the phone's own gestures and home screen away.
//!
//! This is the shape of locking, not yet its security: the lock screen is an
//! ordinary app, and if it crashes the phone is unlocked. The ext-session-lock
//! protocol and a PIN come next.

use std::process::{Child, Command};

/// Lock state. `W` is the window type (smithay's `Window` in the shell, a
/// plain number in tests).
#[derive(Debug, Default)]
pub struct Lock<W> {
    child: Option<Child>,
    window: Option<W>,
}

impl<W: PartialEq + Clone> Lock<W> {
    /// No lock screen.
    pub fn new() -> Self {
        Lock {
            child: None,
            window: None,
        }
    }

    /// Start the lock screen app; the phone counts as locked from now on.
    pub fn start(&mut self, command: &str) {
        let mut cmd = Command::new(command);
        cmd.env("QT_QPA_PLATFORM", "wayland");
        // Without this Qt draws its own title bar with minimise/maximise/close
        // buttons on top of the lock screen (we offer no server-side decorations).
        cmd.env("QT_WAYLAND_DISABLE_WINDOWDECORATION", "1");
        match cmd.spawn() {
            Ok(child) => {
                tracing::info!(pid = child.id(), command, "lock screen started");
                self.child = Some(child);
            }
            Err(e) => tracing::warn!("could not start the lock screen {command}: {e}"),
        }
    }

    /// Locked: the lock screen is starting or showing.
    pub fn is_locked(&self) -> bool {
        self.child.is_some() || self.window.is_some()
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

    /// A window closed; true when it was the lock screen's (now unlocked).
    pub fn window_closed(&mut self, w: &W) -> bool {
        if self.window.as_ref() != Some(w) {
            return false;
        }
        self.window = None;
        if let Some(mut c) = self.child.take() {
            // It normally exits right after closing its window.
            let _ = c.try_wait();
        }
        true
    }

    /// Check whether the lock screen app has exited (for example crashed
    /// before showing a window); true when that just unlocked the phone.
    pub fn poll_exit(&mut self) -> bool {
        let exited = match self.child.as_mut() {
            Some(c) => !matches!(c.try_wait(), Ok(None)),
            None => false,
        };
        if exited {
            self.child = None;
            if self.window.is_none() {
                return true;
            }
        }
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unlocked_by_default() {
        let l: Lock<u32> = Lock::new();
        assert!(!l.is_locked());
        assert!(!l.owns_pid(1));
    }

    #[test]
    fn locked_while_running_and_unlocked_when_window_closes() {
        let mut l: Lock<u32> = Lock::new();
        l.start("true");
        let pid = l.child.as_ref().map(|c| c.id() as i32).unwrap_or(-1);
        assert!(l.is_locked());
        assert!(l.owns_pid(pid));
        l.set_window(7);
        assert_eq!(l.window(), Some(&7));
        assert!(!l.window_closed(&8), "another app's window");
        assert!(l.is_locked());
        assert!(l.window_closed(&7));
        assert!(!l.is_locked());
    }

    #[test]
    fn crash_before_window_unlocks() {
        let mut l: Lock<u32> = Lock::new();
        l.start("true");
        let mut unlocked = false;
        for _ in 0..100 {
            if l.poll_exit() {
                unlocked = true;
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        assert!(unlocked && !l.is_locked());
    }

    #[test]
    fn missing_program_does_not_lock() {
        let mut l: Lock<u32> = Lock::new();
        l.start("/nonexistent/phoneos-lockscreen");
        assert!(!l.is_locked());
    }
}
