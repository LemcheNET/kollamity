//! What the window shows, without Qt: the hosts, their models and the jobs.

use kollamity_core::{
    Error, Snapshot,
    config::Config,
    families::Map,
    host::{Levels, Progress, is_local},
    human_memory, human_size,
    meters::Reading,
    updates::{self, Release, built_here},
};
use serde_json::{Value, json};
use std::{
    cmp::Ordering as Order,
    collections::BTreeMap,
    path::PathBuf,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
};

/// What is known of one host.
#[derive(Default)]
pub struct Look {
    /// The last answer. `None` before the first, and when the last question failed.
    pub found: Option<Snapshot>,
    /// Why the last question failed.
    pub error: String,
    /// A question is on its way.
    pub asking: bool,
}

/// What a job does.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Kind {
    /// Loading a model into memory.
    Run,
    /// Taking it out again.
    Stop,
    /// Everything that changes what is on disk.
    Store,
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Stage {
    Waiting,
    Running,
    Done,
    Failed,
    Cancelled,
}

/// One piece of work on one host.
pub struct Job {
    id: i32,
    kind: Kind,
    title: String,
    model: String,
    address: String,
    stage: Stage,
    message: String,
    completed: u64,
    total: u64,
    stop: Arc<AtomicBool>,
}

/// What a registry said of a model.
#[derive(Debug, Clone, PartialEq)]
pub enum Latest {
    /// The digest of the version it has now.
    Digest(String),
    /// It has no such model.
    Absent,
    /// It could not be asked.
    Unknown,
}

/// Everything the window shows.
pub struct State {
    /// The saved hosts.
    pub config: Config,
    /// Where they are saved. `None`: they are not.
    pub path: Option<PathBuf>,
    /// The latest release of Ollama, as far as is known.
    pub ollama: Release,
    /// Where that is saved. `None`: it is not.
    pub ollama_path: Option<PathBuf>,
    /// What the registries said, by name.
    latest: BTreeMap<String, Latest>,
    /// How much each model can think, by the version of Ollama and the digest: the same two always
    /// give the same answer. `None` while the host is being asked.
    levels: BTreeMap<(String, String), Option<Levels>>,
    looks: BTreeMap<String, Look>,
    jobs: Vec<Job>,
    last_job: i32,
}

impl State {
    /// Nothing has been asked yet.
    pub fn new(config: Config, path: Option<PathBuf>) -> Self {
        Self {
            config,
            path,
            ollama: Release::default(),
            ollama_path: None,
            latest: BTreeMap::new(),
            levels: BTreeMap::new(),
            looks: BTreeMap::new(),
            jobs: Vec::new(),
            last_job: 0,
        }
    }

    /// Notes that the host is being asked. `false` if it already is.
    pub fn ask(&mut self, address: &str) -> bool {
        let look = self.looks.entry(address.to_owned()).or_default();
        !std::mem::replace(&mut look.asking, true)
    }

    /// Takes in an answer.
    pub fn answer(&mut self, address: &str, found: Result<Snapshot, Error>) {
        let look = self.looks.entry(address.to_owned()).or_default();
        look.asking = false;
        (look.found, look.error) = match found {
            Ok(found) => (Some(found), String::new()),
            Err(error) => (None, error.to_string()),
        };
    }

    /// The models that can think, but of which it is not known how much. Notes that they are being
    /// asked about. Each comes with its key for [`State::learned`].
    pub fn unknown_levels(&mut self, address: &str) -> Vec<(String, (String, String))> {
        let Some(found) = self.looks.get(address).and_then(|look| look.found.as_ref()) else {
            return Vec::new();
        };
        let mut unknown = Vec::new();
        for model in &found.models {
            let key = (found.version.clone(), model.digest.clone());
            let thinks = model.capabilities.iter().any(|what| what == "thinking");
            if thinks && !self.levels.contains_key(&key) {
                self.levels.insert(key.clone(), None);
                unknown.push((model.name.clone(), key));
            }
        }
        unknown
    }

