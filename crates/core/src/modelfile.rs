//! Reads and writes Modelfiles. Ollama's API takes fields, not the file.

use crate::Error;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};
use std::path::{Path, PathBuf};

/// What a model is built from.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Recipe {
    /// A model on the host, or a GGUF file on this computer.
    pub from: String,
    /// The system prompt.
    pub system: String,
    /// The prompt template. Empty keeps the base model's.
    pub template: String,
    /// Names and values, in order. `stop` may come more than once.
    pub parameters: Vec<(String, String)>,
    /// Licences to add.
    pub licences: Vec<String>,
    /// Example messages: role and content.
    pub messages: Vec<(String, String)>,
    /// Ollama's built-in renderer to use.
    pub renderer: String,
    /// Ollama's built-in parser to use.
    pub parser: String,
    /// Quantise to this. Empty keeps the base model's.
    pub quantise: String,
}

impl Recipe {
    /// Reads a Modelfile. A relative path in `FROM` is taken from `folder`.
    pub fn parse(text: &str, folder: &Path) -> Result<Self, Error> {
        let mut recipe = Self::default();
        let mut lines = text.lines().enumerate();
        while let Some((index, line)) = lines.next() {
            let number = index + 1;
            let line = line.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            let (word, rest) = split(line);
            let mut value = |rest: &str| value(rest, number, &mut lines);
            match word.to_ascii_uppercase().as_str() {
                "FROM" if !recipe.from.is_empty() => {
                    return Err(Error::Modelfile(number, "a second FROM is not supported".into()));
                }
                "FROM" => recipe.from = resolve(&value(rest)?, folder),
                "SYSTEM" => recipe.system = value(rest)?,
                "TEMPLATE" => recipe.template = value(rest)?,
                "LICENSE" => recipe.licences.push(value(rest)?),
                "RENDERER" => recipe.renderer = value(rest)?,
                "PARSER" => recipe.parser = value(rest)?,
                "PARAMETER" => {
                    let (name, rest) = split(rest);
                    if rest.is_empty() {
                        return Err(Error::Modelfile(number, "PARAMETER needs a value".into()));
                    }
                    recipe.parameters.push((name.to_ascii_lowercase(), value(rest)?));
                }
                "MESSAGE" => {
                    let (role, rest) = split(rest);
                    if !matches!(role, "system" | "user" | "assistant") {
                        return Err(Error::Modelfile(number, format!("unknown role {role:?}")));
                    }
                    recipe.messages.push((role.to_owned(), value(rest)?));
                }
                other => {
                    return Err(Error::Modelfile(number, format!("{other} is not supported")));
                }
            }
        }
        if recipe.from.is_empty() {
            return Err(Error::Modelfile(text.lines().count().max(1), "there is no FROM".into()));
        }
        Ok(recipe)
    }

    /// The recipe as a Modelfile. `quantise` has no instruction and is left out.
    pub fn write(&self) -> String {
        let mut text = format!("FROM {}\n", self.from);
        let mut add = |word: &str, value: &str| {
            if !value.is_empty() {
                text.push_str(&format!("{word} {}\n", quote(value)));
            }
        };
        add("TEMPLATE", &self.template);
        add("RENDERER", &self.renderer);
        add("PARSER", &self.parser);
        add("SYSTEM", &self.system);
        for (name, value) in &self.parameters {
            add(&format!("PARAMETER {name}"), value);
        }
        for (role, content) in &self.messages {
            add(&format!("MESSAGE {role}"), content);
        }
        for licence in &self.licences {
            add("LICENSE", licence);
        }
        text
    }

    /// The file on this computer that `from` names, if it names one.
    pub fn file(&self) -> Option<&Path> {
        self.from.starts_with('/').then(|| Path::new(&self.from))
    }

    /// The body for `/api/create`. A file has to be added by the caller, who knows its digest.
    pub(crate) fn request(&self, name: &str) -> Value {
        let mut body = Map::new();
        body.insert("model".into(), json!(name));
        if self.file().is_none() {
            body.insert("from".into(), json!(self.from));
        }
        for (key, value) in [
            ("system", &self.system),
            ("template", &self.template),
            ("renderer", &self.renderer),
            ("parser", &self.parser),
            ("quantize", &self.quantise),
        ] {
            if !value.is_empty() {
                body.insert(key.into(), json!(value));
            }
        }
        let mut parameters = Map::new();
        for (name, value) in &self.parameters {
            if name == "stop" {
                let list = parameters.entry("stop").or_insert_with(|| json!([]));
                if let Some(list) = list.as_array_mut() {
                    list.push(json!(value));
                }
            } else {
                parameters.insert(name.clone(), typed(value));
            }
        }
        if !parameters.is_empty() {
            body.insert("parameters".into(), parameters.into());
        }
        if !self.licences.is_empty() {
            body.insert("license".into(), json!(self.licences));
        }
        if !self.messages.is_empty() {
            let messages = self.messages.iter();
            let messages =
                messages.map(|(role, content)| json!({"role": role, "content": content}));
            body.insert("messages".into(), messages.collect());
        }
        body.into()
    }
}

