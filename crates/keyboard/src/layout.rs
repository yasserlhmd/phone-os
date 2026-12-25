//! The keys of our keyboards: English (QWERTY) and Arabic (the usual Arabic
//! PC layout, so letters are where people expect them), each with a Shift
//! page, and a numbers and symbols page.

use crate::message::{Message, Special};

/// Which language's letters show.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Lang {
    /// English, left to right.
    English,
    /// Arabic, right to left.
    Arabic,
}

impl Lang {
    /// The other language (the globe key).
    pub fn other(self) -> Lang {
        match self {
            Lang::English => Lang::Arabic,
            Lang::Arabic => Lang::English,
        }
    }

    /// Whether the keyboard is laid out right to left.
    pub fn rtl(self) -> bool {
        self == Lang::Arabic
    }
}

/// Which page of keys shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Page {
    /// Letters.
    Letters,
    /// Letters with Shift (capitals; in Arabic, hamzas and marks).
    Shifted,
    /// Digits and symbols.
    Symbols,
}

/// What a key does.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Action {
    /// Type this text.
    Text(String),
    /// A special key (Backspace, Enter).
    Special(Special),
    /// Toggle Shift.
    Shift,
    /// Switch between letters and symbols.
    Symbols,
    /// Switch language.
    Language,
    /// Put the keyboard away.
    Hide,
}

impl Action {
    /// The message this key sends to the shell, if any (Shift and page or
    /// language keys only change the keyboard itself).
    pub fn message(&self) -> Option<Message> {
        match self {
            Action::Text(t) => Some(Message::Text(t.clone())),
            Action::Special(s) => Some(Message::Key(*s)),
            Action::Hide => Some(Message::Hide),
            Action::Shift | Action::Symbols | Action::Language => None,
        }
    }
}

/// One key.
#[derive(Debug, Clone, PartialEq)]
pub struct Key {
    /// What is written on it.
    pub label: String,
    /// What it does.
    pub action: Action,
    /// Width in key units (most keys are 1).
    pub width: f32,
}

fn text(s: &str) -> Key {
    // A mark (fatha, shadda...) is invisible on its own, so its key shows
    // it on a tatweel; it still types only the mark.
    let mark = s.chars().all(|c| ('\u{64b}'..='\u{655}').contains(&c));
    let label = if mark {
        format!("\u{640}{s}")
    } else {
        s.to_string()
    };
    Key {
        label,
        action: Action::Text(s.to_string()),
        width: 1.0,
    }
}

fn row(chars: &str) -> Vec<Key> {
    chars
        .split(' ')
        .filter(|s| !s.is_empty())
        .map(text)
        .collect()
}

fn control(label: &str, action: Action, width: f32) -> Key {
    Key {
        label: label.to_string(),
        action,
        width,
    }
}

