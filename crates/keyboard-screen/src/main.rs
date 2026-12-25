//! phoneos-keyboard-screen: the on-screen keyboard in Arabic and English,
//! drawn with QML. It fills the keyboard role (RFC-0004): what the user
//! types is written, one message per line, to the pipe the shell passes in
//! `PHONEOS_KEYBOARD_FD`; the shell types it into the app in front.
//!
//! Typed text is never logged or saved.
//!
//! Test switches: PHONEOS_KEYBOARD_SNAPSHOT=<file.png> (with
//! QT_QPA_PLATFORM=offscreen) saves a picture and quits;
//! PHONEOS_KEYBOARD_PAGE=letters|shifted|symbols picks the page.

mod board;
mod keys;

use cxx_qt_lib::{QGuiApplication, QQmlApplicationEngine, QUrl};
use phoneos_keyboard::message::Message;
use std::fs::File;
use std::io::Write;
use std::sync::{Mutex, OnceLock};

/// The pipe to the shell, if we were given one.
static PIPE: OnceLock<Mutex<Option<File>>> = OnceLock::new();

/// Open the pipe named by PHONEOS_KEYBOARD_FD (through /proc, so no unsafe
/// code is needed to adopt the descriptor).
fn open_pipe() -> Option<File> {
    let fd: u32 = std::env::var("PHONEOS_KEYBOARD_FD").ok()?.parse().ok()?;
    match std::fs::OpenOptions::new()
        .write(true)
        .open(format!("/proc/self/fd/{fd}"))
    {
        Ok(f) => Some(f),
        Err(e) => {
            tracing::warn!("keyboard pipe {fd} unusable: {e}");
            None
        }
    }
}

/// Send one message to the shell. Never logs what was typed.
pub fn send(m: &Message) {
    let Some(lock) = PIPE.get() else {
        return;
    };
    let mut guard = lock.lock().unwrap_or_else(|p| p.into_inner());
    let Some(pipe) = guard.as_mut() else {
        return;
    };
    if let Err(e) = writeln!(pipe, "{m}") {
        // The shell went away; it starts us again with a new pipe.
        tracing::error!("keyboard pipe closed: {e}");
        std::process::exit(1);
    }
}

fn main() {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("info")),
        )
        .with_ansi(false)
        // Standard output may be the pipe to the shell (PHONEOS_KEYBOARD_FD=1),
        // so logs go to standard error.
        .with_writer(std::io::stderr)
        .init();
    let pipe = open_pipe();
    if pipe.is_none() {
        tracing::info!("no keyboard pipe: keys type nothing (test mode)");
    }
    let _ = PIPE.set(Mutex::new(pipe));

    let mut app = QGuiApplication::new();
    let mut engine = QQmlApplicationEngine::new();
    if let Some(engine) = engine.as_mut() {
        engine.load(&QUrl::from("qrc:/qt/qml/org/phoneos/keyboard/qml/main.qml"));
    }
    let code = app.as_mut().map(|app| app.exec()).unwrap_or(1);
    std::process::exit(code);
}
