//! The notification list: what apps sent, what is still showing, and when
//! each one expires. No D-Bus here, so it is easy to test.
//!
//! Follows the freedesktop Desktop Notifications Specification 1.2
//! (<https://specifications.freedesktop.org/notification-spec/latest/>).

use std::collections::VecDeque;
use std::time::{Duration, Instant};

/// Most notifications kept at once. The oldest go first.
pub const MAX_KEPT: usize = 100;
/// Longest summary we keep, in characters. Longer text is cut.
pub const MAX_SUMMARY: usize = 200;
/// Longest body we keep, in characters.
pub const MAX_BODY: usize = 2000;

/// How urgent a notification is (the `urgency` hint).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Default)]
pub enum Urgency {
    /// Can wait (hint value 0).
    Low,
    /// The usual (hint value 1, or no hint).
    #[default]
    Normal,
    /// Must be seen: shown even in Do Not Disturb and never expires (hint value 2).
    Critical,
}

impl Urgency {
    /// From the spec's byte value; unknown values count as normal.
    pub fn from_hint(v: u8) -> Self {
        match v {
            0 => Urgency::Low,
            2 => Urgency::Critical,
            _ => Urgency::Normal,
        }
    }
}

/// Why a notification closed (the spec's `NotificationClosed` reason codes).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reason {
    /// Its time ran out.
    Expired = 1,
    /// The user dismissed it.
    Dismissed = 2,
    /// The app asked to close it (`CloseNotification`).
    Closed = 3,
    /// Anything else (here: pushed out because too many were kept).
    Undefined = 4,
}

/// What an app asked to show (the arguments of `Notify`).
#[derive(Debug, Clone, Default)]
pub struct Request {
    /// The sending app's name.
    pub app_name: String,
    /// Replace this earlier notification instead of adding one (0 = new).
    pub replaces_id: u32,
    /// Icon name or file URI.
    pub app_icon: String,
    /// One-line title.
    pub summary: String,
    /// Longer text. We do not advertise `body-markup`, so this is plain text.
    pub body: String,
    /// The `urgency` hint.
    pub urgency: Urgency,
    /// Milliseconds: -1 = our default (keep until dismissed), 0 = never expire.
    pub expire_timeout: i32,
}

/// A notification we are keeping.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Notification {
    /// Id given to the app; never 0.
    pub id: u32,
    /// The sending app's name.
    pub app_name: String,
    /// Icon name or file URI.
    pub app_icon: String,
    /// One-line title (cut to [`MAX_SUMMARY`]).
    pub summary: String,
    /// Longer text (cut to [`MAX_BODY`]).
    pub body: String,
    /// How urgent it is.
    pub urgency: Urgency,
    /// When it closes by itself, if ever.
    pub expires: Option<Instant>,
    /// When it arrived (or was last replaced).
    pub received: Instant,
}

/// All notifications currently kept, newest first.
#[derive(Debug, Default)]
pub struct Store {
    items: VecDeque<Notification>,
    last_id: u32,
    do_not_disturb: bool,
}

fn cut(text: &str, max: usize) -> String {
    match text.char_indices().nth(max) {
        Some((i, _)) => format!("{}…", &text[..i]),
        None => text.to_string(),
    }
}

impl Store {
    /// An empty list.
    pub fn new() -> Self {
        Self::default()
    }

    fn next_id(&mut self) -> u32 {
        self.last_id = self.last_id.checked_add(1).unwrap_or(1);
        // Skip ids still in use after wrapping around.
        while self.items.iter().any(|n| n.id == self.last_id) {
            self.last_id = self.last_id.checked_add(1).unwrap_or(1);
        }
        self.last_id
    }

