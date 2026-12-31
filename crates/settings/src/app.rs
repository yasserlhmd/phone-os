//! The Rust object the QML app talks to. QML only draws.
//!
//! This file holds the Qt bridge, whose generated code needs unsafe; keep
//! other logic in `wifi.rs` and `words.rs`.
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
        #[qproperty(QString, words)]
        #[qproperty(QString, wifi_state)]
        #[qproperty(QString, networks)]
        #[qproperty(QString, languages)]
        #[qproperty(bool, restart_needed)]
        #[qproperty(QString, message)]
        #[qproperty(QString, version)]
        #[qproperty(QString, snapshot)]
        #[qproperty(QString, start_page)]
        #[qproperty(QString, pin_result)]
        #[qproperty(QString, parts)]
        #[qproperty(QString, part_result)]
        type Settings = super::SettingsRust;

        // Read Wi-Fi again (QML calls this every few seconds on that page).
        #[qinvokable]
        fn refresh(self: Pin<&mut Settings>);

        // Look for networks again.
        #[qinvokable]
        fn scan(self: Pin<&mut Settings>);

        // Switch Wi-Fi on or off.
        #[qinvokable]
        fn switch_wifi(self: Pin<&mut Settings>, on: bool);

        // Join a network; an empty password for open or saved networks.
        #[qinvokable]
        fn join(self: Pin<&mut Settings>, ssid: &QString, password: &QString);

        // Forget a saved network.
        #[qinvokable]
        fn forget(self: Pin<&mut Settings>, ssid: &QString);

        // Pick a language ("ar" or "en").
        #[qinvokable]
        fn pick_language(self: Pin<&mut Settings>, tag: &QString);

        // Restart the phone (to apply the language).
        #[qinvokable]
        fn restart_phone(self: Pin<&mut Settings>);

        // Change the PIN; the answer lands in pin_result ("done", "wrong",
        // "weak", "wait:<seconds>" or "failed").
        #[qinvokable]
        fn change_pin(self: Pin<&mut Settings>, current: &QString, fresh: &QString);

        // Pick a component for a role; pin only matters for roles that see
        // secrets. The answer lands in part_result (same words as pin_result).
        #[qinvokable]
        fn pick_part(self: Pin<&mut Settings>, role: &QString, component: &QString, code: &QString);

        // Read the swappable parts again.
        #[qinvokable]
        fn refresh_parts(self: Pin<&mut Settings>);

        // Log where a control is (window coordinates), for tests.
        #[qinvokable]
        fn report(self: &Settings, name: &QString, x: i32, y: i32);
    }
}

use core::pin::Pin;
use cxx_qt::CxxQtType;
use cxx_qt_lib::QString;

use crate::parts;
use crate::pin;
use crate::wifi::{self, Network, State};
use crate::words;

/// State behind the QML `Settings` object.
pub struct SettingsRust {
    rtl: bool,
    words: QString,
    wifi_state: QString,
    networks: QString,
    languages: QString,
    restart_needed: bool,
    message: QString,
    version: QString,
    snapshot: QString,
    start_page: QString,
    pin_result: QString,
    parts: QString,
    part_result: QString,
    /// The language the session runs in now.
    running: String,
    /// The language picked (saved) now.
    picked: String,
    demo: bool,
}

fn env(name: &str) -> String {
    std::env::var(name).unwrap_or_default()
}