    /// Takes in how much a model can think. `None`: it could not be asked, and may be again.
    pub fn learned(&mut self, key: (String, String), levels: Option<Levels>) {
        if levels.is_some() {
            self.levels.insert(key, levels);
        } else {
            self.levels.remove(&key);
        }
    }

    /// Changes the list of hosts and saves it. If it cannot be saved, nothing changes.
    pub fn change(
        &mut self,
        change: impl FnOnce(&mut Config) -> Result<(), Error>,
    ) -> Result<(), Error> {
        let mut config = self.config.clone();
        change(&mut config)?;
        if let Some(path) = &self.path {
            config.save(path)?;
        }
        self.config = config;
        Ok(())
    }

    /// What the user calls the host.
    pub fn name(&self, address: &str) -> String {
        let host = self.config.hosts.iter().find(|host| host.address == address);
        host.map_or_else(|| address.to_owned(), |host| host.name.clone())
    }

    /// Whether the host may change its store.
    pub fn writable(&self, address: &str) -> bool {
        self.config.hosts.iter().any(|host| host.address == address && !host.read_only)
    }

    /// The digest of a model, as far as is known.
    pub fn digest(&self, address: &str, model: &str) -> String {
        let models = self.looks.get(address).and_then(|look| look.found.as_ref());
        let model = models.and_then(|found| found.models.iter().find(|m| m.name == model));
        model.map_or_else(String::new, |model| model.digest.clone())
    }

    /// The names worth asking a registry about. Those built here are noted as absent.
    pub fn start_check(&mut self) -> Vec<String> {
        self.latest.clear();
        let mut names = Vec::new();
        for found in self.looks.values().filter_map(|look| look.found.as_ref()) {
            for model in &found.models {
                if built_here(model, &found.models) {
                    self.latest.insert(model.name.clone(), Latest::Absent);
                } else {
                    names.push(model.name.clone());
                }
            }
        }
        names.sort();
        names.dedup();
        names
    }

    /// Whether it is time to look for a newer Ollama without being asked.
    pub fn due(&self, now: u64) -> bool {
        self.config.daily_check && self.ollama.due(now)
    }

    /// Notes that GitHub is being asked for Ollama's latest release.
    pub fn ask_ollama(&mut self, now: u64) {
        self.ollama.tried = now;
        self.remember();
    }

    /// Takes in the version that GitHub named.
    pub fn ollama_is(&mut self, version: String, now: u64) {
        self.ollama = Release { version, checked: now, tried: now };
        self.remember();
    }

    fn remember(&self) {
        // If it cannot be saved it is asked again after a restart, which is no reason to stop.
        if let Some(Err(error)) = self.ollama_path.as_ref().map(|path| self.ollama.save(path)) {
            eprintln!("kollamity: {error}");
        }
    }

    /// Takes in what a registry said.
    pub fn checked(&mut self, name: String, latest: Latest) {
        self.latest.insert(name, latest);
    }

    /// How many installed models have a newer version.
    pub fn outdated(&self) -> usize {
        let models = self.models();
        models.as_array().map_or(0, |all| all.iter().filter(|m| m["update"] == "new").count())
    }