    /// Add or replace a notification. Returns its id, and the notifications
    /// pushed out to stay under [`MAX_KEPT`] (to be announced as closed).
    pub fn notify(&mut self, req: Request, now: Instant) -> (u32, Vec<u32>) {
        let expires = match (req.urgency, req.expire_timeout) {
            (Urgency::Critical, _) => None,
            (_, t) if t > 0 => Some(now + Duration::from_millis(t as u64)),
            // -1 (server default) and 0: a phone keeps it in the panel until dismissed.
            _ => None,
        };
        let replacing = req.replaces_id != 0 && self.items.iter().any(|n| n.id == req.replaces_id);
        let id = if replacing {
            self.items.retain(|n| n.id != req.replaces_id);
            req.replaces_id
        } else {
            self.next_id()
        };
        self.items.push_front(Notification {
            id,
            app_name: cut(&req.app_name, MAX_SUMMARY),
            app_icon: req.app_icon,
            summary: cut(&req.summary, MAX_SUMMARY),
            body: cut(&req.body, MAX_BODY),
            urgency: req.urgency,
            expires,
            received: now,
        });
        let mut pushed_out = Vec::new();
        while self.items.len() > MAX_KEPT {
            if let Some(old) = self.items.pop_back() {
                pushed_out.push(old.id);
            }
        }
        (id, pushed_out)
    }

    /// Close every notification; returns their ids.
    pub fn clear(&mut self) -> Vec<u32> {
        self.items.drain(..).map(|n| n.id).collect()
    }

    /// Close one notification. Returns false if there was no such id.
    pub fn close(&mut self, id: u32) -> bool {
        let before = self.items.len();
        self.items.retain(|n| n.id != id);
        self.items.len() != before
    }

    /// Remove every notification whose time has run out; returns their ids.
    pub fn expire(&mut self, now: Instant) -> Vec<u32> {
        let gone: Vec<u32> = self
            .items
            .iter()
            .filter(|n| n.expires.is_some_and(|t| t <= now))
            .map(|n| n.id)
            .collect();
        self.items.retain(|n| !gone.contains(&n.id));
        gone
    }

    /// When the next notification expires, if any (to set a timer).
    pub fn next_expiry(&self) -> Option<Instant> {
        self.items.iter().filter_map(|n| n.expires).min()
    }

    /// Notifications, newest first.
    pub fn list(&self) -> impl Iterator<Item = &Notification> {
        self.items.iter()
    }

    /// Turn Do Not Disturb on or off (a quick setting).
    pub fn set_do_not_disturb(&mut self, on: bool) {
        self.do_not_disturb = on;
    }

    /// Whether Do Not Disturb is on.
    pub fn do_not_disturb(&self) -> bool {
        self.do_not_disturb
    }

