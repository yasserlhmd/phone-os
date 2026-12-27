//! Wi-Fi networks through NetworkManager on the system bus.
//!
//! The list the app shows is worked out by plain functions (no D-Bus), so it
//! is easy to test: one row per network name, the strongest signal wins, the
//! connected network first, then by signal.

use std::collections::HashMap;

/// One access point as NetworkManager reports it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AccessPoint {
    /// Network name (empty for hidden networks).
    pub ssid: String,
    /// Signal, 0 to 100.
    pub strength: u8,
    /// Needs a password.
    pub secure: bool,
    /// The one the phone is connected to.
    pub active: bool,
}

/// One row in the list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Network {
    /// Network name.
    pub ssid: String,
    /// Signal, 0 to 100.
    pub strength: u8,
    /// Needs a password.
    pub secure: bool,
    /// Connected now.
    pub active: bool,
    /// Saved: the phone can join without asking for the password again.
    pub known: bool,
}

/// The rows to show, from the access points and the saved network names.
pub fn networks(aps: &[AccessPoint], known: &[String]) -> Vec<Network> {
    let mut by_name: HashMap<&str, Network> = HashMap::new();
    for ap in aps.iter().filter(|a| !a.ssid.is_empty()) {
        let row = by_name.entry(&ap.ssid).or_insert_with(|| Network {
            ssid: ap.ssid.clone(),
            strength: 0,
            secure: ap.secure,
            active: false,
            known: known.contains(&ap.ssid),
        });
        row.strength = row.strength.max(ap.strength);
        row.active |= ap.active;
        row.secure |= ap.secure;
    }
    let mut rows: Vec<Network> = by_name.into_values().collect();
    rows.sort_by(|a, b| {
        b.active
            .cmp(&a.active)
            .then(b.strength.cmp(&a.strength))
            .then(a.ssid.cmp(&b.ssid))
    });
    rows
}

/// Signal bars, 0 to 4.
pub fn bars(strength: u8) -> u8 {
    match strength {
        0..=19 => 0,
        20..=39 => 1,
        40..=59 => 2,
        60..=79 => 3,
        _ => 4,
    }
}

/// The rows as JSON for QML.
pub fn json(rows: &[Network]) -> String {
    let list: Vec<serde_json::Value> = rows
        .iter()
        .map(|n| {
            serde_json::json!({
                "ssid": n.ssid,
                "bars": bars(n.strength),
                "secure": n.secure,
                "active": n.active,
                "known": n.known,
            })
        })
        .collect();
    serde_json::Value::Array(list).to_string()
}

/// What the Wi-Fi page can show.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum State {
    /// NetworkManager is not running (or no system bus).
    Unavailable,
    /// No Wi-Fi hardware.
    NoHardware,
    /// Wi-Fi is switched off.
    Off,
    /// Wi-Fi is on: the list is meaningful.
    On,
}

impl State {
    /// Name for QML.
    pub fn name(self) -> &'static str {
        match self {
            State::Unavailable => "unavailable",
            State::NoHardware => "none",
            State::Off => "off",
            State::On => "on",
        }
    }
}

/// Settings for a new network NetworkManager should join.
pub fn new_connection(
    ssid: &str,
    password: Option<&str>,
) -> HashMap<&'static str, HashMap<&'static str, zbus::Variant<'static>>> {
    let mut conn = HashMap::new();
    conn.insert(
        "connection",
        HashMap::from([
            ("type", zbus::Variant::from("802-11-wireless".to_string())),
            ("id", zbus::Variant::from(ssid.to_string())),
        ]),
    );
    conn.insert(
        "802-11-wireless",
        HashMap::from([("ssid", zbus::Variant::from(ssid.as_bytes().to_vec()))]),
    );
    if let Some(pw) = password {
        conn.insert(
            "802-11-wireless-security",
            HashMap::from([
                ("key-mgmt", zbus::Variant::from("wpa-psk".to_string())),
                ("psk", zbus::Variant::from(pw.to_string())),
            ]),
        );
    }
    conn
}

/// A password NetworkManager will take for WPA (8 to 63 characters).
pub fn password_ok(pw: &str) -> bool {
    (8..=63).contains(&pw.chars().count())
}

const NM: &str = "org.freedesktop.NetworkManager";
const NM_PATH: &str = "/org/freedesktop/NetworkManager";
const DEVICE: &str = "org.freedesktop.NetworkManager.Device";
const WIRELESS: &str = "org.freedesktop.NetworkManager.Device.Wireless";
const AP: &str = "org.freedesktop.NetworkManager.AccessPoint";
const SETTINGS: &str = "org.freedesktop.NetworkManager.Settings";
const SETTINGS_PATH: &str = "/org/freedesktop/NetworkManager/Settings";
const CONNECTION: &str = "org.freedesktop.NetworkManager.Settings.Connection";
/// NetworkManager's device type for Wi-Fi.
const TYPE_WIFI: u32 = 2;

