//! The bridge between the window and the state. Every request runs on a thread of its own, and its
//! answer comes back to Qt's thread. Lists cross the bridge as JSON.
#![allow(unsafe_code)] // Qt is C++: the bridge needs it.

use crate::state::{Kind, Latest, State, clean_name, family_map, meters};
use core::pin::Pin;
use cxx_qt::{CxxQtType, Threading};
use cxx_qt_lib::{QGuiApplication, QQuickStyle, QString, QUrl};
use kollamity_core::{
    Error, Host,
    config::{Config, Entry},
    families,
    host::{self, Levels, Progress},
    hub,
    meters::Meters,
    modelfile::Recipe,
    updates::{self, Release, Sites},
};
use serde_json::{Value, json};
use std::{
    collections::HashMap,
    fs,
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex, PoisonError,
        atomic::{AtomicBool, AtomicUsize, Ordering},
    },
    thread,
    time::{Duration, Instant},
};

#[cxx_qt::bridge]
mod ffi {
    unsafe extern "C++" {
        include!("cxx-qt-lib/qstring.h");
        type QString = cxx_qt_lib::QString;
        include!("cxx-qt-lib/qurl.h");
        type QUrl = cxx_qt_lib::QUrl;
        include!("cxx-qt-lib/qguiapplication.h");
        // Not the one of cxx-qt-lib, which leaves out the icon.
        #[cxx_name = "QGuiApplication"]
        type IconApplication;
        include!(<QtGui/QIcon>);
        type QIcon;
        #[rust_name = "is_null"]
        fn isNull(self: &QIcon) -> bool;
        #[Self = "IconApplication"]
        #[rust_name = "set_window_icon"]
        fn setWindowIcon(icon: &QIcon);
    }

    #[namespace = "rust::cxxqtlib1"]
    unsafe extern "C++" {
        include!("cxx-qt-lib/common.h");
        #[rust_name = "icon_from"]
        fn make_unique(file: &QString) -> UniquePtr<QIcon>;
    }

    #[auto_cxx_name]
    unsafe extern "RustQt" {
        #[qobject]
        #[qml_element]
        #[qproperty(QString, hosts)]
        #[qproperty(QString, models)]
        #[qproperty(QString, jobs)]
        #[qproperty(QString, meters)]
        #[qproperty(QString, results)]
        #[qproperty(QString, details)]
        #[qproperty(QString, families)]
        #[qproperty(QString, problem)]
        #[qproperty(bool, checking)]
        #[qproperty(QString, check_result)]
        #[qproperty(bool, daily)]
        #[qproperty(QString, picture)]
        #[qproperty(bool, settled)]
        type Manager = super::ManagerRust;

        /// Asks every host how it is, unless it still owes an answer.
        #[qinvokable]
        fn poll(self: Pin<&mut Manager>);

        /// Saves a host: the one that was at `old`, or a new one. Returns what is wrong.
        #[qinvokable]
        fn save_host(self: Pin<&mut Manager>, old: &QString, entry: &QString) -> QString;

        /// Takes a host off the list. Nothing changes on the host.
        #[qinvokable]
        fn forget_host(self: Pin<&mut Manager>, address: &QString) -> QString;

        /// Loads a model.
        #[qinvokable]
        fn run_model(self: Pin<&mut Manager>, address: &QString, model: &QString);

        /// Unloads a model.
        #[qinvokable]
        fn stop_model(self: Pin<&mut Manager>, address: &QString, model: &QString);

        /// Pulls a model to each of these hosts, a JSON list. Returns what is wrong.
        #[qinvokable]
        fn pull(self: Pin<&mut Manager>, addresses: &QString, model: &QString) -> QString;

        /// Copies a model on a host. Returns what is wrong.
        #[qinvokable]
        fn copy(
            self: Pin<&mut Manager>,
            address: &QString,
            from: &QString,
            to: &QString,
        ) -> QString;

        /// Deletes a model from a host's disk. Returns what is wrong.
        #[qinvokable]
        fn remove(self: Pin<&mut Manager>, address: &QString, model: &QString) -> QString;

        /// Builds a model on each of these hosts. Returns what is wrong.
        #[qinvokable]
        fn build(
            self: Pin<&mut Manager>,
            addresses: &QString,
            name: &QString,
            recipe: &QString,
        ) -> QString;

        /// Reads a Modelfile: `{"recipe": …}` or `{"error": …}`.
        #[qinvokable]
        fn read_modelfile(self: &Manager, file: &QUrl) -> QString;

        /// Writes a Modelfile. Returns what is wrong.
        #[qinvokable]
        fn write_modelfile(self: &Manager, recipe: &QString, file: &QUrl) -> QString;

        /// The path of a file that a dialog chose.
        #[qinvokable]
        fn path_of(self: &Manager, file: &QUrl) -> QString;

        /// Searches Hugging Face. The answer arrives in `results`.
        #[qinvokable]
        fn search(self: Pin<&mut Manager>, text: &QString);

        /// Looks up what a repository offers. The answer arrives in `results`.
        #[qinvokable]
        fn look_up(self: Pin<&mut Manager>, id: &QString);

        /// Looks for newer versions of every model and of Ollama. Fetches none of them.
        #[qinvokable]
        fn check_updates(self: Pin<&mut Manager>);

        /// Switches the daily look for a newer Ollama on or off, and saves that.
        #[qinvokable]
        fn check_daily(self: Pin<&mut Manager>, on: bool);

        /// Asks for everything about a model. The answer arrives in `details`.
        #[qinvokable]
        fn describe(self: Pin<&mut Manager>, address: &QString, model: &QString);

        /// Works out which models of a host use the same weights. The answer arrives in `families`.
        #[qinvokable]
        fn map_models(self: Pin<&mut Manager>, address: &QString);

        /// Stops a job.
        #[qinvokable]
        fn cancel(self: Pin<&mut Manager>, job: i32);

        /// Forgets the jobs that have ended.
        #[qinvokable]
        fn clear_jobs(self: Pin<&mut Manager>);
    }

