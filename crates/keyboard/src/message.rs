//! Messages from the keyboard to the shell (RFC-0004): one per line.
//!
//! ```text
//! text سلام
//! key BackSpace
//! hide
//! ```

use std::fmt;

/// Longest `text` message, in bytes.
pub const MAX_TEXT: usize = 64;

/// A key with no character of its own.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Special {
    /// Delete the character before the cursor.
    BackSpace,
    /// Enter / new line.
    Return,
    /// Tab.
    Tab,
    /// Cursor left.
    Left,
    /// Cursor right.
    Right,
    /// Cursor up.
    Up,
    /// Cursor down.
    Down,
    /// Delete the character after the cursor.
    Delete,
    /// Escape.
    Escape,
}

impl Special {
    /// Every special key.
    pub const ALL: [Special; 9] = [
        Special::BackSpace,
        Special::Return,
        Special::Tab,
        Special::Left,
        Special::Right,
        Special::Up,
        Special::Down,
        Special::Delete,
        Special::Escape,
    ];

    /// The name in messages, which is also its xkb key symbol name.
    pub fn name(self) -> &'static str {
        match self {
            Special::BackSpace => "BackSpace",
            Special::Return => "Return",
            Special::Tab => "Tab",
            Special::Left => "Left",
            Special::Right => "Right",
            Special::Up => "Up",
            Special::Down => "Down",
            Special::Delete => "Delete",
            Special::Escape => "Escape",
        }
    }

    /// The key with this name.
    pub fn from_name(name: &str) -> Option<Special> {
        Special::ALL.into_iter().find(|s| s.name() == name)
    }
}

/// One message from the keyboard.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Message {
    /// Type these characters.
    Text(String),
    /// Press a special key.
    Key(Special),
    /// The user put the keyboard away.
    Hide,
}

impl Message {
    /// Read one line (without its newline). `None` for anything that is not
    /// a valid message; the shell ignores those.
    pub fn parse(line: &str) -> Option<Message> {
        let line = line.strip_suffix('\r').unwrap_or(line);
        if line == "hide" {
            return Some(Message::Hide);
        }
        if let Some(name) = line.strip_prefix("key ") {
            return Special::from_name(name).map(Message::Key);
        }
        let text = line.strip_prefix("text ")?;
        let ok = !text.is_empty() && text.len() <= MAX_TEXT && !text.chars().any(char::is_control);
        ok.then(|| Message::Text(text.to_string()))
    }
}

impl fmt::Display for Message {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Message::Text(t) => write!(f, "text {t}"),
            Message::Key(k) => write!(f, "key {}", k.name()),
            Message::Hide => f.write_str("hide"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trip() {
        for m in [
            Message::Text("سلام".into()),
            Message::Text("Hi there".into()),
            Message::Key(Special::BackSpace),
            Message::Hide,
        ] {
            assert_eq!(Message::parse(&m.to_string()), Some(m));
        }
    }

    #[test]
    fn bad_lines_are_ignored() {
        for line in [
            "",
            "text ",
            "text a\tb",
            "key Hyper",
            "type a",
            "hide now",
            &format!("text {}", "a".repeat(MAX_TEXT + 1)),
        ] {
            assert_eq!(Message::parse(line), None, "{line:?}");
        }
        assert_eq!(Message::parse("hide\r"), Some(Message::Hide));
    }
}
