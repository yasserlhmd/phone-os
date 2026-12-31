//! phoneos-settings: the Settings app, drawn with QML.
//!
//! Pages: Wi-Fi (networks from NetworkManager: join with a password, forget,
//! switch off), Language (Arabic or English, applied after a restart; the
//! shell reads the choice at start), PIN (changed through the phoneos-pin
//! service, RFC-0005), Parts (pick the lock screen and other swappable
//! parts, saved by the same helper, RFC-0006) and About.
//!
//! Test switches: PHONEOS_SETTINGS_DEMO=1 shows sample networks and saves
//! nothing; PHONEOS_SETTINGS_PAGE=wifi|language|pin|parts|about opens that page;
//! PHONEOS_SETTINGS_SNAPSHOT=<file.png> (with QT_QPA_PLATFORM=offscreen)
//! saves a picture and quits.

mod app;
mod parts;
mod pin;
mod wifi;
mod words;

use cxx_qt_lib::{QGuiApplication, QQmlApplicationEngine, QUrl};
use std::sync::OnceLock;

/// NetworkManager on the system bus (None in demo mode or without a bus).
pub static WIFI: OnceLock<Option<wifi::Wifi>> = OnceLock::new();

fn main() {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("info")),
        )
        .with_ansi(false)
        .init();
    let demo = std::env::var_os("PHONEOS_SETTINGS_DEMO").is_some();
    let _ = WIFI.set(if demo {
        None
    } else {
        wifi::Wifi::connect()
            .map_err(|e| tracing::warn!("no system bus, Wi-Fi page empty: {e}"))
            .ok()
    });

    let mut app = QGuiApplication::new();
    let mut engine = QQmlApplicationEngine::new();
    if let Some(engine) = engine.as_mut() {
        engine.load(&QUrl::from("qrc:/qt/qml/org/phoneos/settings/qml/main.qml"));
    }
    let code = app.as_mut().map(|app| app.exec()).unwrap_or(1);
    std::process::exit(code);
}
