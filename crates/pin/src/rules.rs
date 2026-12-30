//! What a new PIN must look like (RFC-0005). Plain Rust, easy to test.
//! The limits are constants here so they are easy to change.

/// Fewest digits in a PIN.
pub const MIN_DIGITS: usize = 4;
/// Most digits in a PIN.
pub const MAX_DIGITS: usize = 16;

/// Why a new PIN is refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Weak {
    /// Something other than digits.
    NotDigits,
    /// Fewer than [`MIN_DIGITS`] or more than [`MAX_DIGITS`].
    Length,
    /// The same digit every time (1111).
    Repeated,
    /// A straight run up or down (1234, 9876).
    Run,
    /// The same as the current PIN.
    Unchanged,
}

/// Western digits for a PIN typed with Western or Arabic-Indic digits
/// (٠١٢٣٤٥٦٧٨٩ or ۰۱۲۳۴۵۶۷۸۹), or None if anything else is in it.
pub fn normalize(pin: &str) -> Option<String> {
    pin.chars()
        .map(|c| match c {
            '0'..='9' => Some(c),
            '\u{0660}'..='\u{0669}' => char::from_digit(c as u32 - 0x0660, 10),
            '\u{06F0}'..='\u{06F9}' => char::from_digit(c as u32 - 0x06F0, 10),
            _ => None,
        })
        .collect()
}

/// Check a new PIN against the rules; Ok gives it in Western digits.
pub fn check_new(current: &str, new: &str) -> Result<String, Weak> {
    let new = normalize(new).ok_or(Weak::NotDigits)?;
    if !(MIN_DIGITS..=MAX_DIGITS).contains(&new.len()) {
        return Err(Weak::Length);
    }
    let d: Vec<i32> = new.bytes().map(|b| i32::from(b - b'0')).collect();
    if d.iter().all(|&x| x == d[0]) {
        return Err(Weak::Repeated);
    }
    let steps: Vec<i32> = d.windows(2).map(|w| w[1] - w[0]).collect();
    if steps.iter().all(|&s| s == 1) || steps.iter().all(|&s| s == -1) {
        return Err(Weak::Run);
    }
    if normalize(current).as_deref() == Some(new.as_str()) {
        return Err(Weak::Unchanged);
    }
    Ok(new)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn good_pins_pass_in_either_digits() {
        assert_eq!(check_new("1357", "2468"), Ok("2468".into()));
        assert_eq!(check_new("1357", "٢٤٦٨"), Ok("2468".into()));
        assert_eq!(check_new("1357", "۲۴۶۸۰۱"), Ok("246801".into()));
    }

    #[test]
    fn weak_pins_are_refused() {
        assert_eq!(check_new("0000", "12a4"), Err(Weak::NotDigits));
        assert_eq!(check_new("0000", "135"), Err(Weak::Length));
        assert_eq!(check_new("0000", &"13".repeat(9)), Err(Weak::Length));
        assert_eq!(check_new("0000", "7777"), Err(Weak::Repeated));
        assert_eq!(check_new("0000", "1234"), Err(Weak::Run));
        assert_eq!(check_new("0000", "9876"), Err(Weak::Run));
        assert_eq!(check_new("2468", "٢٤٦٨"), Err(Weak::Unchanged));
    }

    #[test]
    fn digits_are_converted() {
        assert_eq!(normalize("٠١٢٣٤٥٦٧٨٩").as_deref(), Some("0123456789"));
        assert_eq!(normalize("12 3"), None);
    }
}
