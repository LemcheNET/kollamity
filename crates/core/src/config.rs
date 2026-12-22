//! The hosts the user has saved.

use crate::{DEFAULT_HOST, Error, host::normalise, write_whole};
use serde::{Deserialize, Serialize};
use std::{
    env, fs, io,
    path::{Path, PathBuf},
};

/// Everything that is saved.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Config {
    /// Look for a newer Ollama once a day, without being asked. Left out of the file while it is
    /// off, because 0.1.0 refuses a file with a setting it does not know.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub daily_check: bool,
    /// Names that may not be pulled, built or copied to start with one of these.
    #[serde(default)]
    pub blocked_prefixes: Vec<String>,
    /// The hosts, in the order they are shown.
    #[serde(default, rename = "host")]
    pub hosts: Vec<Entry>,
}

/// One saved host.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Entry {
    /// What the user calls it.
    pub name: String,
    /// Its base URL, which also identifies it.
    pub address: String,
    /// It may load and unload, and nothing else.
    pub read_only: bool,
    /// Hosts with the same store here serve the same models. Empty: the store is called after
    /// the host's own address, which another host can name here to share it.
    pub store: String,
    /// A note for the card.
    pub note: String,
}

impl Entry {
    /// The same for every host that shares this one's models.
    pub fn store_key(&self) -> &str {
        if self.store.is_empty() { &self.address } else { &self.store }
    }
}

impl Default for Config {
    fn default() -> Self {
        let host = Entry {
            name: "This computer".into(),
            address: DEFAULT_HOST.into(),
            ..Entry::default()
        };
        Self { daily_check: false, blocked_prefixes: Vec::new(), hosts: vec![host] }
    }
}

impl Config {
    /// Where it is kept.
    pub fn path() -> PathBuf {
        let base = env::var_os("XDG_CONFIG_HOME").map(PathBuf::from).filter(|p| p.is_absolute());
        let base = base.unwrap_or_else(|| env::home_dir().unwrap_or_default().join(".config"));
        base.join("kollamity/config.toml")
    }

    /// Reads the file. If there is none, the defaults are used.
    pub fn load(path: &Path) -> Result<Self, Error> {
        match fs::read_to_string(path) {
            Ok(text) => toml::from_str(&text)
                .map_err(|e| Error::File(format!("{}: {}", path.display(), e.message()))),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(Self::default()),
            Err(e) => Err(Error::File(format!("{}: {e}", path.display()))),
        }
    }

    /// Writes the file, all of it or nothing.
    pub fn save(&self, path: &Path) -> Result<(), Error> {
        let text = toml::to_string(self).map_err(|e| Error::File(e.to_string()))?;
        write_whole(path, &text)
    }

    /// Adds a host, or changes the one at `old`. Two hosts cannot have one address.
    pub fn set_host(&mut self, old: &str, mut entry: Entry) -> Result<(), Error> {
        entry.address = normalise(&entry.address)?;
        entry.name = entry.name.trim().to_owned();
        entry.store = entry.store.trim().to_owned();
        if entry.name.is_empty() {
            entry.name.clone_from(&entry.address);
        }
        if entry.address != old && self.hosts.iter().any(|host| host.address == entry.address) {
            return Err(Error::File(format!("{} is already in the list", entry.address)));
        }
        // Others may share this host's models by its address, which may change here. If this host
        // leaves them, they go on sharing under the address of the first.
        if !old.is_empty() {
            if entry.store == old {
                entry.store.clone_from(&entry.address);
            }
            let mut key = (!entry.store.is_empty()).then(|| entry.store.clone());
            for other in self.hosts.iter_mut().filter(|h| h.address != old && h.store == old) {
                other.store = key.get_or_insert_with(|| other.address.clone()).clone();
            }
        }
        match self.hosts.iter_mut().find(|host| host.address == old) {
            Some(host) => *host = entry,
            None => self.hosts.push(entry),
        }
        Ok(())
    }

    /// Refuses a new name for a model that starts with a blocked prefix.
    pub fn allow(&self, name: &str) -> Result<(), Error> {
        let lower = name.trim().to_lowercase();
        match self.blocked_prefixes.iter().find(|p| lower.starts_with(&p.to_lowercase())) {
            Some(prefix) => Err(Error::Host(format!("names starting with {prefix:?} are blocked"))),
            None if lower.is_empty() => Err(Error::Host("a name is needed".into())),
            None => Ok(()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn is_saved_and_read_again() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("a/config.toml");
        let mut config = Config::load(&path).unwrap();
        assert_eq!(config.hosts[0].address, DEFAULT_HOST);
        let cpu = Entry {
            address: "localhost:11435/".into(),
            read_only: true,
            store: "srv".into(),
            ..Entry::default()
        };
        config.set_host("", cpu.clone()).unwrap();
        assert!(config.set_host("", cpu).is_err(), "the same address twice");
        config.save(&path).unwrap();
        assert!(!fs::read_to_string(&path).unwrap().contains("daily_check"), "0.1.0 reads it");
        config.daily_check = true;
        config.save(&path).unwrap();
        let again = Config::load(&path).unwrap();
        assert_eq!(again, config);
        assert_eq!(again.hosts[1].name, "http://localhost:11435");
    }

    #[test]
    fn sharing_by_address_survives_changes() {
        let host = |address: &str, store: &str| Entry {
            address: address.into(),
            store: store.into(),
            ..Entry::default()
        };
        let keys = |config: &Config| {
            config.hosts.iter().map(|host| host.store_key().to_owned()).collect::<Vec<_>>()
        };
        let (a, b, c) = ("http://a", "http://b", "http://c");
        let mut config = Config { hosts: vec![], ..Config::default() };
        config.set_host("", host(a, "")).unwrap();
        config.set_host("", host(b, a)).unwrap();
        config.set_host("", host(c, a)).unwrap();
        assert_eq!(keys(&config), [a, a, a]);
        // The window sends the shared key back when nothing about sharing was changed.
        config.set_host(a, host("http://new", a)).unwrap();
        assert_eq!(keys(&config), ["http://new"; 3]);
        config.set_host("http://new", host("http://new", "")).unwrap();
        assert_eq!(keys(&config), ["http://new", b, b]);
        // Whoever shares with the host that moves goes along.
        config.set_host(b, host(b, "http://new")).unwrap();
        assert_eq!(keys(&config), ["http://new"; 3]);
    }

    #[test]
    fn a_broken_file_is_an_error_not_an_empty_list() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("config.toml");
        fs::write(&path, "host = 3").unwrap();
        assert!(Config::load(&path).is_err());
    }

    #[test]
    fn blocked_names_are_refused() {
        let config = Config { blocked_prefixes: vec!["claude-".into()], ..Config::default() };
        assert!(config.allow("Claude-local").is_err());
        assert!(config.allow(" ").is_err());
        assert!(config.allow("qwen3:8b").is_ok());
    }
}
