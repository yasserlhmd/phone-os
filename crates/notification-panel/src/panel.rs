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
        #[qproperty(bool, popup_shown)]
        #[qproperty(QString, popup_app)]
        #[qproperty(QString, popup_summary)]
        #[qproperty(QString, popup_body)]
        #[qproperty(bool, popup_critical)]
        #[qproperty(QString, wifi_label)]
        #[qproperty(QString, data_label)]
        #[qproperty(QString, airplane_label)]
        #[qproperty(QString, brightness_label)]
        #[qproperty(bool, has_wifi)]
        #[qproperty(bool, wifi_on)]
        #[qproperty(bool, has_data)]
        #[qproperty(bool, data_on)]
        #[qproperty(bool, airplane_on)]
        #[qproperty(i32, brightness)]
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

        // The panel is on screen: what it lists is seen, so it does not
        // pop up any more.
        #[qinvokable]
        fn mark_seen(self: Pin<&mut Panel>);

        // Quick settings: flip Wi-Fi, mobile data or airplane mode.
        #[qinvokable]
        fn set_wifi(self: Pin<&mut Panel>, on: bool);
        #[qinvokable]
        fn set_mobile_data(self: Pin<&mut Panel>, on: bool);
        #[qinvokable]
        fn set_airplane(self: Pin<&mut Panel>, on: bool);

        // Quick settings: the brightness slider moved (0 to 100).
        #[qinvokable]
        fn change_brightness(self: Pin<&mut Panel>, percent: i32);

        // Log where a quick-settings tile is (window coordinates).
        #[qinvokable]
        fn report_tile(self: &Panel, name: &QString, x: i32, y: i32);
    }
}

use core::pin::Pin;
use cxx_qt::CxxQtType;
use cxx_qt_lib::QString;
use phoneos_notifications::server::lock;
use phoneos_notifications::store::Reason;
use std::path::Path;
use std::time::{Duration, Instant};

use crate::quick::{self, Backlight, Radio};
use crate::words::{items_json, popup, words, Lang, Popup};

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
    popup_shown: bool,
    popup_app: QString,
    popup_summary: QString,
    popup_body: QString,
    popup_critical: bool,
    /// When the user last had the panel on screen.
    seen: Option<Instant>,
    lang: Lang,
    wifi_label: QString,
    data_label: QString,
    airplane_label: QString,
    brightness_label: QString,
    has_wifi: bool,
    wifi_on: bool,
    has_data: bool,
    data_on: bool,
    airplane_on: bool,
    /// Percent, or -1 when there is no backlight to set.
    brightness: i32,
    backlight: Option<Backlight>,
    /// When the radios were last read from NetworkManager.
    radios_read: Option<Instant>,
    /// Demo mode: the switches only change on screen.
    demo: bool,
}

const BACKLIGHTS: &str = "/sys/class/backlight";
/// How often the switches are read again, so changes made elsewhere (the
/// settings app, nmcli) show up.
const RADIO_POLL: Duration = Duration::from_secs(2);

impl Default for PanelRust {
    fn default() -> Self {
        let lang = Lang::from_env();
        let w = words(lang);
        let q = quick::quick_words(lang.arabic);
        let demo = std::env::var_os("PHONEOS_NOTIFICATIONS_DEMO").is_some();
        let backlight = quick::find_backlight(Path::new(BACKLIGHTS));
        let brightness = backlight
            .as_ref()
            .and_then(|b| quick::current_percent(Path::new(BACKLIGHTS), b))
            .map_or(if demo { 70 } else { -1 }, i32::from);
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
            popup_shown: false,
            popup_app: QString::default(),
            popup_summary: QString::default(),
            popup_body: QString::default(),
            popup_critical: false,
            seen: None,
            lang,
            wifi_label: QString::from(q.wifi),
            data_label: QString::from(q.mobile_data),
            airplane_label: QString::from(q.airplane),
            brightness_label: QString::from(q.brightness),
            has_wifi: demo,
            wifi_on: demo,
            has_data: demo,
            data_on: false,
            airplane_on: false,
            brightness,
            backlight,
            radios_read: None,
            demo,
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
        let seen = self.rust().seen;
        let now = Instant::now();
        let (json, dnd, pop) = {
            let store = lock(&state.store);
            (
                items_json(&store, lang, now),
                store.do_not_disturb(),
                popup(&store, now, seen),
            )
        };
        self.as_mut().show_popup(pop);
        let json = QString::from(json.as_str());
        if *self.items() != json {
            self.as_mut().set_items(json);
        }
        if *self.dnd() != dnd {
            self.as_mut().set_dnd(dnd);
        }
        let due = self
            .rust()
            .radios_read
            .is_none_or(|t| now.duration_since(t) >= RADIO_POLL);
        if due {
            self.as_mut().read_radios();
        }
    }

