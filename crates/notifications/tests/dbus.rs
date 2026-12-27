//! Talk to the service over a private D-Bus, the way an app would.
//! Skipped (with a note) when `dbus-daemon` is not installed.

use futures_util::StreamExt;
use phoneos_notifications::server::{announce_closed, Server, BUS_NAME, PATH};
use phoneos_notifications::store::{Reason, Store};
use std::collections::HashMap;
use std::io::{BufRead, BufReader};
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex};
use zbus::Variant;

struct Bus(Child, String);

impl Drop for Bus {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn private_bus() -> Option<Bus> {
    let mut child = Command::new("dbus-daemon")
        .args(["--session", "--nofork", "--print-address"])
        .stdout(Stdio::piped())
        .spawn()
        .ok()?;
    let mut line = String::new();
    BufReader::new(child.stdout.take()?)
        .read_line(&mut line)
        .ok()?;
    Some(Bus(child, line.trim().to_string()))
}

async fn connect(addr: &str) -> zbus::Connection {
    zbus::connection::Builder::address(addr)
        .build()
        .await
        .unwrap_or_else(|e| panic!("connect: {e}"))
}

fn call<B, R>(proxy: &zbus::Proxy<'_>, method: &str, body: &B) -> R
where
    B: serde::Serialize + zbus::DynamicType,
    R: for<'d> zbus::wire::DynamicDeserialize<'d>,
{
    zbus::block_on(proxy.call(method, body)).unwrap_or_else(|e| panic!("{method}: {e}"))
}

#[test]
fn an_app_can_send_replace_and_close_notifications() {
    let Some(bus) = private_bus() else {
        eprintln!("dbus-daemon not installed: skipped");
        return;
    };
    let store = Arc::new(Mutex::new(Store::new()));
    // Built in its own block_on call, as the panel does: zbus keeps the
    // service answering between calls.
    let service = zbus::block_on(
        zbus::connection::Builder::address(bus.1.as_str())
            .serve_at(
                PATH,
                Server {
                    store: store.clone(),
                },
            )
            .name(BUS_NAME)
            .build(),
    )
    .unwrap_or_else(|e| panic!("service: {e}"));

    let app = zbus::block_on(connect(&bus.1));
    let proxy = zbus::block_on(zbus::Proxy::new(&app, BUS_NAME, PATH, BUS_NAME))
        .unwrap_or_else(|e| panic!("proxy: {e}"));
    let mut closed = zbus::block_on(proxy.receive_signal("NotificationClosed"))
        .unwrap_or_else(|e| panic!("signal: {e}"));

    let caps: Vec<String> = call(&proxy, "GetCapabilities", &());
    assert!(caps.contains(&"body".to_string()));
    let info: (String, String, String, String) = call(&proxy, "GetServerInformation", &());
    assert_eq!(info.3, "1.2");

    let mut hints: HashMap<&str, Variant> = HashMap::new();
    hints.insert("urgency", Variant::U8(2));
    let actions: Vec<&str> = vec![];
    let id: u32 = call(
        &proxy,
        "Notify",
        &(
            "Messages",
            0u32,
            "",
            "سارة",
            "وصلت؟",
            &actions,
            &hints,
            -1i32,
        ),
    );
    assert_ne!(id, 0);
    let again: u32 = call(
        &proxy,
        "Notify",
        &(
            "Messages",
            id,
            "",
            "سارة",
            "وصلت الآن",
            &actions,
            &hints,
            -1i32,
        ),
    );
    assert_eq!(again, id);
    {
        let s = store.lock().unwrap_or_else(|p| p.into_inner());
        let list: Vec<_> = s.list().collect();
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].body, "وصلت الآن");
        assert_eq!(
            list[0].urgency,
            phoneos_notifications::store::Urgency::Critical
        );
    }

    let () = call(&proxy, "CloseNotification", &(id,));
    let next_closed = |closed: &mut zbus::proxy::SignalStream<'_>| -> (u32, u32) {
        let msg = zbus::block_on(closed.next()).unwrap_or_else(|| panic!("no NotificationClosed"));
        msg.body().deserialize().unwrap_or_else(|e| panic!("{e}"))
    };
    assert_eq!(next_closed(&mut closed), (id, 3));
    assert_eq!(
        store
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .list()
            .count(),
        0
    );

    // A close that does not come over D-Bus (the panel's "Clear all", or
    // expiry on its own thread) is announced from a plain thread.
    let svc = service.clone();
    std::thread::spawn(move || announce_closed(&svc, &[42], Reason::Dismissed))
        .join()
        .unwrap_or_else(|_| panic!("announce thread panicked"))
        .unwrap_or_else(|e| panic!("announce: {e}"));
    assert_eq!(next_closed(&mut closed), (42, Reason::Dismissed as u32));
}