fn split(line: &str) -> (&str, &str) {
    line.split_once(char::is_whitespace).map_or((line, ""), |(word, rest)| (word, rest.trim()))
}

/// A value: the rest of the line, `"quoted"`, or `"""over several lines"""`.
fn value<'a>(
    rest: &str,
    number: usize,
    lines: &mut impl Iterator<Item = (usize, &'a str)>,
) -> Result<String, Error> {
    if let Some(start) = rest.strip_prefix("\"\"\"") {
        let mut text = start.to_owned();
        while !text.trim_end().ends_with("\"\"\"") {
            let Some((_, line)) = lines.next() else {
                return Err(Error::Modelfile(number, "\"\"\" is never closed".into()));
            };
            text.push('\n');
            text.push_str(line);
        }
        let text = text.trim_end();
        let text = &text[..text.len() - 3];
        return Ok(text.strip_prefix('\n').unwrap_or(text).to_owned());
    }
    let inner = rest.strip_prefix('"').and_then(|rest| rest.strip_suffix('"'));
    Ok(inner.unwrap_or(rest).to_owned())
}

fn quote(value: &str) -> String {
    if value.contains(['\n', '"']) || value.trim() != value {
        format!("\"\"\"{value}\"\"\"")
    } else {
        value.to_owned()
    }
}

/// A path becomes absolute; the name of a model stays as it is.
fn resolve(from: &str, folder: &Path) -> String {
    let path = if let Some(rest) = from.strip_prefix("~/") {
        std::env::home_dir().unwrap_or_default().join(rest)
    } else if from.starts_with(['/', '.']) || from.to_ascii_lowercase().ends_with(".gguf") {
        folder.join(from)
    } else {
        return from.to_owned();
    };
    path.components().collect::<PathBuf>().to_string_lossy().into_owned()
}

fn typed(value: &str) -> Value {
    if let Ok(whole) = value.parse::<i64>() {
        json!(whole)
    } else if let Some(number) = value.parse::<f64>().ok().filter(|n| n.is_finite()) {
        json!(number)
    } else if let Ok(truth) = value.parse::<bool>() {
        json!(truth)
    } else {
        json!(value)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const FILE: &str = "# comment\nfrom qwen3:8b\nPARAMETER num_ctx 32768\nPARAMETER temperature 0.6\n\
        PARAMETER stop \"<|end|>\"\nPARAMETER stop User:\nSYSTEM \"\"\"\nBe brief.\n# not a comment\n\"\"\"\n\
        MESSAGE user Hello there\n";

    #[test]
    fn reads_a_modelfile() {
        let recipe = Recipe::parse(FILE, Path::new("/x")).unwrap();
        assert_eq!(recipe.from, "qwen3:8b");
        assert_eq!(recipe.system, "Be brief.\n# not a comment\n");
        let body = recipe.request("mine");
        assert_eq!(body["parameters"]["num_ctx"], 32768);
        assert_eq!(body["parameters"]["temperature"], 0.6);
        assert_eq!(body["parameters"]["stop"], json!(["<|end|>", "User:"]));
        assert_eq!(body["messages"][0]["content"], "Hello there");
        assert_eq!(body["from"], "qwen3:8b");
        assert!(body.get("template").is_none());
    }

    #[test]
    fn writes_what_it_can_read_again() {
        let recipe = Recipe::parse(FILE, Path::new("/x")).unwrap();
        assert_eq!(Recipe::parse(&recipe.write(), Path::new("/x")).unwrap(), recipe);
    }

    #[test]
    fn names_the_line_of_what_it_cannot_do() {
        for (text, line, part) in [
            ("FROM a\nADAPTER ./x", 2, "ADAPTER"),
            ("FROM a\n\nFROM b", 3, "second FROM"),
            ("FROM a\nSYSTEM \"\"\"open", 2, "never closed"),
            ("FROM a\nPARAMETER num_ctx", 2, "needs a value"),
            ("FROM a\nMESSAGE robot hi", 2, "role"),
            ("SYSTEM hi", 1, "no FROM"),
        ] {
            let error = Recipe::parse(text, Path::new("/x")).unwrap_err();
            assert!(matches!(error, Error::Modelfile(n, _) if n == line), "{text:?}: {error}");
            assert!(error.to_string().contains(part), "{error}");
        }
    }

    #[test]
    fn files_are_told_from_models() {
        for (from, want) in [
            ("./a.gguf", "/x/a.gguf"),
            ("a.GGUF", "/x/a.GGUF"),
            ("/m/a.gguf", "/m/a.gguf"),
            ("hf.co/user/Repo-GGUF:Q4_K_M", "hf.co/user/Repo-GGUF:Q4_K_M"),
        ] {
            let recipe = Recipe::parse(&format!("FROM {from}"), Path::new("/x")).unwrap();
            assert_eq!(recipe.from, want);
            assert_eq!(recipe.file().is_some(), want.starts_with('/'));
        }
    }
}
