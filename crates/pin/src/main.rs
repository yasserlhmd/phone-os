//! The `phoneos-pin` service (PIN changes and part choices for Settings):
//! claims `org.phoneos.Pin1` on the system bus
//! (started by D-Bus on the first call) and exits after 30 s with nothing
//! to do. See the library for what it does.

use phoneos_pin::parts::{PartsPaths, PARTS_PATH};
use phoneos_pin::{Pin, BUS_NAME, PATH};
use std::process::ExitCode;
use std::time::Duration;

const IDLE: Duration = Duration::from_secs(30);

fn main() -> ExitCode {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("info")),
        )
        .with_ansi(false)
        .init();
    let pin = Pin::new();
    let parts = pin.parts(PartsPaths::system());
    let watch = pin.watch();
    // PHONEOS_PIN_SESSION_BUS=1 serves on the session bus (for tests).
    let session = std::env::var_os("PHONEOS_PIN_SESSION_BUS").is_some();
    let conn = zbus::block_on(async {
        let b = if session {
            zbus::connection::Builder::session()
        } else {
            zbus::connection::Builder::system()
        };
        b.serve_at(PATH, pin)
            .serve_at(PARTS_PATH, parts)
            .name(BUS_NAME)
            .build()
            .await
    });
    let conn = match conn {
        Ok(c) => c,
        Err(e) => {
            tracing::error!("could not start: {e}");
            return ExitCode::FAILURE;
        }
    };
    tracing::info!("ready on {BUS_NAME}");
    loop {
        std::thread::sleep(Duration::from_secs(5));
        if watch.idle_for() >= IDLE && !watch.waiting() {
            tracing::info!("idle, exiting");
            drop(conn);
            return ExitCode::SUCCESS;
        }
    }
}
