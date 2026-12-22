//! Looks for newer versions of models and of Ollama, without fetching them.
//!
//! A host calls a version of a model by the SHA-256 of its manifest, a small list of its parts. The
//! registry gives out the manifest that a pull would start with, so the two can be compared.

use crate::{
    Error, Model,
    host::{agent, check, read},
};
use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::{cmp::Ordering, time::Duration};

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
pub fn latest_digest(sites: &Sites, name: &str) -> Result<Option<String>, Error> {
    let Some(url) = manifest(sites, name) else { return Ok(None) };
    let request = agent(Some(Duration::from_secs(20)))
        .get(url)
        .header("Accept", "application/vnd.docker.distribution.manifest.v2+json");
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
pub fn latest_ollama(sites: &Sites) -> Result<String, Error> {
    #[derive(Deserialize)]
    struct Release {
        tag_name: String,
    }
    let url = format!("{}/repos/ollama/ollama/releases/latest", sites.github);
    let release: Release = read(check(agent(Some(Duration::from_secs(20))).get(url).call())?)?;
    Ok(release.tag_name.trim_start_matches('v').to_owned())
}

/// Whether one version of Ollama is newer than another. `false` if either cannot be read.
pub fn newer(latest: &str, installed: &str) -> bool {
    // The numbers, then whether it is a release and not a preview of one.
    let read = |version: &str| {
        let (numbers, preview) = match version.split_once('-') {
            Some((numbers, _)) => (numbers, true),
            None => (version, false),
        };
        let numbers: Option<Vec<u64>> = numbers.split('.').map(|n| n.parse().ok()).collect();
        numbers.map(|numbers| (numbers, !preview))
    };
    read(latest).zip(read(installed)).is_some_and(|(a, b)| a.cmp(&b) == Ordering::Greater)
}

#[cfg(test)]
mod tests {
    use super::*;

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
            assert_eq!(newer(latest, installed), want, "{latest} over {installed}");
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
