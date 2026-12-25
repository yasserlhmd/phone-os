//! What the keyboard shows and what each press does. Plain Rust with no Qt,
//! so it is easy to test.

use phoneos_keyboard::layout::{rows, Action, Lang, Page};
use phoneos_keyboard::message::Message;

/// The keyboard's state: language and page.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Board {
    /// Language of the letters.
    pub lang: Lang,
    /// Page on screen.
    pub page: Page,
}

impl Board {
    /// A keyboard showing letters in this language.
    pub fn new(lang: Lang) -> Self {
        Board {
            lang,
            page: Page::Letters,
        }
    }

    /// From a language tag such as "ar_KW.UTF-8" (Arabic) or anything else
    /// (English).
    pub fn from_tag(tag: &str) -> Self {
        let arabic = tag.to_ascii_lowercase().starts_with("ar");
        Board::new(if arabic { Lang::Arabic } else { Lang::English })
    }

    /// The keys on screen as JSON for QML: rows of {label, width, kind},
    /// where kind is "char", "control" or "space".
    pub fn rows_json(&self) -> String {
        let rows: Vec<Vec<serde_json::Value>> = rows(self.lang, self.page)
            .iter()
            .map(|row| {
                row.iter()
                    .map(|k| {
                        let kind = match &k.action {
                            Action::Text(t) if t == " " => "space",
                            Action::Text(_) => "char",
                            Action::Shift if self.page == Page::Shifted => "active",
                            _ => "control",
                        };
                        serde_json::json!({"label": k.label, "width": k.width, "kind": kind})
                    })
                    .collect()
            })
            .collect();
        serde_json::to_string(&rows).unwrap_or_else(|_| "[]".into())
    }

    /// The user pressed the key at this row and column. Returns the message
    /// for the shell, if the key types something.
    pub fn press(&mut self, row: usize, col: usize) -> Option<Message> {
        let key = rows(self.lang, self.page).get(row)?.get(col)?.clone();
        match key.action {
            Action::Shift => {
                self.page = if self.page == Page::Shifted {
                    Page::Letters
                } else {
                    Page::Shifted
                };
                None
            }
            Action::Symbols => {
                self.page = if self.page == Page::Symbols {
                    Page::Letters
                } else {
                    Page::Symbols
                };
                None
            }
            Action::Language => {
                self.lang = self.lang.other();
                self.page = Page::Letters;
                None
            }
            ref a @ Action::Text(_) => {
                // Shift is for one letter, like on every phone.
                if self.page == Page::Shifted {
                    self.page = Page::Letters;
                }
                a.message()
            }
            a => a.message(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use phoneos_keyboard::message::Special;

    #[test]
    fn typing_english_with_one_shot_shift() {
        let mut b = Board::new(Lang::English);
        assert_eq!(b.press(2, 0), None, "shift");
        assert_eq!(b.press(0, 0), Some(Message::Text("Q".into())));
        assert_eq!(
            b.press(0, 0),
            Some(Message::Text("q".into())),
            "shift is for one letter"
        );
    }

    #[test]
    fn language_and_symbols_keys() {
        let mut b = Board::from_tag("ar_KW.UTF-8");
        assert_eq!(b.press(0, 0), Some(Message::Text("ض".into())));
        assert_eq!(b.press(3, 0), None, "symbols");
        assert_eq!(b.press(0, 0), Some(Message::Text("١".into())));
        assert_eq!(b.press(3, 1), None, "language");
        assert_eq!(b, Board::new(Lang::English));
    }

    #[test]
    fn special_keys_and_space() {
        let mut b = Board::new(Lang::English);
        let bottom = phoneos_keyboard::layout::rows(Lang::English, Page::Letters)[3].len();
        assert_eq!(b.press(3, 2), Some(Message::Text(" ".into())));
        assert_eq!(b.press(3, 3), Some(Message::Key(Special::Return)));
        assert_eq!(b.press(3, bottom - 1), Some(Message::Hide));
        let third = phoneos_keyboard::layout::rows(Lang::English, Page::Letters)[2].len();
        assert_eq!(
            b.press(2, third - 1),
            Some(Message::Key(Special::BackSpace))
        );
        assert_eq!(b.press(9, 9), None, "no such key");
    }

    #[test]
    fn json_marks_kinds() {
        let json: serde_json::Value =
            serde_json::from_str(&Board::new(Lang::Arabic).rows_json()).unwrap_or_default();
        assert_eq!(json[0][0]["label"], "ض");
        assert_eq!(json[0][0]["kind"], "char");
        assert_eq!(json[3][2]["kind"], "space");
    }
}
