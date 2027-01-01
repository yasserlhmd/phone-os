//! The apps installed on the phone: read from the standard `.desktop`
//! files in `/usr/share/applications` (the ones every Linux desktop reads),
//! with their icons found in the installed icon themes. Shared by the
//! shell's own home grid and the launcher component (RFC-0007).

use std::path::{Path, PathBuf};

/// One app on the home screen.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AppEntry {
    /// Name shown under the icon, in the chosen language when available.
    pub name: String,
    /// Command line to start it, with desktop-file placeholders removed.
    pub exec: Vec<String>,
    /// Icon name (looked up in the icon theme) or absolute path.
    pub icon: Option<String>,
}

/// Read one `.desktop` file's text. Returns `None` for entries that should
/// not appear (hidden, not an application, terminal-only, no command).
pub fn parse_desktop(text: &str, lang: &str) -> Option<AppEntry> {
    let mut in_entry = false;
    let mut name = None;
    let mut local_name = None;
    let mut exec = None;
    let mut icon = None;
    let mut is_app = false;
    let local_key = format!("Name[{lang}]");
    for line in text.lines() {
        let line = line.trim();
        if line.starts_with('[') {
            in_entry = line == "[Desktop Entry]";
            continue;
        }
        if !in_entry {
            continue;
        }
        let Some((k, v)) = line.split_once('=') else {
            continue;
        };
        let (k, v) = (k.trim(), v.trim());
        match k {
            "Type" => is_app = v == "Application",
            "Name" => name = Some(v.to_string()),
            "Exec" => exec = Some(v.to_string()),
            "Icon" => icon = Some(v.to_string()),
            "NoDisplay" | "Hidden" | "Terminal" if v.eq_ignore_ascii_case("true") => return None,
            _ if k == local_key => local_name = Some(v.to_string()),
            _ => {}
        }
    }
    if !is_app {
        return None;
    }
    let exec = split_exec(&exec?);
    if exec.is_empty() {
        return None;
    }
    Some(AppEntry {
        name: local_name.or(name)?,
        exec,
        icon,
    })
}

/// Split an `Exec=` line into words, dropping `%f`-style placeholders.
/// Handles simple double quotes, which is what real desktop files use.
pub fn split_exec(exec: &str) -> Vec<String> {
    let mut words = Vec::new();
    let mut cur = String::new();
    let mut quoted = false;
    let mut any = false;
    for c in exec.chars() {
        match c {
            '"' => {
                quoted = !quoted;
                any = true;
            }
            ' ' if !quoted => {
                if any {
                    words.push(std::mem::take(&mut cur));
                    any = false;
                }
            }
            _ => {
                cur.push(c);
                any = true;
            }
        }
    }
    if any {
        words.push(cur);
    }
    words
        .into_iter()
        .filter(|w| !(w.len() == 2 && w.starts_with('%')))
        .collect()
}

/// Desktop files of phone-os's own apps start with this; they come first,
/// so they stay on screen while the home screen has only one page.
pub const OWN_APP_PREFIX: &str = "org.phoneos.";

/// All apps in a folder of `.desktop` files: phone-os's own first, then
/// the rest, each part sorted by name.
pub fn load_dir(dir: &Path, lang: &str) -> Vec<AppEntry> {
    let mut apps: Vec<(bool, AppEntry)> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.path().extension().is_some_and(|x| x == "desktop"))
        .filter_map(|e| {
            let own = e.file_name().to_string_lossy().starts_with(OWN_APP_PREFIX);
            let text = std::fs::read_to_string(e.path()).ok()?;
            Some((own, parse_desktop(&text, lang)?))
        })
        .collect();
    apps.sort_by_key(|(own, a)| (!own, a.name.to_lowercase()));
    apps.dedup_by(|a, b| a.1.name == b.1.name);
    apps.into_iter().map(|(_, a)| a).collect()
}

const THEMES: &[&str] = &["hicolor", "Adwaita", "breeze"];
const SIZES: &[&str] = &["128x128", "96x96", "64x64", "256x256", "48x48", "512x512"];

