//! Hardware audit for phase 0.
//!
//! Linux shows the hardware it found as small text files under `/sys` and
//! `/proc`. This crate reads those files and builds a [`Report`] of what is
//! present and working. It only reads; it never changes anything.
//!
//! Every function takes a `root` folder so tests (and reports copied off a
//! phone) can use a fake tree instead of the real `/`.

use serde::Serialize;
use std::fs;
use std::path::{Path, PathBuf};

/// Everything the probe found.
#[derive(Debug, Default, Serialize, PartialEq)]
pub struct Report {
    /// Device model string from the device tree, such as "SHIFT SHIFTphone 8".
    pub model: Option<String>,
    /// Device tree "compatible" strings, such as "shift,otter".
    pub compatible: Vec<String>,
    /// Kernel version.
    pub kernel: Option<String>,
    /// Batteries and chargers.
    pub power: Vec<PowerSupply>,
    /// Display outputs (built-in panel, USB-C video).
    pub displays: Vec<DisplayOutput>,
    /// True if any output looks like DisplayPort (USB-C video out).
    pub usb_c_video_candidate: bool,
    /// Co-processors such as the modem (`mpss`) and audio DSP (`adsp`).
    pub remote_processors: Vec<RemoteProc>,
    /// Network interfaces (Wi-Fi, mobile data).
    pub network: Vec<String>,
    /// Bluetooth controllers.
    pub bluetooth: Vec<String>,
    /// Sensors (accelerometer, light, proximity...).
    pub sensors: Vec<String>,
    /// Video devices (cameras and video encoders).
    pub video_devices: Vec<String>,
    /// Input devices (touchscreen, buttons).
    pub inputs: Vec<String>,
}

/// A battery or charger.
#[derive(Debug, Default, Serialize, PartialEq)]
pub struct PowerSupply {
    /// Kernel name.
    pub name: String,
    /// "Battery", "USB", "Mains"...
    pub kind: Option<String>,
    /// Charge in percent.
    pub capacity: Option<u8>,
    /// "Charging", "Discharging", "Full"...
    pub status: Option<String>,
}

/// A display connector.
#[derive(Debug, Default, Serialize, PartialEq)]
pub struct DisplayOutput {
    /// Connector name, such as "card0-DSI-1" or "card0-DP-1".
    pub name: String,
    /// "connected" or "disconnected".
    pub status: Option<String>,
    /// First (preferred) mode, such as "1080x2400".
    pub mode: Option<String>,
}

/// A co-processor running its own firmware.
#[derive(Debug, Default, Serialize, PartialEq)]
pub struct RemoteProc {
    /// Firmware name, such as "mpss" (modem) or "adsp" (audio).
    pub name: Option<String>,
    /// "running", "offline", "crashed"...
    pub state: Option<String>,
}

fn read(path: &Path) -> Option<String> {
    let s = fs::read_to_string(path).ok()?;
    let s = s.trim_matches(|c: char| c.is_whitespace() || c == '\0');
    (!s.is_empty()).then(|| s.to_string())
}

fn entries(dir: &Path) -> Vec<PathBuf> {
    let mut v: Vec<PathBuf> = fs::read_dir(dir)
        .map(|rd| rd.filter_map(|e| e.ok().map(|e| e.path())).collect())
        .unwrap_or_default();
    v.sort();
    v
}

fn name_of(p: &Path) -> String {
    p.file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default()
}