    /// The cards of the hosts.
    pub fn hosts(&self) -> Value {
        let unknown = Look::default();
        let age = self.ollama.age(updates::now()).unwrap_or_default();
        let cards = self.config.hosts.iter().map(|host| {
            let look = self.looks.get(&host.address).unwrap_or(&unknown);
            let found = look.found.as_ref();
            let latest = &self.ollama.version;
            let order = found.and_then(|found| updates::compare(latest, &found.version));
            let size: u64 = found.map_or(0, |f| f.models.iter().map(|model| model.size).sum());
            let loaded = found.map_or(&[][..], |found| &found.loaded).iter().map(|model| {
                let ram = model.size.saturating_sub(model.size_vram);
                json!({
                    "name": model.name,
                    "vram": if model.size_vram > 0 { human_memory(model.size_vram) } else { String::new() },
                    "ram": if ram > 0 { human_memory(ram) } else { String::new() },
                    "context": model.context_length,
                    "expires": model.expires_at,
                })
            });
            json!({
                "name": host.name,
                "address": host.address,
                "readOnly": host.read_only,
                "store": host.store_key(),
                "note": host.note,
                "online": found.is_some(),
                "error": look.error,
                "version": found.map_or("", |found| &found.version),
                "newer": if order == Some(Order::Greater) { latest } else { "" },
                "current": order.is_some_and(Order::is_le),
                "checked": age,
                "count": found.map_or(0, |found| found.models.len()),
                "size": human_size(size),
                "insecure": host.address.starts_with("http://") && !is_local(&host.address),
                "loaded": loaded.collect::<Vec<_>>(),
            })
        });
        cards.collect()
    }

    /// The rows of the models: one for each model in each store.
    pub fn models(&self) -> Value {
        let mut cards = Vec::new();
        let mut done: Vec<&str> = Vec::new();
        for host in &self.config.hosts {
            let key = host.store_key();
            if done.contains(&key) {
                continue;
            }
            done.push(key);
            let members: Vec<_> = self
                .config
                .hosts
                .iter()
                .filter(|host| host.store_key() == key)
                .filter_map(|host| Some((host, self.looks.get(&host.address)?.found.as_ref()?)))
                .collect();
            let mut names = BTreeMap::new();
            for (_, found) in &members {
                for model in &found.models {
                    names.entry(model.name.to_lowercase()).or_insert(model);
                }
            }
            let writer = members.iter().find(|(host, _)| !host.read_only);
            for model in names.into_values() {
                let places =
                    members.iter().filter(|(_, f)| f.models.iter().any(|m| m.name == model.name));
                let places = places.map(|(host, found)| {
                    json!({
                        "name": host.name,
                        "address": host.address,
                        "running": found.loaded.iter().any(|loaded| loaded.name == model.name),
                        "busy": self.jobs.iter().any(|job| {
                            job.kind != Kind::Store
                                && job.stage == Stage::Running
                                && (&job.address, &job.model) == (&host.address, &model.name)
                        }),
                    })
                });
                let levels = members.iter().find_map(|(_, found)| {
                    self.levels.get(&(found.version.clone(), model.digest.clone()))?.as_ref()
                });
                // A model without a tag does not occur; Ollama adds `latest`.
                let (title, version) = model.name.rsplit_once(':').unwrap_or((&model.name, ""));
                cards.push(json!({
                    "name": model.name,
                    "title": title,
                    "version": version,
                    "digest": model.digest,
                    "parameters": model.details.parameter_size,
                    "quantisation": model.details.quantization_level,
                    "capabilities": model.capabilities,
                    "thinking": levels,
                    "bytes": model.size,
                    "size": human_size(model.size),
                    "modified": model.modified_at,
                    "update": match self.latest.get(&model.name) {
                        None => "",
                        Some(Latest::Digest(latest)) if *latest == model.digest => "current",
                        Some(Latest::Digest(_)) => "new",
                        Some(Latest::Absent) => "local",
                        Some(Latest::Unknown) => "failed",
                    },
                    "writer": writer.map_or("", |(host, _)| &host.address),
                    "hosts": places.collect::<Vec<_>>(),
                }));
            }
        }
        cards.sort_by_key(|card| card["name"].as_str().unwrap_or_default().to_lowercase());
        cards.into()
    }

    /// The jobs worth showing, newest first.
    pub fn jobs(&self) -> Value {
        let jobs = self.jobs.iter().rev().map(|job| {
            json!({
                "id": job.id,
                "title": job.title,
                "host": self.name(&job.address),
                "message": job.message,
                "active": matches!(job.stage, Stage::Waiting | Stage::Running),
                "failed": job.stage == Stage::Failed,
                "canCancel": job.kind == Kind::Store,
                "progress": if job.total > 0 { json!(job.completed as f64 / job.total as f64) } else { Value::Null },
            })
        });
        jobs.collect()
    }