    impl cxx_qt::Threading for Manager {}
}

const HUB: usize = 0;
const MODEL: usize = 1;
const FAMILIES: usize = 2;

type Queue = Arc<Mutex<()>>;

/// Behind [`ffi::Manager`].
pub struct ManagerRust {
    hosts: QString,
    models: QString,
    jobs: QString,
    meters: QString,
    results: QString,
    details: QString,
    families: QString,
    problem: QString,
    checking: bool,
    check_result: QString,
    /// Look for a newer Ollama once a day, without being asked.
    daily: bool,
    picture: QString,
    /// Every host has answered, or failed to, at least once. For the tests.
    settled: bool,
    state: State,
    gauge: Meters,
    /// One for each host: pulls and builds take turns.
    queues: HashMap<String, Queue>,
    /// Counts the questions about Hugging Face, models and their families, so that a late answer to an old
    /// one is dropped.
    questions: [u64; 3],
}

impl Default for ManagerRust {
    fn default() -> Self {
        let options = crate::OPTIONS.get();
        let mut problem = String::new();
        let state = if let Some(address) = options.and_then(|options| options.host.clone()) {
            let host = Entry { name: address.clone(), address, ..Entry::default() };
            State::new(Config { hosts: vec![host], ..Config::default() }, None)
        } else {
            let path = Config::path();
            match Config::load(&path) {
                Ok(config) => {
                    let mut state = State::new(config, Some(path));
                    let path = Release::path();
                    state.ollama = Release::load(&path);
                    state.ollama_path = Some(path);
                    state
                }
                Err(error) => {
                    // Saving would replace a file that a small correction may repair.
                    problem = format!("{error}. Changes are not saved until this is corrected.");
                    State::new(Config::default(), None)
                }
            }
        };
        let idle = json!({ "busy": false, "error": "", "found": null, "tags": {} });
        Self {
            hosts: text(&state.hosts()),
            models: QString::from("[]"),
            jobs: QString::from("[]"),
            meters: text(&meters(&Default::default())),
            results: text(&idle),
            details: QString::from("{}"),
            families: QString::from("{}"),
            problem: QString::from(&problem),
            checking: false,
            check_result: QString::default(),
            daily: state.config.daily_check,
            picture: options.map_or_else(QString::default, |o| QString::from(&o.picture)),
            settled: false,
            state,
            gauge: Meters::default(),
            queues: HashMap::new(),
            questions: [0; 3],
        }
    }
}

