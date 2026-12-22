//! Uses the real window against a pretend host, off screen, and looks at what the host was asked.
//! Qt needs the main thread and its settings from the start, so this program starts itself.

#[path = "../../core/tests/common/mod.rs"]
mod common;

use std::{
    env, fs,
    process::{Command, ExitCode},
};

const SCRIPT: &str = concat!("file://", env!("CARGO_MANIFEST_DIR"), "/tests/using.qml");

fn main() -> ExitCode {
    if env::var_os("KOLLAMITY_TEST_HUB").is_some() {
        return kollamity::run_window(std::iter::empty(), SCRIPT);
    }

    let host = common::serve(common::healthy);
    let hub = common::serve(|asked| {
        if asked.contains("/api/models/") {
            ("200 OK", r#"{"siblings":[{"rfilename":"a-Q4_K_M.gguf"}]}"#)
        } else if asked.contains("/releases/latest") {
            ("200 OK", r#"{"tag_name":"v0.40.25"}"#)
        } else if asked.contains("/v2/library/qwen3/manifests/8b") {
            ("200 OK", "a newer manifest")
        } else if asked.contains("/v2/") {
            ("404 Not Found", "{}")
        } else {
            ("200 OK", r#"[{"id":"user/Repo-GGUF","downloads":5}]"#)
        }
    });
    let home = tempfile::tempdir().unwrap();
    let config = home.path().join("kollamity/config.toml");
    fs::create_dir(config.parent().unwrap()).unwrap();
    let text = format!(
        "blocked_prefixes = [\"claude-\"]\n[[host]]\nname = \"Fake\"\naddress = \"{}\"\n",
        host.address
    );
    fs::write(&config, text).unwrap();
    let output = Command::new("timeout")
        .arg("60")
        .arg(env::current_exe().unwrap())
        .env("KOLLAMITY_TEST_HUB", &hub.address)
        .env("QT_QPA_PLATFORM", "offscreen")
        .env("QT_QUICK_BACKEND", "software")
        .env("HOME", home.path())
        .env("XDG_CONFIG_HOME", home.path())
        .env("XDG_CACHE_HOME", home.path())
        .env("XDG_STATE_HOME", home.path().join("state"))
        .output()
        .unwrap();
    let messages = String::from_utf8_lossy(&output.stderr);
    assert!(output.status.success(), "{messages}");
    assert!(!messages.contains(".qml"), "QML warnings: {messages}");

    let generate = host.sent("POST /api/generate");
    assert!(generate.iter().any(|body| body.contains("keep_alive")), "stop: {generate:?}");
    assert_eq!(
        host.sent("POST /api/pull"),
        [r#"{"model":"hf.co/user/Repo-GGUF:Q4_K_M"}"#, r#"{"model":"qwen3:8b"}"#]
    );
    let created = &host.sent("POST /api/create")[0];
    for part in [r#""from":"qwen3:8b""#, r#""num_ctx":4096"#, r#""system":"Be brief.""#] {
        assert!(created.contains(part), "{created}");
    }
    assert_eq!(host.sent("POST /api/copy"), [r#"{"destination":"mine","source":"qwen3:8b"}"#]);
    assert_eq!(host.sent("DELETE /api/delete"), [r#"{"model":"qwen3:8b"}"#]);
    let saved = fs::read_to_string(&config).unwrap();
    assert!(saved.contains("http://127.0.0.1:1\"") && saved.contains("claude-"), "{saved}");
    assert!(saved.contains("daily_check = true"), "{saved}");
    // Once by itself and once when told to, though the window looked at the time more often.
    assert_eq!(hub.sent("GET /repos/ollama/ollama/releases/latest").len(), 2);
    let release = home.path().join("state/kollamity/ollama-release.json");
    let release = fs::read_to_string(release).unwrap();
    assert!(release.contains("0.40.25"), "{release}");
    println!("the window works");
    ExitCode::SUCCESS
}
