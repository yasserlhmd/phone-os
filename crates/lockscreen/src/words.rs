//! What the lock screen says: the time and the date, in the user's language.
//! Plain Rust with no Qt, so it is easy to test.

use phoneos_locale::{convert_digits, direction_for_language, Digits, Direction};

/// The user's language as far as the lock screen cares.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Lang {
    /// Arabic (or another right-to-left language).
    pub rtl: bool,
    /// Arabic names for days and months.
    pub arabic: bool,
    /// Digit shapes to use.
    pub digits: Digits,
}

impl Lang {
    /// From a language tag such as "ar", "ar_KW.UTF-8" or "en-US".
    pub fn from_tag(tag: &str) -> Self {
        let code = tag
            .split(['_', '-', '.', '@'])
            .next()
            .unwrap_or("")
            .to_ascii_lowercase();
        let arabic = code == "ar";
        Lang {
            rtl: direction_for_language(&code) == Direction::Rtl,
            arabic,
            digits: if arabic {
                Digits::ArabicIndic
            } else {
                Digits::Western
            },
        }
    }

    /// From PHONEOS_LANG, then LANG, else English.
    pub fn from_env() -> Self {
        let tag = std::env::var("PHONEOS_LANG")
            .or_else(|_| std::env::var("LANG"))
            .unwrap_or_else(|_| "en".into());
        Lang::from_tag(&tag)
    }
}

const DAYS_EN: [&str; 7] = [
    "Monday",
    "Tuesday",
    "Wednesday",
    "Thursday",
    "Friday",
    "Saturday",
    "Sunday",
];
const DAYS_AR: [&str; 7] = [
    "الاثنين",
    "الثلاثاء",
    "الأربعاء",
    "الخميس",
    "الجمعة",
    "السبت",
    "الأحد",
];
const MONTHS_EN: [&str; 12] = [
    "January",
    "February",
    "March",
    "April",
    "May",
    "June",
    "July",
    "August",
    "September",
    "October",
    "November",
    "December",
];
// The month names used in Kuwait and the Gulf (not the Levantine ones).
const MONTHS_AR: [&str; 12] = [
    "يناير",
    "فبراير",
    "مارس",
    "أبريل",
    "مايو",
    "يونيو",
    "يوليو",
    "أغسطس",
    "سبتمبر",
    "أكتوبر",
    "نوفمبر",
    "ديسمبر",
];

/// "21:05" or "٢١:٠٥".
pub fn time_text(hour: i8, minute: i8, lang: Lang) -> String {
    convert_digits(&format!("{hour:02}:{minute:02}"), lang.digits)
}

/// "Tuesday 8 December" or "الثلاثاء ٨ ديسمبر". `weekday` counts from
/// Monday = 0, `month` from January = 1.
pub fn date_text(weekday: usize, day: i8, month: i8, lang: Lang) -> String {
    let m = (month.clamp(1, 12) - 1) as usize;
    let w = weekday % 7;
    let (days, months) = if lang.arabic {
        (&DAYS_AR, &MONTHS_AR)
    } else {
        (&DAYS_EN, &MONTHS_EN)
    };
    convert_digits(&format!("{} {} {}", days[w], day, months[m]), lang.digits)
}

/// The line under the clock that says how to unlock.
pub fn unlock_hint(lang: Lang) -> &'static str {
    if lang.arabic {
        "اسحب للأعلى لفتح القفل"
    } else {
        "Swipe up to unlock"
    }
}

/// Title over the PIN pad.
pub fn pin_prompt(lang: Lang) -> &'static str {
    if lang.arabic {
        "أدخل الرمز"
    } else {
        "Enter PIN"
    }
}

/// Shown after a wrong PIN.
pub fn wrong_pin(lang: Lang) -> &'static str {
    if lang.arabic {
        "رمز خاطئ"
    } else {
        "Wrong PIN"
    }
}

/// Shown while too many wrong PINs make the phone wait.
pub fn wait_text(seconds: u64, lang: Lang) -> String {
    if lang.arabic {
        convert_digits(&format!("حاول مرة أخرى بعد {seconds} ثانية"), lang.digits)
    } else {
        format!("Try again in {seconds} s")
    }
}

/// A digit (0 to 9) as the user reads it, for the PIN pad keys.
pub fn digit(n: u8, lang: Lang) -> String {
    convert_digits(&(n % 10).to_string(), lang.digits)
}

/// The PIN with Arabic-Indic or Persian digits turned into 0-9, other
/// characters kept (the password is checked exactly as typed otherwise).
pub fn western_digits(pin: &str) -> String {
    pin.chars()
        .map(|c| match c {
            '\u{0660}'..='\u{0669}' => char::from(b'0' + (c as u32 - 0x0660) as u8),
            '\u{06F0}'..='\u{06F9}' => char::from(b'0' + (c as u32 - 0x06F0) as u8),
            _ => c,
        })
        .collect()
}

/// Time and date for a moment, in local time.
pub fn now_texts(now: &jiff::Zoned, lang: Lang) -> (String, String) {
    let weekday = now.weekday().to_monday_zero_offset() as usize;
    (
        time_text(now.hour(), now.minute(), lang),
        date_text(weekday, now.day(), now.month(), lang),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn languages() {
        let ar = Lang::from_tag("ar_KW.UTF-8");
        assert!(ar.rtl && ar.arabic && ar.digits == Digits::ArabicIndic);
        let en = Lang::from_tag("en-US");
        assert!(!en.rtl && !en.arabic && en.digits == Digits::Western);
        assert!(!Lang::from_tag("").arabic);
    }

    #[test]
    fn time_in_both_languages() {
        assert_eq!(time_text(9, 5, Lang::from_tag("en")), "09:05");
        assert_eq!(time_text(21, 30, Lang::from_tag("ar")), "٢١:٣٠");
    }

    #[test]
    fn date_in_both_languages() {
        assert_eq!(
            date_text(1, 8, 12, Lang::from_tag("en")),
            "Tuesday 8 December"
        );
        assert_eq!(
            date_text(1, 8, 12, Lang::from_tag("ar")),
            "الثلاثاء ٨ ديسمبر"
        );
        // Out-of-range input does not panic.
        assert_eq!(
            date_text(13, 1, 0, Lang::from_tag("en")),
            "Sunday 1 January"
        );
    }

    #[test]
    fn from_a_real_moment() {
        let t: jiff::Zoned = "2026-12-08T09:07:00+03:00[Asia/Kuwait]"
            .parse()
            .expect("time");
        let (time, date) = now_texts(&t, Lang::from_tag("en"));
        assert_eq!(time, "09:07");
        assert_eq!(date, "Tuesday 8 December");
    }
    #[test]
    fn pin_words_and_digits() {
        let ar = Lang::from_tag("ar");
        let en = Lang::from_tag("en");
        assert_eq!(digit(7, ar), "٧");
        assert_eq!(digit(7, en), "7");
        assert_eq!(wait_text(30, ar), "حاول مرة أخرى بعد ٣٠ ثانية");
        assert_eq!(wait_text(30, en), "Try again in 30 s");
        assert_eq!(western_digits("١٤٧۱x9"), "1471x9");
        assert_ne!(pin_prompt(ar), pin_prompt(en));
        assert_ne!(wrong_pin(ar), wrong_pin(en));
    }
}
