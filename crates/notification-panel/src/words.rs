//! What the panel says, in the user's language, and the list it shows.
//! Plain Rust with no Qt, so it is easy to test.

use phoneos_locale::{convert_digits, direction_for_language, Digits, Direction};
use phoneos_notifications::store::{Store, Urgency};
use std::time::Instant;

/// The user's language as far as the panel cares.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Lang {
    /// Right-to-left layout.
    pub rtl: bool,
    /// Arabic words and digits.
    pub arabic: bool,
}

impl Lang {
    /// From a language tag such as "ar", "ar_KW.UTF-8" or "en-US".
    pub fn from_tag(tag: &str) -> Self {
        let code = tag
            .split(['_', '-', '.', '@'])
            .next()
            .unwrap_or("")
            .to_ascii_lowercase();
        Lang {
            rtl: direction_for_language(&code) == Direction::Rtl,
            arabic: code == "ar",
        }
    }

    /// From PHONEOS_LANG, then LANG, else English.
    pub fn from_env() -> Self {
        let tag = std::env::var("PHONEOS_LANG")
            .or_else(|_| std::env::var("LANG"))
            .unwrap_or_else(|_| "en".into());
        Lang::from_tag(&tag)
    }

    fn digits(self, s: &str) -> String {
        let style = if self.arabic {
            Digits::ArabicIndic
        } else {
            Digits::Western
        };
        convert_digits(s, style)
    }
}

/// Fixed words on the panel.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Words {
    /// Panel title.
    pub title: &'static str,
    /// The Do Not Disturb switch.
    pub do_not_disturb: &'static str,
    /// The button that dismisses every notification.
    pub clear_all: &'static str,
    /// Shown when there is nothing.
    pub empty: &'static str,
}

/// The fixed words for a language.
pub fn words(lang: Lang) -> Words {
    if lang.arabic {
        Words {
            title: "الإشعارات",
            do_not_disturb: "عدم الإزعاج",
            clear_all: "مسح الكل",
            empty: "لا توجد إشعارات",
        }
    } else {
        Words {
            title: "Notifications",
            do_not_disturb: "Do not disturb",
            clear_all: "Clear all",
            empty: "No notifications",
        }
    }
}

/// How long ago, short: "now", "5 min", "2 h" (Arabic: "الآن", "٥ د", "٢ س").
pub fn age(lang: Lang, secs: u64) -> String {
    let text = match (secs, lang.arabic) {
        (0..=59, false) => "now".to_string(),
        (0..=59, true) => "الآن".to_string(),
        (60..=3599, false) => format!("{} min", secs / 60),
        (60..=3599, true) => format!("{} د", secs / 60),
        (_, false) => format!("{} h", secs / 3600),
        (_, true) => format!("{} س", secs / 3600),
    };
    lang.digits(&text)
}

/// The list for QML, as JSON: newest first, each with id, app, summary,
/// body, critical and age.
pub fn items_json(store: &Store, lang: Lang, now: Instant) -> String {
    let items: Vec<serde_json::Value> = store
        .list()
        .map(|n| {
            serde_json::json!({
                "id": n.id,
                "app": n.app_name,
                "summary": n.summary,
                "body": n.body,
                "critical": n.urgency == Urgency::Critical,
                "age": age(lang, now.saturating_duration_since(n.received).as_secs()),
            })
        })
        .collect();
    serde_json::Value::Array(items).to_string()
}

/// Sample notifications for screenshot tests (PHONEOS_NOTIFICATIONS_DEMO=1).
pub fn add_demo(store: &mut Store, lang: Lang, now: Instant) {
    use phoneos_notifications::store::Request;
    let samples: [(&str, &str, &str, Urgency); 3] = if lang.arabic {
        [
            ("الرسائل", "سارة", "وصلت؟ أنا عند الباب", Urgency::Normal),
            (
                "التقويم",
                "اجتماع الفريق",
                "بعد ١٥ دقيقة في المكتب",
                Urgency::Normal,
            ),
            ("المنبه", "منبه ٦:٣٠", "حان وقت الاستيقاظ", Urgency::Critical),
        ]
    } else {
        [
            (
                "Messages",
                "Sara",
                "Are you here? I'm at the door",
                Urgency::Normal,
            ),
            (
                "Calendar",
                "Team meeting",
                "In 15 minutes at the office",
                Urgency::Normal,
            ),
            ("Alarm", "Alarm 6:30", "Time to wake up", Urgency::Critical),
        ]
    };
    for (app, summary, body, urgency) in samples {
        store.notify(
            Request {
                app_name: app.into(),
                summary: summary.into(),
                body: body.into(),
                urgency,
                expire_timeout: 0,
                ..Request::default()
            },
            now,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const AR: Lang = Lang {
        rtl: true,
        arabic: true,
    };
    const EN: Lang = Lang {
        rtl: false,
        arabic: false,
    };

    #[test]
    fn language_from_tags() {
        assert_eq!(Lang::from_tag("ar_KW.UTF-8"), AR);
        assert_eq!(Lang::from_tag("en-US"), EN);
        assert_eq!(Lang::from_tag(""), EN);
    }

    #[test]
    fn ages_in_both_languages() {
        assert_eq!(age(EN, 5), "now");
        assert_eq!(age(EN, 300), "5 min");
        assert_eq!(age(EN, 7200), "2 h");
        assert_eq!(age(AR, 5), "الآن");
        assert_eq!(age(AR, 300), "٥ د");
        assert_eq!(age(AR, 7200), "٢ س");
    }

    #[test]
    fn words_differ_by_language() {
        assert_eq!(words(EN).clear_all, "Clear all");
        assert_eq!(words(AR).title, "الإشعارات");
    }

    #[test]
    fn list_as_json_newest_first() {
        let mut s = Store::new();
        let now = Instant::now();
        add_demo(&mut s, EN, now);
        let json: serde_json::Value =
            serde_json::from_str(&items_json(&s, EN, now)).unwrap_or_default();
        let items = json.as_array().cloned().unwrap_or_default();
        assert_eq!(items.len(), 3);
        assert_eq!(items[0]["app"], "Alarm");
        assert_eq!(items[0]["critical"], true);
        assert_eq!(items[2]["summary"], "Sara");
        assert_eq!(items[2]["age"], "now");
    }

    #[test]
    fn json_escapes_text_from_apps() {
        let mut s = Store::new();
        s.notify(
            phoneos_notifications::store::Request {
                summary: "\"quoted\" <b>bold</b>\n".into(),
                ..Default::default()
            },
            Instant::now(),
        );
        let json: serde_json::Value =
            serde_json::from_str(&items_json(&s, EN, Instant::now())).unwrap_or_default();
        assert_eq!(json[0]["summary"], "\"quoted\" <b>bold</b>\n");
    }
}