/// Run every probe against `root` (use `/` on a real phone).
pub fn probe(root: &Path) -> Report {
    let compatible = fs::read(root.join("proc/device-tree/compatible"))
        .map(|b| {
            b.split(|&c| c == 0)
                .filter(|s| !s.is_empty())
                .map(|s| String::from_utf8_lossy(s).into_owned())
                .collect()
        })
        .unwrap_or_default();

    let power = entries(&root.join("sys/class/power_supply"))
        .into_iter()
        .map(|p| PowerSupply {
            name: name_of(&p),
            kind: read(&p.join("type")),
            capacity: read(&p.join("capacity")).and_then(|c| c.parse().ok()),
            status: read(&p.join("status")),
        })
        .collect();

    let displays: Vec<DisplayOutput> = entries(&root.join("sys/class/drm"))
        .into_iter()
        .filter(|p| name_of(p).contains('-') && p.join("status").exists())
        .map(|p| DisplayOutput {
            name: name_of(&p),
            status: read(&p.join("status")),
            mode: read(&p.join("modes")).and_then(|m| m.lines().next().map(str::to_string)),
        })
        .collect();
    let usb_c_video_candidate = displays.iter().any(|d| d.name.contains("-DP-"));

    let remote_processors = entries(&root.join("sys/class/remoteproc"))
        .into_iter()
        .map(|p| RemoteProc {
            name: read(&p.join("name")),
            state: read(&p.join("state")),
        })
        .collect();

    let names = |dir: &str| -> Vec<String> {
        entries(&root.join(dir))
            .iter()
            .map(|p| name_of(p))
            .collect()
    };
    let named = |dir: &str| -> Vec<String> {
        entries(&root.join(dir))
            .iter()
            .filter_map(|p| read(&p.join("name")))
            .collect()
    };

    Report {
        model: read(&root.join("proc/device-tree/model")),
        compatible,
        kernel: read(&root.join("proc/sys/kernel/osrelease")),
        power,
        displays,
        usb_c_video_candidate,
        remote_processors,
        network: names("sys/class/net")
            .into_iter()
            .filter(|n| n != "lo")
            .collect(),
        bluetooth: names("sys/class/bluetooth"),
        sensors: named("sys/bus/iio/devices"),
        video_devices: named("sys/class/video4linux"),
        inputs: named("sys/class/input")
            .into_iter()
            .chain(
                entries(&root.join("sys/class/input"))
                    .iter()
                    .filter_map(|p| read(&p.join("device/name"))),
            )
            .collect(),
    }
}

impl Report {
    /// True if the modem co-processor is running.
    pub fn modem_running(&self) -> bool {
        self.remote_processors
            .iter()
            .any(|r| r.name.as_deref() == Some("mpss") && r.state.as_deref() == Some("running"))
    }

