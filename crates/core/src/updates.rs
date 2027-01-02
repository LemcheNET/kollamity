//! Looks for newer versions of models and of Ollama, without fetching them.
//!
//! A host calls a version of a model by the SHA-256 of its manifest, a small list of its parts. The
//! registry gives out the manifest that a pull would start with, so the two can be compared.

use crate::{
    Error, Model,
    host::{check, read},
    write_whole,
};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    cmp::Ordering,
    env, fs,
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};
use ureq::Agent;

const HOUR: u64 = 60 * 60;
const DAY: u64 = 24 * HOUR;

/// Where to ask.
#[derive(Debug, Clone)]
pub struct Sites {
    /// Ollama's registry of models.
    pub ollama: String,
    /// Hugging Face, for models called `hf.co/…`.
    pub hugging_face: String,
    /// GitHub's API, for releases of Ollama.
    pub github: String,
}

impl Default for Sites {
    fn default() -> Self {
        Self {
            ollama: "https://registry.ollama.ai".into(),
            hugging_face: crate::hub::HUGGING_FACE.into(),
            github: "https://api.github.com".into(),
        }
    }
}

/// Whether a model was built on its host, as far as can be told: its parent is another model there,
/// or a file. A registry has nothing to say about it, and need not hear its name.
pub fn built_here(model: &Model, all: &[Model]) -> bool {
    let parent = &model.details.parent_model;
    let latest = format!("{parent}:latest");
    parent.starts_with("sha256-")
        || (!parent.is_empty() && all.iter().any(|m| m.name == *parent || m.name == latest))
}

/// The digest of the version the registry has now. `None` if it has no such model.
///
/// Uses `agent` for connection pooling across calls.
pub fn latest_digest(sites: &Sites, name: &str, agent: &Agent) -> Result<Option<String>, Error> {
    let Some(url) = manifest(sites, name) else { return Ok(None) };
    let request =
        agent.get(url).header("Accept", "application/vnd.docker.distribution.manifest.v2+json");
    match check(request.call()) {
        Ok(mut response) => {
            let bytes = response.body_mut().read_to_vec();
            let bytes = bytes.map_err(|e| Error::Unreachable(e.to_string()))?;
            Ok(Some(Sha256::digest(bytes).iter().map(|byte| format!("{byte:02x}")).collect()))
        }
        // Hugging Face says 401 for what does not exist, or is private.
        Err(Error::Status(401 | 403 | 404, _)) => Ok(None),
        Err(other) => Err(other),
    }
}

fn manifest(sites: &Sites, name: &str) -> Option<String> {
    let plain = |c: char| c.is_ascii_alphanumeric() || "-_./:".contains(c);
    if !name.chars().all(plain) || name.contains("..") {
        return None;
    }
    let (path, tag) = name.rsplit_once(':').unwrap_or((name, "latest"));
    let parts: Vec<_> = path.split('/').collect();
    let (site, path) = match parts[..] {
        [model] => (&sites.ollama, format!("library/{model}")),
        ["hf.co" | "huggingface.co", user, model] => {
            (&sites.hugging_face, format!("{user}/{model}"))
        }
        [user, model] => (&sites.ollama, format!("{user}/{model}")),
        _ => return None, // Another registry, which may want a password.
    };
    Some(format!("{site}/v2/{path}/manifests/{tag}"))
}

/// The latest stable release of Ollama.
pub fn latest_ollama(sites: &Sites, agent: &Agent) -> Result<String, Error> {
    #[derive(Deserialize)]
    struct Release {
        tag_name: String,
    }
    let url = format!("{}/repos/ollama/ollama/releases/latest", sites.github);
    let release: Release = read(check(agent.get(url).call())?)?;
    Ok(release.tag_name.trim_start_matches('v').to_owned())
}

/// What is remembered of Ollama's latest release. Times are in seconds since 1970.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Release {
    /// Its version. Empty if it was never found out.
    pub version: String,
    /// When that was.
    pub checked: u64,
    /// When it was last asked for, with or without an answer.
    pub tried: u64,
}

impl Release {
    /// Where it is kept.
    pub fn path() -> PathBuf {
        let base = env::var_os("XDG_STATE_HOME").map(PathBuf::from).filter(|p| p.is_absolute());
        let base = base.unwrap_or_else(|| env::home_dir().unwrap_or_default().join(".local/state"));
        base.join("kollamity/ollama-release.json")
    }

    /// Reads the file. One that is missing or broken only means that GitHub is asked again.
    pub fn load(path: &Path) -> Self {
        let text = fs::read_to_string(path).unwrap_or_default();
        serde_json::from_str(&text).unwrap_or_default()
    }

    /// Writes the file, all of it or nothing.
    pub fn save(&self, path: &Path) -> Result<(), Error> {
        write_whole(path, &serde_json::to_string(self).map_err(|e| Error::File(e.to_string()))?)
    }

