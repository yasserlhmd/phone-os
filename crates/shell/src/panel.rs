//! The notifications role (RFC-0003): the shell starts the component that
//! fills it (ours is `phoneos-notification-panel`), keeps it running, and
//! shows its window only while the user has pulled the panel down.
//!
//! A second window from the same component is a pop-up: a small banner for
//! a new notification, shown over apps near the top of the screen until the
//! component closes it (RFC-0003, interface 1.1).
//!
//! If the component ends, it is started again after a short wait; after 3
//! crashes in a row a component the user chose is set aside and the default
//! takes over (RFC-0001).

use phoneos_compd::{load, CrashOutcome, Registry};
use phoneos_roles::{InterfaceVersion, Role};
use std::process::{Child, Command};
use std::time::{Duration, Instant};

/// The notifications interface version this shell offers (RFC-0003).
pub const NOTIFICATIONS_INTERFACE: InterfaceVersion = InterfaceVersion::new(1, 1);

/// Wait before starting the panel again after it ended.
const RESTART_DELAY: Duration = Duration::from_secs(2);

/// Notifications panel state. `W` is the window type (smithay's `Window`
/// in the shell, a plain number in tests).
#[derive(Debug)]
pub struct Panel<W> {
    /// Where the program comes from; `None` when the role is not used.
    registry: Option<Registry>,
    child: Option<Child>,
    window: Option<W>,
    /// The pop-up banner window, while the component has one open.
    popup: Option<W>,
    shown: bool,
    last_start: Option<Instant>,
}

impl<W: PartialEq + Clone> Default for Panel<W> {
    fn default() -> Self {
        Panel {
            registry: None,
            child: None,
            window: None,
            popup: None,
            shown: false,
            last_start: None,
        }
    }
}

