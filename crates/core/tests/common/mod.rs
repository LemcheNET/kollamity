//! A pretend Ollama on a local port.

use std::{
    io::{BufRead, BufReader, Write},
    net::TcpListener,
    sync::{Arc, Mutex},
    thread,
};

/// The address of the server, and the paths asked for so far.
pub struct Fake {
    pub address: String,
    pub asked: Arc<Mutex<Vec<String>>>,
}

/// Answers each request with the status and body that `answer` gives for its path.
pub fn serve(answer: fn(&str) -> (&'static str, &'static str)) -> Fake {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = format!("http://{}", listener.local_addr().unwrap());
    let asked = Arc::new(Mutex::new(Vec::new()));
    let log = Arc::clone(&asked);
    thread::spawn(move || {
        for stream in listener.incoming() {
            let mut stream = stream.unwrap();
            let mut lines = BufReader::new(stream.try_clone().unwrap()).lines();
            let first = lines.next().unwrap().unwrap();
            while lines.next().is_some_and(|line| !line.unwrap().is_empty()) {}
            let path = first.split(' ').nth(1).unwrap().to_owned();
            let (status, body) = answer(&path);
            log.lock().unwrap().push(path);
            let _ = write!(
                stream,
                "HTTP/1.1 {status}\r\nContent-Type: application/json\r\n\
                 Content-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            );
        }
    });
    Fake { address, asked }
}

/// A healthy host with two models.
pub fn healthy(path: &str) -> (&'static str, &'static str) {
    match path {
        "/api/version" => ("200 OK", r#"{"version":"0.40.21"}"#),
        "/api/tags" => (
            "200 OK",
            r#"{"models":[
              {"name":"qwen3:8b","size":5200000000,"modified_at":"2026-12-01T10:00:00+01:00",
               "details":{"parameter_size":"8.2B","quantization_level":"Q4_K_M","families":null}},
              {"name":"nomic-embed-text:latest","size":274302450,
               "modified_at":"2026-11-02T09:00:00+01:00",
               "details":{"parameter_size":"137M","quantization_level":"F16"}}]}"#,
        ),
        _ => ("404 Not Found", "{}"),
    }
}
