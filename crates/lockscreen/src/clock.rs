//! The Rust object the QML screen talks to: it knows the time, the date and
//! the language. QML only draws.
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
        #[qproperty(QString, time)]
        #[qproperty(QString, date)]
        #[qproperty(bool, rtl)]
        #[qproperty(QString, hint)]
        #[qproperty(QString, snapshot)]
        #[qproperty(QString, prompt)]
        #[qproperty(QString, message)]
        #[qproperty(bool, start_on_pad)]
        type Clock = super::ClockRust;

        // Read the clock again (QML calls this every second).
        #[qinvokable]
        fn refresh(self: Pin<&mut Clock>);

        // Check a PIN; true unlocks (the app then quits with success).
        #[qinvokable]
        fn check_pin(self: Pin<&mut Clock>, pin: &QString) -> bool;

        // A digit 0-9 as the user reads it (for the PIN pad keys).
        #[qinvokable]
        fn digit(self: &Clock, n: i32) -> QString;
    }
}

use core::pin::Pin;
use cxx_qt::CxxQtType;
use cxx_qt_lib::QString;

use crate::guard::Guard;
use crate::words::{now_texts, Lang};

/// State behind the QML `Clock` object.
pub struct ClockRust {
    time: QString,
    date: QString,
    rtl: bool,
    hint: QString,
    /// PHONEOS_LOCKSCREEN_SNAPSHOT: save a picture of the screen to this
    /// file and quit (for screenshot tests, no display server needed).
    snapshot: QString,
    prompt: QString,
    /// Wrong PIN or "try again in ..." (empty when nothing to say).
    message: QString,
    /// PHONEOS_LOCKSCREEN_SHOW=pin: open on the PIN pad (screenshot tests).
    start_on_pad: bool,
    lang: Lang,
    guard: Guard,
    failed_wait_shown: bool,
}

impl Default for ClockRust {
    fn default() -> Self {
        let lang = Lang::from_env();
        let (time, date) = now_texts(&jiff::Zoned::now(), lang);
        ClockRust {
            time: QString::from(time.as_str()),
            date: QString::from(date.as_str()),
            rtl: lang.rtl,
            hint: QString::from(crate::words::unlock_hint(lang)),
            snapshot: QString::from(
                std::env::var("PHONEOS_LOCKSCREEN_SNAPSHOT")
                    .unwrap_or_default()
                    .as_str(),
            ),
            prompt: QString::from(crate::words::pin_prompt(lang)),
            message: QString::default(),
            start_on_pad: std::env::var("PHONEOS_LOCKSCREEN_SHOW").is_ok_and(|v| v == "pin"),
            lang,
            guard: Guard::default(),
            failed_wait_shown: false,
        }
    }
}

impl qobject::Clock {
    fn refresh(mut self: Pin<&mut Self>) {
        let lang = self.as_ref().rust().lang;
        let (time, date) = now_texts(&jiff::Zoned::now(), lang);
        self.as_mut().set_time(QString::from(time.as_str()));
        self.as_mut().set_date(QString::from(date.as_str()));
        // Clear "try again in ..." once the wait is over.
        if self
            .as_ref()
            .rust()
            .guard
            .may_try(std::time::Instant::now())
            .is_ok()
            && self.as_ref().rust().failed_wait_shown
        {
            self.as_mut().rust_mut().failed_wait_shown = false;
            self.as_mut().set_message(QString::default());
        }
    }

    fn check_pin(mut self: Pin<&mut Self>, pin: &QString) -> bool {
        let lang = self.as_ref().rust().lang;
        let now = std::time::Instant::now();
        if let Err(wait) = self.as_ref().rust().guard.may_try(now) {
            let text = crate::words::wait_text(wait.as_secs().max(1), lang);
            self.as_mut().rust_mut().failed_wait_shown = true;
            self.as_mut().set_message(QString::from(text.as_str()));
            return false;
        }
        let pin = crate::words::western_digits(&pin.to_string());
        let ok = !pin.is_empty()
            && crate::pam::current_user()
                .is_some_and(|user| crate::pam::check(crate::pam::SERVICE, &user, &pin));
        if ok {
            self.as_mut().rust_mut().guard.succeeded();
            crate::UNLOCKED.store(true, std::sync::atomic::Ordering::SeqCst);
            println!("phoneos-lockscreen: right PIN, unlocking");
            return true;
        }
        println!("phoneos-lockscreen: wrong PIN");
        self.as_mut().rust_mut().guard.failed(now);
        let text = match self.as_ref().rust().guard.may_try(now) {
            Ok(()) => crate::words::wrong_pin(lang).to_string(),
            Err(wait) => {
                self.as_mut().rust_mut().failed_wait_shown = true;
                crate::words::wait_text(wait.as_secs(), lang)
            }
        };
        self.as_mut().set_message(QString::from(text.as_str()));
        false
    }

    fn digit(&self, n: i32) -> QString {
        QString::from(crate::words::digit(n.clamp(0, 9) as u8, self.rust().lang).as_str())
    }
}
