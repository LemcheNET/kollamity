//! The client for one Ollama server.

use crate::{Error, modelfile::Recipe, template};
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    collections::HashMap,
    fs::File,
    io::{BufRead, BufReader, Read},
    path::Path,
    sync::atomic::{AtomicBool, Ordering},
    time::Duration,
};
use ureq::{
    Agent, Body, SendBody,
    http::Response,
    tls::{RootCerts, TlsConfig},
};

/// How long a question about the host's state may take.
const TIMEOUT: Duration = Duration::from_secs(10);

/// One model on one host, as `/api/tags` lists it.
#[derive(Debug, Clone, Deserialize)]
pub struct Model {
    /// Name with tag.
    pub name: String,
    /// Bytes on disk.
    #[serde(default)]
    pub size: u64,
    /// Identifies this exact version of the model.
    #[serde(default)]
    pub digest: String,
    /// When the host last wrote it, in RFC 3339.
    #[serde(default)]
    pub modified_at: String,
    /// What the model is made of.
    #[serde(default)]
    pub details: Details,
    /// What it can do, such as `completion` or `embedding`. Empty on old versions of Ollama.
    #[serde(default)]
    pub capabilities: Vec<String>,
}

/// The parts of a model's description that are shown.
#[derive(Debug, Clone, Default, Deserialize)]
pub struct Details {
    /// Number of parameters, such as `8.0B`.
    #[serde(default)]
    pub parameter_size: String,
    /// Quantisation, such as `Q4_K_M`.
    #[serde(default)]
    pub quantization_level: String,
    /// What it was built from. Published models may name a file or model of their publisher.
    #[serde(default)]
    pub parent_model: String,
}

/// A model in memory, as `/api/ps` lists it.
#[derive(Debug, Clone, Deserialize)]
pub struct Loaded {
    /// Name with tag.
    pub name: String,
    /// Bytes in memory, of both kinds.
    #[serde(default)]
    pub size: u64,
    /// The part of `size` on the graphics card.
    #[serde(default)]
    pub size_vram: u64,
    /// Tokens of context it was loaded with.
    #[serde(default)]
    pub context_length: u64,
    /// When the host unloads it, in RFC 3339.
    #[serde(default)]
    pub expires_at: String,
}

/// What one look at a host found.
#[derive(Debug, Clone)]
pub struct Snapshot {
    /// The version of Ollama on the host.
    pub version: String,
    /// Its models, sorted by name.
    pub models: Vec<Model>,
    /// Those in memory.
    pub loaded: Vec<Loaded>,
}

/// What `/api/show` tells of a model.
#[derive(Debug, Clone, Default, Deserialize)]
pub struct Description {
    /// The Modelfile that would build it again.
    #[serde(default)]
    pub modelfile: String,
    /// Its parameters, one on each line.
    #[serde(default)]
    pub parameters: String,
    /// The system prompt, if it has one.
    #[serde(default)]
    pub system: String,
    /// The prompt template.
    #[serde(default)]
    pub template: String,
    /// What it can do.
    #[serde(default)]
    pub capabilities: Vec<String>,
    /// As the host sent it, so that a form not known here spoils nothing else. See
    /// [`Description::levels`].
    #[serde(default)]
    thinking: Value,
}

/// How much a model can be asked to think.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct Levels {
    /// `off`, `on` or the model's own names, in the host's order. Empty if the host does not say.
    pub levels: Vec<String>,
    /// The one used when nothing is asked for. Empty if the host does not say.
    pub default: String,
    /// Ollama does not say; this is what the model's own template accepts.
    pub from_template: bool,
}

impl Description {
    /// How much it can be asked to think.
    pub fn levels(&self) -> Levels {
        let name = |level: &Value| match level {
            Value::Bool(on) => Some(if *on { "on" } else { "off" }.to_owned()),
            Value::String(name) => Some(name.clone()),
            _ => None,
        };
        let levels = self.thinking["values"].as_array();
        let levels: Vec<_> = levels.into_iter().flatten().filter_map(name).collect();
        if levels.is_empty() {
            return template::levels(&self.template);
        }
        let default = name(&self.thinking["default"]).unwrap_or_default();
        Levels { levels, default, from_template: false }
    }
}