    /// Whether this notification should pop up over the screen now. In Do
    /// Not Disturb only critical ones do; the rest wait quietly in the panel.
    pub fn should_pop_up(&self, n: &Notification) -> bool {
        !self.do_not_disturb || n.urgency == Urgency::Critical
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn req(summary: &str) -> Request {
        Request {
            app_name: "test".into(),
            summary: summary.into(),
            expire_timeout: -1,
            ..Request::default()
        }
    }

    fn summaries(s: &Store) -> Vec<&str> {
        s.list().map(|n| n.summary.as_str()).collect()
    }

    #[test]
    fn ids_are_new_and_never_zero() {
        let mut s = Store::new();
        let now = Instant::now();
        let (a, _) = s.notify(req("a"), now);
        let (b, _) = s.notify(req("b"), now);
        assert!(a != 0 && b != 0 && a != b);
        assert_eq!(summaries(&s), ["b", "a"], "newest first");
    }

    #[test]
    fn replaces_id_updates_in_place() {
        let mut s = Store::new();
        let now = Instant::now();
        let (a, _) = s.notify(req("Downloading 10%"), now);
        let (again, _) = s.notify(
            Request {
                replaces_id: a,
                ..req("Downloading 90%")
            },
            now,
        );
        assert_eq!(again, a);
        assert_eq!(summaries(&s), ["Downloading 90%"]);
        // An unknown replaces_id gets a new id, as the spec says.
        let (c, _) = s.notify(
            Request {
                replaces_id: 999,
                ..req("other")
            },
            now,
        );
        assert_ne!(c, 999);
    }

    #[test]
    fn expiry_follows_the_timeout() {
        let mut s = Store::new();
        let now = Instant::now();
        let (short, _) = s.notify(
            Request {
                expire_timeout: 5000,
                ..req("short")
            },
            now,
        );
        s.notify(req("kept"), now);
        s.notify(
            Request {
                expire_timeout: 0,
                ..req("never")
            },
            now,
        );
        s.notify(
            Request {
                expire_timeout: 10,
                urgency: Urgency::Critical,
                ..req("critical")
            },
            now,
        );
        assert_eq!(s.next_expiry(), Some(now + Duration::from_secs(5)));
        assert!(s.expire(now + Duration::from_secs(4)).is_empty());
        assert_eq!(s.expire(now + Duration::from_secs(5)), [short]);
        assert_eq!(summaries(&s), ["critical", "never", "kept"]);
        assert_eq!(s.next_expiry(), None);
    }

    #[test]
    fn close_removes_once() {
        let mut s = Store::new();
        let (a, _) = s.notify(req("a"), Instant::now());
        assert!(s.close(a));
        assert!(!s.close(a));
        assert_eq!(s.list().count(), 0);
        let (b, _) = s.notify(req("b"), Instant::now());
        let (c, _) = s.notify(req("c"), Instant::now());
        assert_eq!(s.clear(), [c, b]);
        assert_eq!(s.list().count(), 0);
    }

    #[test]
    fn keeps_at_most_max_and_reports_pushed_out() {
        let mut s = Store::new();
        let now = Instant::now();
        let (first, _) = s.notify(req("first"), now);
        for i in 1..MAX_KEPT {
            s.notify(req(&i.to_string()), now);
        }
        let (_, pushed) = s.notify(req("one more"), now);
        assert_eq!(pushed, [first]);
        assert_eq!(s.list().count(), MAX_KEPT);
    }

    #[test]
    fn long_text_is_cut_on_a_character_boundary() {
        let mut s = Store::new();
        let arabic = "مرحبا".repeat(100); // 500 characters, 2 bytes each
        s.notify(
            Request {
                body: "x".repeat(MAX_BODY + 50),
                ..req(&arabic)
            },
            Instant::now(),
        );
        let n = s.list().next().map(|n| (n.summary.clone(), n.body.clone()));
        let (summary, body) = n.unwrap_or_default();
        assert_eq!(summary.chars().count(), MAX_SUMMARY + 1);
        assert!(summary.ends_with('…'));
        assert_eq!(body.chars().count(), MAX_BODY + 1);
    }

    #[test]
    fn do_not_disturb_lets_only_critical_pop_up() {
        let mut s = Store::new();
        let now = Instant::now();
        s.notify(req("normal"), now);
        s.notify(
            Request {
                urgency: Urgency::Critical,
                ..req("alarm")
            },
            now,
        );
        let pops = |s: &Store| -> Vec<String> {
            s.list()
                .filter(|n| s.should_pop_up(n))
                .map(|n| n.summary.clone())
                .collect()
        };
        assert_eq!(pops(&s), ["alarm", "normal"]);
        s.set_do_not_disturb(true);
        assert!(s.do_not_disturb());
        assert_eq!(pops(&s), ["alarm"]);
        assert_eq!(s.list().count(), 2, "still kept in the panel");
    }

    #[test]
    fn urgency_hint_values() {
        assert_eq!(Urgency::from_hint(0), Urgency::Low);
        assert_eq!(Urgency::from_hint(1), Urgency::Normal);
        assert_eq!(Urgency::from_hint(2), Urgency::Critical);
        assert_eq!(Urgency::from_hint(9), Urgency::Normal);
    }
}
