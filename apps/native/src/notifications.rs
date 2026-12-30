//! One observer of the same committed stream as Desktop. The serial worker
//! owns native calls; focus and removal invalidate queued work immediately.
#[cfg(all(target_os = "linux", any(test, not(feature = "acceptance"))))]
#[cfg_attr(test, allow(dead_code))]
mod linux;
#[cfg(all(target_os = "macos", not(any(test, feature = "acceptance"))))]
mod macos;
mod observe;
#[cfg(any(test, feature = "acceptance"))]
mod recording;
#[cfg(all(target_os = "windows", not(any(test, feature = "acceptance"))))]
mod windows;

use crate::connection::Model;
use async_channel::{Receiver, Sender};
use bytebite_code_contracts::{EngineEvent, EngineUpdate, SessionSummary, SettingsSnapshot};
use serde::Serialize;
use serde_json::Value;
use std::{
    cell::{Cell, RefCell},
    collections::HashMap,
    rc::Rc,
    sync::{
        Arc, Weak,
        atomic::{AtomicBool, Ordering},
    },
};

#[cfg(all(
    any(target_os = "macos", target_os = "windows"),
    not(any(test, feature = "acceptance"))
))]
const IDENTIFIER: &str = "dev.bytebite.code.native";
pub(crate) use crate::connection::NOTIFICATION_SETTING_KEY as KEY;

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

struct Notification {
    session_id: String,
    source: String,
    kind: Kind,
    title: &'static str,
    body: String,
}

trait NotificationSink: Send + Sync {
    fn permission(&self) -> Permission;
    fn request_permission(&self) -> Permission;
    fn show(&self, notification: &Notification) -> Result<(), String>;
    fn remove(&self, session_ids: &[String]);
    fn remove_all(&self);
    fn set_badge(&self, count: usize);
}

enum Work {
    Permission {
        enable: bool,
        reply: Sender<Permission>,
    },
    Show(Notification, Weak<AtomicBool>),
    Clear,
    Stop(Sender<()>),
    Remove(String),
}

#[derive(Default)]
struct Shown(HashMap<String, Weak<AtomicBool>>);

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
                if let Some(delivered) = valid.upgrade() {
                    delivered.store(true, Ordering::Release);
                    self.0.insert(notification.session_id, valid);
                } else {
                    sink.remove(std::slice::from_ref(&notification.session_id));
                    self.0.remove(&notification.session_id);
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
                // A replacement may have failed. Only remove an alert
                // whose own source or target has actually gone away.
                if self.0.get(&id).is_none_or(|key| key.strong_count() != 0) {
                    return;
                }
                sink.remove(std::slice::from_ref(&id));
                self.0.remove(&id);
            }
        }
        sink.set_badge(self.0.len());
    }
}

// OS replacement and clicks use the target. A child can disappear while
// its parent still exists, so retain the actual source as well.
struct Live {
    source: String,
    kind: Kind,
    valid: Arc<AtomicBool>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum SaveFailure {
    Rejected,
    Unconfirmed,
}

pub(crate) const UNCONFIRMED: &str = "Could not confirm your notification choices. Some alerts may be paused until you save again or reconnect.";

// The ordered admission lane bounds unacknowledged writes. During a long
// subscription gap only the newest accepted choice needs to survive.
#[derive(Default)]
struct Edits {
    feedback: Option<SaveFailure>,
    submitted: Vec<(String, Options)>,
    accepted: Option<(u32, Options)>,
    // A missing outcome cannot authorize an alert. Keep only the affected
    // restrictions until a fresh snapshot or the next confirmed full save.
    unconfirmed: Option<(Option<u32>, Options)>,
}

impl Edits {
    fn latest(&self) -> Option<Options> {
        self.submitted
            .last()
            .map(|(_, value)| *value)
            .or_else(|| self.accepted.map(|(_, value)| value))
    }

    // Pending edits may suppress a category immediately. Enabling one
    // must never bypass an earlier restriction that is still in flight.
    fn allows(&self, kind: Kind) -> bool {
        self.unconfirmed.is_none_or(|(_, value)| value.allows(kind))
            && self.accepted.is_none_or(|(_, value)| value.allows(kind))
            && self.submitted.iter().all(|(_, value)| value.allows(kind))
    }