/// How far a pull or a build has come.
#[derive(Debug, Clone, PartialEq)]
pub struct Progress {
    /// What the host says it is doing.
    pub status: String,
    /// Bytes done.
    pub completed: u64,
    /// Bytes in all, as far as the host has told. 0 while unknown.
    pub total: u64,
}

#[derive(Deserialize)]
struct Version {
    version: String,
}

#[derive(Deserialize)]
struct List<T> {
    models: Option<Vec<T>>,
}

#[derive(Deserialize)]
struct Event {
    #[serde(default)]
    status: String,
    #[serde(default)]
    digest: String,
    #[serde(default)]
    total: u64,
    #[serde(default)]
    completed: u64,
    error: Option<String>,
}

/// One Ollama server.
#[derive(Debug, Clone)]
pub struct Host {
    base: String,
    /// For questions that are answered at once.
    quick: Agent,
    /// For work that takes as long as it takes.
    patient: Agent,
}

impl Host {
    /// A host at this address. `http://` is assumed if no scheme is given.
    pub fn new(address: &str) -> Result<Self, Error> {
        Self::with_timeout(address, TIMEOUT)
    }

    /// As [`Host::new`], with another limit on each question.
    pub fn with_timeout(address: &str, timeout: Duration) -> Result<Self, Error> {
        Ok(Self { base: normalise(address)?, quick: agent(Some(timeout)), patient: agent(None) })
    }

    /// The version, the models and what is in memory.
    pub fn snapshot(&self) -> Result<Snapshot, Error> {
        let Version { version } = self.get("/api/version")?;
        let mut models = self.get::<List<Model>>("/api/tags")?.models.unwrap_or_default();
        let loaded = self.get::<List<Loaded>>("/api/ps")?.models.unwrap_or_default();
        models.sort_by_key(|model| model.name.to_lowercase());
        Ok(Snapshot { version, models, loaded })
    }

    /// Everything about one model.
    pub fn describe(&self, model: &str) -> Result<Description, Error> {
        read(post(&self.quick, &self.url("/api/show"), &json!({ "model": model }))?)
    }

    /// Loads a model into memory, for as long as the host is set to keep it.
    pub fn load(&self, model: &str) -> Result<(), Error> {
        let capabilities = self.describe(model)?.capabilities;
        let only_embeds = capabilities.iter().any(|c| c == "embedding")
            && !capabilities.iter().any(|c| c == "completion");
        let (path, body) = if only_embeds {
            ("/api/embed", json!({ "model": model, "input": "" }))
        } else {
            ("/api/generate", json!({ "model": model, "stream": false }))
        };
        post(&self.patient, &self.url(path), &body).map(drop)
    }

    /// Takes a model out of memory.
    pub fn unload(&self, model: &str) -> Result<(), Error> {
        let body = json!({ "model": model, "keep_alive": 0, "stream": false });
        post(&self.patient, &self.url("/api/generate"), &body).map(drop)
    }

    /// Copies a model to another name.
    pub fn copy(&self, from: &str, to: &str) -> Result<(), Error> {
        let body = json!({ "source": from, "destination": to });
        post(&self.quick, &self.url("/api/copy"), &body).map(drop)
    }

    /// Removes a model from the host's disk.
    pub fn delete(&self, model: &str) -> Result<(), Error> {
        let request = self.quick.delete(self.url("/api/delete")).force_send_body();
        check(request.send_json(json!({ "model": model }))).map(drop)
    }

    /// Fetches a model from its registry, or brings it up to date.
    pub fn pull(
        &self,
        model: &str,
        stop: &AtomicBool,
        progress: impl FnMut(Progress),
    ) -> Result<(), Error> {
        self.follow("/api/pull", &json!({ "model": model }), stop, progress)
    }

    /// Builds a model. A file named in the recipe is sent to the host first.
    pub fn build(
        &self,
        name: &str,
        recipe: &Recipe,
        stop: &AtomicBool,
        mut progress: impl FnMut(Progress),
    ) -> Result<(), Error> {
        let mut body = recipe.request(name);
        if let Some(file) = recipe.file() {
            let digest = self.send_file(file, stop, &mut progress)?;
            let file_name = file.file_name().unwrap_or_default().to_string_lossy();
            body["files"] = json!({ file_name: digest });
        }
        self.follow("/api/create", &body, stop, progress)
    }