    /// A short list of plain-language findings for the phase-0 checklist.
    pub fn summary(&self) -> Vec<String> {
        let yes_no = |b: bool| if b { "yes" } else { "NO" };
        let battery = self
            .power
            .iter()
            .find(|p| p.kind.as_deref() == Some("Battery"));
        vec![
            format!("Model: {}", self.model.as_deref().unwrap_or("unknown")),
            format!("Kernel: {}", self.kernel.as_deref().unwrap_or("unknown")),
            format!(
                "Battery seen: {}",
                battery.map_or("NO".to_string(), |b| format!(
                    "yes ({}%, {})",
                    b.capacity.map_or("?".into(), |c| c.to_string()),
                    b.status.as_deref().unwrap_or("?")
                ))
            ),
            format!("Modem running: {}", yes_no(self.modem_running())),
            format!(
                "Wi-Fi interface: {}",
                yes_no(self.network.iter().any(|n| n.starts_with("wlan")))
            ),
            format!("Bluetooth: {}", yes_no(!self.bluetooth.is_empty())),
            format!(
                "USB-C video output seen: {}",
                yes_no(self.usb_c_video_candidate)
            ),
            format!("Sensors: {}", self.sensors.len()),
            format!(
                "Video devices (cameras, codecs): {}",
                self.video_devices.len()
            ),
        ]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn put(root: &Path, rel: &str, content: &[u8]) {
        let p = root.join(rel);
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(p, content).unwrap();
    }

    fn fake_phone() -> tempfile::TempDir {
        let d = tempfile::tempdir().unwrap();
        let r = d.path();
        put(r, "proc/device-tree/model", b"SHIFT SHIFTphone 8\0");
        put(
            r,
            "proc/device-tree/compatible",
            b"shift,otter\0qcom,qcm6490\0",
        );
        put(r, "proc/sys/kernel/osrelease", b"6.12.0-sc7280\n");
        put(
            r,
            "sys/class/power_supply/qcom-battmgr-bat/type",
            b"Battery\n",
        );
        put(
            r,
            "sys/class/power_supply/qcom-battmgr-bat/capacity",
            b"81\n",
        );
        put(
            r,
            "sys/class/power_supply/qcom-battmgr-bat/status",
            b"Discharging\n",
        );
        put(r, "sys/class/power_supply/qcom-battmgr-usb/type", b"USB\n");
        put(r, "sys/class/drm/card0-DSI-1/status", b"connected\n");
        put(r, "sys/class/drm/card0-DSI-1/modes", b"1080x2400\n");
        put(r, "sys/class/drm/card0-DP-1/status", b"disconnected\n");
        put(r, "sys/class/drm/card0-DP-1/modes", b"");
        put(r, "sys/class/drm/version", b"1.1.0\n");
        put(r, "sys/class/remoteproc/remoteproc0/name", b"mpss\n");
        put(r, "sys/class/remoteproc/remoteproc0/state", b"running\n");
        put(r, "sys/class/remoteproc/remoteproc1/name", b"adsp\n");
        put(r, "sys/class/remoteproc/remoteproc1/state", b"running\n");
        put(r, "sys/class/net/lo/type", b"772\n");
        put(r, "sys/class/net/wlan0/type", b"1\n");
        put(r, "sys/class/net/rmnet_ipa0/type", b"519\n");
        put(r, "sys/class/bluetooth/hci0/type", b"Primary\n");
        put(
            r,
            "sys/bus/iio/devices/iio:device0/name",
            b"accelerometer\n",
        );
        put(
            r,
            "sys/class/video4linux/video0/name",
            b"qcom-venus-decoder\n",
        );
        put(r, "sys/class/input/input0/name", b"Goodix touchscreen\n");
        d
    }

    #[test]
    fn reads_a_fake_phone() {
        let d = fake_phone();
        let r = probe(d.path());
        assert_eq!(r.model.as_deref(), Some("SHIFT SHIFTphone 8"));
        assert_eq!(r.compatible, ["shift,otter", "qcom,qcm6490"]);
        assert_eq!(r.kernel.as_deref(), Some("6.12.0-sc7280"));
        assert_eq!(r.power.len(), 2);
        assert_eq!(r.power[0].capacity, Some(81));
        assert_eq!(r.displays.len(), 2);
        assert!(r.usb_c_video_candidate);
        assert!(r.modem_running());
        assert_eq!(r.network, ["rmnet_ipa0", "wlan0"]);
        assert_eq!(r.bluetooth, ["hci0"]);
        assert_eq!(r.sensors, ["accelerometer"]);
        assert_eq!(r.video_devices, ["qcom-venus-decoder"]);
        assert_eq!(r.inputs, ["Goodix touchscreen"]);
        let s = r.summary().join("\n");
        assert!(s.contains("Battery seen: yes (81%, Discharging)"));
        assert!(s.contains("Modem running: yes"));
        assert!(s.contains("USB-C video output seen: yes"));
    }

    #[test]
    fn empty_root_gives_empty_report() {
        let d = tempfile::tempdir().unwrap();
        let r = probe(d.path());
        assert_eq!(r, Report::default());
        assert!(!r.modem_running());
        assert!(r.summary().iter().any(|l| l == "Battery seen: NO"));
    }

    #[test]
    fn report_serialises_to_json() {
        let d = fake_phone();
        let json = serde_json::to_string(&probe(d.path())).unwrap();
        assert!(json.contains("\"usb_c_video_candidate\":true"));
    }
}
