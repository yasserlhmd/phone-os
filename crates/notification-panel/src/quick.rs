//! Quick settings: Wi-Fi, mobile data, airplane mode and screen brightness.
//!
//! The radios belong to NetworkManager (its `WirelessEnabled` and
//! `WwanEnabled` switches on the system bus). Brightness goes through
//! logind (`Session.SetBrightness`), which lets the person at the phone set
//! it without root. When a part is missing (no NetworkManager, no backlight,
//! as on the virtual phone) its control is hidden instead of failing.
//!
//! The pure parts (finding the backlight, percent maths, airplane mode,
//! words) have no D-Bus or Qt, so they are easy to test.

use std::path::Path;

/// A screen backlight under /sys/class/backlight.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Backlight {
    /// Its name, as logind wants it (for example "panel0-backlight").
    pub name: String,
    /// Its brightest value.
    pub max: u32,
}

fn read_u32(path: &Path) -> Option<u32> {
    std::fs::read_to_string(path).ok()?.trim().parse().ok()
}

/// The first backlight in `dir` (usually /sys/class/backlight) with a
/// usable range, by name so the choice stays the same between runs.
pub fn find_backlight(dir: &Path) -> Option<Backlight> {
    let mut names: Vec<String> = std::fs::read_dir(dir)
        .ok()?
        .filter_map(|e| e.ok())
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    names.into_iter().find_map(|name| {
        let max = read_u32(&dir.join(&name).join("max_brightness"))?;
        (max > 0).then_some(Backlight { name, max })
    })
}

/// The backlight's brightness now, as a percent (0 to 100).
pub fn current_percent(dir: &Path, b: &Backlight) -> Option<u8> {
    read_u32(&dir.join(&b.name).join("brightness")).map(|v| percent(v, b.max))
}

/// A raw value as a percent of `max`, rounded.
pub fn percent(value: u32, max: u32) -> u8 {
    if max == 0 {
        return 0;
    }
    let p = (u64::from(value.min(max)) * 100 + u64::from(max) / 2) / u64::from(max);
    p as u8
}

/// The raw value for a percent of `max`. Never 0: a black screen you
/// cannot see to turn back up is worse than a dim one.
pub fn value_for(percent: u8, max: u32) -> u32 {
    let p = u64::from(percent.min(100));
    let v = (p * u64::from(max) + 50) / 100;
    (v as u32).clamp(1.min(max), max)
}

/// Airplane mode is on when every radio we know about is off.
pub fn airplane(wifi: Option<bool>, wwan: Option<bool>) -> bool {
    let known: Vec<bool> = [wifi, wwan].into_iter().flatten().collect();
    !known.is_empty() && known.iter().all(|on| !on)
}

/// The quick-settings words in the user's language.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QuickWords {
    /// Wi-Fi tile.
    pub wifi: &'static str,
    /// Mobile data tile.
    pub mobile_data: &'static str,
    /// Airplane mode tile.
    pub airplane: &'static str,
    /// Brightness slider.
    pub brightness: &'static str,
}

/// Words for the tiles.
pub fn quick_words(arabic: bool) -> QuickWords {
    if arabic {
        QuickWords {
            wifi: "واي فاي",
            mobile_data: "بيانات الجوال",
            airplane: "وضع الطيران",
            brightness: "السطوع",
        }
    } else {
        QuickWords {
            wifi: "Wi-Fi",
            mobile_data: "Mobile data",
            airplane: "Airplane mode",
            brightness: "Brightness",
        }
    }
}

/// A radio switch in NetworkManager.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Radio {
    /// Wi-Fi.
    Wifi,
    /// Mobile data (WWAN).
    Wwan,
}

impl Radio {
    fn property(self) -> &'static str {
        match self {
            Radio::Wifi => "WirelessEnabled",
            Radio::Wwan => "WwanEnabled",
        }
    }
}

const NM: &str = "org.freedesktop.NetworkManager";
const NM_PATH: &str = "/org/freedesktop/NetworkManager";

/// Talks to NetworkManager and logind on the system bus. Its calls are
/// synchronous (each runs in [`zbus::block_on`]); call them from the Qt
/// thread, never from inside zbus's own tasks.
pub struct System {
    conn: zbus::Connection,
}

impl System {
    /// Connect to the system bus.
    pub fn connect() -> zbus::Result<Self> {
        Ok(System {
            conn: zbus::block_on(zbus::Connection::system())?,
        })
    }

    async fn nm(&self) -> zbus::Result<zbus::Proxy<'_>> {
        zbus::Proxy::new(&self.conn, NM, NM_PATH, NM).await
    }

    /// Whether this radio is switched on (None when NetworkManager is not
    /// there or does not know it).
    pub fn radio(&self, r: Radio) -> Option<bool> {
        zbus::block_on(async {
            self.nm()
                .await
                .ok()?
                .get_property::<bool>(r.property())
                .await
                .ok()
        })
    }

    /// Switch a radio on or off.
    pub fn set_radio(&self, r: Radio, on: bool) -> zbus::Result<()> {
        zbus::block_on(async {
            self.nm()
                .await?
                .set_property(r.property(), on)
                .await
                .map_err(zbus::Error::from)
        })
    }

    /// Set the backlight through logind (allowed for the active session).
    pub fn set_brightness(&self, b: &Backlight, value: u32) -> zbus::Result<()> {
        zbus::block_on(async {
            let session = zbus::Proxy::new(
                &self.conn,
                "org.freedesktop.login1",
                "/org/freedesktop/login1/session/auto",
                "org.freedesktop.login1.Session",
            )
            .await?;
            session
                .call_method("SetBrightness", &("backlight", b.name.as_str(), value))
                .await?;
            Ok(())
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_the_first_usable_backlight() {
        let dir = tempfile::tempdir().unwrap();
        for (name, max) in [("b-broken", "0"), ("a-none", ""), ("panel0", "255")] {
            let d = dir.path().join(name);
            std::fs::create_dir(&d).unwrap();
            if !max.is_empty() {
                std::fs::write(d.join("max_brightness"), format!("{max}\n")).unwrap();
            }
        }
        std::fs::write(dir.path().join("panel0/brightness"), "128\n").unwrap();
        let b = find_backlight(dir.path()).unwrap();
        assert_eq!(
            b,
            Backlight {
                name: "panel0".into(),
                max: 255
            }
        );
        assert_eq!(current_percent(dir.path(), &b), Some(50));
        assert_eq!(find_backlight(&dir.path().join("missing")), None);
    }

    #[test]
    fn percents_round_trip_and_never_go_black() {
        assert_eq!(percent(255, 255), 100);
        assert_eq!(percent(0, 255), 0);
        assert_eq!(percent(300, 255), 100);
        assert_eq!(value_for(100, 255), 255);
        assert_eq!(value_for(50, 255), 128);
        assert_eq!(value_for(0, 255), 1);
        assert_eq!(value_for(0, 0), 0);
        for p in [1u8, 25, 60, 99] {
            assert!(percent(value_for(p, 1000), 1000).abs_diff(p) <= 1);
        }
    }

    #[test]
    fn airplane_mode_means_every_known_radio_is_off() {
        assert!(airplane(Some(false), Some(false)));
        assert!(airplane(Some(false), None));
        assert!(!airplane(Some(true), Some(false)));
        assert!(!airplane(None, None));
    }

    #[test]
    fn words_in_both_languages() {
        assert_eq!(quick_words(false).wifi, "Wi-Fi");
        assert_eq!(quick_words(true).airplane, "وضع الطيران");
    }
}
