//! The Rust object the QML launcher talks to. QML only draws.
//!
//! This file holds the Qt bridge, whose generated code needs unsafe; keep
//! other logic in `list.rs`.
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
        #[qproperty(QString, apps)]
        #[qproperty(QString, snapshot)]
        #[qproperty(i32, start_page)]
        type Launcher = super::LauncherRust;

        // Start the app at this place in the list.
        #[qinvokable]
        fn open(self: &Launcher, index: i32);

        // Read the installed apps again.
        #[qinvokable]
        fn reload(self: Pin<&mut Launcher>);

        // Log where an app's tile is (window coordinates, page from 1), for tests.
        #[qinvokable]
        fn report(self: &Launcher, program: &QString, page: i32, x: i32, y: i32);

        // Log that the page changed (from 1).
        #[qinvokable]
        fn page_shown(self: &Launcher, page: i32, pages: i32);
    }
}

use core::pin::Pin;
use cxx_qt::CxxQtType;
use cxx_qt_lib::QString;
use std::path::{Path, PathBuf};

use crate::list;
use phoneos_apps::AppEntry;

/// State behind the QML `Launcher` object.
pub struct LauncherRust {
    rtl: bool,
    apps: QString,
    snapshot: QString,
    start_page: i32,
    entries: Vec<AppEntry>,
    dir: PathBuf,
    lang: String,
}

impl Default for LauncherRust {
    fn default() -> Self {
        let lang = list::lang_tag();
        let dir = std::env::var_os("PHONEOS_LAUNCHER_APPS")
            .map_or_else(|| PathBuf::from("/usr/share/applications"), PathBuf::from);
        let entries = phoneos_apps::load_dir(&dir, &lang);
        tracing::info!(count = entries.len(), "launcher apps");
        LauncherRust {
            rtl: list::rtl(&lang),
            apps: QString::from(list::json(&entries, Path::new("/")).as_str()),
            snapshot: QString::from(
                std::env::var("PHONEOS_LAUNCHER_SNAPSHOT")
                    .unwrap_or_default()
                    .as_str(),
            ),
            start_page: std::env::var("PHONEOS_LAUNCHER_PAGE")
                .ok()
                .and_then(|p| p.parse::<i32>().ok())
                .map_or(0, |p| (p - 1).max(0)),
            entries,
            dir,
            lang,
        }
    }
}

impl qobject::Launcher {
    fn open(&self, index: i32) {
        let Some(app) = usize::try_from(index)
            .ok()
            .and_then(|i| self.rust().entries.get(i))
        else {
            return;
        };
        tracing::info!(name = %app.name, cmd = ?app.exec, "launching app");
        if let Err(e) = list::start(app) {
            tracing::warn!("could not start {}: {e}", app.name);
        }
    }

    fn reload(mut self: Pin<&mut Self>) {
        let entries = phoneos_apps::load_dir(&self.rust().dir, &self.rust().lang);
        if entries != self.rust().entries {
            let json = QString::from(list::json(&entries, Path::new("/")).as_str());
            self.as_mut().rust_mut().entries = entries;
            self.as_mut().set_apps(json);
        }
    }

    fn report(&self, program: &QString, page: i32, x: i32, y: i32) {
        tracing::info!(
            program = program.to_string().as_str(),
            page,
            x,
            y,
            "launcher app"
        );
    }

    fn page_shown(&self, page: i32, pages: i32) {
        tracing::info!(page, pages, "launcher page");
    }
}
