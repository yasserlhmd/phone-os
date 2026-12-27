//! Arabic is built in, not bolted on. This crate holds the small rules every
//! part of the OS shares: which way text runs, which digits to show, and the
//! defaults for a region.

use serde::{Deserialize, Serialize};
use unicode_bidi::{bidi_class, BidiClass};

pub mod choice;

/// Which way a piece of text or a whole screen runs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Direction {
    /// Left to right (English).
    Ltr,
    /// Right to left (Arabic).
    Rtl,
}

/// Languages written right to left.
const RTL_LANGS: [&str; 8] = ["ar", "fa", "he", "ur", "ps", "ckb", "yi", "dv"];

/// The screen direction for a language tag such as `ar-KW` or `en`.
pub fn direction_for_language(tag: &str) -> Direction {
    let lang = tag
        .split(['-', '_'])
        .next()
        .unwrap_or("")
        .to_ascii_lowercase();
    if RTL_LANGS.contains(&lang.as_str()) {
        Direction::Rtl
    } else {
        Direction::Ltr
    }
}

/// The direction of a piece of text, from its first strong letter (the
/// Unicode "first strong" rule). Returns `None` for text with no letters,
/// such as "123" or "!!", so the caller can keep the surrounding direction.
pub fn text_direction(text: &str) -> Option<Direction> {
    text.chars().find_map(|c| match bidi_class(c) {
        BidiClass::L => Some(Direction::Ltr),
        BidiClass::R | BidiClass::AL => Some(Direction::Rtl),
        _ => None,
    })
}

/// Which digit shapes to show.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Digits {
    /// 0123456789
    Western,
    /// ٠١٢٣٤٥٦٧٨٩
    ArabicIndic,
}

/// Rewrite every digit in `s` (Western or Arabic-Indic) in the chosen style.
pub fn convert_digits(s: &str, style: Digits) -> String {
    s.chars()
        .map(|c| {
            let value = match c {
                '0'..='9' => Some(c as u32 - '0' as u32),
                '\u{0660}'..='\u{0669}' => Some(c as u32 - 0x0660),
                '\u{06F0}'..='\u{06F9}' => Some(c as u32 - 0x06F0),
                _ => None,
            };
            match value {
                None => c,
                Some(v) => {
                    let base = match style {
                        Digits::Western => '0' as u32,
                        Digits::ArabicIndic => 0x0660,
                    };
                    char::from_u32(base + v).unwrap_or(c)
                }
            }
        })
        .collect()
}

/// Defaults the setup wizard offers for a region. The user can change all of them.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RegionDefaults {
    /// Language tag for the interface.
    pub language: String,
    /// Language to fall back to for missing translations.
    pub fallback: String,
    /// Digits shown in the interface.
    pub digits: Digits,
    /// Keyboard layouts enabled out of the box.
    pub keyboards: Vec<String>,
    /// Time zone.
    pub timezone: String,
    /// First day of the week (0 = Sunday, 6 = Saturday).
    pub week_starts: u8,
}

/// Defaults for an ISO country code such as `KW`. Unknown regions get English.
pub fn region_defaults(country: &str) -> RegionDefaults {
    let gulf = |tz: &str| RegionDefaults {
        language: "ar".into(),
        fallback: "en".into(),
        digits: Digits::Western,
        keyboards: vec!["ar".into(), "en".into()],
        timezone: tz.into(),
        week_starts: 0,
    };
    match country.to_ascii_uppercase().as_str() {
        "KW" => gulf("Asia/Kuwait"),
        "SA" => gulf("Asia/Riyadh"),
        "AE" => RegionDefaults {
            week_starts: 1,
            ..gulf("Asia/Dubai")
        },
        "QA" => gulf("Asia/Qatar"),
        "BH" => gulf("Asia/Bahrain"),
        "OM" => RegionDefaults {
            week_starts: 0,
            ..gulf("Asia/Muscat")
        },
        _ => RegionDefaults {
            language: "en".into(),
            fallback: "en".into(),
            digits: Digits::Western,
            keyboards: vec!["en".into()],
            timezone: "UTC".into(),
            week_starts: 1,
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn language_direction() {
        assert_eq!(direction_for_language("ar"), Direction::Rtl);
        assert_eq!(direction_for_language("ar-KW"), Direction::Rtl);
        assert_eq!(direction_for_language("AR_kw"), Direction::Rtl);
        assert_eq!(direction_for_language("en-US"), Direction::Ltr);
        assert_eq!(direction_for_language(""), Direction::Ltr);
    }

    #[test]
    fn first_strong_letter_decides() {
        assert_eq!(text_direction("مرحبا"), Some(Direction::Rtl));
        assert_eq!(text_direction("Hello"), Some(Direction::Ltr));
        assert_eq!(text_direction("123 مرحبا Hello"), Some(Direction::Rtl));
        assert_eq!(text_direction("  (Zain) زين"), Some(Direction::Ltr));
        assert_eq!(text_direction("שלום"), Some(Direction::Rtl));
        assert_eq!(text_direction("2026!"), None);
        assert_eq!(text_direction(""), None);
    }

    #[test]
    fn digits_convert_both_ways() {
        assert_eq!(
            convert_digits("KD 12.500", Digits::ArabicIndic),
            "KD ١٢.٥٠٠"
        );
        assert_eq!(convert_digits("٠٥٠ ١٢٣", Digits::Western), "050 123");
        assert_eq!(convert_digits("۱۲۳", Digits::Western), "123");
        assert_eq!(
            convert_digits("no digits", Digits::ArabicIndic),
            "no digits"
        );
    }

    #[test]
    fn kuwait_defaults() {
        let d = region_defaults("kw");
        assert_eq!(d.language, "ar");
        assert_eq!(d.timezone, "Asia/Kuwait");
        assert_eq!(d.keyboards, ["ar", "en"]);
        assert_eq!(direction_for_language(&d.language), Direction::Rtl);
        assert_eq!(region_defaults("ZZ").language, "en");
    }
}
