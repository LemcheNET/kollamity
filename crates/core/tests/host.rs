//! The client against a pretend host: healthy, broken, slow and absent.

mod common;

use kollamity_core::{Error, Host};
use std::{net::TcpListener, time::Duration};

#[test]
fn reads_version_and_models_sorted_by_name() {
    let fake = common::serve(common::healthy);
    let found = Host::new(&fake.address).unwrap().snapshot().unwrap();
    assert_eq!(found.version, "0.40.21");
    let names: Vec<_> = found.models.iter().map(|m| m.name.as_str()).collect();
    assert_eq!(names, ["nomic-embed-text:latest", "qwen3:8b"]);
    assert_eq!(found.models[1].details.quantization_level, "Q4_K_M");
    assert_eq!(*fake.asked.lock().unwrap(), ["/api/version", "/api/tags"]);
}

#[test]
fn an_error_status_is_reported() {
    let fake = common::serve(|_| ("500 Internal Server Error", "{}"));
    let error = Host::new(&fake.address).unwrap().snapshot().unwrap_err();
    assert!(matches!(error, Error::Status(500)), "{error}");
}

#[test]
fn a_redirect_is_not_followed() {
    let fake = common::serve(|_| ("302 Found\r\nLocation: http://127.0.0.1:1/", ""));
    let error = Host::new(&fake.address).unwrap().snapshot().unwrap_err();
    assert!(matches!(error, Error::Status(302)), "{error}");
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
