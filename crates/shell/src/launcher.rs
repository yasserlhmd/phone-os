//! The home screen's app list and grid, kept free of Smithay so it can be
//! unit tested.
//!
//! Apps come from the standard `.desktop` files in `/usr/share/applications`
//! (the same ones every Linux desktop reads). The grid fills from the top
//! left in English and from the top right in Arabic.

use std::path::Path;

use phoneos_locale::Direction;

use crate::layout::{self, Rect};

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

/// Grid size settings.
pub const COLUMNS: i32 = 4;
/// Height of one cell (tile plus label).
pub const CELL_H: i32 = 110;
/// Side of the square tile inside a cell.
pub const TILE: i32 = 64;
/// Label height under the tile.
pub const LABEL_H: i32 = 24;

/// Where cell `i` sits on a screen of the given size, or `None` when it
/// doesn't fit (one page only for now).
pub fn cell_rect(i: usize, screen_w: i32, screen_h: i32, dir: Direction) -> Option<Rect> {
    let area = layout::app_area(screen_w, screen_h);
    let cell_w = area.w / COLUMNS;
    let rows = area.h / CELL_H;
    let i = i32::try_from(i).ok()?;
    if cell_w <= 0 || i >= rows * COLUMNS {
        return None;
    }
    let r = Rect {
        x: area.x + (i % COLUMNS) * cell_w,
        y: area.y + (i / COLUMNS) * CELL_H,
        w: cell_w,
        h: CELL_H,
    };
    Some(layout::mirror(r, screen_w, dir))
}

/// The square tile inside a cell, centred, with a gap above.
pub fn tile_rect(cell: Rect) -> Rect {
    Rect {
        x: cell.x + (cell.w - TILE) / 2,
        y: cell.y + 10,
        w: TILE,
        h: TILE,
    }
}

/// Which app a tap at (x, y) hits, if any.
pub fn hit(
    count: usize,
    x: f64,
    y: f64,
    screen_w: i32,
    screen_h: i32,
    dir: Direction,
) -> Option<usize> {
    (0..count).find(|&i| {
        cell_rect(i, screen_w, screen_h, dir).is_some_and(|c| {
            let t = tile_rect(c);
            x >= f64::from(c.x)
                && x < f64::from(c.x + c.w)
                && y >= f64::from(t.y)
                && y < f64::from(t.y + t.h + LABEL_H)
        })
    })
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
    fn grid_mirrors_in_arabic() {
        let ltr = cell_rect(0, 400, 800, Direction::Ltr).expect("fits");
        let rtl = cell_rect(0, 400, 800, Direction::Rtl).expect("fits");
        assert_eq!(ltr.x, 0);
        assert_eq!(rtl.x + rtl.w, 400);
        assert_eq!(ltr.y, layout::STATUS_BAR);
    }

    #[test]
    fn taps_hit_the_right_app() {
        let c = cell_rect(5, 400, 800, Direction::Ltr).expect("fits");
        let t = tile_rect(c);
        let (x, y) = (f64::from(t.x + 5), f64::from(t.y + 5));
        assert_eq!(hit(10, x, y, 400, 800, Direction::Ltr), Some(5));
        assert_eq!(hit(3, x, y, 400, 800, Direction::Ltr), None, "only 3 apps");
        assert_eq!(
            hit(10, 1.0, 1.0, 400, 800, Direction::Ltr),
            None,
            "status bar"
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
    fn too_many_apps_stop_at_one_page() {
        assert!(cell_rect(1000, 400, 800, Direction::Ltr).is_none());
    }
}
