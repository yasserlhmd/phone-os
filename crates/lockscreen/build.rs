//! Builds the Qt side: the C++ glue for the Rust objects and the QML module.
use cxx_qt_build::{CxxQtBuilder, QmlModule};

fn main() {
    CxxQtBuilder::new_qml_module(
        QmlModule::new("org.phoneos.lockscreen").qml_files(["qml/main.qml"]),
    )
    .qt_module("Quick")
    .files(["src/clock.rs"])
    .build();
}