impl Default for SettingsRust {
    fn default() -> Self {
        let tag = words::current_tag();
        let arabic = words::arabic_from_tag(&tag);
        let running = if arabic { "ar" } else { "en" }.to_string();
        let demo = std::env::var_os("PHONEOS_SETTINGS_DEMO").is_some();
        let picked = phoneos_locale::choice::user_file()
            .and_then(|f| phoneos_locale::choice::read(&f))
            .map_or_else(|| running.clone(), str::to_string);
        SettingsRust {
            rtl: words::rtl_from_tag(&tag),
            words: QString::from(words::words_json(arabic).as_str()),
            wifi_state: QString::from(State::Unavailable.name()),
            networks: QString::from("[]"),
            languages: QString::from(words::languages_json(&picked).as_str()),
            restart_needed: picked != running,
            message: QString::default(),
            version: QString::from(env!("CARGO_PKG_VERSION")),
            snapshot: QString::from(env("PHONEOS_SETTINGS_SNAPSHOT").as_str()),
            start_page: QString::from(env("PHONEOS_SETTINGS_PAGE").as_str()),
            pin_result: QString::default(),
            parts: QString::from(
                parts::json(&if demo {
                    parts::demo()
                } else {
                    parts::read_system()
                })
                .as_str(),
            ),
            part_result: QString::default(),
            running,
            picked,
            demo,
        }
    }
}

fn demo_networks() -> Vec<Network> {
    let aps = [
        wifi::AccessPoint {
            ssid: "بيت العائلة".into(),
            strength: 82,
            secure: true,
            active: true,
        },
        wifi::AccessPoint {
            ssid: "Zain-Fiber-5G".into(),
            strength: 64,
            secure: true,
            active: false,
        },
        wifi::AccessPoint {
            ssid: "Cafe Free WiFi".into(),
            strength: 41,
            secure: false,
            active: false,
        },
        wifi::AccessPoint {
            ssid: "ooredoo-2.4G".into(),
            strength: 18,
            secure: true,
            active: false,
        },
    ];
    wifi::networks(&aps, &["بيت العائلة".to_string()])
}

/// The word QML gets for an outcome.
fn outcome_word(o: &pin::Outcome) -> String {
    match o {
        pin::Outcome::Done => "done".to_string(),
        pin::Outcome::Wrong => "wrong".to_string(),
        pin::Outcome::Weak => "weak".to_string(),
        pin::Outcome::Wait(s) => format!("wait:{s}"),
        pin::Outcome::Failed => "failed".to_string(),
    }
}

fn with_wifi<T>(f: impl FnOnce(&wifi::Wifi) -> T) -> Option<T> {
    crate::WIFI.get().and_then(|w| w.as_ref()).map(f)
}

impl qobject::Settings {
    fn refresh(mut self: Pin<&mut Self>) {
        let (state, rows) = if self.rust().demo {
            (State::On, demo_networks())
        } else {
            with_wifi(|w| w.read()).unwrap_or((State::Unavailable, vec![]))
        };
        let name = QString::from(state.name());
        if *self.wifi_state() != name {
            tracing::info!(state = state.name(), "wifi state");
            self.as_mut().set_wifi_state(name);
        }
        let json = QString::from(wifi::json(&rows).as_str());
        if *self.networks() != json {
            self.as_mut().set_networks(json);
        }
    }

    fn scan(self: Pin<&mut Self>) {
        if let Some(Err(e)) = with_wifi(|w| w.scan()) {
            tracing::warn!("wifi scan: {e}");
        }
    }

    fn switch_wifi(mut self: Pin<&mut Self>, on: bool) {
        match with_wifi(|w| w.set_enabled(on)) {
            Some(Ok(())) => tracing::info!(on, "wifi switched"),
            Some(Err(e)) => tracing::warn!(on, "could not switch wifi: {e}"),
            None => {}
        }
        self.as_mut().refresh();
    }

    fn join(mut self: Pin<&mut Self>, ssid: &QString, password: &QString) {
        let ssid = ssid.to_string();
        let pw = password.to_string();
        let pw = (!pw.is_empty()).then_some(pw.as_str());
        let w: serde_json::Value =
            serde_json::from_str(&self.words().to_string()).unwrap_or_default();
        let say = |k: &str| w[k].as_str().unwrap_or(k).to_string();
        if pw.is_some_and(|p| !wifi::password_ok(p)) {
            self.as_mut()
                .set_message(QString::from(say("password_short").as_str()));
            return;
        }
        tracing::info!(ssid = %ssid, "joining wifi network");
        let msg = match with_wifi(|w| w.join(&ssid, pw)) {
            Some(Ok(())) => say("connecting"),
            Some(Err(e)) => {
                tracing::warn!(ssid = %ssid, "could not join: {e}");
                say("could_not")
            }
            None => String::new(),
        };
        self.as_mut().set_message(QString::from(msg.as_str()));
        self.as_mut().refresh();
    }