/// The rows of keys for a language and page, top to bottom. Each row is in
/// reading order (right to left for Arabic is up to whoever draws it).
pub fn rows(lang: Lang, page: Page) -> Vec<Vec<Key>> {
    let (r1, r2, r3) = match (lang, page) {
        (Lang::English, Page::Letters) => (
            row("q w e r t y u i o p"),
            row("a s d f g h j k l"),
            row("z x c v b n m"),
        ),
        (Lang::English, Page::Shifted) => (
            row("Q W E R T Y U I O P"),
            row("A S D F G H J K L"),
            row("Z X C V B N M"),
        ),
        (Lang::Arabic, Page::Letters) => (
            row("ض ص ث ق ف غ ع ه خ ح ج"),
            row("ش س ي ب ل ا ت ن م ك ط"),
            row("ذ ء ؤ ر ى ة و ز ظ د"),
        ),
        (Lang::Arabic, Page::Shifted) => (
            row("\u{64e} \u{64b} \u{650} \u{64d} \u{64f} \u{64c} \u{651} \u{652} ـ ٔ"),
            row("أ إ آ ئ لا لأ لإ لآ « »"),
            row("، ؛ ؟ ! . : ( )"),
        ),
        (Lang::English, Page::Symbols) => (
            row("1 2 3 4 5 6 7 8 9 0"),
            row("@ # $ % & - + ( ) /"),
            row("* \" ' : ; ! ? , ."),
        ),
        (Lang::Arabic, Page::Symbols) => (
            row("١ ٢ ٣ ٤ ٥ ٦ ٧ ٨ ٩ ٠"),
            row("@ # $ ٪ & - + ( ) /"),
            row("* \" ' : ؛ ! ؟ ، ."),
        ),
    };
    // Shift and Backspace share what the letters leave of an 11-key row.
    let extra = if page == Page::Symbols { 1 } else { 2 };
    let side = ((11.0 - r3.len() as f32) / extra as f32).clamp(1.0, 2.0);
    let mut third = Vec::new();
    if page != Page::Symbols {
        third.push(control("⇧", Action::Shift, side));
    }
    third.extend(r3);
    third.push(control("⌫", Action::Special(Special::BackSpace), side));
    let (symbols_label, space_label) = match (lang, page) {
        (Lang::Arabic, Page::Symbols) => ("أبج", "مسافة"),
        (Lang::English, Page::Symbols) => ("abc", "space"),
        (Lang::Arabic, _) => ("١٢٣", "مسافة"),
        (Lang::English, _) => ("123", "space"),
    };
    let bottom = vec![
        control(symbols_label, Action::Symbols, 1.5),
        control("🌐", Action::Language, 1.0),
        Key {
            label: space_label.to_string(),
            action: Action::Text(" ".into()),
            width: 4.5,
        },
        control("⏎", Action::Special(Special::Return), 1.5),
        control("⌄", Action::Hide, 1.0),
    ];
    vec![r1, r2, third, bottom]
}

#[cfg(test)]
mod tests {
    use super::*;

    const LANGS: [Lang; 2] = [Lang::English, Lang::Arabic];
    const PAGES: [Page; 3] = [Page::Letters, Page::Shifted, Page::Symbols];

    #[test]
    fn every_page_has_four_rows_backspace_space_and_enter() {
        for lang in LANGS {
            for page in PAGES {
                let r = rows(lang, page);
                assert_eq!(r.len(), 4, "{lang:?} {page:?}");
                let all: Vec<&Key> = r.iter().flatten().collect();
                for needed in [
                    Action::Special(Special::BackSpace),
                    Action::Special(Special::Return),
                    Action::Text(" ".into()),
                    Action::Language,
                    Action::Symbols,
                ] {
                    assert!(
                        all.iter().any(|k| k.action == needed),
                        "{lang:?} {page:?} {needed:?}"
                    );
                }
            }
        }
    }

    #[test]
    fn every_arabic_letter_is_on_the_letters_page() {
        let typed: String = rows(Lang::Arabic, Page::Letters)
            .iter()
            .flatten()
            .filter_map(|k| match &k.action {
                Action::Text(t) => Some(t.clone()),
                _ => None,
            })
            .collect();
        for c in "ابتثجحخدذرزسشصضطظعغفقكلمنهويءآأإؤئىة".chars()
        {
            let on_letters = typed.contains(c);
            let on_shift = rows(Lang::Arabic, Page::Shifted)
                .iter()
                .flatten()
                .any(|k| k.action == Action::Text(c.to_string()));
            assert!(on_letters || on_shift, "missing {c}");
        }
    }

    #[test]
    fn rows_fit_on_a_phone() {
        for lang in LANGS {
            for page in PAGES {
                for r in rows(lang, page) {
                    let width: f32 = r.iter().map(|k| k.width).sum();
                    assert!(width <= 12.0, "{lang:?} {page:?} row is {width} keys wide");
                }
            }
        }
    }

    #[test]
    fn marks_show_on_a_tatweel_but_type_alone() {
        let shadda = text("\u{651}");
        assert_eq!(shadda.label, "\u{640}\u{651}");
        assert_eq!(shadda.action, Action::Text("\u{651}".into()));
    }

    #[test]
    fn keys_send_messages() {
        assert_eq!(text("ب").action.message(), Some(Message::Text("ب".into())));
        assert_eq!(Action::Shift.message(), None);
        assert_eq!(Action::Hide.message(), Some(Message::Hide));
    }

    #[test]
    fn language_key_flips() {
        assert_eq!(Lang::English.other(), Lang::Arabic);
        assert!(Lang::Arabic.rtl());
    }
}
