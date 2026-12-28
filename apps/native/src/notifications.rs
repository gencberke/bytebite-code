//! One observer of the same committed stream as Desktop. The serial worker
//! owns native calls; focus and removal invalidate queued work immediately.
#[cfg(all(target_os = "linux", any(test, not(feature = "acceptance"))))]
#[cfg_attr(test, allow(dead_code))]
mod linux;
#[cfg(all(target_os = "macos", not(any(test, feature = "acceptance"))))]
mod macos;
mod observe;
#[cfg(all(target_os = "windows", not(any(test, feature = "acceptance"))))]
mod windows;

use crate::connection::Model;
use async_channel::{Receiver, Sender};
use bytebite_code_contracts::{EngineEvent, EngineUpdate, SettingsSnapshot};
use serde::Serialize;
use serde_json::Value;
use std::{
    cell::{Cell, RefCell},
    collections::HashMap,
    rc::Rc,
    sync::{Arc, Weak},
};

#[cfg(all(
    any(target_os = "macos", target_os = "windows"),
    not(any(test, feature = "acceptance"))
))]
const IDENTIFIER: &str = "dev.bytebite.code.native";
pub(crate) const KEY: &str = "notifications";

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Options {
    pub enabled: bool,
    pub work_completes: bool,
    pub input_needed: bool,
}

impl Options {
    pub fn read(settings: &SettingsSnapshot) -> Self {
        let value = settings
            .settings
            .iter()
            .find(|s| s.key == KEY)
            .map(|s| &s.value)
            .unwrap_or(&Value::Null);
        Self::from_value(value)
    }

    fn from_value(value: &Value) -> Self {
        Self {
            enabled: value["enabled"].as_bool().unwrap_or(false),
            work_completes: value["workCompletes"].as_bool().unwrap_or(true),
            input_needed: value["inputNeeded"].as_bool().unwrap_or(true),
        }
    }