type Path = zbus::OwnedObjectPath;

/// Talks to NetworkManager. Each call is synchronous (it runs in
/// [`zbus::block_on`]); call them from the Qt thread.
pub struct Wifi {
    conn: zbus::Connection,
}

impl Wifi {
    /// Connect to the system bus.
    pub fn connect() -> zbus::Result<Self> {
        Ok(Wifi {
            conn: zbus::block_on(zbus::Connection::system())?,
        })
    }

    async fn proxy<'a>(&'a self, path: &'a str, iface: &'a str) -> zbus::Result<zbus::Proxy<'a>> {
        let dest = NM;
        zbus::Proxy::new(&self.conn, dest, path.to_string(), iface).await
    }

    async fn device(&self) -> zbus::Result<Option<Path>> {
        let nm = self.proxy(NM_PATH, NM).await?;
        let devices: Vec<Path> = nm.call("GetDevices", &()).await?;
        for d in devices {
            let dev = self.proxy(d.as_str(), DEVICE).await?;
            if dev.get_property::<u32>("DeviceType").await.ok() == Some(TYPE_WIFI) {
                return Ok(Some(d));
            }
        }
        Ok(None)
    }

    /// The page's state and the rows to show.
    pub fn read(&self) -> (State, Vec<Network>) {
        zbus::block_on(async {
            let Ok(nm) = self.proxy(NM_PATH, NM).await else {
                return (State::Unavailable, vec![]);
            };
            let Ok(enabled) = nm.get_property::<bool>("WirelessEnabled").await else {
                return (State::Unavailable, vec![]);
            };
            let device = match self.device().await {
                Ok(Some(d)) => d,
                Ok(None) => return (State::NoHardware, vec![]),
                Err(_) => return (State::Unavailable, vec![]),
            };
            if !enabled {
                return (State::Off, vec![]);
            }
            let aps = self.access_points(&device).await.unwrap_or_default();
            let known = self.known().await.unwrap_or_default();
            (State::On, networks(&aps, &known))
        })
    }

    async fn access_points(&self, device: &Path) -> zbus::Result<Vec<AccessPoint>> {
        let wl = self.proxy(device.as_str(), WIRELESS).await?;
        let paths: Vec<Path> = wl.call("GetAllAccessPoints", &()).await?;
        let active: Option<Path> = wl.get_property("ActiveAccessPoint").await.ok();
        let mut aps = Vec::new();
        for p in paths {
            let ap = self.proxy(p.as_str(), AP).await?;
            let ssid: Vec<u8> = ap.get_property("Ssid").await.unwrap_or_default();
            let strength: u8 = ap.get_property("Strength").await.unwrap_or(0);
            let flags = |name: &'static str| {
                let ap = &ap;
                async move { ap.get_property::<u32>(name).await.unwrap_or(0) }
            };
            let secure = flags("Flags").await & 1 != 0
                || flags("WpaFlags").await != 0
                || flags("RsnFlags").await != 0;
            aps.push(AccessPoint {
                ssid: String::from_utf8_lossy(&ssid).into_owned(),
                strength,
                secure,
                active: active.as_ref() == Some(&p),
            });
        }
        Ok(aps)
    }

    /// Saved Wi-Fi networks: (name, connection path).
    async fn saved(&self) -> zbus::Result<Vec<(String, Path)>> {
        let settings = self.proxy(SETTINGS_PATH, SETTINGS).await?;
        let paths: Vec<Path> = settings.call("ListConnections", &()).await?;
        let mut out = Vec::new();
        for p in paths {
            let c = self.proxy(p.as_str(), CONNECTION).await?;
            let s: HashMap<String, HashMap<String, zbus::OwnedVariant>> =
                match c.call("GetSettings", &()).await {
                    Ok(s) => s,
                    Err(_) => continue,
                };
            let ssid = s
                .get("802-11-wireless")
                .and_then(|w| w.get("ssid"))
                .and_then(|v| Vec::<u8>::try_from(v.clone()).ok());
            if let Some(ssid) = ssid {
                out.push((String::from_utf8_lossy(&ssid).into_owned(), p));
            }
        }
        Ok(out)
    }

    async fn known(&self) -> zbus::Result<Vec<String>> {
        Ok(self.saved().await?.into_iter().map(|(s, _)| s).collect())
    }

    /// Ask the hardware to look for networks again.
    pub fn scan(&self) -> zbus::Result<()> {
        zbus::block_on(async {
            let Some(d) = self.device().await? else {
                return Ok(());
            };
            let wl = self.proxy(d.as_str(), WIRELESS).await?;
            let opts: HashMap<&str, zbus::Variant<'_>> = HashMap::new();
            wl.call_method("RequestScan", &(opts,)).await?;
            Ok(())
        })
    }

    /// Switch Wi-Fi on or off.
    pub fn set_enabled(&self, on: bool) -> zbus::Result<()> {
        zbus::block_on(async {
            self.proxy(NM_PATH, NM)
                .await?
                .set_property("WirelessEnabled", on)
                .await
                .map_err(zbus::Error::from)
        })
    }

    /// Join a network: a saved one as it is, a new one with this password
    /// (None for an open network). NetworkManager saves new ones.
    pub fn join(&self, ssid: &str, password: Option<&str>) -> zbus::Result<()> {
        zbus::block_on(async {
            let Some(device) = self.device().await? else {
                return Err(zbus::Error::Failure("no Wi-Fi device".into()));
            };
            let nm = self.proxy(NM_PATH, NM).await?;
            let root = zbus::ObjectPath::try_from("/")?;
            if let Some((_, conn)) = self.saved().await?.into_iter().find(|(s, _)| s == ssid) {
                if password.is_none() {
                    nm.call_method("ActivateConnection", &(&conn, &device, &root))
                        .await?;
                    return Ok(());
                }
                // A new password for a saved network: start again.
                let c = self.proxy(conn.as_str(), CONNECTION).await?;
                c.call_method("Delete", &()).await?;
            }
            nm.call_method(
                "AddAndActivateConnection",
                &(new_connection(ssid, password), &device, &root),
            )
            .await?;
            Ok(())
        })
    }

    /// Forget a saved network (and disconnect from it).
    pub fn forget(&self, ssid: &str) -> zbus::Result<()> {
        zbus::block_on(async {
            for (s, conn) in self.saved().await? {
                if s == ssid {
                    let c = self.proxy(conn.as_str(), CONNECTION).await?;
                    c.call_method("Delete", &()).await?;
                }
            }
            Ok(())
        })
    }
}

