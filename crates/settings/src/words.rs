//! What the app says, in the user's language. Plain Rust, easy to test.

use phoneos_locale::{direction_for_language, Direction};

/// Arabic words and right-to-left layout, or English.
pub fn arabic_from_tag(tag: &str) -> bool {
    tag.split(['_', '-', '.', '@'])
        .next()
        .unwrap_or("")
        .eq_ignore_ascii_case("ar")
}

/// Right-to-left for this tag.
pub fn rtl_from_tag(tag: &str) -> bool {
    let code = tag.split(['_', '-', '.', '@']).next().unwrap_or("");
    direction_for_language(&code.to_ascii_lowercase()) == Direction::Rtl
}

/// The language the app runs in now: PHONEOS_LANG, then LANG, else English.
pub fn current_tag() -> String {
    std::env::var("PHONEOS_LANG")
        .or_else(|_| std::env::var("LANG"))
        .unwrap_or_else(|_| "en".into())
}

/// Every fixed word on the screens, as JSON for QML (`words.title`, ...).
pub fn words_json(arabic: bool) -> String {
    let pairs: &[(&str, &str, &str)] = &[
        ("title", "الإعدادات", "Settings"),
        ("wifi", "واي فاي", "Wi-Fi"),
        ("language", "اللغة", "Language"),
        ("about", "عن الهاتف", "About phone"),
        ("back", "رجوع", "Back"),
        ("connected", "متصل", "Connected"),
        ("saved", "محفوظة", "Saved"),
        ("secured", "محمية", "Secured"),
        ("open", "مفتوحة", "Open"),
        ("connect", "اتصال", "Connect"),
        ("cancel", "إلغاء", "Cancel"),
        ("forget", "نسيان الشبكة", "Forget network"),
        ("password", "كلمة المرور", "Password"),
        (
            "password_short",
            "كلمة المرور من ٨ أحرف على الأقل",
            "Password must be at least 8 characters",
        ),
        ("connecting", "جارٍ الاتصال…", "Connecting…"),
        ("could_not", "تعذّر الاتصال", "Could not connect"),
        (
            "searching",
            "جارٍ البحث عن الشبكات…",
            "Searching for networks…",
        ),
        ("wifi_off", "الواي فاي مقفل", "Wi-Fi is off"),
        ("turn_on", "تشغيل", "Turn on"),
        (
            "no_wifi",
            "لا يوجد واي فاي في هذا الهاتف",
            "This phone has no Wi-Fi",
        ),
        (
            "no_network_service",
            "خدمة الشبكة لا تعمل",
            "The network service is not running",
        ),
        (
            "language_note",
            "تُطبَّق اللغة بعد إعادة تشغيل الهاتف.",
            "The language applies after the phone restarts.",
        ),
        ("restart", "إعادة التشغيل الآن", "Restart now"),
        ("version", "الإصدار", "Version"),
        ("pin", "رمز القفل", "PIN"),
        (
            "pin_detail",
            "تغيير الرمز الذي يفتح الهاتف",
            "Change the code that unlocks the phone",
        ),
        ("pin_current", "أدخل الرمز الحالي", "Enter your current PIN"),
        ("pin_new", "أدخل رمزًا جديدًا", "Enter a new PIN"),
        (
            "pin_again",
            "أدخل الرمز الجديد مرة أخرى",
            "Enter the new PIN again",
        ),
        (
            "pin_mismatch",
            "الرمزان غير متطابقين، حاول من جديد",
            "The PINs don't match. Try again",
        ),
        (
            "pin_wrong",
            "الرمز الحالي غير صحيح",
            "The current PIN is wrong",
        ),
        (
            "pin_weak",
            "اختر رمزًا أصعب: ٤ أرقام على الأقل، وليس ١١١١ أو ١٢٣٤",
            "Choose a harder PIN: at least 4 digits, not 1111 or 1234",
        ),
        (
            "pin_wait",
            "محاولات كثيرة. حاول بعد %1 ثانية",
            "Too many tries. Try again in %1 seconds",
        ),
        ("pin_done", "تم تغيير الرمز", "PIN changed"),
        ("pin_failed", "تعذّر تغيير الرمز", "Could not change the PIN"),
        ("next", "التالي", "Next"),
        ("parts", "الأجزاء القابلة للتبديل", "Swappable parts"),
        ("parts_detail", "شاشة القفل وغيرها", "Lock screen and more"),
        (
            "parts_note",
            "يُستخدم الجزء المختار في المرة القادمة التي يبدأ فيها.",
            "A part you pick is used the next time it starts.",
        ),
        (
            "parts_pin",
            "أدخل الرمز لتغيير هذا الجزء",
            "Enter your PIN to change this part",
        ),
        ("parts_done", "تم الحفظ", "Saved"),
        ("parts_failed", "تعذّر الحفظ", "Could not save"),
        ("in_use", "مستخدم الآن", "In use"),
        ("role_lock-screen", "شاشة القفل", "Lock screen"),
        ("role_keyboard", "لوحة المفاتيح", "Keyboard"),
        ("role_notifications", "الإشعارات", "Notifications"),
        ("delete", "حذف", "Delete"),
    ];
    let map: serde_json::Map<String, serde_json::Value> = pairs
        .iter()
        .map(|(k, ar, en)| {
            (
                (*k).to_string(),
                serde_json::Value::from(if arabic { *ar } else { *en }),
            )
        })
        .collect();
    serde_json::Value::Object(map).to_string()
}

/// The languages to pick from, as JSON: tag, own name, picked.
pub fn languages_json(picked: &str) -> String {
    let list: Vec<serde_json::Value> = phoneos_locale::choice::LANGUAGES
        .iter()
        .map(|(tag, name)| serde_json::json!({"tag": tag, "name": name, "picked": *tag == picked}))
        .collect();
    serde_json::Value::Array(list).to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn language_tags() {
        assert!(arabic_from_tag("ar_KW.UTF-8"));
        assert!(rtl_from_tag("ar"));
        assert!(!arabic_from_tag("en-US"));
        assert!(!rtl_from_tag("en"));
    }

    #[test]
    fn words_in_both_languages() {
        let ar: serde_json::Value = serde_json::from_str(&words_json(true)).unwrap();
        let en: serde_json::Value = serde_json::from_str(&words_json(false)).unwrap();
        assert_eq!(ar["title"], "الإعدادات");
        assert_eq!(en["wifi"], "Wi-Fi");
        assert_eq!(ar.as_object().unwrap().len(), en.as_object().unwrap().len());
    }

    #[test]
    fn language_list_marks_the_pick() {
        let v: serde_json::Value = serde_json::from_str(&languages_json("en")).unwrap();
        assert_eq!(v[0]["tag"], "ar");
        assert_eq!(v[0]["picked"], false);
        assert_eq!(v[1]["picked"], true);
    }
}
