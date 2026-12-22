//! The Rust object the QML panel talks to. QML only draws.
//!
//! This file holds the Qt bridge, whose generated code needs unsafe; keep
//! other logic in `words.rs`.
#![allow(unsafe_code, missing_docs)]

#[cxx_qt::bridge]
pub mod qobject {
    unsafe extern "C++" {
        include!("cxx-qt-lib/qstring.h");
        // Qt string type
        type QString = cxx_qt_lib::QString;
    }

    extern "RustQt" {
        #[qobject]
        #[qml_element]
        #[qproperty(bool, rtl)]
        #[qproperty(QString, title)]
        #[qproperty(QString, dnd_label)]
        #[qproperty(QString, clear_label)]
        #[qproperty(QString, empty_label)]
        #[qproperty(QString, items)]
        #[qproperty(bool, dnd)]
        #[qproperty(QString, snapshot)]
        type Panel = super::PanelRust;

        // Read the list again (QML calls this twice a second).
        #[qinvokable]
        fn refresh(self: Pin<&mut Panel>);

        // The user swiped one notification away.
        #[qinvokable]
        fn dismiss(self: Pin<&mut Panel>, id: i32);

        // The user tapped "Clear all".
        #[qinvokable]
        fn clear_all(self: Pin<&mut Panel>);

        // The user flipped Do Not Disturb.
        #[qinvokable]
        fn set_do_not_disturb(self: Pin<&mut Panel>, on: bool);
    }
}

use core::pin::Pin;
use cxx_qt::CxxQtType;
use cxx_qt_lib::QString;
use phoneos_notifications::server::lock;
use phoneos_notifications::store::Reason;
use std::time::Instant;

use crate::words::{items_json, words, Lang};

/// State behind the QML `Panel` object.
pub struct PanelRust {
    rtl: bool,
    title: QString,
    dnd_label: QString,
    clear_label: QString,
    empty_label: QString,
    /// The list as JSON (see `words::items_json`).
    items: QString,
    dnd: bool,
    /// PHONEOS_NOTIFICATIONS_SNAPSHOT: save a picture to this file and quit.
    snapshot: QString,
    lang: Lang,
}

impl Default for PanelRust {
    fn default() -> Self {
        let lang = Lang::from_env();
        let w = words(lang);
        PanelRust {
            rtl: lang.rtl,
            title: QString::from(w.title),
            dnd_label: QString::from(w.do_not_disturb),
            clear_label: QString::from(w.clear_all),
            empty_label: QString::from(w.empty),
            items: QString::from("[]"),
            dnd: false,
            snapshot: QString::from(
                std::env::var("PHONEOS_NOTIFICATIONS_SNAPSHOT")
                    .unwrap_or_default()
                    .as_str(),
            ),
            lang,
        }
    }
}

fn announce(ids: &[u32], reason: Reason) {
    if ids.is_empty() {
        return;
    }
    if let Some(conn) = crate::STATE.get().and_then(|s| s.conn.as_ref()) {
        if let Err(e) = phoneos_notifications::server::announce_closed(conn, ids, reason) {
            tracing::warn!("could not tell apps about closed notifications: {e}");
        }
    }
}

impl qobject::Panel {
    fn refresh(mut self: Pin<&mut Self>) {
        let Some(state) = crate::STATE.get() else {
            return;
        };
        let lang = self.rust().lang;
        let (json, dnd) = {
            let store = lock(&state.store);
            (
                items_json(&store, lang, Instant::now()),
                store.do_not_disturb(),
            )
        };
        let json = QString::from(json.as_str());
        if *self.items() != json {
            self.as_mut().set_items(json);
        }
        if *self.dnd() != dnd {
            self.as_mut().set_dnd(dnd);
        }
    }

    fn dismiss(mut self: Pin<&mut Self>, id: i32) {
        let Some(state) = crate::STATE.get() else {
            return;
        };
        let id = u32::try_from(id).unwrap_or(0);
        let closed = lock(&state.store).close(id);
        if closed {
            announce(&[id], Reason::Dismissed);
        }
        self.as_mut().refresh();
    }

    fn clear_all(mut self: Pin<&mut Self>) {
        let Some(state) = crate::STATE.get() else {
            return;
        };
        let ids = lock(&state.store).clear();
        announce(&ids, Reason::Dismissed);
        self.as_mut().refresh();
    }

    fn set_do_not_disturb(mut self: Pin<&mut Self>, on: bool) {
        if let Some(state) = crate::STATE.get() {
            lock(&state.store).set_do_not_disturb(on);
            tracing::info!(on, "do not disturb");
        }
        self.as_mut().refresh();
    }
}
