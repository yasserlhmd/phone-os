//! The keyboard role (RFC-0004): the shell starts the on-screen keyboard
//! (ours is `phoneos-keyboard-screen`), gives it a pipe as its standard
//! output, reads what it typed, and shows its window at the bottom of the
//! screen when the user asks for it.
//!
//! What the keyboard sends is typed text, so it is never logged.

use phoneos_compd::{load, CrashOutcome, Registry};
use phoneos_keyboard::message::Message;
use phoneos_roles::{InterfaceVersion, Role};
use std::io::{BufRead, BufReader};
use std::process::{Child, Command, Stdio};
use std::sync::mpsc::{channel, Receiver};
use std::time::{Duration, Instant};

/// The keyboard interface version this shell offers (RFC-0004).
pub const KEYBOARD_INTERFACE: InterfaceVersion = InterfaceVersion::new(1, 0);

/// Wait before starting the keyboard again after it ended.
const RESTART_DELAY: Duration = Duration::from_secs(2);

/// Share of the screen height the keyboard takes.
pub const HEIGHT_SHARE: f64 = 0.4;

/// On-screen keyboard state. `W` is the window type (smithay's `Window` in
/// the shell, a plain number in tests).
#[derive(Debug)]
pub struct Keyboard<W> {
    registry: Option<Registry>,
    child: Option<Child>,
    messages: Option<Receiver<Message>>,
    window: Option<W>,
    shown: bool,
    last_start: Option<Instant>,
}

impl<W> Default for Keyboard<W> {
    fn default() -> Self {
        Keyboard {
            registry: None,
            child: None,
            messages: None,
            window: None,
            shown: false,
            last_start: None,
        }
    }
}