    /// Sends a file unless the host has it. Returns its digest.
    fn send_file(
        &self,
        path: &Path,
        stop: &AtomicBool,
        progress: &mut impl FnMut(Progress),
    ) -> Result<String, Error> {
        let wrong = |e: std::io::Error| Error::File(format!("{}: {e}", path.display()));
        let total = path.metadata().map_err(wrong)?.len();
        let watched = |status: &str| {
            let file = File::open(path).map_err(wrong)?;
            let status = status.to_owned();
            Ok::<_, Error>(Watched { file, status, completed: 0, total, reported: 0 })
        };

        let mut reader = watched("reading the file")?;
        let mut hash = Sha256::new();
        let mut buffer = vec![0; 1 << 20];
        loop {
            let read = reader.step(&mut buffer, stop, progress).map_err(wrong)?;
            if stop.load(Ordering::Relaxed) {
                return Err(Error::Cancelled);
            }
            if read == 0 {
                break;
            }
            hash.update(&buffer[..read]);
        }
        let hex: String = hash.finalize().iter().map(|byte| format!("{byte:02x}")).collect();
        let digest = format!("sha256:{hex}");

        let url = self.url(&format!("/api/blobs/{digest}"));
        match check(self.quick.head(&url).call()) {
            Ok(_) => return Ok(digest),
            Err(Error::Status(404, _)) => {}
            Err(other) => return Err(other),
        }
        let mut upload =
            Upload { reader: watched("sending the file")?, stop, progress: &mut *progress };
        let request = self.patient.post(&url).header("Content-Length", total.to_string());
        let sent = check(request.send(SendBody::from_reader(&mut upload)));
        if stop.load(Ordering::Relaxed) {
            return Err(Error::Cancelled);
        }
        sent.map(|_| digest)
    }

    /// Starts work on the host and reports what it streams back. Dropping the answer, which
    /// cancelling does, makes Ollama stop.
    fn follow(
        &self,
        path: &str,
        body: &Value,
        stop: &AtomicBool,
        mut progress: impl FnMut(Progress),
    ) -> Result<(), Error> {
        let mut response = post(&self.patient, &self.url(path), body)?;
        // The host reports each layer on its own.
        let mut layers: HashMap<String, (u64, u64)> = HashMap::new();
        let mut last = String::new();
        for line in BufReader::new(response.body_mut().as_reader()).lines() {
            if stop.load(Ordering::Relaxed) {
                return Err(Error::Cancelled);
            }
            let line = line.map_err(|e| Error::Unreachable(e.to_string()))?;
            if line.trim().is_empty() {
                continue;
            }
            let event: Event =
                serde_json::from_str(&line).map_err(|e| Error::Answer(e.to_string()))?;
            if let Some(error) = event.error {
                return Err(Error::Host(error));
            }
            if event.total > 0 {
                layers.insert(event.digest, (event.completed, event.total));
            }
            last.clone_from(&event.status);
            let (completed, total) =
                layers.values().fold((0, 0), |sum, layer| (sum.0 + layer.0, sum.1 + layer.1));
            progress(Progress { status: event.status, completed, total });
        }
        // A connection that breaks between two lines looks like an ordinary end.
        if last == "success" {
            Ok(())
        } else {
            Err(Error::Host(format!("the host stopped early, after: {last}")))
        }
    }

    fn url(&self, path: &str) -> String {
        format!("{}{path}", self.base)
    }

    fn get<T: DeserializeOwned>(&self, path: &str) -> Result<T, Error> {
        read(check(self.quick.get(self.url(path)).call())?)
    }
}

/// A file that tells how far it has been read, at most once for each percent.
struct Watched {
    file: File,
    status: String,
    completed: u64,
    total: u64,
    reported: u64,
}

impl Watched {
    fn step(
        &mut self,
        buffer: &mut [u8],
        stop: &AtomicBool,
        progress: &mut impl FnMut(Progress),
    ) -> std::io::Result<usize> {
        if stop.load(Ordering::Relaxed) {
            return Ok(0);
        }
        let read = self.file.read(buffer)?;
        self.completed += read as u64;
        if self.completed - self.reported > self.total / 100 {
            self.reported = self.completed;
            let (completed, total) = (self.completed, self.total);
            progress(Progress { status: self.status.clone(), completed, total });
        }
        Ok(read)
    }
}