    fn forget(mut self: Pin<&mut Self>, ssid: &QString) {
        let ssid = ssid.to_string();
        if let Some(Err(e)) = with_wifi(|w| w.forget(&ssid)) {
            tracing::warn!(ssid = %ssid, "could not forget: {e}");
        } else {
            tracing::info!(ssid = %ssid, "wifi network forgotten");
        }
        self.as_mut().refresh();
    }

    fn pick_language(mut self: Pin<&mut Self>, tag: &QString) {
        let tag = tag.to_string();
        let Some(tag) = phoneos_locale::choice::parse(&tag) else {
            return;
        };
        if !self.rust().demo {
            let Some(file) = phoneos_locale::choice::user_file() else {
                tracing::warn!("no home folder: language not saved");
                return;
            };
            if let Err(e) = phoneos_locale::choice::write(&file, tag) {
                tracing::warn!("could not save the language: {e}");
                return;
            }
        }
        tracing::info!(language = tag, "language picked");
        self.as_mut().rust_mut().picked = tag.to_string();
        let restart = self.rust().picked != self.rust().running;
        self.as_mut()
            .set_languages(QString::from(words::languages_json(tag).as_str()));
        self.as_mut().set_restart_needed(restart);
    }

    fn restart_phone(self: Pin<&mut Self>) {
        tracing::info!("restarting the phone");
        if self.rust().demo {
            return;
        }
        if let Err(e) = wifi::restart_phone() {
            tracing::warn!("could not restart: {e}");
        }
    }

    fn change_pin(mut self: Pin<&mut Self>, current: &QString, fresh: &QString) {
        let (current, new) = (current.to_string(), fresh.to_string());
        let outcome = if self.rust().demo {
            pin::change_demo(&current, &new)
        } else {
            pin::change(&current, &new)
        };
        let result = outcome_word(&outcome);
        tracing::info!(result = %result, "PIN change");
        // Set twice so QML hears the same answer again.
        self.as_mut().set_pin_result(QString::default());
        self.as_mut().set_pin_result(QString::from(result.as_str()));
    }

    fn pick_part(mut self: Pin<&mut Self>, role: &QString, component: &QString, code: &QString) {
        let (role, component, code) = (role.to_string(), component.to_string(), code.to_string());
        let outcome = if self.rust().demo {
            if code == "1357" || role != "lock-screen" {
                pin::Outcome::Done
            } else {
                pin::Outcome::Wrong
            }
        } else {
            parts::choose(&role, &component, &code)
        };
        let result = outcome_word(&outcome);
        tracing::info!(role = %role, component = %component, result = %result, "part picked");
        if outcome == pin::Outcome::Done {
            if self.rust().demo {
                let mut rows = parts::demo();
                for r in rows.iter_mut().filter(|r| r.role.id() == role) {
                    r.current = component.clone();
                }
                self.as_mut()
                    .set_parts(QString::from(parts::json(&rows).as_str()));
            } else {
                self.as_mut().refresh_parts();
            }
        }
        self.as_mut().set_part_result(QString::default());
        self.as_mut()
            .set_part_result(QString::from(result.as_str()));
    }

    fn refresh_parts(mut self: Pin<&mut Self>) {
        if self.rust().demo {
            return;
        }
        let json = QString::from(parts::json(&parts::read_system()).as_str());
        if *self.parts() != json {
            self.as_mut().set_parts(json);
        }
    }

    fn report(&self, name: &QString, x: i32, y: i32) {
        tracing::info!(control = %name, x, y, "settings control");
    }
}
