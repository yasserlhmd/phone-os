//! Builds the Qt side: the C++ glue for the Rust object and the QML module.
use cxx_qt_build::{CxxQtBuilder, QmlModule};

fn main() {
    CxxQtBuilder::new_qml_module(
        QmlModule::new("org.phoneos.notifications")
            .qml_files(["qml/main.qml", "qml/QuickTile.qml"]),
    )
    .qt_module("Quick")
    .files(["src/panel.rs"])
    .build();
}
