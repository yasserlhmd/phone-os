//! phoneos-launcher: the home screen, drawn with QML. It fills the
//! launcher role (RFC-0007): the shell shows its window whenever no app is
//! on screen, and it starts the apps the person taps.
//!
//! Apps come from the `.desktop` files in `/usr/share/applications`
//! (`PHONEOS_LAUNCHER_APPS` picks another folder), on as many pages as
//! needed; swipe sideways to turn the page. Arabic lays it out right to left.
//!
//! Test switches: PHONEOS_LAUNCHER_SNAPSHOT=<file.png> (with
//! QT_QPA_PLATFORM=offscreen) saves a picture and quits;
//! PHONEOS_LAUNCHER_PAGE=<n> opens page n.

mod app;
mod list;

use cxx_qt_lib::{QGuiApplication, QQmlApplicationEngine, QUrl};

fn main() {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("info")),
        )
        .with_ansi(false)
        .init();
    let mut app = QGuiApplication::new();
    let mut engine = QQmlApplicationEngine::new();
    if let Some(engine) = engine.as_mut() {
        engine.load(&QUrl::from("qrc:/qt/qml/org/phoneos/launcher/qml/main.qml"));
    }
    let code = app.as_mut().map(|app| app.exec()).unwrap_or(1);
    std::process::exit(code);
}