    fn allows(self, kind: Kind) -> bool {
        self.enabled
            && match kind {
                Kind::Approval | Kind::Question => self.input_needed,
                _ => self.work_completes,
            }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Permission {
    #[cfg_attr(any(test, feature = "acceptance"), allow(dead_code))]
    NotDetermined,
    Authorized,
    Denied,
    Unavailable,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    Completion,
    Failure,
    UsageLimit,
    Approval,
    Question,
}

impl Kind {
    fn title(self) -> &'static str {
        match self {
            Self::Completion => "Session completed",
            Self::Failure => "Session failed",
            Self::UsageLimit => "Usage limit reached",
            Self::Approval => "Approval needed",
            Self::Question => "Input needed",
        }
    }
}

#[cfg_attr(any(test, feature = "acceptance"), allow(dead_code))]
struct Notification {
    session_id: String,
    kind: Kind,
    title: &'static str,
    body: String,
}

#[cfg(any(all(target_os = "linux", test), not(any(test, feature = "acceptance"))))]
trait NotificationSink: Send + Sync {
    fn permission(&self) -> Permission;
    fn request_permission(&self) -> Permission;
    fn show(&self, notification: &Notification) -> Result<(), String>;
    fn remove(&self, session_ids: &[String]);
    fn remove_all(&self);
    fn set_badge(&self, count: usize);
}

#[cfg_attr(any(test, feature = "acceptance"), allow(dead_code))]
enum Work {
    Permission {
        enable: bool,
        reply: Sender<Permission>,
    },
    Show(Notification, Weak<()>),
    Clear,
    Stop(Sender<()>),
    Remove(String),
}

#[cfg(any(all(target_os = "linux", test), not(any(test, feature = "acceptance"))))]
#[derive(Default)]
struct Shown(std::collections::HashSet<String>);

#[cfg(any(all(target_os = "linux", test), not(any(test, feature = "acceptance"))))]
impl Shown {
    fn process(&mut self, sink: &dyn NotificationSink, work: Work) {
        match work {
            Work::Permission { enable, reply } => {
                let mut permission = sink.permission();
                if enable && permission == Permission::NotDetermined {
                    permission = sink.request_permission();
                }
                let _ = reply.try_send(permission);
                return;
            }
            Work::Show(notification, valid) => {
                if valid.strong_count() == 0 || sink.permission() != Permission::Authorized {
                    return;
                }
                // A foreground transition may have arrived during the OS read.
                if valid.strong_count() == 0 {
                    return;
                }
                if sink.show(&notification).is_err() {
                    return;
                }
                if valid.strong_count() == 0 {
                    sink.remove(std::slice::from_ref(&notification.session_id));
                    self.0.remove(&notification.session_id);
                } else {
                    self.0.insert(notification.session_id);
                }
            }
            Work::Stop(done) => {
                if !cfg!(target_os = "macos") {
                    sink.remove_all();
                    sink.set_badge(0);
                }
                let _ = done.try_send(());
                return;
            }
            Work::Clear => {
                sink.remove_all();
                self.0.clear();
            }
            Work::Remove(id) => {
                sink.remove(std::slice::from_ref(&id));
                self.0.remove(&id);
            }
        }
        sink.set_badge(self.0.len());
    }
}

struct State {
    observer: RefCell<Option<observe::Observer>>,
    foreground: Cell<bool>,
    disabling: Cell<bool>,
    previous_run: Cell<bool>,
    #[cfg(all(target_os = "linux", not(any(test, feature = "acceptance"))))]
    linux_start: RefCell<Option<(Sender<String>, Receiver<Work>)>>,
    live: RefCell<HashMap<String, Arc<()>>>,
    worker: Sender<Work>,
    #[cfg(all(windows, not(any(test, feature = "acceptance"))))]
    badges: Receiver<usize>,
}

#[derive(Clone)]
pub struct Notifications(Rc<State>);
impl gpui::Global for Notifications {}

/// Call after creating the native application and before entering its event loop.
pub fn prepare_activation() {
    #[cfg(all(target_os = "macos", not(any(test, feature = "acceptance"))))]
    let _ = macos::activation();
}

impl Notifications {
    pub fn new(foreground: bool) -> (Self, Receiver<String>) {
        #[cfg(any(not(target_os = "macos"), test, feature = "acceptance"))]
        let (click, clicks) = async_channel::unbounded::<String>();
        let (worker, jobs) = async_channel::unbounded::<Work>();
        #[cfg(all(windows, not(any(test, feature = "acceptance"))))]
        let (badge, badges) = async_channel::unbounded();
        #[cfg(all(target_os = "macos", not(any(test, feature = "acceptance"))))]
        let (sink, clicks) = match macos::activation() {
            Some(clicks) => (Some(macos::Center), clicks),
            None => (None, async_channel::unbounded().1),
        };
        #[cfg(all(windows, not(any(test, feature = "acceptance"))))]
        let sink = Some(windows::Center::start(click, badge));
        #[cfg(all(
            any(target_os = "macos", windows),
            not(any(test, feature = "acceptance"))
        ))]
        if let Some(center) = sink {
            let _ = std::thread::Builder::new()
                .name("Notifications".into())
                .spawn(move || {
                    let mut shown = Shown::default();
                    while let Ok(job) = jobs.recv_blocking() {
                        shown.process(&center, job);
                    }
                });
        }
        #[cfg(any(test, feature = "acceptance"))]
        drop((click, jobs));
        let this = Self(Rc::new(State {
            observer: RefCell::default(),
            disabling: Cell::new(false),
            previous_run: Cell::new(!cfg!(target_os = "linux")),
            #[cfg(all(target_os = "linux", not(any(test, feature = "acceptance"))))]
            linux_start: RefCell::new(Some((click, jobs))),
            foreground: Cell::new(foreground),
            live: RefCell::default(),
            worker,
            #[cfg(all(windows, not(any(test, feature = "acceptance"))))]
            badges,
        }));
        // Linux only has transient notifications and no persisted history.
        if foreground {
            this.clear();
        }
        (this, clicks)
    }

    fn send(&self, work: Work) {
        #[cfg(all(target_os = "linux", not(any(test, feature = "acceptance"))))]
        if let Some((click, jobs)) = self.0.linux_start.take() {
            let _ = std::thread::Builder::new()
                .name("Notifications".into())
                .spawn(move || linux::run(click, jobs));
        }
        let _ = self.0.worker.try_send(work);
    }

    pub fn connected(&self, model: &Model) {
        if self.0.observer.borrow().is_some() {
            self.clear();
        }
        self.0
            .observer
            .replace(Some(observe::Observer::snapshot(&model.snapshot.sessions)));
    }

    pub fn disconnected(&self) {
        self.0.observer.take();
        self.clear();
    }

    pub fn foreground(&self, active: bool) {
        if !self.0.foreground.replace(active) && active {
            self.clear();
        }
    }

    pub(crate) fn pending_disable(&self, disabling: bool) {
        self.0.disabling.set(disabling);
        if disabling {
            self.clear();
        }
    }

    pub fn clear(&self) {
        let mut live = self.0.live.borrow_mut();
        if self.0.previous_run.replace(false) || !live.is_empty() {
            live.clear();
            self.send(Work::Clear);
        }
    }

    /// Let GPUI drain outstanding removals within its own quit deadline.
    pub fn shutdown(&self) -> impl std::future::Future<Output = ()> + 'static + use<> {
        self.0.observer.take();
        self.0.live.borrow_mut().clear();
        let (done, finished) = async_channel::bounded(1);
        #[cfg(all(target_os = "linux", not(any(test, feature = "acceptance"))))]
        self.0.linux_start.take();
        self.send(Work::Stop(done));
        self.0.worker.close();
        async move {
            let _ = finished.recv().await;
        }
    }

    pub(crate) async fn permission(&self, enable: bool) -> Permission {
        let (reply, result) = async_channel::bounded(1);
        self.send(Work::Permission { enable, reply });
        result.recv().await.unwrap_or(Permission::Unavailable)
    }

    pub fn event(&self, event: &EngineEvent, settings: &SettingsSnapshot) {
        match &event.update {
            EngineUpdate::SessionRemoved { session_id }
            | EngineUpdate::SessionArchived { session_id } => {
                if self.0.live.borrow_mut().remove(session_id).is_some() {
                    self.send(Work::Remove(session_id.clone()));
                }
            }
            EngineUpdate::SettingRemoved { key }
                if key == KEY && event.sequence > settings.sequence =>
            {
                self.clear()
            }
            EngineUpdate::SettingChanged { setting }
                if setting.key == KEY
                    && event.sequence > settings.sequence
                    && !Options::from_value(&setting.value).enabled =>
            {
                self.clear()
            }
            _ => {}
        }
        let Some(note) = self
            .0
            .observer
            .borrow_mut()
            .as_mut()
            .and_then(|observer| observer.event(&event.update))
        else {
            return;
        };
        if self.0.foreground.get()
            || self.0.disabling.get()
            || !Options::read(settings).allows(note.kind)
            || self.0.worker.is_closed()
        {
            return;
        }
        let token = Arc::new(());
        self.0
            .live
            .borrow_mut()
            .insert(note.session_id.clone(), token.clone());
        self.send(Work::Show(note, Arc::downgrade(&token)));
    }

    #[cfg(windows)]
    pub fn bind_taskbar<T: 'static>(&self, _window: &gpui::Window, _cx: &mut gpui::Context<T>) {
        #[cfg(not(any(test, feature = "acceptance")))]
        {
            let badges = self.0.badges.clone();
            _cx.spawn_in(_window, async move |view, cx| {
                while let Ok(count) = badges.recv().await {
                    if view
                        .update_in(cx, |_, window, _| windows::taskbar_count(window, count))
                        .is_err()
                    {
                        break;
                    }
                }
            })
            .detach();
        }
    }
}

#[cfg(test)]
mod tests;
