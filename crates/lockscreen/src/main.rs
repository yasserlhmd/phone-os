//! phoneos-lockscreen: the lock screen, drawn with QML.
//!
//! Shows the time and date in the user's language (Arabic digits and
//! right-to-left layout in Arabic). Swiping up shows a PIN pad; the right
//! PIN (the user's password, checked by PAM) makes it quit with success,
//! which is the only way the shell unlocks the phone. Any other exit
//! (a crash, a closed window) leaves the phone locked.

mod clock;
mod guard;
mod pam;
mod words;

use std::sync::atomic::{AtomicBool, Ordering};

/// Set only after a right PIN; decides the exit status.
pub static UNLOCKED: AtomicBool = AtomicBool::new(false);

/// Exit status when the app ends without a right PIN.
const EXIT_STILL_LOCKED: i32 = 3;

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
    let snapshot = std::env::var_os("PHONEOS_LOCKSCREEN_SNAPSHOT").is_some();
    std::process::exit(
        if UNLOCKED.load(Ordering::SeqCst) || (snapshot && code == 0) {
            0
        } else if code == 0 {
            EXIT_STILL_LOCKED
        } else {
            code
        },
    );
}