    /// Adds a job. Returns its number, and the flag that stops it.
    pub fn add(
        &mut self,
        kind: Kind,
        title: String,
        model: &str,
        address: &str,
    ) -> (i32, Arc<AtomicBool>) {
        self.last_job += 1;
        let stop = Arc::new(AtomicBool::new(false));
        self.jobs.push(Job {
            id: self.last_job,
            kind,
            title,
            model: model.to_owned(),
            address: address.to_owned(),
            stage: if kind == Kind::Store { Stage::Waiting } else { Stage::Running },
            message: String::new(),
            completed: 0,
            total: 0,
            stop: Arc::clone(&stop),
        });
        (self.last_job, stop)
    }

    /// Whether the same job is already at work.
    pub fn at_work(&self, kind: Kind, model: &str, address: &str) -> bool {
        self.jobs.iter().any(|job| {
            job.kind == kind
                && job.stage == Stage::Running
                && job.model == model
                && job.address == address
        })
    }

    /// Takes in how far a job has come.
    pub fn progress(&mut self, id: i32, progress: Progress) {
        let Some(job) = self.job(id) else { return };
        if matches!(job.stage, Stage::Waiting | Stage::Running) {
            job.stage = Stage::Running;
            job.completed = progress.completed;
            job.total = progress.total;
            job.message = if progress.total > 0 {
                let (completed, total) =
                    (human_size(progress.completed), human_size(progress.total));
                format!("{} ({completed} of {total})", progress.status)
            } else {
                progress.status
            };
        }
    }

    /// Takes in how a job ended. Running and stopping a model needs no word when it worked.
    pub fn finish(&mut self, id: i32, result: Result<String, Error>) {
        let Some(job) = self.job(id) else { return };
        (job.stage, job.message) = match result {
            Ok(message) => (Stage::Done, message),
            Err(Error::Cancelled) => (Stage::Cancelled, "cancelled".into()),
            Err(error) => (Stage::Failed, error.to_string()),
        };
        job.total = 0;
        self.jobs.retain(|job| job.kind == Kind::Store || job.stage != Stage::Done);
    }

    /// Asks a job to stop. One that still waits is stopped at once.
    pub fn cancel(&mut self, id: i32) {
        let Some(job) = self.job(id) else { return };
        job.stop.store(true, Ordering::Relaxed);
        match job.stage {
            Stage::Waiting => {
                job.stage = Stage::Cancelled;
                job.message = "cancelled".into();
            }
            Stage::Running => job.message = "cancelling".into(),
            _ => {}
        }
    }

    /// Forgets the jobs that have ended.
    pub fn clear(&mut self) {
        self.jobs.retain(|job| matches!(job.stage, Stage::Waiting | Stage::Running));
    }

    fn job(&mut self, id: i32) -> Option<&mut Job> {
        self.jobs.iter_mut().find(|job| job.id == id)
    }
}

/// The meters, each with a fraction and a text. What could not be read has neither.
pub fn meters(reading: &Reading) -> Value {
    let load = |percent: Option<u64>| match percent {
        Some(percent) => json!({ "value": percent as f64 / 100.0, "text": format!("{percent} %") }),
        None => Value::Null,
    };
    let memory = |memory: Option<(u64, u64)>| match memory {
        Some((used, total)) if total > 0 => json!({
            "value": used as f64 / total as f64,
            "text": format!("{} of {}", human_memory(used), human_memory(total)),
        }),
        _ => Value::Null,
    };
    json!({
        "cpu": load(reading.cpu),
        "ram": memory(reading.ram),
        "gpu": load(reading.gpu),
        "vram": memory(reading.vram),
    })
}

