//! Generates the bridge between Rust and Qt, and packs the window's QML into the program.

use cxx_qt_build::{CxxQtBuilder, QmlModule};

fn main() {
    // Chosen by .cargo/config.toml; Cargo does not see by itself that they changed.
    println!("cargo::rerun-if-changed=../../tools/qt");
    CxxQtBuilder::new_qml_module(QmlModule::new("net.lemche.kollamity").qml_files([
        "qml/Main.qml",
        "qml/PlainLabel.qml",
        "qml/Meter.qml",
        "qml/HostCard.qml",
        "qml/ModelRow.qml",
        "qml/JobsPanel.qml",
        "qml/HostChoice.qml",
        "qml/HostDialog.qml",
        "qml/PullDialog.qml",
        "qml/BuildDialog.qml",
        "qml/CopyDialog.qml",
        "qml/RemoveDialog.qml",
        "qml/DetailsDialog.qml",
        "qml/MapDialog.qml",
        "qml/MapGraph.qml",
    ]))
    .qrc_resources(["qml/logo.png"])
    .qt_module("Quick")
    .file("src/manager.rs")
    .build();
}