/// Names the desktop file and takes KDE's style, unless another was asked for.
pub fn desktop(file: &QString) {
    QGuiApplication::set_desktop_file_name(file);
    if std::env::var_os("QT_QUICK_CONTROLS_STYLE").is_none() {
        QQuickStyle::set_style(&QString::from("org.kde.desktop"));
    }
}

/// Gives the window its icon. The desktop shows the one of the installed menu entry, if there is one;
/// this is for when there is none, as when the program runs from its source.
pub fn window_icon() {
    let icon = ffi::icon_from(&QString::from(":/qt/qml/net/lemche/kollamity/qml/logo.png"));
    if icon.as_ref().is_none_or(ffi::QIcon::is_null) {
        eprintln!("kollamity: the window's icon is missing");
    }
    ffi::IconApplication::set_window_icon(&icon);
}

fn text(value: &Value) -> QString {
    QString::from(&value.to_string())
}

fn complaint(result: Result<(), Error>) -> QString {
    result.err().map_or_else(QString::default, |error| QString::from(&error.to_string()))
}

fn list(json: &QString) -> Vec<String> {
    serde_json::from_str(&json.to_string()).unwrap_or_default()
}

fn answer_error(what: serde_json::Error) -> Error {
    Error::Answer(what.to_string())
}

/// The websites, or what stands in for all of them in the tests.
fn sites() -> Sites {
    match std::env::var("KOLLAMITY_TEST_HUB") {
        Ok(site) => Sites { ollama: site.clone(), hugging_face: site.clone(), github: site },
        Err(_) => Sites::default(),
    }
}

/// One agent for all the registry calls in one check, so that its connections are reused.
fn hub_agent() -> kollamity_core::host::SharedAgent {
    host::agent(Some(Duration::from_secs(20)))
}

impl ffi::Manager {
    /// Tells QML what changed, one property at a time and only what differs. QML re-reads a property
    /// it is told about, and rebuilding all three lists on every progress tick is what made the
    /// window rebuild every row five times a second.
    fn show(mut self: Pin<&mut Self>) {
        let (hosts, models, jobs) = {
            let state = &self.rust().state;
            (text(&state.hosts()), text(&state.models()), text(&state.jobs()))
        };
        if self.hosts() != &hosts {
            self.as_mut().set_hosts(hosts);
        }
        if self.models() != &models {
            self.as_mut().set_models(models);
        }
        if self.jobs() != &jobs {
            self.set_jobs(jobs);
        }
    }

    /// Sets only `jobs`: what a progress tick has changed and nothing else.
    fn tell_jobs(self: Pin<&mut Self>) {
        let jobs = text(&self.rust().state.jobs());
        if self.jobs() != &jobs {
            self.set_jobs(jobs);
        }
    }

    fn poll(mut self: Pin<&mut Self>) {
        let reading = self.as_mut().rust_mut().gauge.read();
        self.as_mut().set_meters(text(&meters(&reading)));
        let hosts = self.rust().state.config.hosts.iter().map(|host| host.address.clone());
        for address in hosts.collect::<Vec<_>>() {
            self.as_mut().ask(address);
        }
        let now = updates::now();
        if self.rust().state.due(now) {
            self.look_for_ollama(now);
        }
    }

    /// The daily check: Ollama only, because a registry would hear the names of the models.
    fn look_for_ollama(mut self: Pin<&mut Self>, now: u64) {
        self.as_mut().rust_mut().state.ask_ollama(now);
        let qt = self.qt_thread();
        // One agent for the whole check: a fresh one per call would mean a fresh handshake each time.
        let (sites, agent) = (sites(), hub_agent());
        thread::spawn(move || {
            // Without an answer the card keeps the last one and says how old it is.
            let Ok(latest) = updates::latest_ollama(&sites, &agent) else { return };
            let _ = qt.queue(move |mut manager| {
                manager.as_mut().rust_mut().state.ollama_is(latest, updates::now());
                manager.show();
            });
        });
    }

    fn check_daily(mut self: Pin<&mut Self>, on: bool) {
        let result = self.as_mut().rust_mut().state.change(|config| {
            config.daily_check = on;
            Ok(())
        });
        // Without a path the problem is another one: the file could not be read.
        if self.rust().state.path.is_some() {
            self.as_mut().set_problem(complaint(result));
        }
        let on = self.rust().state.config.daily_check;
        self.as_mut().set_daily(on);
        self.poll();
    }

