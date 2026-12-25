//! Builds the Qt side: the C++ glue for the Rust object and the QML module.
use cxx_qt_build::{CxxQtBuilder, QmlModule};

fn main() {
    CxxQtBuilder::new_qml_module(
        QmlModule::new("org.phoneos.keyboard").qml_files(["qml/main.qml"]),
    )
    .qt_module("Quick")
    .files(["src/keys.rs"])
    .build();
}
