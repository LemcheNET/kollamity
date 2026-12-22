//! A pretend Ollama, or Hugging Face, on a local port.
#![allow(dead_code)] // Each test file uses its own part.

use std::{
    io::{BufRead, BufReader, Read, Write},
    net::TcpListener,
    sync::{Arc, Mutex},
    thread,
};

/// Method and path, then the body.
pub type Asked = Arc<Mutex<Vec<(String, String)>>>;

/// The address of the server, and what it has been asked so far.
pub struct Fake {
    pub address: String,
    pub asked: Asked,
}

impl Fake {
    /// The bodies sent with this method and path.
    pub fn sent(&self, what: &str) -> Vec<String> {
        let asked = self.asked.lock().unwrap();
        asked.iter().filter(|(line, _)| line == what).map(|(_, body)| body.clone()).collect()
    }
}

/// Answers each request with the status and body that `answer` gives for its method and path.
pub fn serve(answer: fn(&str) -> (&'static str, &'static str)) -> Fake {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = format!("http://{}", listener.local_addr().unwrap());
    let asked = Asked::default();
    let log = Arc::clone(&asked);
    thread::spawn(move || {
        for stream in listener.incoming() {
            let mut stream = stream.unwrap();
            let mut reader = BufReader::new(stream.try_clone().unwrap());
            let mut first = String::new();
            reader.read_line(&mut first).unwrap();
            let mut length = 0;
            loop {
                let mut line = String::new();
                if reader.read_line(&mut line).unwrap() == 0 || line == "\r\n" {
                    break;
                }
                let lower = line.to_ascii_lowercase();
                if let Some(value) = lower.strip_prefix("content-length:") {
                    length = value.trim().parse().unwrap();
                }
            }
            let mut body = vec![0; length];
            reader.read_exact(&mut body).unwrap();
            let mut words = first.split(' ');
            let line = format!("{} {}", words.next().unwrap(), words.next().unwrap_or_default());
            let head = line.starts_with("HEAD");
            // JSON without its spaces, so that tests can look for parts of it.
            let body = serde_json::from_slice::<serde_json::Value>(&body)
                .map_or_else(|_| String::from_utf8_lossy(&body).into_owned(), |v| v.to_string());
            // Models differ in what `show` says of them.
            let model = serde_json::from_str::<serde_json::Value>(&body).unwrap_or_default();
            let asked = match model["model"].as_str() {
                Some(model) if line.ends_with("/api/show") => format!("{line} {model}"),
                _ => line.clone(),
            };
            let (status, reply) = answer(&asked);
            log.lock().unwrap().push((line, body));
            let _ = write!(
                stream,
                "HTTP/1.1 {status}\r\nContent-Type: application/json\r\n\
                 Content-Length: {}\r\nConnection: close\r\n\r\n{}",
                reply.len(),
                if head { "" } else { reply }
            );
        }
    });
    Fake { address, asked }
}

/// A healthy host with two models, one of them in memory.
pub fn healthy(asked: &str) -> (&'static str, &'static str) {
    match asked {
        "GET /api/version" => ("200 OK", r#"{"version":"0.40.21"}"#),
        "GET /api/tags" => (
            "200 OK",
            r#"{"models":[
              {"name":"qwen3:8b","size":5200000000,"modified_at":"2026-12-01T10:00:00+01:00",
               "digest":"aa","capabilities":["completion","tools","thinking"],
               "details":{"parameter_size":"8.2B","quantization_level":"Q4_K_M","families":null}},
              {"name":"nomic-embed-text:latest","size":274302450,"digest":"bb",
               "modified_at":"2026-11-02T09:00:00+01:00","capabilities":["embedding"],
               "details":{"parameter_size":"137M","quantization_level":"F16"}}]}"#,
        ),
        "GET /api/ps" => (
            "200 OK",
            r#"{"models":[{"name":"qwen3:8b","size":6000000000,"size_vram":4000000000,
              "context_length":8192,"expires_at":"2319-04-03T10:58:32+02:00"}]}"#,
        ),
        // The same weights, and for qwen3 another file.
        "POST /api/show nomic-embed-text:latest" => (
            "200 OK",
            r#"{"modelfile":"FROM /m/sha256-00000000000000000000000000000000000000000000000000000000000000aa",
              "capabilities":["completion"]}"#,
        ),
        asked if asked.starts_with("POST /api/show") => (
            "200 OK",
            r#"{"modelfile":"FROM /m/sha256-00000000000000000000000000000000000000000000000000000000000000aa\nFROM /m/sha256-00000000000000000000000000000000000000000000000000000000000000bb",
              "capabilities":["completion","thinking"],
              "thinking":{"values":[false,"low","high"],"default":"low"}}"#,
        ),
        "POST /api/pull" | "POST /api/create" => (
            "200 OK",
            "{\"status\":\"pulling manifest\"}\n\
             {\"status\":\"pulling a\",\"digest\":\"a\",\"total\":100}\n\
             {\"status\":\"pulling a\",\"digest\":\"a\",\"total\":100,\"completed\":100}\n\
             {\"status\":\"pulling b\",\"digest\":\"b\",\"total\":300,\"completed\":100}\n\
             {\"status\":\"success\"}\n",
        ),
        "POST /api/generate" | "POST /api/embed" | "POST /api/copy" | "DELETE /api/delete" => {
            ("200 OK", "{}")
        }
        _ => ("404 Not Found", r#"{"error":"not here"}"#),
    }
}
