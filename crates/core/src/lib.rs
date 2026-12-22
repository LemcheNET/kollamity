//! Everything Kollamity does that needs no window.

pub mod config;
pub mod families;
pub mod host;
pub mod hub;
pub mod meters;
pub mod modelfile;
mod template;
pub mod updates;

pub use host::{Host, Loaded, Model, Snapshot};

use std::{fs, io, path::Path};

/// Where Ollama listens unless it has been told otherwise.
pub const DEFAULT_HOST: &str = "http://localhost:11434";

/// Why something did not work.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    /// The text is not the address of a host.
    #[error("not a host address: {0:?} (expected http://name:port)")]
    Address(String),
    /// No answer came.
    #[error("cannot reach the host: {0}")]
    Unreachable(String),
    /// An answer came, with a status other than success, and what it said.
    #[error("the host answered with HTTP {0}{sep}{1}", sep = if .1.is_empty() { "" } else { ": " })]
    Status(u16, String),
    /// The answer could not be read.
    #[error("the answer could not be understood: {0}")]
    Answer(String),
    /// The host tried and reported a failure.
    #[error("{0}")]
    Host(String),
    /// The user stopped it.
    #[error("cancelled")]
    Cancelled,
    /// A Modelfile could not be read, at this line.
    #[error("line {0}: {1}")]
    Modelfile(usize, String),
    /// A file on this computer could not be read or written.
    #[error("{0}")]
    File(String),
}

/// Writes a file and the folder it is in, all of it or nothing.
fn write_whole(path: &Path, text: &str) -> Result<(), Error> {
    let write = || {
        fs::create_dir_all(path.parent().unwrap_or(Path::new(".")))?;
        let draft = path.with_added_extension("new");
        fs::write(&draft, text)?;
        fs::rename(draft, path)
    };
    write().map_err(|e: io::Error| Error::File(format!("{}: {e}", path.display())))
}

/// The size of a file or download, in the decimal units Ollama uses.
pub fn human_size(bytes: u64) -> String {
    scaled(bytes, 1e3, ["kB", "MB", "GB"])
}

/// An amount of memory. It is made and sold in steps of 1024, so 24 GiB is a card of "24 GB".
pub fn human_memory(bytes: u64) -> String {
    scaled(bytes, 1024.0, ["KiB", "MiB", "GiB"])
}

fn scaled(bytes: u64, step: f64, [kilo, mega, giga]: [&str; 3]) -> String {
    let size = bytes as f64;
    let (limit, unit) = match size {
        s if s >= step.powi(3) => (step.powi(3), giga),
        s if s >= step.powi(2) => (step.powi(2), mega),
        s if s >= step => (step, kilo),
        _ => return format!("{bytes} B"),
    };
    format!("{:.1} {unit}", size / limit)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sizes_are_decimal() {
        assert_eq!(human_size(999), "999 B");
        assert_eq!(human_size(274_302_450), "274.3 MB");
        assert_eq!(human_size(17_400_000_000), "17.4 GB");
    }

    #[test]
    fn memory_is_binary() {
        assert_eq!(human_memory(1023), "1023 B");
        assert_eq!(human_memory(512 << 20), "512.0 MiB");
        assert_eq!(human_memory(24 << 30), "24.0 GiB");
    }

    #[test]
    fn a_status_shows_what_the_host_said() {
        assert_eq!(
            Error::Status(500, String::new()).to_string(),
            "the host answered with HTTP 500"
        );
        assert!(
            Error::Status(404, "no such model".into()).to_string().ends_with("404: no such model")
        );
    }
}
