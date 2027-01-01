//! The app list QML shows, and starting an app. Plain Rust, easy to test.

use std::path::Path;
use std::process::{Command, Stdio};

use phoneos_apps::AppEntry;

/// The apps as JSON for QML: `[{name, icon, program}]`. `icon` is a
/// `file://` URL or empty (QML then draws a coloured tile with a letter).
pub fn json(apps: &[AppEntry], root: &Path) -> String {
    let rows: Vec<serde_json::Value> = apps
        .iter()
        .map(|a| {
            let icon = a
                .icon
                .as_deref()
                .and_then(|n| phoneos_apps::find_icon(root, n))
                .map(|p| format!("file://{}", p.display()))
                .unwrap_or_default();
            serde_json::json!({
                "name": a.name,
                "icon": icon,
                "program": a.exec.first().map(String::as_str).unwrap_or(""),
            })
        })
        .collect();
    serde_json::Value::Array(rows).to_string()
}

/// The language tag to read app names in: PHONEOS_LANG, then LANG, else
/// English; only the language part ("ar" from "ar_KW.UTF-8").
pub fn lang_tag() -> String {
    let tag = std::env::var("PHONEOS_LANG")
        .or_else(|_| std::env::var("LANG"))
        .unwrap_or_else(|_| "en".into());
    tag.split(['_', '-', '.', '@'])
        .next()
        .unwrap_or("en")
        .to_ascii_lowercase()
}

/// Right to left for this language.
pub fn rtl(lang: &str) -> bool {
    matches!(lang, "ar" | "fa" | "he" | "ur")
}

/// Start an app as its own process, in the environment we were given
/// (Wayland display, session bus, language). It keeps running if the
/// launcher ends. Its output goes where ours goes (the session's journal),
/// as when the shell starts apps.
pub fn start(app: &AppEntry) -> Result<(), String> {
    let (program, args) = app.exec.split_first().ok_or("no command")?;
    Command::new(program)
        .args(args)
        .stdin(Stdio::null())
        .spawn()
        .map(|_| ())
        .map_err(|e| format!("{program}: {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn json_lists_names_icons_and_programs() {
        let dir = tempfile::tempdir().expect("dir");
        let apps_dir = dir.path().join("usr/share/icons/hicolor/scalable/apps");
        std::fs::create_dir_all(&apps_dir).expect("dirs");
        std::fs::write(apps_dir.join("calc.svg"), "<svg/>").expect("icon");
        let apps = [
            AppEntry {
                name: "آلة حاسبة".into(),
                exec: vec!["gnome-calculator".into()],
                icon: Some("calc".into()),
            },
            AppEntry {
                name: "Maps".into(),
                exec: vec!["maps".into(), "--x".into()],
                icon: None,
            },
        ];
        let v: serde_json::Value = serde_json::from_str(&json(&apps, dir.path())).expect("json");
        assert_eq!(v[0]["name"], "آلة حاسبة");
        assert!(v[0]["icon"].as_str().expect("str").ends_with("calc.svg"));
        assert_eq!(v[1]["icon"], "");
        assert_eq!(v[1]["program"], "maps");
    }

    #[test]
    fn arabic_is_right_to_left() {
        assert!(rtl("ar"));
        assert!(!rtl("en"));
    }

    #[test]
    fn starting_a_missing_program_fails() {
        let app = AppEntry {
            name: "x".into(),
            exec: vec!["/nonexistent/program".into()],
            icon: None,
        };
        assert!(start(&app).is_err());
    }
}
