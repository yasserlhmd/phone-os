//! phoneos-lockscreen: the lock screen, drawn with QML.
//!
//! Shows the time and date in the user's language (Arabic digits and
//! right-to-left layout in Arabic) and closes when swiped up. For now it is
//! only a screen, not a security boundary: real locking (the ext-session-lock
//! protocol and a PIN) comes in a later step.

mod clock;
mod words;

use cxx_qt_lib::{QGuiApplication, QQmlApplicationEngine, QUrl};

fn main() {
    let mut app = QGuiApplication::new();
    let mut engine = QQmlApplicationEngine::new();
    if let Some(engine) = engine.as_mut() {
        engine.load(&QUrl::from(
            "qrc:/qt/qml/org/phoneos/lockscreen/qml/main.qml",
        ));
    }
    let code = app.as_mut().map(|app| app.exec()).unwrap_or(1);
    std::process::exit(code);
}