/// Ask logind to restart the phone (allowed for the person at the phone).
pub fn restart_phone() -> zbus::Result<()> {
    zbus::block_on(async {
        let conn = zbus::Connection::system().await?;
        let mgr = zbus::Proxy::new(
            &conn,
            "org.freedesktop.login1",
            "/org/freedesktop/login1",
            "org.freedesktop.login1.Manager",
        )
        .await?;
        mgr.call_method("Reboot", &(false,)).await?;
        Ok(())
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ap(ssid: &str, strength: u8, secure: bool, active: bool) -> AccessPoint {
        AccessPoint {
            ssid: ssid.into(),
            strength,
            secure,
            active,
        }
    }

    #[test]
    fn one_row_per_name_connected_first_then_strongest() {
        let aps = [
            ap("Cafe", 40, false, false),
            ap("Home", 30, true, false),
            ap("Home", 70, true, true),
            ap("", 99, true, false),
            ap("Zain-5G", 90, true, false),
        ];
        let rows = networks(&aps, &["Home".to_string()]);
        let names: Vec<&str> = rows.iter().map(|r| r.ssid.as_str()).collect();
        assert_eq!(names, ["Home", "Zain-5G", "Cafe"]);
        assert_eq!(rows[0].strength, 70);
        assert!(rows[0].active && rows[0].known && rows[0].secure);
        assert!(!rows[2].secure && !rows[2].known);
    }

    #[test]
    fn bars_and_json() {
        assert_eq!(bars(0), 0);
        assert_eq!(bars(45), 2);
        assert_eq!(bars(100), 4);
        let rows = networks(&[ap("بيتي", 85, true, true)], &[]);
        let v: serde_json::Value = serde_json::from_str(&json(&rows)).unwrap();
        assert_eq!(v[0]["ssid"], "بيتي");
        assert_eq!(v[0]["bars"], 4);
        assert_eq!(v[0]["active"], true);
    }

    #[test]
    fn new_connection_settings() {
        let open = new_connection("Cafe", None);
        assert!(!open.contains_key("802-11-wireless-security"));
        let wpa = new_connection("Home", Some("secret123"));
        assert!(wpa.contains_key("802-11-wireless-security"));
        assert_eq!(
            wpa["802-11-wireless"]["ssid"],
            zbus::Variant::from(b"Home".to_vec())
        );
    }

    #[test]
    fn wpa_password_length() {
        assert!(!password_ok("short"));
        assert!(password_ok("12345678"));
        assert!(password_ok("كلمة سر طويلة"));
        assert!(!password_ok(&"x".repeat(64)));
    }
}
