//! Searches Hugging Face for models that Ollama can pull, through its public API.

use crate::{
    Error,
    host::{agent, check, read},
};
use serde::Deserialize;
use std::{collections::BTreeSet, time::Duration};

/// Where Hugging Face answers.
pub const HUGGING_FACE: &str = "https://huggingface.co";

/// One repository with GGUF files.
#[derive(Debug, Clone, Deserialize)]
pub struct Found {
    /// User and repository.
    pub id: String,
    /// Downloads in the last month.
    #[serde(default)]
    pub downloads: u64,
    /// Likes.
    #[serde(default)]
    pub likes: u64,
}

impl Found {
    /// The name Ollama pulls it by.
    pub fn pull_name(&self) -> String {
        format!("hf.co/{}", self.id)
    }
}

/// The most downloaded GGUF repositories that match the text.
pub fn search(site: &str, text: &str) -> Result<Vec<Found>, Error> {
    let request = agent(Some(Duration::from_secs(20))).get(format!("{site}/api/models"));
    let request = request.query("search", text).query("filter", "gguf");
    read(check(request.query("sort", "downloads").query("limit", "30").call())?)
}

/// The quantisations a repository offers, from the names of its files.
pub fn quantisations(site: &str, id: &str) -> Result<Vec<String>, Error> {
    #[derive(Deserialize)]
    struct Repository {
        #[serde(default)]
        siblings: Vec<Sibling>,
    }
    #[derive(Deserialize)]
    struct Sibling {
        rfilename: String,
    }
    let plain = |c: char| c.is_ascii_alphanumeric() || "-_./".contains(c);
    if !id.chars().all(plain) || id.contains("..") || id.split('/').count() != 2 {
        return Err(Error::Answer(format!("not a repository: {id:?}")));
    }
    let request = agent(Some(Duration::from_secs(20))).get(format!("{site}/api/models/{id}"));
    let found: Repository = read(check(request.call())?)?;
    let names: BTreeSet<_> =
        found.siblings.iter().filter_map(|file| quantisation(&file.rfilename)).collect();
    Ok(names.into_iter().collect())
}

/// `Q4_K_M` from `folder/Model-Q4_K_M-00001-of-00002.gguf`.
fn quantisation(file: &str) -> Option<String> {
    let name = file.rsplit('/').next()?.strip_suffix(".gguf")?;
    if name.to_ascii_lowercase().contains("mmproj") {
        return None;
    }
    let name = match name.rsplit_once("-of-") {
        Some((start, _)) => start.rsplit_once('-')?.0,
        None => name,
    };
    let last = name.rsplit(['-', '.']).next()?;
    let digits = last.trim_start_matches(|c: char| c.is_ascii_alphabetic());
    let kind = last[..last.len() - digits.len()].to_ascii_uppercase();
    let known = matches!(kind.as_str(), "Q" | "IQ" | "TQ" | "F" | "BF")
        && digits.starts_with(|c: char| c.is_ascii_digit());
    known.then(|| last.to_ascii_uppercase())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quantisations_come_from_file_names() {
        for (file, want) in [
            ("Qwen3-8B-Q4_K_M.gguf", Some("Q4_K_M")),
            ("BF16/Big-BF16-00001-of-00002.gguf", Some("BF16")),
            ("model.q8_0.gguf", Some("Q8_0")),
            ("Qwen3-8B-UD-IQ1_S.gguf", Some("IQ1_S")),
            ("mmproj-F16.gguf", None),
            ("Qwen3-8B.gguf", None),
            ("README.md", None),
        ] {
            assert_eq!(quantisation(file).as_deref(), want, "{file}");
        }
    }
}