/// Where to look for an app's icon called `name` under `root` (normally
/// `/`), following the freedesktop icon theme layout (hicolor, Adwaita)
/// closely enough for app icons: scalable SVGs and fixed-size PNGs.
/// Symbolic (single-colour) icons are skipped. An absolute path is used as is.
pub fn find_icon(root: &Path, name: &str) -> Option<PathBuf> {
    if name.is_empty() || name.ends_with("-symbolic") {
        return None;
    }
    if name.starts_with('/') {
        let p = root.join(name.trim_start_matches('/'));
        return p.is_file().then_some(p);
    }
    let icons = root.join("usr/share/icons");
    for theme in THEMES {
        let t = icons.join(theme);
        let scalable = t.join("scalable/apps").join(format!("{name}.svg"));
        if scalable.is_file() {
            return Some(scalable);
        }
        for size in SIZES {
            let p = t.join(size).join("apps").join(format!("{name}.png"));
            if p.is_file() {
                return Some(p);
            }
        }
    }
    let pixmaps = root.join("usr/share/pixmaps");
    ["svg", "png"]
        .iter()
        .map(|ext| pixmaps.join(format!("{name}.{ext}")))
        .find(|p| p.is_file())
}

#[cfg(test)]
mod tests {
    use super::*;

    const FOOT: &str = "[Desktop Entry]\nType=Application\nName=Foot\nName[ar]=فوت\nExec=foot %U\nIcon=foot\n\n[Desktop Action new]\nName=New window\nExec=foot --new\n";

    #[test]
    fn reads_name_and_command() {
        let e = parse_desktop(FOOT, "en").expect("entry");
        assert_eq!(e.name, "Foot");
        assert_eq!(e.exec, vec!["foot"]);
        assert_eq!(e.icon.as_deref(), Some("foot"));
        assert_eq!(parse_desktop(FOOT, "ar").expect("entry").name, "فوت");
    }

    #[test]
    fn skips_hidden_and_non_apps() {
        assert_eq!(
            parse_desktop("[Desktop Entry]\nType=Link\nName=x\nExec=x", "en"),
            None
        );
        assert_eq!(
            parse_desktop(
                "[Desktop Entry]\nType=Application\nName=x\nExec=x\nNoDisplay=true",
                "en"
            ),
            None
        );
        assert_eq!(
            parse_desktop("[Desktop Entry]\nType=Application\nName=x", "en"),
            None
        );
    }

    #[test]
    fn exec_quotes_and_placeholders() {
        assert_eq!(
            split_exec(r#"env "A B" app --x %F"#),
            vec!["env", "A B", "app", "--x"]
        );
    }

    #[test]
    fn our_own_apps_come_first() {
        let dir = tempfile::tempdir().unwrap();
        for (file, name) in [
            ("a.calc.desktop", "Calculator"),
            ("org.phoneos.Settings.desktop", "Settings"),
            ("b.maps.desktop", "Maps"),
        ] {
            std::fs::write(
                dir.path().join(file),
                format!("[Desktop Entry]\nType=Application\nName={name}\nExec=x"),
            )
            .unwrap();
        }
        let names: Vec<String> = load_dir(dir.path(), "en")
            .into_iter()
            .map(|a| a.name)
            .collect();
        assert_eq!(names, ["Settings", "Calculator", "Maps"]);
    }

    #[test]
    fn missing_and_symbolic_icons_are_skipped() {
        let dir = tempfile::tempdir().expect("dir");
        let apps = dir.path().join("usr/share/icons/hicolor/scalable/apps");
        std::fs::create_dir_all(&apps).expect("dirs");
        std::fs::write(apps.join("maps.svg"), "<svg/>").expect("icon");
        assert_eq!(find_icon(dir.path(), "maps"), Some(apps.join("maps.svg")));
        assert_eq!(find_icon(dir.path(), "none"), None);
        assert_eq!(find_icon(dir.path(), "maps-symbolic"), None);
    }
}
