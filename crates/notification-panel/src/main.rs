//! phoneos-notification-panel: the notifications and quick settings panel,
//! drawn with QML, with the notifications service running inside it.
//!
//! It owns `org.freedesktop.Notifications` on the session bus, keeps the
//! list, and shows it under the quick settings (Wi-Fi, mobile data,
//! airplane mode, Do Not Disturb, brightness) with "Clear all". The
//! shell decides when the panel is on screen (a swipe down from the top).
//!
//! Test switches: PHONEOS_NOTIFICATIONS_DEMO=1 adds sample notifications and
//! skips D-Bus; PHONEOS_NOTIFICATIONS_SNAPSHOT=<file.png> (with
//! QT_QPA_PLATFORM=offscreen) saves a picture and quits.

mod panel;
mod quick;
mod words;

use cxx_qt_lib::{QGuiApplication, QQmlApplicationEngine, QUrl};
use phoneos_notifications::server::{lock, run_expiry, start, Shared};
use phoneos_notifications::store::Store;
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Instant;

/// Shared by the panel and the D-Bus service.
pub struct State {
    /// The list.
    pub store: Shared,
    /// The D-Bus connection (none in demo mode).
    pub conn: Option<zbus::blocking::Connection>,
    /// The system bus for quick settings (none in demo mode or without it).
    pub system: Option<quick::System>,
}

/// Set once at start.
pub static STATE: OnceLock<State> = OnceLock::new();

fn main() {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("info")),
        )
        .with_ansi(false)
        .init();
    let store: Shared = Arc::new(Mutex::new(Store::new()));
    let demo = std::env::var_os("PHONEOS_NOTIFICATIONS_DEMO").is_some();
    let conn = if demo {
        words::add_demo(&mut lock(&store), words::Lang::from_env(), Instant::now());
        None
    } else {
        match start(store.clone()) {
            Ok(conn) => Some(conn),
            Err(e) => {
                // Without the service there is nothing to show; the shell
                // starts us again later.
                tracing::error!("notifications service could not start: {e}");
                std::process::exit(1);
            }
        }
    };
    if let Some(conn) = conn.clone() {
        let store = store.clone();
        std::thread::spawn(move || {
            if let Err(e) = run_expiry(&conn, &store) {
                // Usually the session bus went away. Quit so the shell
                // starts us again on the new bus.
                tracing::error!("notifications service lost D-Bus: {e}");
                std::process::exit(1);
            }
        });
    }
    let system = if demo {
        None
    } else {
        quick::System::connect()
            .map_err(|e| tracing::warn!("no system bus, quick settings hidden: {e}"))
            .ok()
    };
    let _ = STATE.set(State {
        store,
        conn,
        system,
    });

    let mut app = QGuiApplication::new();
    let mut engine = QQmlApplicationEngine::new();
    if let Some(engine) = engine.as_mut() {
        engine.load(&QUrl::from(
            "qrc:/qt/qml/org/phoneos/notifications/qml/main.qml",
        ));
    }
    let code = app.as_mut().map(|app| app.exec()).unwrap_or(1);
    std::process::exit(code);
}