/// A model's name from what people paste: a command, or the address of a page.
pub fn clean_name(text: &str) -> String {
    let mut name = text.trim();
    for command in ["ollama pull ", "ollama run "] {
        name = name.strip_prefix(command).unwrap_or(name).trim();
    }
    let name = name.strip_prefix("https://").unwrap_or(name).trim_end_matches('/');
    for (site, prefix) in [
        ("huggingface.co/", "hf.co/"),
        ("ollama.com/library/", ""),
        ("ollama.com/", ""),
        ("registry.ollama.ai/library/", ""),
    ] {
        if let Some(rest) = name.strip_prefix(site) {
            return format!("{prefix}{rest}");
        }
    }
    name.to_owned()
}

/// The map of a host's models: a row for each that shares its weights, a summary, and what removing
/// each model gives back.
pub fn family_map(map: &Map) -> Value {
    let all = || map.families.iter().flatten().chain(&map.alone);
    let rows = map.families.iter().flatten().map(|member| {
        json!({
            "name": member.name,
            "depth": member.depth,
            "recorded": member.recorded,
            "size": human_size(member.size),
            "adds": match member.adds {
                Some(0) => "almost nothing".into(),
                Some(bytes) => human_size(bytes),
                None => "not known".into(),
            },
        })
    });
    let missing = match map.unread.len() {
        0 => String::new(),
        1 => format!("{} could not be read.", map.unread[0]),
        many => format!("{many} models could not be read."),
    };
    let removing = all().map(|member| {
        let others = match member.sharers {
            0 => String::new(),
            1 => " 1 other model uses files of it.".into(),
            many => format!(" {many} other models use files of it."),
        };
        let frees = match member.frees {
            Some(0) => "This frees almost nothing.".into(),
            Some(bytes) => format!("This frees {}.", human_size(bytes)),
            None => "How much space this frees is not known.".into(),
        };
        // A model that could not be read may use the same files.
        let doubt = if map.unread.is_empty() || member.frees == Some(0) {
            String::new()
        } else {
            format!(" It may be less: {missing}")
        };
        (member.name.clone(), format!("{frees}{others}{doubt}").into())
    });

    let listed: u64 = all().map(|member| member.size).sum();
    let known = all().map(|member| member.adds).sum::<Option<u64>>();
    let mut summary = vec![match known {
        Some(bytes) => format!(
            "{} on disk. The listed sizes add up to {}, because they count shared files again for each model.",
            human_size(bytes),
            human_size(listed)
        ),
        None => "Some sizes cannot be told apart.".into(),
    }];
    match map.alone.len() {
        0 => {}
        1 => summary.push("1 model shares its weights with no other.".into()),
        many => summary.push(format!("{many} models share their weights with no other.")),
    }
    if !missing.is_empty() {
        summary.push(missing.clone());
    }
    json!({
        "rows": rows.collect::<Vec<_>>(),
        "summary": summary.join(" "),
        "removing": removing.collect::<serde_json::Map<_, _>>(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use kollamity_core::families::Member;
    use kollamity_core::{Loaded, Model, config::Entry};

    fn entry(address: &str, read_only: bool, store: &str) -> Entry {
        let (name, address, store) = (address.to_uppercase(), address.into(), store.into());
        Entry { name, address, read_only, store, note: String::new() }
    }

    fn found(models: &[&str], loaded: &[&str]) -> Snapshot {
        let model = |name: &&str| {
            serde_json::from_value::<Model>(json!({"name": name, "size": 5, "digest": "d"}))
                .unwrap()
        };
        let load = |name: &&str| {
            serde_json::from_value::<Loaded>(json!({"name": name, "size": 9, "size_vram": 4}))
                .unwrap()
        };
        Snapshot {
            version: "1".into(),
            models: models.iter().map(model).collect(),
            loaded: loaded.iter().map(load).collect(),
        }
    }

    fn state(hosts: Vec<Entry>) -> State {
        State::new(Config { hosts, ..Config::default() }, None)
    }

    #[test]
    fn a_shared_store_shows_each_model_once() {
        let mut state =
            state(vec![entry("cpu", true, "s"), entry("gpu", false, "s"), entry("box", false, "")]);
        state.answer("cpu", Ok(found(&["a", "b"], &["a"])));
        state.answer("gpu", Ok(found(&["a", "b"], &[])));
        state.answer("box", Ok(found(&["a"], &[])));
        let cards = state.models();
        let names: Vec<_> = cards
            .as_array()
            .unwrap()
            .iter()
            .map(|c| (c["name"].as_str().unwrap(), c["writer"].as_str().unwrap()))
            .collect();
        assert_eq!(names, [("a", "gpu"), ("a", "box"), ("b", "gpu")]);
        assert_eq!(cards[0]["hosts"][0]["running"], true);
        assert_eq!(cards[0]["hosts"][1]["running"], false);
    }

    #[test]
    fn without_its_writer_a_store_cannot_be_changed() {
        let mut state = state(vec![entry("cpu", true, "s"), entry("gpu", false, "s")]);
        state.answer("cpu", Ok(found(&["a"], &[])));
        state.answer("gpu", Err(Error::Unreachable("gone".into())));
        assert_eq!(state.models()[0]["writer"], "");
        assert_eq!(state.hosts()[1]["online"], false);
        assert!(state.hosts()[1]["error"].as_str().unwrap().contains("gone"));
    }

    #[test]
    fn a_waiting_job_is_cancelled_at_once_and_stays_so() {
        let mut state = state(vec![entry("box", false, "")]);
        let (id, stop) = state.add(Kind::Store, "Pull a".into(), "a", "box");
        state.cancel(id);
        assert!(stop.load(Ordering::Relaxed));
        state.progress(id, Progress { status: "x".into(), completed: 0, total: 0 });
        assert_eq!(state.jobs()[0]["active"], false);
        state.clear();
        assert_eq!(state.jobs(), json!([]));
    }

    #[test]
    fn a_model_that_runs_leaves_no_job_but_a_failure_does() {
        let mut state = state(vec![entry("box", false, "")]);
        let (id, _) = state.add(Kind::Run, "Run a".into(), "a", "box");
        assert!(state.at_work(Kind::Run, "a", "box"));
        state.finish(id, Ok(String::new()));
        assert_eq!(state.jobs(), json!([]));
        let (id, _) = state.add(Kind::Run, "Run a".into(), "a", "box");
        state.finish(id, Err(Error::Host("no memory".into())));
        assert_eq!(state.jobs()[0]["message"], "no memory");
    }

    #[test]
    fn a_model_is_new_until_it_has_been_pulled() {
        let mut state = state(vec![entry("box", false, "")]);
        state.answer("box", Ok(found(&["a:1", "b:1", "c:1"], &[])));
        assert_eq!(state.start_check(), ["a:1", "b:1", "c:1"]);
        assert_eq!(state.models()[0]["update"], "");
        state.checked("a:1".into(), Latest::Digest("other".into()));
        state.checked("b:1".into(), Latest::Digest("d".into()));
        state.checked("c:1".into(), Latest::Absent);
        let now = |state: &State| {
            let rows = state.models();
            let rows = rows.as_array().unwrap().iter();
            rows.map(|row| row["update"].as_str().unwrap().to_owned()).collect::<Vec<_>>()
        };
        assert_eq!(now(&state), ["new", "current", "local"]);
        assert_eq!(state.outdated(), 1);
        let mut pulled = found(&["a:1", "b:1", "c:1"], &[]);
        pulled.models[0].digest = "other".into();
        state.answer("box", Ok(pulled));
        assert_eq!(now(&state)[0], "current");
    }

    #[test]
    fn a_card_says_whether_its_ollama_is_the_latest() {
        let mut state = state(vec![entry("box", false, "")]);
        state.answer("box", Ok(found(&[], &[])));
        let now = updates::now();
        let card = |state: &State| {
            let card = &state.hosts()[0];
            (card["newer"].clone(), card["current"].clone(), card["checked"].clone())
        };
        assert_eq!(card(&state), (json!(""), json!(false), json!("")), "not known yet");
        state.ollama_is("2".into(), now);
        assert_eq!(card(&state), (json!("2"), json!(false), json!("")));
        state.ollama_is("1".into(), now);
        assert_eq!(card(&state), (json!(""), json!(true), json!("")));
        // A try without an answer leaves the last one, which grows old.
        state.ollama_is("1".into(), now - 3 * 24 * 60 * 60);
        state.ask_ollama(now);
        assert_eq!(card(&state), (json!(""), json!(true), json!("3 days ago")));
    }

    #[test]
    fn ollama_is_looked_up_unasked_only_when_that_is_switched_on() {
        let mut state = state(vec![]);
        let now = updates::now();
        assert!(!state.due(now));
        state.config.daily_check = true;
        assert!(state.due(now));
        state.ask_ollama(now);
        assert!(!state.due(now));
    }

    #[test]
    fn a_model_is_asked_once_how_much_it_can_think() {
        let mut state = state(vec![entry("cpu", true, "s"), entry("gpu", false, "s")]);
        let thinking = |digest: &str| {
            let mut found = found(&["a", "b"], &[]);
            found.models[0].capabilities = vec!["thinking".into()];
            found.models[0].digest = digest.into();
            found
        };
        state.answer("cpu", Ok(thinking("1")));
        let asked = state.unknown_levels("cpu");
        assert_eq!(asked.iter().map(|(name, _)| name.as_str()).collect::<Vec<_>>(), ["a"]);
        assert_eq!(state.models()[0]["thinking"], Value::Null);
        // The other host has the same model, and the question is on its way.
        state.answer("gpu", Ok(thinking("1")));
        assert!(state.unknown_levels("gpu").is_empty());
        // It could not be asked.
        state.learned(asked[0].1.clone(), None);
        let asked = state.unknown_levels("gpu");
        assert_eq!(asked.len(), 1);
        let levels = Levels {
            levels: vec!["off".into(), "on".into()],
            default: "on".into(),
            from_template: true,
        };
        state.learned(asked[0].1.clone(), Some(levels));
        assert!(state.unknown_levels("cpu").is_empty());
        assert_eq!(
            state.models()[0]["thinking"],
            json!({"levels": ["off", "on"], "default": "on", "from_template": true})
        );
        assert_eq!(state.models()[1]["thinking"], Value::Null);
        // A new version of the model may differ.
        state.answer("gpu", Ok(thinking("2")));
        assert_eq!(state.unknown_levels("gpu").len(), 1);
    }

    #[test]
    fn pasted_names_are_cleaned() {
        for (given, want) in [
            (" qwen3:8b ", "qwen3:8b"),
            ("ollama run qwen3:8b", "qwen3:8b"),
            ("https://ollama.com/library/qwen3", "qwen3"),
            ("https://huggingface.co/user/Repo-GGUF/", "hf.co/user/Repo-GGUF"),
            ("ollama pull hf.co/user/Repo:Q4_K_M", "hf.co/user/Repo:Q4_K_M"),
        ] {
            assert_eq!(clean_name(given), want);
        }
    }

    #[test]
    fn the_map_says_what_is_not_certain() {
        let member = |name: &str, frees| Member {
            name: name.into(),
            size: 2_000_000_000,
            adds: frees,
            frees,
            sharers: 0,
            depth: 0,
            recorded: false,
        };
        let alone = vec![member("a:latest", Some(2_000_000_000)), member("b:latest", None)];
        let map = family_map(&Map { families: Vec::new(), alone, unread: vec!["c:latest".into()] });
        assert_eq!(
            map["removing"]["a:latest"],
            "This frees 2.0 GB. It may be less: c:latest could not be read."
        );
        assert!(map["removing"]["b:latest"].as_str().unwrap().contains("not known"));
        assert!(map["summary"].as_str().unwrap().contains("cannot be told apart"));
    }
}
