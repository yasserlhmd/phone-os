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
        type Clock = super::ClockRust;

        // Read the clock again (QML calls this every second).
        #[qinvokable]
        fn refresh(self: Pin<&mut Clock>);
    }
}

use core::pin::Pin;
use cxx_qt::CxxQtType;
use cxx_qt_lib::QString;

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
    lang: Lang,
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
            lang,
        }
    }
}

impl qobject::Clock {
    fn refresh(mut self: Pin<&mut Self>) {
        let lang = self.as_ref().rust().lang;
        let (time, date) = now_texts(&jiff::Zoned::now(), lang);
        self.as_mut().set_time(QString::from(time.as_str()));
        self.as_mut().set_date(QString::from(date.as_str()));
    }
}