    /// Whether the daily check should ask now: a day after the last answer, and an hour after the
    /// last try. A time in the future is a clock that was wrong, and does not count.
    pub fn due(&self, now: u64) -> bool {
        let within = |time: u64, span: u64| time <= now && now - time < span;
        !within(self.checked, DAY) && !within(self.tried, HOUR)
    }

    /// How old the answer is, in words, once it is more than a day old.
    pub fn age(&self, now: u64) -> Option<String> {
        match now.saturating_sub(self.checked) / DAY {
            _ if self.version.is_empty() => None,
            0 => None,
            1 => Some("1 day ago".into()),
            days => Some(format!("{days} days ago")),
        }
    }
}

/// The time, in seconds since 1970.
pub fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |time| time.as_secs())
}

/// How one version of Ollama compares with another. `None` if either cannot be read.
pub fn compare(latest: &str, installed: &str) -> Option<Ordering> {
    // The numbers, then whether it is a release and not a preview of one.
    let read = |version: &str| {
        let (numbers, preview) = match version.split_once('-') {
            Some((numbers, _)) => (numbers, true),
            None => (version, false),
        };
        let numbers: Option<Vec<u64>> = numbers.split('.').map(|n| n.parse().ok()).collect();
        numbers.map(|numbers| (numbers, !preview))
    };
    read(latest).zip(read(installed)).map(|(a, b)| a.cmp(&b))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_daily_check_is_due_a_day_after_an_answer_and_an_hour_after_a_try() {
        let now = 1_000 * DAY;
        let release = |checked, tried| Release { version: "1".into(), checked, tried };
        assert!(Release::default().due(now), "never asked");
        assert!(!release(now - DAY + 1, now - DAY + 1).due(now), "answered today");
        assert!(release(now - DAY, now - DAY).due(now), "answered a day ago");
        assert!(!release(now - 2 * DAY, now - HOUR + 1).due(now), "just failed");
        assert!(release(now - 2 * DAY, now - HOUR).due(now), "failed an hour ago");
        assert!(release(now + DAY, now + DAY).due(now), "the clock was wrong");
    }

    #[test]
    fn an_old_answer_says_how_old_it_is() {
        let age = |checked| Release { version: "1".into(), checked, tried: 0 }.age(9 * DAY);
        assert_eq!(age(8 * DAY + 1), None);
        assert_eq!(age(8 * DAY).unwrap(), "1 day ago");
        assert_eq!(age(DAY).unwrap(), "8 days ago");
        assert_eq!(Release::default().age(9 * DAY), None);
    }

    #[test]
    fn the_release_is_remembered() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("a/release.json");
        assert_eq!(Release::load(&path), Release::default());
        let release = Release { version: "0.40.25".into(), checked: 5, tried: 6 };
        release.save(&path).unwrap();
        assert_eq!(Release::load(&path), release);
        fs::write(&path, "{").unwrap();
        assert_eq!(Release::load(&path), Release::default());
    }

    #[test]
    fn versions_are_compared_as_numbers() {
        for (latest, installed, want) in [
            ("0.40.25", "0.40.21", true),
            ("0.40.10", "0.40.9", true),
            ("0.40.21", "0.40.21", false),
            ("0.40.21", "0.41.0-rc1", false),
            ("0.41.0", "0.41.0-rc1", true),
            ("0.41.0", "a build", false),
        ] {
            let newer = compare(latest, installed) == Some(Ordering::Greater);
            assert_eq!(newer, want, "{latest} over {installed}");
        }
    }

    #[test]
    fn names_lead_to_their_registry() {
        let sites = Sites { ollama: "o".into(), hugging_face: "h".into(), github: "g".into() };
        for (name, want) in [
            ("qwen3:8b", Some("o/v2/library/qwen3/manifests/8b")),
            ("mannix/whisper", Some("o/v2/mannix/whisper/manifests/latest")),
            ("hf.co/user/Repo-GGUF:Q4_K_M", Some("h/v2/user/Repo-GGUF/manifests/Q4_K_M")),
            ("registry.example/a/b:c", None),
            ("a/../b", None),
            ("a?b", None),
        ] {
            assert_eq!(manifest(&sites, name).as_deref(), want, "{name}");
        }
    }

    #[test]
    fn a_model_with_a_parent_on_its_host_was_built_there() {
        let model = |name: &str, parent: &str| {
            let json = serde_json::json!({"name": name, "details": {"parent_model": parent}});
            serde_json::from_value::<Model>(json).unwrap()
        };
        let all = [
            model("base:latest", ""),
            model("mine:latest", "base"),
            model("file:latest", "sha256-5b04"),
            // Publishers leave the name of their own parent.
            model("laguna:latest", "laguna:q4_K_M"),
            model("granite:3b", "/Users/runner/.ollama/models/blobs/sha256-66"),
        ];
        let here: Vec<_> = all.iter().map(|m| built_here(m, &all)).collect();
        assert_eq!(here, [false, true, true, false, false]);
    }
}
