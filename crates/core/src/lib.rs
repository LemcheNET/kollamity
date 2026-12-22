//! Everything Kollamity does that needs no window.

use serde::{Deserialize, de::DeserializeOwned};
use std::time::Duration;
use ureq::tls::{RootCerts, TlsConfig};

/// Where Ollama listens unless it has been told otherwise.
pub const DEFAULT_HOST: &str = "http://localhost:11434";

/// How long one request may take.
const TIMEOUT: Duration = Duration::from_secs(10);

/// Why a host could not be read.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    /// The text is not the address of a host.
    #[error("not a host address: {0:?} (expected http://name:port)")]
    Address(String),
    /// No answer came.
    #[error("cannot reach the host: {0}")]
    Unreachable(String),
    /// An answer came, with a status other than 200.
    #[error("the host answered with HTTP {0}")]
    Status(u16),
    /// The answer could not be read.
    #[error("the answer is not what Ollama sends: {0}")]
    Answer(String),
}

/// One model on one host, as `/api/tags` lists it.
#[derive(Debug, Clone, Deserialize)]
pub struct Model {
    /// Name with tag.
    pub name: String,
    /// Bytes on disk.
    #[serde(default)]
    pub size: u64,
    /// When the host last wrote it, in RFC 3339.
    #[serde(default)]
    pub modified_at: String,
    /// What the model is made of.
    #[serde(default)]
    pub details: Details,
}

/// The parts of a model's description that the list shows.
#[derive(Debug, Clone, Default, Deserialize)]
pub struct Details {
    /// Number of parameters, such as `8.0B`.
    #[serde(default)]
    pub parameter_size: String,
    /// Quantisation, such as `Q4_K_M`.
    #[serde(default)]
    pub quantization_level: String,
}

/// What one look at a host found.
#[derive(Debug)]
pub struct Snapshot {
    /// The version of Ollama on the host.
    pub version: String,
    /// Its models, sorted by name.
    pub models: Vec<Model>,
}

#[derive(Deserialize)]
struct Version {
    version: String,
}

#[derive(Deserialize)]
struct Tags {
    models: Vec<Model>,
}

/// One Ollama server.
#[derive(Debug)]
pub struct Host {
    base: String,
    agent: ureq::Agent,
}

impl Host {
    /// A host at this address. `http://` is assumed if no scheme is given.
    pub fn new(address: &str) -> Result<Self, Error> {
        Self::with_timeout(address, TIMEOUT)
    }

    /// As [`Host::new`], with another limit on each request.
    pub fn with_timeout(address: &str, timeout: Duration) -> Result<Self, Error> {
        let base = normalise(address)?;
        // No proxy from the environment and no redirects: requests go to the host named, only.
        let agent = ureq::Agent::config_builder()
            .timeout_global(Some(timeout))
            .proxy(None)
            .max_redirects(0)
            .tls_config(TlsConfig::builder().root_certs(RootCerts::PlatformVerifier).build())
            .build()
            .new_agent();
        Ok(Self { base, agent })
    }

    /// The address in the form requests use.
    pub fn address(&self) -> &str {
        &self.base
    }

    /// The version and the models.
    pub fn snapshot(&self) -> Result<Snapshot, Error> {
        let Version { version } = self.get("/api/version")?;
        let Tags { mut models } = self.get("/api/tags")?;
        models.sort_by_key(|model| model.name.to_lowercase());
        Ok(Snapshot { version, models })
    }

    fn get<T: DeserializeOwned>(&self, path: &str) -> Result<T, Error> {
        let mut response =
            self.agent.get(format!("{}{path}", self.base)).call().map_err(|error| match error {
                ureq::Error::StatusCode(status) => Error::Status(status),
                other => Error::Unreachable(other.to_string()),
            })?;
        match response.status().as_u16() {
            200 => response.body_mut().read_json().map_err(|e| Error::Answer(e.to_string())),
            status => Err(Error::Status(status)),
        }
    }
}

fn normalise(address: &str) -> Result<String, Error> {
    let trimmed = address.trim();
    let wrong = || Error::Address(address.to_owned());
    let (scheme, rest) = trimmed.split_once("://").unwrap_or(("http", trimmed));
    let rest = rest.trim_end_matches('/');
    let scheme = scheme.to_ascii_lowercase();
    // No user names or passwords in an address: it is shown and, later, saved.
    let bad = |c: char| c.is_whitespace() || c.is_control() || "@?#".contains(c);
    if !matches!(scheme.as_str(), "http" | "https")
        || rest.is_empty()
        || rest.starts_with(['/', ':'])
        || rest.contains(bad)
    {
        return Err(wrong());
    }
    Ok(format!("{scheme}://{rest}"))
}

/// A size in the decimal units Ollama uses.
pub fn human_size(bytes: u64) -> String {
    let (limit, unit) = match bytes {
        b if b >= 1_000_000_000 => (1e9, "GB"),
        b if b >= 1_000_000 => (1e6, "MB"),
        b if b >= 1_000 => (1e3, "kB"),
        _ => return format!("{bytes} B"),
    };
    format!("{:.1} {unit}", bytes as f64 / limit)
}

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
    fn sizes_are_decimal() {
        assert_eq!(human_size(999), "999 B");
        assert_eq!(human_size(274_302_450), "274.3 MB");
        assert_eq!(human_size(17_400_000_000), "17.4 GB");
    }
}
