//! The client against a pretend host: healthy, broken, slow and absent.

mod common;

use kollamity_core::{Error, Host, hub, modelfile::Recipe};
use std::{net::TcpListener, sync::atomic::AtomicBool, time::Duration};

static GO: AtomicBool = AtomicBool::new(false);

#[test]
fn reads_version_models_and_memory() {
    let fake = common::serve(common::healthy);
    let found = Host::new(&fake.address).unwrap().snapshot().unwrap();
    assert_eq!(found.version, "0.40.21");
    let names: Vec<_> = found.models.iter().map(|m| m.name.as_str()).collect();
    assert_eq!(names, ["nomic-embed-text:latest", "qwen3:8b"]);
    assert_eq!(found.models[1].details.quantization_level, "Q4_K_M");
    assert_eq!(found.loaded[0].size_vram, 4_000_000_000);
}

#[test]
fn an_error_status_is_reported_with_its_text() {
    let fake = common::serve(|_| ("500 Internal Server Error", r#"{"error":"out of memory"}"#));
    let error = Host::new(&fake.address).unwrap().snapshot().unwrap_err();
    assert!(matches!(&error, Error::Status(500, said) if said == "out of memory"), "{error}");
}

#[test]
fn a_redirect_is_not_followed() {
    let fake = common::serve(|_| ("302 Found\r\nLocation: http://127.0.0.1:1/", ""));
    let error = Host::new(&fake.address).unwrap().snapshot().unwrap_err();
    assert!(matches!(error, Error::Status(302, _)), "{error}");
}

#[test]
fn nonsense_is_reported() {
    let fake = common::serve(|_| ("200 OK", "<html>not Ollama</html>"));
    let error = Host::new(&fake.address).unwrap().snapshot().unwrap_err();
    assert!(matches!(error, Error::Answer(_)), "{error}");
}

#[test]
fn a_silent_host_times_out() {
    // Connections are accepted by the kernel and never answered.
    let silent = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = silent.local_addr().unwrap().to_string();
    let host = Host::with_timeout(&address, Duration::from_millis(300)).unwrap();
    let error = host.snapshot().unwrap_err();
    assert!(matches!(error, Error::Unreachable(_)), "{error}");
}

#[test]
fn an_absent_host_is_unreachable() {
    let address = TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().to_string();
    let error = Host::new(&address).unwrap().snapshot().unwrap_err();
    assert!(matches!(error, Error::Unreachable(_)), "{error}");
}

#[test]
fn loads_and_unloads_without_a_prompt() {
    let fake = common::serve(common::healthy);
    let host = Host::new(&fake.address).unwrap();
    host.load("qwen3:8b").unwrap();
    host.unload("qwen3:8b").unwrap();
    let sent = fake.sent("POST /api/generate");
    assert!(!sent[0].contains("keep_alive") && !sent[0].contains("prompt"), "{sent:?}");
    assert!(sent[1].contains("\"keep_alive\":0"), "{sent:?}");
}

#[test]
fn an_embedding_model_is_loaded_through_embed() {
    let fake = common::serve(|asked| match asked {
        asked if asked.starts_with("POST /api/show") => {
            ("200 OK", r#"{"capabilities":["embedding"]}"#)
        }
        other => common::healthy(other),
    });
    Host::new(&fake.address).unwrap().load("nomic-embed-text").unwrap();
    assert_eq!(fake.sent("POST /api/embed").len(), 1);
    assert!(fake.sent("POST /api/generate").is_empty());
}

#[test]
fn reads_how_much_a_model_can_think() {
    let ask = |answer| Host::new(&common::serve(answer).address).unwrap().describe("x").unwrap();
    let levels = ask(common::healthy).levels();
    assert_eq!((levels.levels.join(" "), levels.default.as_str()), ("off low high".into(), "low"));
    let levels = ask(|_| ("200 OK", r#"{"thinking":{"values":[false,true],"default":true}}"#));
    assert_eq!(levels.levels().levels, ["off", "on"]);
    // What Ollama says goes before the template.
    let both = ask(|_| {
        (
            "200 OK",
            r#"{"template":"enable_thinking","thinking":{"values":["low"],"default":"low"}}"#,
        )
    });
    assert_eq!((both.levels().levels, both.levels().from_template), (vec!["low".into()], false));
    let template = ask(|_| ("200 OK", r#"{"template":"enable_thinking"}"#)).levels();
    assert_eq!((template.levels.join(" "), template.from_template), ("off on".into(), true));
    // An older host does not say, and a newer one may say it in another way.
    for about in [
        ask(|_| ("200 OK", r#"{"system":"s"}"#)),
        ask(|_| ("200 OK", r#"{"system":"s","thinking":null}"#)),
        ask(|_| ("200 OK", r#"{"system":"s","thinking":["low"]}"#)),
        ask(|_| ("200 OK", r#"{"system":"s","thinking":{"values":7,"default":{}}}"#)),
    ] {
        assert_eq!((about.system.as_str(), about.levels()), ("s", Default::default()));
    }
}

#[test]
fn copies_and_deletes() {
    let fake = common::serve(common::healthy);
    let host = Host::new(&fake.address).unwrap();
    host.copy("a", "b").unwrap();
    host.delete("a").unwrap();
    assert!(fake.sent("POST /api/copy")[0].contains(r#""destination":"b""#));
    assert_eq!(fake.sent("DELETE /api/delete"), [r#"{"model":"a"}"#]);
}

#[test]
fn a_pull_adds_up_its_layers() {
    let fake = common::serve(common::healthy);
    let mut seen = Vec::new();
    let host = Host::new(&fake.address).unwrap();
    host.pull("qwen3:8b", &GO, |p| seen.push((p.completed, p.total))).unwrap();
    assert_eq!(seen, [(0, 0), (0, 100), (100, 100), (200, 400), (200, 400)]);
}

#[test]
fn a_pull_that_fails_or_breaks_off_is_an_error() {
    let fake =
        common::serve(|_| ("200 OK", "{\"status\":\"pulling\"}\n{\"error\":\"no such model\"}\n"));
    let error = Host::new(&fake.address).unwrap().pull("x", &GO, |_| {}).unwrap_err();
    assert!(matches!(&error, Error::Host(said) if said == "no such model"), "{error}");

    let fake = common::serve(|_| ("200 OK", "{\"status\":\"pulling\"}\n"));
    let error = Host::new(&fake.address).unwrap().pull("x", &GO, |_| {}).unwrap_err();
    assert!(error.to_string().contains("stopped early"), "{error}");
}

#[test]
fn a_pull_can_be_cancelled() {
    let fake = common::serve(common::healthy);
    let stop = AtomicBool::new(true);
    let error = Host::new(&fake.address).unwrap().pull("x", &stop, |_| {}).unwrap_err();
    assert!(matches!(error, Error::Cancelled), "{error}");
}

#[test]
fn a_build_sends_its_file_first() {
    let folder = tempfile::tempdir().unwrap();
    let file = folder.path().join("tiny.gguf");
    std::fs::write(&file, "GGUF").unwrap();
    let fake = common::serve(|asked| match asked {
        a if a.starts_with("POST /api/blobs/") => ("201 Created", ""),
        other => common::healthy(other),
    });
    let recipe = Recipe { from: file.to_str().unwrap().into(), ..Recipe::default() };
    Host::new(&fake.address).unwrap().build("mine", &recipe, &GO, |_| {}).unwrap();
    let asked = fake.asked.lock().unwrap().clone();
    assert!(asked[0].0.starts_with("HEAD /api/blobs/sha256:"), "{asked:?}");
    assert_eq!(asked[1].1, "GGUF");
    let digest = asked[1].0.strip_prefix("POST /api/blobs/").unwrap();
    assert!(asked[2].1.contains(&format!(r#""files":{{"tiny.gguf":"{digest}"}}"#)), "{asked:?}");
    assert!(!asked[2].1.contains("from"), "{asked:?}");
}

#[test]
fn searches_hugging_face_for_gguf() {
    let fake = common::serve(|asked| {
        if asked.contains("/api/models/") {
            (
                "200 OK",
                r#"{"siblings":[{"rfilename":"a-Q8_0.gguf"},{"rfilename":"a-Q4_K_M.gguf"},{"rfilename":"x.md"}]}"#,
            )
        } else {
            ("200 OK", r#"[{"id":"user/Repo-GGUF","downloads":5,"likes":2}]"#)
        }
    });
    let found = hub::search(&fake.address, "qwen 3&x").unwrap();
    assert_eq!(found[0].pull_name(), "hf.co/user/Repo-GGUF");
    let asked = fake.asked.lock().unwrap()[0].0.clone();
    assert!(asked.contains("filter=gguf") && asked.contains("%26x"), "{asked}");
    assert_eq!(hub::quantisations(&fake.address, "user/Repo-GGUF").unwrap(), ["Q4_K_M", "Q8_0"]);
    assert!(hub::quantisations(&fake.address, "../x").is_err());
}
