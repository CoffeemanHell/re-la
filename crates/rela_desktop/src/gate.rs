//! What no theme may touch: the login form and the permission to update. Their windows (qml/Gate.qml) run in a QML
//! engine of their own, and `Gate` is a property of that engine's context alone: it is not a QML type, so `import Rela`
//! does not give it to a theme. A theme can only ask for a window (App.openLogin, App.openUpdates).
use crate::hub::{GATE_QT, player};
use crate::qtgui::{app_engine, ffi as qt};
use core::pin::Pin;
use cxx_qt::{CxxQtType, Threading};
use cxx_qt_lib::{QQmlApplicationEngine, QString, QUrl};
use rela_core::player::PlayerSnapshot;
use serde_json::Value;

#[cxx_qt::bridge]
pub mod ffi {
    unsafe extern "C++" {
        include!("cxx-qt-lib/qstring.h");
        type QString = cxx_qt_lib::QString;
    }

    extern "RustQt" {
        #[qobject]
        #[qproperty(bool, online, READ, NOTIFY = changed)]
        #[qproperty(bool, signed_in, cxx_name = "signedIn", READ, NOTIFY = changed)] // has a token; may still be connecting
        #[qproperty(bool, connecting, READ, NOTIFY = changed)]
        #[qproperty(bool, login_failed, cxx_name = "loginFailed", READ, NOTIFY = changed)] // status says why
        #[qproperty(QString, status, READ, NOTIFY = changed)]
        #[qproperty(QString, url, READ, CONSTANT)] // the last login's, to start the form with
        #[qproperty(QString, user, READ, CONSTANT)]
        #[qproperty(bool, auto_update, cxx_name = "autoUpdate", READ, WRITE = set_auto_update, NOTIFY = changed)]
        type Gate = super::GateRust;
    }

    unsafe extern "RustQt" {
        #[qsignal]
        fn changed(self: Pin<&mut Gate>);
        /// A theme asked for a window.
        #[qsignal]
        #[cxx_name = "loginRequested"]
        fn login_requested(self: Pin<&mut Gate>);
        #[qsignal]
        #[cxx_name = "updatesRequested"]
        fn updates_requested(self: Pin<&mut Gate>);

        #[qinvokable]
        fn login(self: &Gate, server: &QString, user: &QString, password: &QString);
        /// Also gives up a login under way.
        #[qinvokable]
        fn logout(self: &Gate);
        #[cxx_name = "setAutoUpdate"]
        fn set_auto_update(self: Pin<&mut Gate>, on: bool);
    }

    impl cxx_qt::Threading for Gate {}
    impl cxx_qt::Initialize for Gate {}

    #[namespace = "rust::cxxqtlib1"]
    unsafe extern "C++" {
        include!("cxx-qt-lib/common.h");
        #[cxx_name = "make_unique"]
        fn make_gate() -> UniquePtr<Gate>;
    }
}

#[derive(Default)]
pub struct GateRust {
    online: bool,
    signed_in: bool,
    connecting: bool,
    login_failed: bool,
    status: QString,
    url: QString,
    user: QString,
    auto_update: bool,
}

/// The part of a snapshot the windows show.
pub(crate) struct State {
    online: bool,
    signed_in: bool,
    connecting: bool,
    login_failed: bool,
    status: String,
    auto_update: bool,
}

impl From<&PlayerSnapshot> for State {
    fn from(s: &PlayerSnapshot) -> Self {
        State {
            online: s.online,
            signed_in: s.signed_in,
            connecting: s.connecting,
            login_failed: s.login_failed,
            status: s.status.clone(),
            auto_update: s.options.get("autoUpdate").and_then(Value::as_bool).unwrap_or_default(),
        }
    }
}

impl cxx_qt::Initialize for ffi::Gate {
    fn initialize(mut self: Pin<&mut Self>) {
        *GATE_QT.lock().unwrap() = Some(self.qt_thread());
        {
            let saved = |k: &str| QString::from(player().settings().get_string(k).as_str());
            let mut r = self.as_mut().rust_mut();
            r.url = saved("url");
            r.user = saved("user");
        }
        if let Some(s) = player().snapshot() {
            self.apply(State::from(&s)); // Gate.qml decides at its start whether to show the form
        }
    }
}

impl ffi::Gate {
    pub(crate) fn apply(mut self: Pin<&mut Self>, s: State) {
        {
            let mut r = self.as_mut().rust_mut();
            r.online = s.online;
            r.signed_in = s.signed_in;
            r.connecting = s.connecting;
            r.login_failed = s.login_failed;
            r.status = QString::from(s.status.as_str());
            r.auto_update = s.auto_update;
        }
        self.changed();
    }
    fn login(&self, server: &QString, user: &QString, password: &QString) {
        let (s, u, p) = (server.to_string(), user.to_string(), password.to_string());
        player().call(move |c| c.login(&s, &u, &p));
    }
    fn logout(&self) {
        player().call(|c| c.logout());
    }
    fn set_auto_update(self: Pin<&mut Self>, on: bool) {
        player().call(move |c| c.set_option("autoUpdate", on.into()));
    }
}

/// The two windows; keep it until the app ends. The engine goes before the Gate its context points to (field order).
pub struct Windows {
    _engine: cxx::UniquePtr<QQmlApplicationEngine>,
    _gate: cxx::UniquePtr<ffi::Gate>,
}

/// After the theme's engine: the form opens over the theme's window, and the translations are in place.
pub fn open() -> Windows {
    let gate = ffi::make_gate();
    let mut engine = QQmlApplicationEngine::new();
    let object = gate.as_mut_ptr().cast::<qt::QObject>(); // QObject is its base
    if let Some(mut e) = engine.as_mut() {
        let context = app_engine(e.as_mut()).root_context();
        // SAFETY: the engine's own context, alive as long as it is, never moved; the Gate outlives the engine (Windows)
        unsafe { Pin::new_unchecked(&mut *context).set_context_property(&QString::from("gate"), object) };
        e.as_mut().on_object_creation_failed(|_, _| std::process::exit(1)).release(); // no login: nothing to go on with
        e.as_mut().load(&QUrl::from("qrc:/gate/Gate.qml"));
    }
    Windows { _engine: engine, _gate: gate }
}
