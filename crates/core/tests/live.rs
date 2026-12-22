//! The whole life of a model on a real Ollama. Not part of `make test`: it changes the host, so it
//! runs only when asked, against an instance made for it:
//!
//!   KOLLAMITY_LIVE_HOST=http://127.0.0.1:11999 KOLLAMITY_LIVE_GGUF=<file> \
//!     cargo test -p kollamity-core --test live -- --ignored

use kollamity_core::{Host, modelfile::Recipe};
use std::{env, sync::atomic::AtomicBool};

#[test]
#[ignore = "needs an Ollama of its own"]
fn builds_runs_stops_copies_and_removes() {
    let host = Host::new(&env::var("KOLLAMITY_LIVE_HOST").unwrap()).unwrap();
    assert!(host.snapshot().unwrap().models.is_empty(), "only an empty host is used");
    let go = AtomicBool::new(false);

    let file = env::var("KOLLAMITY_LIVE_GGUF").unwrap();
    let mut steps = Vec::new();
    let recipe = Recipe { from: file, ..Recipe::default() };
    host.build("from-file", &recipe, &go, |p| steps.push(p.status)).unwrap();
    assert!(steps.iter().any(|status| status == "sending the file"), "{steps:?}");

    let text = "FROM from-file\nSYSTEM Be brief.\nPARAMETER num_ctx 2048\nPARAMETER stop \"User:\"";
    let recipe = Recipe::parse(text, "/".as_ref()).unwrap();
    host.build("derived", &recipe, &go, |_| {}).unwrap();
    let about = host.describe("derived").unwrap();
    assert!(about.parameters.contains("2048") && about.system == "Be brief.", "{about:?}");

    host.load("derived").unwrap();
    let loaded = host.snapshot().unwrap().loaded;
    assert_eq!(loaded[0].name, "derived:latest");
    assert_eq!(loaded[0].context_length, 2048);
    host.unload("derived").unwrap();
    // The host answers before the memory is free.
    let gone = (0..50).any(|_| {
        std::thread::sleep(std::time::Duration::from_millis(100));
        host.snapshot().unwrap().loaded.is_empty()
    });
    assert!(gone, "still loaded");

    host.copy("derived", "copied").unwrap();
    assert_eq!(host.snapshot().unwrap().models.len(), 3);
    let error = host.pull("kollamity-no-such-model", &go, |_| {}).unwrap_err();
    println!("a pull that fails says: {error}");
    for name in ["derived", "copied", "from-file"] {
        host.delete(name).unwrap();
    }
    assert!(host.snapshot().unwrap().models.is_empty());
}