    fn observed(&mut self, sequence: u32) -> bool {
        let mut changed = false;
        if matches!(self.unconfirmed, Some((Some(end),_)) if sequence >= end) {
            self.unconfirmed = None;
            changed = true;
            if self.feedback == Some(SaveFailure::Unconfirmed) {
                self.feedback = None;
            }
        }
        if self
            .accepted
            .is_some_and(|(through, _)| sequence >= through)
        {
            self.accepted = None;
            changed = true;
        }
        changed
    }
}

struct State {
    observer: RefCell<Option<observe::Observer>>,
    epoch: RefCell<Option<String>>,
    connected: Cell<bool>,
    foreground: Cell<bool>,
    edits: RefCell<Edits>,
    previous_run: Cell<bool>,
    #[cfg(all(target_os = "linux", not(any(test, feature = "acceptance"))))]
    linux_start: RefCell<Option<(Sender<String>, Receiver<Work>)>>,
    live: RefCell<HashMap<String, Vec<Live>>>,
    #[cfg(test)]
    recording: recording::Center,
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
        #[cfg(any(test, feature = "acceptance"))]
        let recording = recording::Center::new(click);
        #[cfg(any(test, feature = "acceptance"))]
        let sink = Some(recording.clone());
        #[cfg(any(test, feature = "acceptance", target_os = "macos", windows))]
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
        let this = Self(Rc::new(State {
            observer: RefCell::default(),
            epoch: RefCell::default(),
            connected: Cell::new(false),
            #[cfg(test)]
            recording,
            edits: RefCell::default(),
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
        self.snapshot(
            &model.snapshot.epoch,
            &model.snapshot.sessions,
            &model.settings,
        );
    }

    fn snapshot(&self, epoch: &str, sessions: &[SessionSummary], settings: &SettingsSnapshot) {
        let mut observer = observe::Observer::snapshot(sessions);
        let previous = self.0.epoch.replace(Some(epoch.to_owned()));
        if previous.as_deref() == Some(epoch)
            && let Some(old) = self.0.observer.take()
        {
            observer.resume(old);
        }
        if previous.as_deref() != Some(epoch) {
            self.0.edits.take();
        } else {
            let mut edits = self.0.edits.borrow_mut();
            edits.observed(settings.sequence);
            edits.unconfirmed = None;
            if edits.feedback == Some(SaveFailure::Unconfirmed) {
                edits.feedback = None;
            }
        }
        let options = Options::read(settings);
        if previous.is_some_and(|old| old != epoch) || !options.enabled {
            self.clear();
        } else {
            self.retain(|target, live| {
                let request = matches!(live.kind, Kind::Approval | Kind::Question);
                options.allows(live.kind) && observer.target(&live.source, request) == Some(target)
            });
        }
        self.0.observer.replace(Some(observer));
        self.0.connected.set(true);
    }

    pub fn disconnected(&self) {
        self.0.connected.set(false);
    }

    fn retain(&self, keep: impl Fn(&str, &Live) -> bool) {
        self.0.live.borrow_mut().retain(|target, entries| {
            let before = entries.len();
            entries.retain(|live| Arc::weak_count(&live.valid) != 0 && keep(target, live));
            if before != entries.len() {
                self.send(Work::Remove(target.clone()));
            }
            !entries.is_empty()
        });
    }

    pub fn foreground(&self, active: bool) {
        if !self.0.foreground.replace(active) && active {
            self.clear();
        }
    }

    pub(crate) fn epoch(&self) -> Option<String> {
        self.0.epoch.borrow().clone()
    }

    pub(crate) fn pending_options(&self) -> Option<Options> {
        self.0.edits.borrow().latest()
    }

    pub(crate) fn unconfirmed(&self) -> bool {
        self.0.edits.borrow().unconfirmed.is_some()
    }

    pub(crate) fn submitted(&self, token: String, options: Options) {
        {
            let mut edits = self.0.edits.borrow_mut();
            edits.feedback = None;
            edits.submitted.push((token, options));
        }
        if options.enabled {
            self.retain(|_, live| options.allows(live.kind));
        } else {
            self.clear();
        }
    }

    // An earlier accepted save still supplies the next edit if its successor
    // is rejected before the setting arrives. A replaced epoch owns no token.
    pub(crate) fn receipt(
        &self,
        token: &str,
        accepted: Option<bool>,
        waiting: Option<u32>,
    ) -> bool {
        let mut edits = self.0.edits.borrow_mut();
        let Some(index) = edits.submitted.iter().position(|(id, _)| id == token) else {
            return false;
        };
        let (_, options) = edits.submitted.remove(index);
        match accepted {
            Some(true) => {
                edits.accepted = waiting.map(|through| (through, options));
                edits.unconfirmed = edits
                    .unconfirmed
                    .and_then(|(_, restrictions)| waiting.map(|end| (Some(end), restrictions)));
            }
            Some(false) => {}
            None => {
                let mut quiet = options;
                if let Some((_, older)) = edits.unconfirmed {
                    quiet.enabled &= older.enabled;
                    quiet.work_completes &= older.work_completes;
                    quiet.input_needed &= older.input_needed;
                }
                edits.unconfirmed = Some((None, quiet));
            }
        }
        // Full saves share one FIFO. A newer pending choice owns feedback,
        // but an uncertain opt-out above must still suppress alerts.
        if edits.submitted.is_empty() && accepted != Some(true) {
            edits.feedback = Some(if edits.unconfirmed.is_some() {
                SaveFailure::Unconfirmed
            } else {
                SaveFailure::Rejected
            });
        }
        true
    }

    pub fn save_feedback(&self) -> Option<&'static str> {
        self.0.edits.borrow().feedback.map(|failure| match failure {
            SaveFailure::Rejected => {
                "Notifications could not be saved. Your last saved choice is still in use."
            }
            SaveFailure::Unconfirmed => UNCONFIRMED,
        })
    }

    pub fn dismiss_save_feedback(&self) {
        // Acknowledging a warning never authorizes delivery.
        self.0.edits.borrow_mut().feedback = None;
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

    /// A text event can complete an earlier edit even with Settings hidden.
    /// Return whether a view of the notification options needs refreshing.
    pub fn event(&self, event: &EngineEvent, settings: &SettingsSnapshot) -> bool {
        if !self.0.connected.get() {
            return false;
        }
        let changed = self.0.edits.borrow_mut().observed(event.sequence);
        self.observe_event(event, settings);
        changed
    }

    fn observe_event(&self, event: &EngineEvent, settings: &SettingsSnapshot) {
        match &event.update {
            EngineUpdate::SessionRemoved { session_id }
            | EngineUpdate::SessionArchived { session_id } => {
                self.retain(|target, live| target != session_id && &live.source != session_id);
            }
            EngineUpdate::SessionChanged { session } if session.archive.is_some() => {
                self.retain(|target, live| target != session.id && live.source != session.id);
            }
            EngineUpdate::SettingRemoved { key }
                if key == KEY && event.sequence > settings.sequence =>
            {
                self.clear()
            }
            EngineUpdate::SettingChanged { setting }
                if setting.key == KEY && event.sequence > settings.sequence =>
            {
                let options = Options::from_value(&setting.value);
                if options.enabled {
                    self.retain(|_, live| options.allows(live.kind));
                } else {
                    self.clear();
                }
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
            || !self.0.edits.borrow().allows(note.kind)
            || !Options::read(settings).allows(note.kind)
            || self.0.worker.is_closed()
        {
            return;
        }
        let live = Live {
            source: note.source.clone(),
            kind: note.kind,
            valid: Arc::new(AtomicBool::new(false)),
        };
        let token = Arc::downgrade(&live.valid);
        // Keep the last successful delivery while its replacement waits
        // for permission. Superseded queued work loses its ticket at once.
        let mut active = self.0.live.borrow_mut();
        let entries = active.entry(note.session_id.clone()).or_default();
        entries.retain(|old| old.valid.load(Ordering::Acquire) && Arc::weak_count(&old.valid) != 0);
        entries.push(live);
        self.send(Work::Show(note, token));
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
