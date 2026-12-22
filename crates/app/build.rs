//! Generates the bridge between Rust and Qt, and packs the window's QML into the program.

use cxx_qt_build::{CxxQtBuilder, QmlModule};

fn main() {
    CxxQtBuilder::new_qml_module(
        QmlModule::new("net.lemche.kollamity").qml_files(["qml/Main.qml"]),
    )
    .qt_module("Quick")
    .file("src/view.rs")
    .build();
}
