//! `phoneos-notifications`: the notifications service. Started in our
//! screen manager's session; owns `org.freedesktop.Notifications` on the
//! session bus.

use phoneos_notifications::server::{lock, Server, Shared, BUS_NAME, PATH};
use phoneos_notifications::store::{Reason, Store};
use std::process::ExitCode;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

fn main() -> ExitCode {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("info")),
        )
        .with_ansi(false)
        .init();
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            tracing::error!("notifications service stopped: {e}");
            ExitCode::FAILURE
        }
    }
}

fn run() -> zbus::Result<()> {
    let store: Shared = Arc::new(Mutex::new(Store::new()));
    let conn = zbus::blocking::connection::Builder::session()?
        .serve_at(
            PATH,
            Server {
                store: store.clone(),
            },
        )?
        .name(BUS_NAME)?
        .build()?;
    tracing::info!("notifications service ready on {BUS_NAME}");
    let iface = conn.object_server().interface::<_, Server>(PATH)?;
    // Close notifications whose time ran out, and tell their apps.
    loop {
        let wait = lock(&store)
            .next_expiry()
            .map(|t| t.saturating_duration_since(Instant::now()))
            .unwrap_or(Duration::from_secs(1))
            .min(Duration::from_secs(1));
        std::thread::sleep(wait);
        let gone = lock(&store).expire(Instant::now());
        for id in gone {
            zbus::block_on(Server::notification_closed(
                iface.signal_emitter(),
                id,
                Reason::Expired as u32,
            ))?;
        }
    }
}