    /// Read the radio switches from NetworkManager and show them.
    fn read_radios(mut self: Pin<&mut Self>) {
        self.as_mut().rust_mut().radios_read = Some(Instant::now());
        let (wifi, wwan) = if self.rust().demo {
            (Some(*self.wifi_on()), Some(*self.data_on()))
        } else {
            match crate::STATE.get().and_then(|s| s.system.as_ref()) {
                Some(sys) => (sys.radio(Radio::Wifi), sys.radio(Radio::Wwan)),
                None => (None, None),
            }
        };
        let values = [
            (wifi.is_some(), *self.has_wifi()),
            (wifi.unwrap_or(false), *self.wifi_on()),
            (wwan.is_some(), *self.has_data()),
            (wwan.unwrap_or(false), *self.data_on()),
        ];
        if values[0].0 != values[0].1 {
            self.as_mut().set_has_wifi(values[0].0);
        }
        if values[1].0 != values[1].1 {
            self.as_mut().set_wifi_on(values[1].0);
        }
        if values[2].0 != values[2].1 {
            self.as_mut().set_has_data(values[2].0);
        }
        if values[3].0 != values[3].1 {
            self.as_mut().set_data_on(values[3].0);
        }
        let airplane = quick::airplane(wifi, wwan);
        if *self.airplane_on() != airplane {
            self.as_mut().set_airplane_on(airplane);
        }
    }

    /// Switch one radio, then show what NetworkManager says now.
    fn switch_radio(mut self: Pin<&mut Self>, radio: Radio, on: bool) {
        if self.rust().demo {
            match radio {
                Radio::Wifi => self.as_mut().set_wifi_on(on),
                Radio::Wwan => self.as_mut().set_data_on(on),
            }
        } else if let Some(sys) = crate::STATE.get().and_then(|s| s.system.as_ref()) {
            match sys.set_radio(radio, on) {
                Ok(()) => tracing::info!(?radio, on, "radio switched"),
                Err(e) => tracing::warn!(?radio, on, "could not switch radio: {e}"),
            }
        }
        self.as_mut().read_radios();
    }

    fn set_wifi(self: Pin<&mut Self>, on: bool) {
        self.switch_radio(Radio::Wifi, on);
    }

    fn set_mobile_data(self: Pin<&mut Self>, on: bool) {
        self.switch_radio(Radio::Wwan, on);
    }

    /// Airplane mode on switches every radio off; off switches them on.
    fn set_airplane(mut self: Pin<&mut Self>, on: bool) {
        tracing::info!(on, "airplane mode");
        if *self.has_wifi() {
            self.as_mut().switch_radio(Radio::Wifi, !on);
        }
        if *self.has_data() {
            self.as_mut().switch_radio(Radio::Wwan, !on);
        }
    }

    fn report_tile(&self, name: &QString, x: i32, y: i32) {
        tracing::info!(tile = %name, x, y, "quick tile");
    }

    fn change_brightness(mut self: Pin<&mut Self>, percent: i32) {
        let p = u8::try_from(percent.clamp(0, 100)).unwrap_or(100);
        if let Some(b) = self.rust().backlight.clone() {
            if let Some(sys) = crate::STATE.get().and_then(|s| s.system.as_ref()) {
                if let Err(e) = sys.set_brightness(&b, quick::value_for(p, b.max)) {
                    tracing::warn!("could not set brightness: {e}");
                }
            }
        }
        if *self.brightness() != i32::from(p) && *self.brightness() >= 0 {
            self.as_mut().set_brightness(i32::from(p));
        }
    }

    fn show_popup(mut self: Pin<&mut Self>, pop: Option<Popup>) {
        let Some(p) = pop else {
            if *self.popup_shown() {
                self.as_mut().set_popup_shown(false);
            }
            return;
        };
        let app = QString::from(p.app.as_str());
        if *self.popup_app() != app {
            self.as_mut().set_popup_app(app);
        }
        let summary = QString::from(p.summary.as_str());
        if *self.popup_summary() != summary {
            self.as_mut().set_popup_summary(summary);
        }
        let body = QString::from(p.body.as_str());
        if *self.popup_body() != body {
            self.as_mut().set_popup_body(body);
        }
        if *self.popup_critical() != p.critical {
            self.as_mut().set_popup_critical(p.critical);
        }
        if !*self.popup_shown() {
            tracing::info!(id = p.id, "pop-up shown");
            self.as_mut().set_popup_shown(true);
        }
    }

    fn mark_seen(mut self: Pin<&mut Self>) {
        self.as_mut().rust_mut().seen = Some(Instant::now());
        self.as_mut().refresh();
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
