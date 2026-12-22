//! Talk to the service over a private D-Bus, the way an app would.
//! Skipped (with a note) when `dbus-daemon` is not installed.

use phoneos_notifications::server::{Server, BUS_NAME, PATH};
use phoneos_notifications::store::Store;
use std::collections::HashMap;
use std::io::{BufRead, BufReader};
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex};
use zbus::zvariant::Value;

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

fn connect(addr: &str) -> zbus::blocking::Connection {
    zbus::blocking::connection::Builder::address(addr)
        .and_then(|b| b.build())
        .unwrap_or_else(|e| panic!("connect: {e}"))
}

#[test]
fn an_app_can_send_replace_and_close_notifications() {
    let Some(bus) = private_bus() else {
        eprintln!("dbus-daemon not installed: skipped");
        return;
    };
    let store = Arc::new(Mutex::new(Store::new()));
    let _service = zbus::blocking::connection::Builder::address(bus.1.as_str())
        .and_then(|b| {
            b.serve_at(
                PATH,
                Server {
                    store: store.clone(),
                },
            )
        })
        .and_then(|b| b.name(BUS_NAME))
        .and_then(|b| b.build())
        .unwrap_or_else(|e| panic!("service: {e}"));

    let app = connect(&bus.1);
    let proxy = zbus::blocking::Proxy::new(&app, BUS_NAME, PATH, BUS_NAME)
        .unwrap_or_else(|e| panic!("proxy: {e}"));
    let mut closed = proxy
        .receive_signal("NotificationClosed")
        .unwrap_or_else(|e| panic!("signal: {e}"));

    let caps: Vec<String> = proxy
        .call("GetCapabilities", &())
        .unwrap_or_else(|e| panic!("{e}"));
    assert!(caps.contains(&"body".to_string()));
    let info: (String, String, String, String) = proxy
        .call("GetServerInformation", &())
        .unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(info.3, "1.2");

    let mut hints: HashMap<&str, Value> = HashMap::new();
    hints.insert("urgency", Value::U8(2));
    let actions: Vec<&str> = vec![];
    let id: u32 = proxy
        .call(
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
        )
        .unwrap_or_else(|e| panic!("Notify: {e}"));
    assert_ne!(id, 0);
    let again: u32 = proxy
        .call(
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
        )
        .unwrap_or_else(|e| panic!("Notify replace: {e}"));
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

    let () = proxy
        .call("CloseNotification", &(id,))
        .unwrap_or_else(|e| panic!("Close: {e}"));
    let msg = closed
        .next()
        .unwrap_or_else(|| panic!("no NotificationClosed"));
    let (cid, reason): (u32, u32) = msg.body().deserialize().unwrap_or_else(|e| panic!("{e}"));
    assert_eq!((cid, reason), (id, 3));
    assert_eq!(
        store
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .list()
            .count(),
        0
    );
}
