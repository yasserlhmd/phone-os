//! The keyboard role (RFC-0004), the parts that need no screen:
//!
//! - [`layout`]: the keys of our Arabic and English keyboards.
//! - [`message`]: what the keyboard writes to the shell, one line each.
//! - [`keymap`]: how the shell turns any character into a key press.

pub mod keymap;
pub mod layout;
pub mod message;