impl<W: PartialEq + Clone> Keyboard<W> {
    /// Start the component that fills the keyboard role on this system.
    pub fn start_from_system(&mut self) {
        let (reg, warnings) = load::load_registry(
            &load::Paths::system(),
            &[(Role::Keyboard, KEYBOARD_INTERFACE)],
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
        match reg.active(Role::Keyboard) {
            Ok(m) => {
                tracing::info!(component = %m.id, "keyboard component");
                m.exec.clone()
            }
            Err(e) => {
                tracing::warn!("no keyboard component: {e}");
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
        cmd.args(args)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .env("PHONEOS_KEYBOARD_FD", "1")
            .env("QT_QPA_PLATFORM", "wayland")
            .env("QT_WAYLAND_DISABLE_WINDOWDECORATION", "1")
            .env_remove("PHONEOS_KEYBOARD_SNAPSHOT")
            .env_remove("PHONEOS_KEYBOARD_PAGE");
        match cmd.spawn() {
            Ok(mut child) => {
                tracing::info!(pid = child.id(), program, "keyboard started");
                if let Some(out) = child.stdout.take() {
                    let (tx, rx) = channel();
                    std::thread::spawn(move || {
                        for line in BufReader::new(out).lines() {
                            let Ok(line) = line else { break };
                            // Malformed lines are dropped (RFC-0004).
                            if let Some(m) = Message::parse(&line) {
                                if tx.send(m).is_err() {
                                    break;
                                }
                            }
                        }
                    });
                    self.messages = Some(rx);
                }
                self.child = Some(child);
            }
            Err(e) => tracing::warn!("could not start the keyboard {program}: {e}"),
        }
    }

    /// What the keyboard sent since the last call.
    pub fn take_messages(&mut self) -> Vec<Message> {
        self.messages
            .as_ref()
            .map(|rx| rx.try_iter().collect())
            .unwrap_or_default()
    }

    /// Whether a client with this process id is the keyboard.
    pub fn owns_pid(&self, pid: i32) -> bool {
        self.child.as_ref().is_some_and(|c| c.id() as i32 == pid)
    }

    /// The keyboard opened its window (hidden until wanted).
    pub fn set_window(&mut self, w: W) {
        self.window = Some(w);
    }

    /// The keyboard's window, if it has one.
    pub fn window(&self) -> Option<&W> {
        self.window.as_ref()
    }

    /// A window closed; true when it was the keyboard's.
    pub fn window_closed(&mut self, w: &W) -> bool {
        if self.window.as_ref() != Some(w) {
            return false;
        }
        self.window = None;
        self.shown = false;
        true
    }

    /// Whether the keyboard is on screen.
    pub fn is_shown(&self) -> bool {
        self.shown && self.window.is_some()
    }

    /// Show the keyboard. Returns its window, or `None` if it has none yet.
    pub fn show(&mut self) -> Option<W> {
        let w = self.window.clone()?;
        self.shown = true;
        Some(w)
    }

    /// Hide the keyboard. Returns its window if it was showing.
    pub fn hide(&mut self) -> Option<W> {
        let was = self.is_shown();
        self.shown = false;
        if was {
            self.window.clone()
        } else {
            None
        }
    }

    /// Check on the keyboard program (call often). Returns true when it was
    /// started again.
    pub fn poll(&mut self) -> bool {
        if self.registry.is_none() {
            return false;
        }
        if let Some(child) = self.child.as_mut() {
            match child.try_wait() {
                Ok(None) => return false,
                Ok(Some(status)) => {
                    tracing::warn!(%status, "keyboard ended");
                    self.ended();
                }
                Err(e) => {
                    tracing::warn!("keyboard status unknown ({e})");
                    self.ended();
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

    fn ended(&mut self) {
        self.child = None;
        self.messages = None;
        self.window = None;
        self.shown = false;
        if let Some(reg) = self.registry.as_mut() {
            if let CrashOutcome::FellBackToDefault { disabled } = reg.record_crash(Role::Keyboard) {
                tracing::warn!(component = %disabled,
                    "keyboard kept crashing; set aside, the default takes over");
            }
        }
    }
}

/// Where the keyboard goes on a screen of this size: full width, at the
/// bottom just above the gesture area.
pub fn area(screen_w: i32, screen_h: i32) -> crate::layout::Rect {
    let app = crate::layout::app_area(screen_w, screen_h);
    let h = ((f64::from(screen_h) * HEIGHT_SHARE).round() as i32).clamp(0, app.h);
    crate::layout::Rect {
        x: 0,
        y: app.y + app.h - h,
        w: screen_w.max(0),
        h,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use phoneos_keyboard::message::Special;

    fn registry(argv: &[&str]) -> Registry {
        let mut reg = Registry::new();
        reg.offer(Role::Keyboard, KEYBOARD_INTERFACE);
        let exec: Vec<String> = argv
            .iter()
            .map(|a| format!("\"{}\"", a.replace('\\', "\\\\").replace('"', "\\\"")))
            .collect();
        let text = format!(
            "id = \"org.phoneos.keyboard\"\nname = \"x\"\nversion = \"1.0.0\"\nprovides = [\"role:keyboard@1\"]\nexec = [{}]",
            exec.join(", ")
        );
        reg.install(phoneos_roles::Manifest::from_toml(&text).unwrap_or_else(|e| panic!("{e}")));
        reg.set_default(Role::Keyboard, "org.phoneos.keyboard")
            .unwrap_or_else(|e| panic!("{e}"));
        reg
    }

    #[test]
    fn reads_what_the_keyboard_types_and_drops_junk() {
        let mut k: Keyboard<u32> = Keyboard::default();
        k.start(registry(&[
            "/bin/sh",
            "-c",
            "printf 'text \\330\\250\\nnonsense\\nkey BackSpace\\nhide\\n'",
        ]));
        let mut got = Vec::new();
        for _ in 0..200 {
            got.extend(k.take_messages());
            if got.len() >= 3 {
                break;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        assert_eq!(
            got,
            vec![
                Message::Text("ب".into()),
                Message::Key(Special::BackSpace),
                Message::Hide
            ]
        );
    }

    #[test]
    fn shown_only_with_a_window() {
        let mut k: Keyboard<u32> = Keyboard::default();
        assert_eq!(k.show(), None);
        k.set_window(7);
        assert!(!k.is_shown());
        assert_eq!(k.show(), Some(7));
        assert_eq!(k.hide(), Some(7));
        assert_eq!(k.hide(), None);
        assert!(k.window_closed(&7));
    }

    #[test]
    fn sits_above_the_gesture_area() {
        let a = area(432, 960);
        assert_eq!((a.x, a.w, a.h), (0, 432, 384));
        assert_eq!(a.y + a.h, 960 - crate::layout::GESTURE_AREA);
    }
}