    fn ask(mut self: Pin<&mut Self>, address: String) {
        if !self.as_mut().rust_mut().state.ask(&address) {
            return;
        }
        let qt = self.qt_thread();
        thread::spawn(move || {
            let found = Host::new(&address).and_then(|host| host.snapshot());
            // Fails only if the window has gone.
            let _ = qt.queue(move |mut manager| {
                manager.as_mut().rust_mut().state.answer(&address, found);
                manager.as_mut().show();
                manager.learn(address);
            });
        });
    }

    /// Asks a host how much its models can think. It tells this for one model at a time only, so each
    /// is asked about once. The questions run on a few threads at once, like [`families::read`].
    fn learn(mut self: Pin<&mut Self>, address: String) {
        let unknown = self.as_mut().rust_mut().state.unknown_levels(&address);
        if unknown.is_empty() {
            self.set_settled(true);
            return;
        }
        let qt = self.qt_thread();
        thread::spawn(move || {
            let host = match Host::new(&address) {
                Ok(host) => host,
                Err(_) => {
                    // The host is gone: nothing to learn.
                    let _ = qt.queue(move |manager| manager.set_settled(true));
                    return;
                }
            };
            let next = AtomicUsize::new(0);
            let found = Mutex::new(Vec::new());
            thread::scope(|scope| {
                for _ in 0..4 {
                    scope.spawn(|| {
                        while let Some((name, key)) =
                            unknown.get(next.fetch_add(1, Ordering::Relaxed))
                        {
                            let levels = match host.describe(name) {
                                Ok(about) => Some(about.levels()),
                                // The host answers, but not about this one: asking again would not help.
                                Err(Error::Status(..) | Error::Answer(_)) => {
                                    Some(Levels::default())
                                }
                                // The host is gone: the rest would fail too.
                                Err(_) => None,
                            };
                            found
                                .lock()
                                .unwrap_or_else(PoisonError::into_inner)
                                .push((key.clone(), levels));
                        }
                    });
                }
            });
            let answers = found.into_inner().unwrap_or_else(PoisonError::into_inner);
            let _ = qt.queue(move |mut manager| {
                for (key, levels) in answers {
                    manager.as_mut().rust_mut().state.learned(key, levels);
                }
                manager.as_mut().show();
                manager.set_settled(true);
            });
        });
    }

    fn save_host(mut self: Pin<&mut Self>, old: &QString, entry: &QString) -> QString {
        let old = old.to_string();
        let result = serde_json::from_str::<Entry>(&entry.to_string())
            .map_err(answer_error)
            .and_then(|entry| {
                self.as_mut().rust_mut().state.change(|config| config.set_host(&old, entry))
            });
        self.as_mut().show();
        self.poll();
        complaint(result)
    }

    fn forget_host(mut self: Pin<&mut Self>, address: &QString) -> QString {
        let address = address.to_string();
        let result = self.as_mut().rust_mut().state.change(|config| {
            config.hosts.retain(|host| host.address != address);
            Ok(())
        });
        self.show();
        complaint(result)
    }

    /// Starts a job on a thread of its own and asks the host how it is when the job ends.
    fn start(
        mut self: Pin<&mut Self>,
        kind: Kind,
        title: String,
        model: &str,
        address: String,
        work: impl FnOnce(&Host, &AtomicBool, &mut dyn FnMut(Progress)) -> Result<String, Error>
        + Send
        + 'static,
    ) {
        if kind != Kind::Store && self.rust().state.at_work(kind, model, &address) {
            return;
        }
        let queue = (kind == Kind::Store).then(|| {
            Arc::clone(self.as_mut().rust_mut().queues.entry(address.clone()).or_default())
        });
        let (id, stop) = self.as_mut().rust_mut().state.add(kind, title, model, &address);
        self.as_mut().show();
        let qt = self.qt_thread();
        thread::spawn(move || {
            let turn = queue.as_ref().map(|q| q.lock().unwrap_or_else(PoisonError::into_inner));
            let mut last: Option<(Instant, String)> = None;
            let mut tell = |progress: Progress| {
                // A pull reports many times a second; the eye needs fewer.
                let soon = |(at, status): &(Instant, String)| {
                    *status == progress.status && at.elapsed() < Duration::from_millis(200)
                };
                if last.as_ref().is_some_and(soon) {
                    return;
                }
                last = Some((Instant::now(), progress.status.clone()));
                let _ = qt.queue(move |mut manager| {
                    manager.as_mut().rust_mut().state.progress(id, progress);
                    manager.tell_jobs();
                });
            };
            let result = if stop.load(Ordering::Relaxed) {
                Err(Error::Cancelled)
            } else {
                tell(Progress { status: "starting".into(), completed: 0, total: 0 });
                Host::new(&address).and_then(|host| work(&host, &stop, &mut tell))
            };
            drop(turn);
            let _ = qt.queue(move |mut manager| {
                manager.as_mut().rust_mut().state.finish(id, result);
                manager.as_mut().show();
                manager.ask(address);
            });
        });
    }

