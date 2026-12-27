//! The D-Bus side: `org.freedesktop.Notifications` at
//! `/org/freedesktop/Notifications` on the session bus.

// `zbus::interface` adds methods of its own that have no doc comments.
#![allow(missing_docs)]

use crate::store::{Reason, Request, Store, Urgency};
use std::collections::HashMap;
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Instant;
use zbus::object_server::SignalEmitter;
use zbus::OwnedVariant;

/// The bus name and object path the spec fixes.
pub const BUS_NAME: &str = "org.freedesktop.Notifications";
/// See [`BUS_NAME`].
pub const PATH: &str = "/org/freedesktop/Notifications";

/// What we can do, as told to apps. No `actions` or `body-markup` yet:
/// apps then send plain text and no buttons.
pub const CAPABILITIES: [&str; 2] = ["body", "persistence"];

/// The shared list, used by the D-Bus methods and the expiry timer.
pub type Shared = Arc<Mutex<Store>>;

/// Lock the list, even if a panic elsewhere poisoned the lock.
pub fn lock(shared: &Shared) -> MutexGuard<'_, Store> {
    shared.lock().unwrap_or_else(|p| p.into_inner())
}

/// The D-Bus object.
pub struct Server {
    /// The list.
    pub store: Shared,
}

fn urgency(hints: &HashMap<String, OwnedVariant>) -> Urgency {
    hints
        .get("urgency")
        .and_then(|v| u8::try_from(v).ok())
        .map(Urgency::from_hint)
        .unwrap_or_default()
}

#[zbus::interface(name = "org.freedesktop.Notifications")]
impl Server {
    #[allow(clippy::too_many_arguments)]
    async fn notify(
        &self,
        app_name: String,
        replaces_id: u32,
        app_icon: String,
        summary: String,
        body: String,
        _actions: Vec<String>,
        hints: HashMap<String, OwnedVariant>,
        expire_timeout: i32,
        #[zbus(signal_emitter)] emitter: SignalEmitter<'_>,
    ) -> u32 {
        let req = Request {
            app_name,
            replaces_id,
            app_icon,
            summary,
            body,
            urgency: urgency(&hints),
            expire_timeout,
        };
        let (id, pushed_out) = {
            let mut store = lock(&self.store);
            let r = store.notify(req, Instant::now());
            if let Some(n) = store.list().next() {
                // Only the app name and id go to the log, never the text.
                tracing::info!(id = n.id, app = %n.app_name, urgency = ?n.urgency,
                    pop_up = store.should_pop_up(n), "notification");
            }
            r
        };
        for old in pushed_out {
            let _ = Self::notification_closed(&emitter, old, Reason::Undefined as u32).await;
        }
        id
    }

    async fn close_notification(
        &self,
        id: u32,
        #[zbus(signal_emitter)] emitter: SignalEmitter<'_>,
    ) {
        let closed = lock(&self.store).close(id);
        if closed {
            let _ = Self::notification_closed(&emitter, id, Reason::Closed as u32).await;
        }
    }

    fn get_capabilities(&self) -> Vec<String> {
        CAPABILITIES.iter().map(|s| s.to_string()).collect()
    }

    fn get_server_information(&self) -> (String, String, String, String) {
        (
            "phone-os".into(),
            "phone-os".into(),
            env!("CARGO_PKG_VERSION").into(),
            "1.2".into(),
        )
    }

    /// Sent when a notification closes, with a [`Reason`] code.
    #[zbus(signal)]
    pub async fn notification_closed(
        emitter: &SignalEmitter<'_>,
        id: u32,
        reason: u32,
    ) -> zbus::Result<()>;
}

/// Tell apps these notifications closed (for closes that do not come from a
/// D-Bus call, such as expiry or the user dismissing them in the panel).
///
/// Synchronous: call it from plain threads, not from inside zbus's tasks.
pub fn announce_closed(conn: &zbus::Connection, ids: &[u32], reason: Reason) -> zbus::Result<()> {
    if ids.is_empty() {
        return Ok(());
    }
    zbus::block_on(async {
        let iface = conn.object_server().interface::<_, Server>(PATH).await?;
        for &id in ids {
            Server::notification_closed(iface.signal_emitter(), id, reason as u32).await?;
        }
        Ok(())
    })
}

/// Start the service on the session bus.
///
/// The connection keeps serving calls between calls to [`zbus::block_on`]
/// (zbus hands its work to a helper thread then).
pub fn start(store: Shared) -> zbus::Result<zbus::Connection> {
    let conn = zbus::block_on(async {
        zbus::connection::Builder::session()
            .serve_at(PATH, Server { store })
            .name(BUS_NAME)
            .build()
            .await
    })?;
    tracing::info!("notifications service ready on {BUS_NAME}");
    Ok(conn)
}

/// Close expired notifications and tell their apps, forever (run on its
/// own thread). Returns an error when the bus goes away (for example the
/// user's D-Bus restarted), so the caller can exit and be started again.
pub fn run_expiry(conn: &zbus::Connection, store: &Shared) -> zbus::Result<()> {
    use std::time::{Duration, Instant};
    let bus = zbus::block_on(zbus::fdo::DBusProxy::new(conn))?;
    let mut last_ping = Instant::now();
    loop {
        if last_ping.elapsed() >= Duration::from_secs(5) {
            zbus::block_on(bus.get_id())?;
            last_ping = Instant::now();
        }
        let wait = lock(store)
            .next_expiry()
            .map(|t| t.saturating_duration_since(Instant::now()))
            .unwrap_or(Duration::from_secs(1))
            .min(Duration::from_secs(1));
        std::thread::sleep(wait);
        let gone = lock(store).expire(Instant::now());
        announce_closed(conn, &gone, Reason::Expired)?;
    }
}