impl<W: PartialEq + Clone> Panel<W> {
    /// Start the component that fills the notifications role on this system.
    pub fn start_from_system(&mut self) {
        let (reg, warnings) = load::load_registry(
            &load::Paths::system(),
            &[(Role::Notifications, NOTIFICATIONS_INTERFACE)],
        );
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
        match reg.active(Role::Notifications) {
            Ok(m) => {
                tracing::info!(component = %m.id, "notifications component");
                m.exec.clone()
            }
            Err(e) => {
                tracing::warn!("no notifications component: {e}");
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
        cmd.env_remove("PHONEOS_NOTIFICATIONS_DEMO");
        cmd.env_remove("PHONEOS_NOTIFICATIONS_SNAPSHOT");
        match cmd.spawn() {
            Ok(child) => {
                tracing::info!(pid = child.id(), program, "notifications panel started");
                self.child = Some(child);
            }
            Err(e) => tracing::warn!("could not start the notifications panel {program}: {e}"),
        }
    }

    /// Whether a client with this process id is the panel.
    pub fn owns_pid(&self, pid: i32) -> bool {
        self.child.as_ref().is_some_and(|c| c.id() as i32 == pid)
    }

    /// The panel opened a window. The first one is the panel itself (it
    /// stays hidden until pulled down); one opened while the panel window
    /// exists is a pop-up. Returns true for a pop-up.
    pub fn add_window(&mut self, w: W) -> bool {
        if self.window.is_none() {
            self.window = Some(w);
            false
        } else {
            self.popup = Some(w);
            true
        }
    }

    /// The pop-up banner, if one is open.
    pub fn popup(&self) -> Option<&W> {
        self.popup.as_ref()
    }

    /// A window closed; true when it was the pop-up.
    pub fn popup_closed(&mut self, w: &W) -> bool {
        if self.popup.as_ref() != Some(w) {
            return false;
        }
        self.popup = None;
        true
    }

    /// The panel's window, if it has one.
    pub fn window(&self) -> Option<&W> {
        self.window.as_ref()
    }

    /// A window closed; true when it was the panel's.
    pub fn window_closed(&mut self, w: &W) -> bool {
        if self.window.as_ref() != Some(w) {
            return false;
        }
        self.window = None;
        self.shown = false;
        true
    }

    /// Whether the panel is pulled down now.
    pub fn is_shown(&self) -> bool {
        self.shown && self.window.is_some()
    }

    /// Pull the panel down. Returns its window to put on screen, or `None`
    /// if it has no window yet.
    pub fn show(&mut self) -> Option<W> {
        let w = self.window.clone()?;
        self.shown = true;
        Some(w)
    }

    /// Put the panel away. Returns its window to take off screen, if it was
    /// showing.
    pub fn hide(&mut self) -> Option<W> {
        if !self.is_shown() {
            self.shown = false;
            return None;
        }
        self.shown = false;
        self.window.clone()
    }

    /// Check on the panel program (call often). Returns true when it was
    /// started again.
    pub fn poll(&mut self) -> bool {
        if self.registry.is_none() {
            return false;
        }
        if let Some(child) = self.child.as_mut() {
            match child.try_wait() {
                Ok(None) => return false,
                Ok(Some(status)) => {
                    tracing::warn!(%status, "notifications panel ended");
                    self.child = None;
                    self.window = None;
                    self.popup = None;
                    self.shown = false;
                    self.crashed();
                }
                Err(e) => {
                    tracing::warn!("notifications panel status unknown ({e})");
                    self.child = None;
                    self.crashed();
                }
            }
        }
        let due = self.last_start.is_none_or(|t| t.elapsed() >= RESTART_DELAY);
        if self.child.is_none() && due {
            self.spawn();
            return self.child.is_some();
        }
        false
    }

    fn crashed(&mut self) {
        if let Some(reg) = self.registry.as_mut() {
            if let CrashOutcome::FellBackToDefault { disabled } =
                reg.record_crash(Role::Notifications)
            {
                tracing::warn!(component = %disabled,
                    "notifications panel kept crashing; set aside, the default takes over");
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn registry(program: &str) -> Registry {
        let mut reg = Registry::new();
        reg.offer(Role::Notifications, NOTIFICATIONS_INTERFACE);
        let text = format!(
            "id = \"org.phoneos.notifications\"\nname = \"x\"\nversion = \"1.0.0\"\nprovides = [\"role:notifications@1\"]\nexec = [\"{program}\"]"
        );
        reg.install(phoneos_roles::Manifest::from_toml(&text).unwrap_or_else(|e| panic!("{e}")));
        reg.set_default(Role::Notifications, "org.phoneos.notifications")
            .unwrap_or_else(|e| panic!("{e}"));
        reg
    }

    #[test]
    fn hidden_until_pulled_down() {
        let mut p: Panel<u32> = Panel::default();
        p.start(registry("/bin/sleep"));
        assert!(!p.is_shown());
        assert_eq!(p.show(), None, "no window yet");
        assert!(!p.add_window(4), "the first window is the panel");
        assert!(!p.is_shown(), "a new window stays hidden");
        assert_eq!(p.show(), Some(4));
        assert!(p.is_shown());
        assert_eq!(p.hide(), Some(4));
        assert_eq!(p.hide(), None, "already hidden");
        assert!(!p.window_closed(&5));
        assert!(p.window_closed(&4));
        assert_eq!(p.show(), None);
    }

    #[test]
    fn second_window_is_a_popup() {
        let mut p: Panel<u32> = Panel::default();
        p.start(registry("/bin/sleep"));
        assert!(!p.add_window(1));
        assert!(p.add_window(2), "a second window is a pop-up");
        assert_eq!(p.popup(), Some(&2));
        assert!(!p.window_closed(&2), "the pop-up is not the panel");
        assert!(p.popup_closed(&2));
        assert_eq!(p.popup(), None);
        assert!(p.add_window(3), "a new pop-up later");
        assert_eq!(p.window(), Some(&1));
    }

    #[test]
    fn ended_panel_is_started_again() {
        let mut p: Panel<u32> = Panel::default();
        p.start(registry("/bin/false"));
        let mut restarted = false;
        for _ in 0..300 {
            if p.poll() {
                restarted = true;
                break;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        assert!(restarted);
    }

    #[test]
    fn no_component_means_no_panel() {
        let mut p: Panel<u32> = Panel::default();
        p.start(Registry::new());
        assert!(p.child.is_none());
        let mut unused: Panel<u32> = Panel::default();
        assert!(!unused.poll(), "role not used");
    }
}