    fn run_model(self: Pin<&mut Self>, address: &QString, model: &QString) {
        let name = model.to_string();
        self.start(
            Kind::Run,
            format!("Run {name}"),
            &name.clone(),
            address.to_string(),
            move |host, _, _| host.load(&name).map(|()| String::new()),
        );
    }

    fn stop_model(self: Pin<&mut Self>, address: &QString, model: &QString) {
        let name = model.to_string();
        self.start(
            Kind::Stop,
            format!("Stop {name}"),
            &name.clone(),
            address.to_string(),
            move |host, _, _| host.unload(&name).map(|()| String::new()),
        );
    }

    /// Refuses a name that is blocked, no hosts at all and a host that may not change its store.
    fn may_write(&self, addresses: &[String], name: &str) -> Result<(), Error> {
        let state = &self.rust().state;
        state.config.allow(name)?;
        if addresses.is_empty() {
            return Err(Error::Host("choose a host".into()));
        }
        match addresses.iter().find(|address| !state.writable(address)) {
            Some(address) => Err(Error::Host(format!("{} is read-only", state.name(address)))),
            None => Ok(()),
        }
    }

    fn pull(mut self: Pin<&mut Self>, addresses: &QString, model: &QString) -> QString {
        let (addresses, name) = (list(addresses), clean_name(&model.to_string()));
        if let Err(error) = self.may_write(&addresses, &name) {
            return complaint(Err(error));
        }
        for address in addresses {
            let name = name.clone();
            let before = self.rust().state.digest(&address, &name);
            self.as_mut().start(
                Kind::Store,
                format!("Pull {name}"),
                &name.clone(),
                address,
                move |host, stop, tell| {
                    host.pull(&name, stop, tell)?;
                    let models = host.snapshot()?.models;
                    let current = !before.is_empty()
                        && models.iter().any(|model| model.name == name && model.digest == before);
                    Ok(if current { "already current" } else { "pulled" }.into())
                },
            );
        }
        QString::default()
    }

    fn copy(self: Pin<&mut Self>, address: &QString, from: &QString, to: &QString) -> QString {
        let (address, from, to) =
            (address.to_string(), from.to_string(), to.to_string().trim().to_owned());
        if let Err(error) = self.may_write(std::slice::from_ref(&address), &to) {
            return complaint(Err(error));
        }
        // Ollama would replace a model of that name without a word.
        let full = if to.contains(':') { to.clone() } else { format!("{to}:latest") };
        if !self.rust().state.digest(&address, &full).is_empty() {
            return complaint(Err(Error::Host(format!("{full} already exists"))));
        }
        self.start(
            Kind::Store,
            format!("Copy {from} to {to}"),
            &from.clone(),
            address,
            move |host, _, _| host.copy(&from, &to).map(|()| "copied".into()),
        );
        QString::default()
    }

    fn remove(self: Pin<&mut Self>, address: &QString, model: &QString) -> QString {
        let (address, name) = (address.to_string(), model.to_string());
        if !self.rust().state.writable(&address) {
            return complaint(Err(Error::Host("this host is read-only".into())));
        }
        self.start(
            Kind::Store,
            format!("Remove {name}"),
            &name.clone(),
            address,
            move |host, _, _| host.delete(&name).map(|()| "removed".into()),
        );
        QString::default()
    }