struct Upload<'a, F> {
    reader: Watched,
    stop: &'a AtomicBool,
    progress: &'a mut F,
}

impl<F: FnMut(Progress)> Read for Upload<'_, F> {
    fn read(&mut self, buffer: &mut [u8]) -> std::io::Result<usize> {
        self.reader.step(buffer, self.stop, self.progress)
    }
}

/// No proxy from the environment and no redirects: requests go to the host named, only.
///
/// The app holds one of these for a run of registry calls, so that the connections are reused.
pub fn agent(timeout: Option<Duration>) -> Agent {
    Agent::config_builder()
        .timeout_global(timeout)
        .timeout_connect(Some(TIMEOUT))
        .proxy(None)
        .max_redirects(0)
        .http_status_as_error(false)
        .tls_config(TlsConfig::builder().root_certs(RootCerts::PlatformVerifier).build())
        .build()
        .new_agent()
}

fn post(agent: &Agent, url: &str, body: &Value) -> Result<Response<Body>, Error> {
    check(agent.post(url).send_json(body))
}

/// Turns every status but success into an error, with the host's own words.
pub(crate) fn check(answer: Result<Response<Body>, ureq::Error>) -> Result<Response<Body>, Error> {
    let mut response = answer.map_err(|e| Error::Unreachable(e.to_string()))?;
    if response.status().is_success() {
        return Ok(response);
    }
    let said = response.body_mut().read_json::<Value>().ok();
    let said = said.and_then(|v| v["error"].as_str().map(str::to_owned)).unwrap_or_default();
    Err(Error::Status(response.status().as_u16(), said))
}

pub(crate) fn read<T: DeserializeOwned>(mut response: Response<Body>) -> Result<T, Error> {
    response.body_mut().read_json().map_err(|e| Error::Answer(e.to_string()))
}

/// The address in the form requests use.
pub fn normalise(address: &str) -> Result<String, Error> {
    let trimmed = address.trim();
    let (scheme, rest) = trimmed.split_once("://").unwrap_or(("http", trimmed));
    let rest = rest.trim_end_matches('/');
    let scheme = scheme.to_ascii_lowercase();
    // No user names or passwords in an address: it is shown and saved.
    let bad = |c: char| c.is_whitespace() || c.is_control() || "@?#".contains(c);
    if !matches!(scheme.as_str(), "http" | "https")
        || rest.is_empty()
        || rest.starts_with(['/', ':'])
        || rest.contains(bad)
    {
        return Err(Error::Address(address.to_owned()));
    }
    Ok(format!("{scheme}://{rest}"))
}

/// Whether an address is on this computer.
pub fn is_local(address: &str) -> bool {
    let rest = address.split_once("://").map_or(address, |(_, rest)| rest);
    let place = rest.split('/').next().unwrap_or_default();
    let name = match place.strip_prefix('[') {
        Some(v6) => v6.split(']').next().unwrap_or_default(),
        None => place.split(':').next().unwrap_or_default(),
    };
    name == "localhost"
        || name.parse::<std::net::IpAddr>().is_ok_and(|address| address.is_loopback())
}

/// Re-exported so that the app can hold one agent for the registry checks.
pub use ureq::Agent as SharedAgent;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn addresses_are_normalised() {
        for (given, want) in [
            ("http://localhost:11434/", "http://localhost:11434"),
            (" localhost:11435 ", "http://localhost:11435"),
            ("HTTPS://box.example/ollama", "https://box.example/ollama"),
            ("http://[::1]:11434", "http://[::1]:11434"),
        ] {
            assert_eq!(normalise(given).unwrap(), want);
        }
    }

    #[test]
    fn other_text_is_refused() {
        for given in ["", "ftp://box", "http://", "http://user:pw@box", "a b", "box?x=1", ":11434"]
        {
            assert!(normalise(given).is_err(), "{given:?}");
        }
    }

    #[test]
    fn local_addresses_are_known() {
        for local in ["http://localhost:1", "http://127.0.0.1:1/x", "http://[::1]:1"] {
            assert!(is_local(local), "{local}");
        }
        for remote in ["http://box:1", "http://localhost.example", "http://127.0.0.1.example"] {
            assert!(!is_local(remote), "{remote}");
        }
    }
}
