//! `phoneos-notifications`: the notifications service on its own, with no
//! panel (for systems or tests without a screen). The panel app
//! `phoneos-notification-panel` runs the same service inside it.

use phoneos_notifications::server::{run_expiry, start};
use phoneos_notifications::store::Store;
use std::process::ExitCode;
use std::sync::{Arc, Mutex};

fn main() -> ExitCode {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("info")),
        )
        .with_ansi(false)
        .init();
    let store = Arc::new(Mutex::new(Store::new()));
    let result = start(store.clone()).and_then(|conn| run_expiry(&conn, &store));
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            tracing::error!("notifications service stopped: {e}");
            ExitCode::FAILURE
        }
    }
}
