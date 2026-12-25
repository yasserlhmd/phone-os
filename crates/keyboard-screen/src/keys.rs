//! The Rust object the QML keyboard talks to. QML only draws.
//!
//! This file holds the Qt bridge, whose generated code needs unsafe; keep
//! other logic in `board.rs`.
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
        #[qproperty(QString, rows)]
        #[qproperty(QString, snapshot)]
        type Keys = super::KeysRust;

        // The user pressed the key at this row and column.
        #[qinvokable]
        fn press(self: Pin<&mut Keys>, row: i32, col: i32);
    }
}

use core::pin::Pin;
use cxx_qt::CxxQtType;
use cxx_qt_lib::QString;
use phoneos_keyboard::layout::Page;

use crate::board::Board;

/// State behind the QML `Keys` object.
pub struct KeysRust {
    rtl: bool,
    /// The keys as JSON (see `Board::rows_json`).
    rows: QString,
    /// PHONEOS_KEYBOARD_SNAPSHOT: save a picture to this file and quit.
    snapshot: QString,
    board: Board,
}

impl Default for KeysRust {
    fn default() -> Self {
        let tag = std::env::var("PHONEOS_LANG")
            .or_else(|_| std::env::var("LANG"))
            .unwrap_or_default();
        let mut board = Board::from_tag(&tag);
        // Screenshot tests can ask for a page.
        board.page = match std::env::var("PHONEOS_KEYBOARD_PAGE").as_deref() {
            Ok("shifted") => Page::Shifted,
            Ok("symbols") => Page::Symbols,
            _ => Page::Letters,
        };
        KeysRust {
            rtl: board.lang.rtl(),
            rows: QString::from(board.rows_json().as_str()),
            snapshot: QString::from(
                std::env::var("PHONEOS_KEYBOARD_SNAPSHOT")
                    .unwrap_or_default()
                    .as_str(),
            ),
            board,
        }
    }
}

impl qobject::Keys {
    fn press(mut self: Pin<&mut Self>, row: i32, col: i32) {
        let (Ok(row), Ok(col)) = (usize::try_from(row), usize::try_from(col)) else {
            return;
        };
        let message = self.as_mut().rust_mut().board.press(row, col);
        if let Some(m) = message {
            crate::send(&m);
        }
        let board = self.rust().board;
        if *self.rtl() != board.lang.rtl() {
            self.as_mut().set_rtl(board.lang.rtl());
        }
        let rows = QString::from(board.rows_json().as_str());
        if *self.rows() != rows {
            self.as_mut().set_rows(rows);
        }
    }
}
