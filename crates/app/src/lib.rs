//! The Kollamity window.

mod manager;
mod state;

use cxx_qt_lib::{QQmlApplicationEngine, QString, QUrl};
use cxx_qt_lib_extras::QApplication;
use std::{env, ffi::OsString, process::ExitCode, sync::OnceLock};

const WINDOW: &str = "qrc:/qt/qml/net/lemche/kollamity/qml/Main.qml";
const USAGE: &str = "usage: kollamity [--host <address>] [--picture <file.png>]";

/// What the command line asked for.
#[derive(Debug)]
struct Options {
    /// Show this host instead of the saved ones, and save nothing.
    host: Option<String>,
    /// For the tests: save a picture of the window here, then close.
    picture: String,
}

static OPTIONS: OnceLock<Options> = OnceLock::new();

impl Options {
    fn read(mut args: impl Iterator<Item = String>) -> Result<Self, String> {
        let mut options = Self { host: None, picture: String::new() };
        while let Some(arg) = args.next() {
            let mut value = || args.next().ok_or_else(|| format!("{arg} needs a value\n{USAGE}"));
            match arg.as_str() {
                "--host" => {
                    let host = value()?;
                    let host = kollamity_core::host::normalise(&host).map_err(|e| e.to_string())?;
                    options.host = Some(host);
                }
                "--picture" => options.picture = value()?,
                _ => return Err(format!("unknown argument {arg:?}\n{USAGE}")),
            }
        }
        Ok(options)
    }
}

/// Opens the window and waits until it is closed.
pub fn run() -> ExitCode {
    run_window(env::args_os().skip(1), WINDOW)
}

/// Opens the window in this QML file. For the tests, which put a script around the real one.
pub fn run_window(args: impl Iterator<Item = OsString>, window: &str) -> ExitCode {
    let options = args
        .map(|arg| arg.into_string().map_err(|arg| format!("not UTF-8: {arg:?}")))
        .collect::<Result<Vec<_>, _>>()
        .and_then(|args| Options::read(args.into_iter()));
    match options {
        Ok(options) => OPTIONS.set(options).expect("run is called once"),
        Err(e) => {
            eprintln!("kollamity: {e}");
            return ExitCode::FAILURE;
        }
    }
    // KDE's style draws with widgets, so it needs a QApplication.
    let mut app = QApplication::new();
    manager::desktop(&QString::from("net.lemche.kollamity"));
    if let Some(app) = app.as_mut() {
        app.set_application_name(&QString::from("kollamity"));
    }
    manager::window_icon();
    let mut engine = QQmlApplicationEngine::new();
    if let Some(mut engine) = engine.as_mut() {
        engine
            .as_mut()
            .on_object_creation_failed(|_, _| {
                eprintln!("kollamity: cannot open the window");
                std::process::exit(1);
            })
            .release();
        engine.load(&QUrl::from(window));
    }
    match app.as_mut().map(|app| app.exec()) {
        Some(0) => ExitCode::SUCCESS,
        _ => ExitCode::FAILURE,
    }
}