    fn build(
        mut self: Pin<&mut Self>,
        addresses: &QString,
        name: &QString,
        recipe: &QString,
    ) -> QString {
        let (addresses, name) = (list(addresses), name.to_string().trim().to_owned());
        let recipe = self.may_write(&addresses, &name).and_then(|()| {
            serde_json::from_str::<Recipe>(&recipe.to_string()).map_err(answer_error)
        });
        let recipe = match recipe {
            Ok(recipe) if recipe.from.trim().is_empty() => {
                return QString::from("a base model or file is needed");
            }
            Ok(recipe) => recipe,
            Err(error) => return complaint(Err(error)),
        };
        for address in addresses {
            let (name, recipe) = (name.clone(), recipe.clone());
            self.as_mut().start(
                Kind::Store,
                format!("Build {name}"),
                &name.clone(),
                address,
                move |host, stop, tell| {
                    host.build(&name, &recipe, stop, tell).map(|()| "built".into())
                },
            );
        }
        QString::default()
    }

    fn read_modelfile(&self, file: &QUrl) -> QString {
        let path = local(file);
        let recipe = fs::read_to_string(&path)
            .map_err(|e| Error::File(format!("{}: {e}", path.display())))
            .and_then(|text| Recipe::parse(&text, path.parent().unwrap_or(Path::new("/"))));
        text(&match recipe {
            Ok(recipe) => json!({ "recipe": recipe }),
            Err(error) => json!({ "error": error.to_string() }),
        })
    }

    fn write_modelfile(&self, recipe: &QString, file: &QUrl) -> QString {
        let path = local(file);
        let recipe = serde_json::from_str::<Recipe>(&recipe.to_string()).map_err(answer_error);
        complaint(recipe.and_then(|recipe| {
            fs::write(&path, recipe.write())
                .map_err(|e| Error::File(format!("{}: {e}", path.display())))
        }))
    }

    fn path_of(&self, file: &QUrl) -> QString {
        QString::from(&*local(file).to_string_lossy())
    }

