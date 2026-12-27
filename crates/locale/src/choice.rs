//! The language the phone's user picked in Settings.
//!
//! Kept in `~/.config/phoneos/language` as one tag ("ar" or "en"). The shell
//! reads it when the session starts and passes it on to everything it starts
//! (our screens and apps) through `PHONEOS_LANG`, `LANGUAGE` and `LANG`, so a
//! change shows after the next restart of the session.

use std::io;
use std::path::{Path, PathBuf};

/// Languages the phone offers, as (tag, name in that language).
pub const LANGUAGES: [(&str, &str); 2] = [("ar", "العربية"), ("en", "English")];

/// The file under a home folder.
pub fn file_in(home: &Path) -> PathBuf {
    home.join(".config/phoneos/language")
}

/// The file for the user running this program (from `HOME`).
pub fn user_file() -> Option<PathBuf> {
    std::env::var_os("HOME")
        .filter(|h| !h.is_empty())
        .map(|h| file_in(Path::new(&h)))
}

/// A tag we offer, from the file's text. Anything else counts as no choice.
pub fn parse(text: &str) -> Option<&'static str> {
    let t = text.trim();
    LANGUAGES.iter().map(|(tag, _)| *tag).find(|tag| *tag == t)
}

/// The picked language in this file, if any.
pub fn read(file: &Path) -> Option<&'static str> {
    parse(&std::fs::read_to_string(file).ok()?)
}

/// Save a choice (only tags we offer).
pub fn write(file: &Path, tag: &str) -> io::Result<()> {
    let tag = parse(tag).ok_or_else(|| {
        io::Error::new(
            io::ErrorKind::InvalidInput,
            format!("unknown language {tag:?}"),
        )
    })?;
    if let Some(dir) = file.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let tmp = file.with_extension("new");
    std::fs::write(&tmp, format!("{tag}\n"))?;
    std::fs::rename(&tmp, file)
}

/// The environment for a language: `PHONEOS_LANG` for our screens,
/// `LANGUAGE` and `LANG` for apps.
pub fn environment(tag: &str) -> [(&'static str, String); 3] {
    let lang = match tag {
        "ar" => "ar_KW.UTF-8",
        _ => "en_US.UTF-8",
    };
    [
        ("PHONEOS_LANG", tag.to_string()),
        ("LANGUAGE", tag.to_string()),
        ("LANG", lang.to_string()),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_offered_languages_count() {
        assert_eq!(parse("ar\n"), Some("ar"));
        assert_eq!(parse(" en "), Some("en"));
        assert_eq!(parse("fr"), None);
        assert_eq!(parse(""), None);
    }

    #[test]
    fn a_choice_is_saved_and_read_back() {
        let home = tempfile::tempdir().unwrap();
        let file = file_in(home.path());
        assert_eq!(read(&file), None);
        write(&file, "ar").unwrap();
        assert_eq!(read(&file), Some("ar"));
        write(&file, "en").unwrap();
        assert_eq!(read(&file), Some("en"));
        assert!(write(&file, "xx").is_err());
        assert_eq!(read(&file), Some("en"));
    }

    #[test]
    fn environment_for_apps() {
        let env = environment("ar");
        assert_eq!(env[0], ("PHONEOS_LANG", "ar".to_string()));
        assert_eq!(env[2].1, "ar_KW.UTF-8");
    }
}
