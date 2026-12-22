//! What the window shows of one host. The requests run on their own thread.
#![allow(unsafe_code)] // Qt is C++: the bridge needs it.

use core::pin::Pin;
use cxx_qt::{CxxQtType, Threading};
use cxx_qt_lib::{QGuiApplication, QQuickStyle, QString};
use kollamity_core::{Error, Host, Snapshot, human_size};

#[cxx_qt::bridge]
mod ffi {
    unsafe extern "C++" {
        include!("cxx-qt-lib/qstring.h");
        type QString = cxx_qt_lib::QString;
    }

    #[auto_cxx_name]
    unsafe extern "RustQt" {
        #[qobject]
        #[qml_element]
        #[qproperty(QString, host)]
        #[qproperty(QString, version)]
        #[qproperty(QString, error)]
        #[qproperty(QString, models)]
        #[qproperty(QString, picture)]
        #[qproperty(bool, busy)]
        type HostView = super::HostViewRust;

        /// Asks the host for its models. The answer arrives in the properties.
        #[qinvokable]
        fn refresh(self: Pin<&mut HostView>);
    }

    impl cxx_qt::Threading for HostView {}
}

/// Behind [`ffi::HostView`].
pub struct HostViewRust {
    host: QString,
    version: QString,
    error: QString,
    /// The rows as JSON, which QML turns into the list's model.
    models: QString,
    picture: QString,
    busy: bool,
    /// Counts the requests, so that a late answer to an old one is dropped.
    request: u64,
}

impl Default for HostViewRust {
    fn default() -> Self {
        let options = crate::OPTIONS.get();
        Self {
            host: options.map_or_else(QString::default, |o| QString::from(&o.host)),
            version: QString::default(),
            error: QString::default(),
            models: QString::from("[]"),
            picture: options.map_or_else(QString::default, |o| QString::from(&o.picture)),
            busy: false,
            request: 0,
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

impl ffi::HostView {
    fn refresh(mut self: Pin<&mut Self>) {
        let request = self.rust().request + 1;
        self.as_mut().rust_mut().request = request;
        // Nothing from the last host may stay on screen under the new one's name.
        self.as_mut().set_version(QString::default());
        self.as_mut().set_models(QString::from("[]"));
        self.as_mut().set_error(QString::default());
        self.as_mut().set_busy(true);

        let address = self.host().to_string();
        let thread = self.qt_thread();
        std::thread::spawn(move || {
            let found = Host::new(&address).and_then(|host| host.snapshot());
            // Fails only if the window has gone.
            let _ = thread.queue(move |view| view.show(request, found));
        });
    }

    fn show(mut self: Pin<&mut Self>, request: u64, found: Result<Snapshot, Error>) {
        if self.rust().request != request {
            return;
        }
        match found {
            Ok(found) => {
                self.as_mut().set_version(QString::from(&found.version));
                self.as_mut().set_models(QString::from(&rows(&found)));
            }
            Err(error) => self.as_mut().set_error(QString::from(&error.to_string())),
        }
        self.set_busy(false);
    }
}

fn rows(found: &Snapshot) -> String {
    let rows = found.models.iter().map(|model| {
        serde_json::json!({
            "name": model.name,
            "parameters": model.details.parameter_size,
            "quantisation": model.details.quantization_level,
            "size": human_size(model.size),
            "modified": model.modified_at.split('T').next().unwrap_or_default(),
        })
    });
    serde_json::Value::from_iter(rows).to_string()
}
