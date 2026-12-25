//! How the shell types any character (RFC-0004): each character or special
//! key gets a spare key code in a keymap built as needed, like the `wtype`
//! tool does. When the keymap changes the shell sends it to apps again.

use crate::message::Special;

/// First key code we hand out (xkb codes start at 8; the key event an app
/// gets is this minus 8).
pub const FIRST_CODE: u32 = 9;
/// How many different keys the keymap holds before it starts over.
pub const CAPACITY: usize = 240;

/// A key symbol the shell can press.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Sym {
    /// A character, written as the Unicode key symbol `U0628`.
    Char(char),
    /// A special key, by its xkb name.
    Special(Special),
}

impl Sym {
    /// The xkb key symbol name.
    pub fn xkb_name(&self) -> String {
        match self {
            Sym::Char(c) => format!("U{:04X}", u32::from(*c)),
            Sym::Special(s) => s.name().to_string(),
        }
    }
}

/// The keymap the shell types with.
#[derive(Debug, Default, Clone)]
pub struct Keymap {
    syms: Vec<Sym>,
}

impl Keymap {
    /// An empty keymap.
    pub fn new() -> Self {
        Keymap::default()
    }

    /// The xkb key code for this symbol, adding it if needed. The bool is
    /// true when the keymap changed and must be sent to apps again.
    pub fn code(&mut self, sym: Sym) -> (u32, bool) {
        if let Some(i) = self.syms.iter().position(|s| *s == sym) {
            return (code_at(i), false);
        }
        if self.syms.len() >= CAPACITY {
            self.syms.clear();
        }
        self.syms.push(sym);
        (code_at(self.syms.len() - 1), true)
    }

    /// The keymap in xkb text format.
    pub fn to_xkb(&self) -> String {
        let last = code_at(self.syms.len().max(1) - 1);
        let mut codes = String::new();
        let mut symbols = String::new();
        for (i, s) in self.syms.iter().enumerate() {
            codes.push_str(&format!("    <K{i}> = {};\n", code_at(i)));
            symbols.push_str(&format!("    key <K{i}> {{ [ {} ] }};\n", s.xkb_name()));
        }
        format!(
            "xkb_keymap {{\n\
             xkb_keycodes \"phoneos\" {{\n    minimum = 8;\n    maximum = {last};\n{codes}}};\n\
             xkb_types \"phoneos\" {{ include \"complete\" }};\n\
             xkb_compatibility \"phoneos\" {{ include \"complete\" }};\n\
             xkb_symbols \"phoneos\" {{\n{symbols}}};\n\
             }};\n"
        )
    }
}

fn code_at(i: usize) -> u32 {
    FIRST_CODE + u32::try_from(i).unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use xkbcommon::xkb;

    #[test]
    fn codes_are_reused_and_new_ones_change_the_keymap() {
        let mut k = Keymap::new();
        assert_eq!(k.code(Sym::Char('ب')), (9, true));
        assert_eq!(k.code(Sym::Special(Special::BackSpace)), (10, true));
        assert_eq!(k.code(Sym::Char('ب')), (9, false));
    }

    #[test]
    fn full_keymap_starts_over() {
        let mut k = Keymap::new();
        for i in 0..CAPACITY {
            let c = char::from_u32(0x4e00 + i as u32).unwrap_or('x');
            k.code(Sym::Char(c));
        }
        assert_eq!(k.code(Sym::Char('a')), (FIRST_CODE, true));
    }

    #[test]
    fn xkbcommon_reads_our_keymap_and_types_arabic() {
        let mut k = Keymap::new();
        let (alef, _) = k.code(Sym::Char('ا'));
        let (bs, _) = k.code(Sym::Special(Special::BackSpace));
        let (emoji, _) = k.code(Sym::Char('😀'));
        let ctx = xkb::Context::new(xkb::CONTEXT_NO_FLAGS);
        let map = xkb::Keymap::new_from_string(
            &ctx,
            k.to_xkb(),
            xkb::KEYMAP_FORMAT_TEXT_V1,
            xkb::KEYMAP_COMPILE_NO_FLAGS,
        )
        .unwrap_or_else(|| panic!("keymap did not compile:\n{}", k.to_xkb()));
        let state = xkb::State::new(&map);
        assert_eq!(state.key_get_utf8(alef.into()), "ا");
        assert_eq!(state.key_get_utf8(emoji.into()), "😀");
        assert_eq!(state.key_get_one_sym(bs.into()), xkb::Keysym::BackSpace);
    }

    #[test]
    fn empty_keymap_still_compiles() {
        let ctx = xkb::Context::new(xkb::CONTEXT_NO_FLAGS);
        let text = Keymap::new().to_xkb();
        assert!(xkb::Keymap::new_from_string(
            &ctx,
            text,
            xkb::KEYMAP_FORMAT_TEXT_V1,
            xkb::KEYMAP_COMPILE_NO_FLAGS
        )
        .is_some());
    }
}