    /// Asks something on another thread and shows the answer, unless a newer question came.
    fn wonder<T: Send + 'static>(
        mut self: Pin<&mut Self>,
        about: usize,
        question: impl FnOnce() -> T + Send + 'static,
        show: impl FnOnce(Pin<&mut Self>, T) + Send + 'static,
    ) {
        let number = self.rust().questions[about] + 1;
        self.as_mut().rust_mut().questions[about] = number;
        let qt = self.qt_thread();
        thread::spawn(move || {
            let answer = question();
            let _ = qt.queue(move |manager| {
                if manager.rust().questions[about] == number {
                    show(manager, answer);
                }
            });
        });
    }

    fn search(mut self: Pin<&mut Self>, words: &QString) {
        let words = words.to_string().trim().to_owned();
        if words.is_empty() {
            return;
        }
        self.as_mut()
            .set_results(text(&json!({ "busy": true, "error": "", "found": [], "tags": {} })));
        self.wonder(
            HUB,
            move || hub::search(&sites().hugging_face, &words),
            |manager, answer| {
                let (found, error) = match answer {
                    Ok(found) => (found, String::new()),
                    Err(error) => (Vec::new(), error.to_string()),
                };
                let found = found.iter().map(|found| {
                    json!({ "id": found.id, "pull": found.pull_name(), "downloads": found.downloads, "likes": found.likes })
                });
                let found: Value = found.collect();
                manager.set_results(text(&json!({ "busy": false, "error": error, "found": found, "tags": {} })));
            },
        );
    }

    fn look_up(self: Pin<&mut Self>, id: &QString) {
        let id = id.to_string();
        let asked = id.clone();
        self.wonder(
            HUB,
            move || hub::quantisations(&sites().hugging_face, &asked),
            move |manager, answer| {
                let mut results: Value =
                    serde_json::from_str(&manager.results().to_string()).unwrap_or_default();
                match answer {
                    Ok(tags) => results["tags"][id] = json!(tags),
                    Err(error) => results["error"] = json!(error.to_string()),
                }
                manager.set_results(text(&results));
            },
        );
    }

    fn check_updates(mut self: Pin<&mut Self>) {
        if self.rust().checking {
            return;
        }
        self.as_mut().set_checking(true);
        self.as_mut().set_check_result(QString::from("Checking…"));
        self.as_mut().rust_mut().state.ask_ollama(updates::now());
        let names = self.as_mut().rust_mut().state.start_check();
        self.as_mut().show();
        let qt = self.qt_thread();
        thread::spawn(move || {
            // One agent for all of it: the four workers share its connections.
            let (sites, agent) = (sites(), hub_agent());
            let (ollama, failed) = thread::scope(|scope| {
                let ollama = scope.spawn(|| updates::latest_ollama(&sites, &agent));
                // A few at a time, to be gentle with the registries.
                let next = AtomicUsize::new(0);
                let failed = AtomicUsize::new(0);
                thread::scope(|scope| {
                    for _ in 0..4 {
                        let qt = qt.clone();
                        let (names, next, failed, sites, agent) =
                            (&names, &next, &failed, &sites, &agent);
                        scope.spawn(move || {
                            while let Some(name) = names.get(next.fetch_add(1, Ordering::Relaxed)) {
                                let latest = match updates::latest_digest(sites, name, agent) {
                                    Ok(Some(digest)) => Latest::Digest(digest),
                                    Ok(None) => Latest::Absent,
                                    Err(_) => {
                                        failed.fetch_add(1, Ordering::Relaxed);
                                        Latest::Unknown
                                    }
                                };
                                let name = name.clone();
                                let _ = qt.queue(move |mut manager| {
                                    manager.as_mut().rust_mut().state.checked(name, latest);
                                });
                            }
                        });
                    }
                });
                let ollama = ollama.join().unwrap_or(Err(Error::Cancelled));
                (ollama, failed.into_inner())
            });
            let _ = qt.queue(move |mut manager| {
                let mut said = Vec::new();
                match ollama {
                    Ok(latest) => {
                        manager.as_mut().rust_mut().state.ollama_is(latest, updates::now());
                    }
                    Err(error) => said.push(format!("Ollama's releases: {error}")),
                }
                said.insert(
                    0,
                    match manager.rust().state.outdated() {
                        0 => "No newer models found".to_owned(),
                        1 => "1 model has a newer version".to_owned(),
                        many => format!("{many} models have a newer version"),
                    },
                );
                if failed > 0 {
                    said.push(format!("{failed} could not be checked"));
                }
                manager.as_mut().show();
                manager.as_mut().set_check_result(QString::from(&said.join(" · ")));
                manager.set_checking(false);
            });
        });
    }

    fn describe(mut self: Pin<&mut Self>, address: &QString, model: &QString) {
        let (address, name) = (address.to_string(), model.to_string());
        self.as_mut().set_details(text(&json!({ "name": name, "busy": true })));
        self.wonder(
            MODEL,
            {
                let name = name.clone();
                move || Host::new(&address).and_then(|host| host.describe(&name))
            },
            move |manager, answer| {
                manager.set_details(text(&match answer {
                    Ok(found) => json!({
                        "name": name,
                        "capabilities": found.capabilities.join(", "),
                        "thinks": found.capabilities.iter().any(|what| what == "thinking"),
                        "thinking": found.levels(),
                        "parameters": found.parameters,
                        "system": found.system,
                        "modelfile": found.modelfile,
                    }),
                    Err(error) => json!({ "name": name, "error": error.to_string() }),
                }));
            },
        );
    }

    fn map_models(mut self: Pin<&mut Self>, address: &QString) {
        let address = address.to_string();
        self.as_mut().set_families(text(&json!({ "busy": true })));
        self.wonder(
            FAMILIES,
            move || Host::new(&address).and_then(|host| families::read(&host)),
            |manager, answer| {
                manager.set_families(text(&match answer {
                    Ok(map) => family_map(&map),
                    Err(error) => json!({ "error": error.to_string() }),
                }));
            },
        );
    }

    fn cancel(mut self: Pin<&mut Self>, job: i32) {
        self.as_mut().rust_mut().state.cancel(job);
        self.show();
    }

    fn clear_jobs(mut self: Pin<&mut Self>) {
        self.as_mut().rust_mut().state.clear();
        self.show();
    }
}

fn local(file: &QUrl) -> PathBuf {
    file.to_local_file().map_or_else(PathBuf::new, |path| PathBuf::from(path.to_string()))
}
