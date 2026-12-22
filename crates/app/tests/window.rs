//! Opens the real window without a screen, against a pretend host.

#[path = "../../core/tests/common/mod.rs"]
mod common;

use std::{
    path::Path,
    process::{Command, Stdio},
    thread,
    time::{Duration, Instant},
};

/// Runs the program until it has saved its picture. Returns what it wrote to stderr.
fn run(host: &str, home: &Path) -> String {
    let picture = home.join("window.png");
    let mut child = Command::new(env!("CARGO_BIN_EXE_kollamity"))
        .args(["--host", host, "--picture"])
        .arg(&picture)
        .env("QT_QPA_PLATFORM", "offscreen")
        .env("QT_QUICK_BACKEND", "software")
        .env("HOME", home)
        .env("XDG_CONFIG_HOME", home)
        .env("XDG_CACHE_HOME", home)
        .env("XDG_STATE_HOME", home)
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let end = Instant::now() + Duration::from_secs(60);
    while child.try_wait().unwrap().is_none() {
        if Instant::now() > end {
            child.kill().unwrap();
            panic!("the window did not close: {:?}", child.wait_with_output());
        }
        thread::sleep(Duration::from_millis(50));
    }
    let output = child.wait_with_output().unwrap();
    let messages = String::from_utf8_lossy(&output.stderr).into_owned();
    assert!(output.status.success(), "{messages}");
    assert!(picture.exists(), "{messages}");
    assert!(!messages.contains(".qml"), "QML warnings: {messages}");
    assert!(!messages.contains("icon"), "{messages}");
    messages
}

#[test]
fn asks_the_host_for_its_models() {
    let home = tempfile::tempdir().unwrap();
    let fake = common::serve(common::healthy);
    run(&fake.address, home.path());
    assert_eq!(
        fake.asked.lock().unwrap().iter().map(|a| a.0.as_str()).collect::<Vec<_>>(),
        ["GET /api/version", "GET /api/tags", "GET /api/ps", "POST /api/show"]
    );
}

#[test]
fn opens_when_the_host_is_broken() {
    let home = tempfile::tempdir().unwrap();
    let fake = common::serve(|_| ("500 Internal Server Error", "{}"));
    run(&fake.address, home.path());
}
