//! Native Session notifications (notifications spec, GEN-41). The window decides what deserves a
//! notification; the host owns the system permission, delivery, removal, the Dock badge, clicks and
//! the moment the app comes forward. Delivery goes through a sink: macOS's notification center only
//! from an installed app bundle, Windows toasts only from an installed app, a recording sink in
//! acceptance builds, and otherwise none, which reports notifications as unavailable in this build.

use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Mutex;
use tauri::{AppHandle, Emitter, Manager};

/// Reports a clicked notification's Session to the window.
#[cfg_attr(
    not(any(target_os = "macos", windows)),
    allow(dead_code, reason = "only the macOS and Windows sinks report clicks")
)]
const CLICKED_EVENT: &str = "notification-clicked";
/// Reports that the app came to the foreground, so the window reads the permission again.
const FOREGROUND_EVENT: &str = "app-foreground";
const MAIN_WINDOW: &str = "main";

/// The system permission as macOS reports it, or unavailable where this build cannot deliver.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) enum Permission {
    NotDetermined,
    Authorized,
    Denied,
    Unavailable,
}

/// One notification: the Session it opens, its kind, a fixed kind title and the Session title.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Notification {
    pub session_id: String,
    pub kind: String,
    pub title: String,
    pub body: String,
}

/// What a delivery request did.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) enum Delivery {
    Shown,
    /// The app is in front: nothing is shown.
    Foreground,
    /// macOS does not allow notifications, or this build cannot show them.
    NotAllowed,
    /// The Session's notification, or every one, was removed while it was being shown.
    Removed,
}

/// Where notifications go. Calls may block (a permission dialog waits for the user), so the host
/// makes them off the main thread and off the async runtime's workers.
pub(crate) trait NotificationSink: Send + Sync {
    fn permission(&self) -> Permission;
    fn request_permission(&self) -> Permission;
    fn show(&self, notification: &Notification) -> Result<(), String>;
    fn remove(&self, session_ids: &[String]);
    /// Removes every notification of the app, including ones an earlier run left.
    fn remove_all(&self);
    fn set_badge(&self, count: usize);
}

/// The sink of a build that cannot deliver, such as an unbundled development binary: macOS's
/// notification center needs an installed app bundle and must never be called from anything else.
struct Unavailable;

impl NotificationSink for Unavailable {
    fn permission(&self) -> Permission {
        Permission::Unavailable
    }
    fn request_permission(&self) -> Permission {
        Permission::Unavailable
    }
    fn show(&self, _: &Notification) -> Result<(), String> {
        Err("Notifications are unavailable in this build.".into())
    }
    fn remove(&self, _: &[String]) {}
    fn remove_all(&self) {}
    fn set_badge(&self, _: usize) {}
}

/// The notifications currently shown, at most one per Session; the Dock badge counts them.
/// Sink calls never happen under a lock: they may block, and the main thread must never wait.
pub(crate) struct Notifications {
    sink: Box<dyn NotificationSink>,
    shown: Mutex<Shown>,
    /// Orders badge writes, so the last write is the last count.
    badge: Mutex<()>,
    /// A clicked notification's Session until the window takes it, so a click while the window
    /// is still starting is not lost.
    clicked: Mutex<Option<String>>,
}

struct Shown {
    /// The Sessions whose notification macOS shows.
    notifications: BTreeSet<String>,
    /// Counts removals. A delivery notes it before it starts and takes back what it showed when a
    /// removal of its Session, or of every notification, came while it was being shown.
    removals: u64,
    all_removed_at: u64,
    removed_at: BTreeMap<String, u64>,
    /// macOS may show notifications this run does not track: ones an earlier run left, or one
    /// whose request failed here but reached macOS anyway. Until removing every notification has
    /// cleared them, coming forward asks macOS to remove them even when nothing is tracked.
    untracked: bool,
}

impl Default for Shown {
    fn default() -> Self {
        Self {
            notifications: BTreeSet::new(),
            removals: 0,
            all_removed_at: 0,
            removed_at: BTreeMap::new(),
            untracked: true,
        }
    }
}

impl Shown {
    fn removed_since(&self, start: u64, session_id: &str) -> bool {
        self.all_removed_at > start
            || self
                .removed_at
                .get(session_id)
                .is_some_and(|at| *at > start)
    }
}

impl Notifications {
    pub(crate) fn new(sink: Box<dyn NotificationSink>) -> Self {
        Self {
            sink,
            shown: Mutex::default(),
            badge: Mutex::default(),
            clicked: Mutex::default(),
        }
    }

    /// The sink this build uses: recording in acceptance builds, macOS's center from a bundle,
    /// Windows toasts, which report notifications as unavailable unless the app is installed.
    pub(crate) fn for_this_build() -> Self {
        if let Some(sink) = crate::acceptance::notification_sink() {
            return Self::new(sink);
        }
        #[cfg(target_os = "macos")]
        if macos::running_from_bundle() {
            return Self::new(Box::new(macos::Center::start()));
        }
        #[cfg(windows)]
        if let Some(center) = self::windows::Center::start() {
            return Self::new(Box::new(center));
        }
        Self::new(Box::new(Unavailable))
    }

    pub(crate) fn permission(&self) -> Permission {
        self.sink.permission()
    }

    /// Asks macOS once while the permission is not determined; otherwise reports it.
    pub(crate) fn request_permission(&self) -> Permission {
        match self.sink.permission() {
            Permission::NotDetermined => self.sink.request_permission(),
            permission => permission,
        }
    }

    /// Shows a notification in place of the Session's earlier one, unless the app is in front or
    /// macOS does not allow it. The permission and the showing may wait on macOS, so the app may
    /// come forward, or the notification be removed, meanwhile: then what was shown is taken back.
    /// A failed delivery changes nothing else.
    pub(crate) fn deliver(
        &self,
        notification: Notification,
        foreground: impl Fn() -> bool,
    ) -> Result<Delivery, String> {
        let start = self.lock_shown()?.removals;
        if foreground() {
            return Ok(Delivery::Foreground);
        }
        if self.sink.permission() != Permission::Authorized {
            return Ok(Delivery::NotAllowed);
        }
        if let Err(error) = self.sink.show(&notification) {
            if let Ok(mut shown) = self.shown.lock() {
                shown.untracked = true;
            }
            return Err(error);
        }
        let in_front = foreground();
        let session_id = notification.session_id;
        let delivery = {
            let mut shown = self.lock_shown()?;
            if in_front || shown.removed_since(start, &session_id) {
                shown.notifications.remove(&session_id);
                if in_front {
                    Delivery::Foreground
                } else {
                    Delivery::Removed
                }
            } else {
                shown.notifications.insert(session_id.clone());
                Delivery::Shown
            }
        };
        if delivery != Delivery::Shown {
            self.sink.remove(&[session_id]);
        }
        self.show_count();
        Ok(delivery)
    }

    /// Removes one Session's notification, or every one when `session_id` is `None`, including
    /// any left in macOS from an earlier run. The app comes forward on every focus, so removing
    /// every notification asks macOS only while something may be shown.
    pub(crate) fn remove(&self, session_id: Option<&str>) {
        let removed = {
            let Ok(mut shown) = self.shown.lock() else {
                return;
            };
            shown.removals += 1;
            let at = shown.removals;
            match session_id {
                Some(id) => {
                    shown.removed_at.insert(id.to_owned(), at);
                    shown.notifications.remove(id)
                }
                None => {
                    shown.all_removed_at = at;
                    shown.removed_at.clear();
                    let any = !shown.notifications.is_empty() || shown.untracked;
                    shown.notifications.clear();
                    shown.untracked = false;
                    any
                }
            }
        };
        if !removed {
            return;
        }
        match session_id {
            Some(id) => self.sink.remove(&[id.to_owned()]),
            None => self.sink.remove_all(),
        }
        self.show_count();
    }

    /// A clicked notification's Session waits here until the window takes it.
    #[cfg_attr(
        not(any(target_os = "macos", windows)),
        allow(dead_code, reason = "only the macOS and Windows sinks report clicks")
    )]
    fn clicked(&self, session_id: String) {
        if let Ok(mut clicked) = self.clicked.lock() {
            *clicked = Some(session_id);
        }
    }

    fn take_clicked(&self) -> Option<String> {
        self.clicked.lock().ok()?.take()
    }

    fn lock_shown(&self) -> Result<std::sync::MutexGuard<'_, Shown>, String> {
        self.shown
            .lock()
            .map_err(|_| "Notifications are unavailable.".to_owned())
    }

    fn show_count(&self) {
        let Ok(_order) = self.badge.lock() else {
            return;
        };
        let Ok(count) = self.shown.lock().map(|shown| shown.notifications.len()) else {
            return;
        };
        self.sink.set_badge(count);
    }
}

/// The app is in front when its window is shown, not minimized and focused; a hidden window,
/// one closed under the continue policy, a minimized one or another app in front is background.
/// Window getters wait for the main thread, so this is never called on it.
fn foreground(app: &AppHandle) -> bool {
    // Focus first: in the background, the usual case for a delivery, one main-thread read decides.
    app.get_webview_window(MAIN_WINDOW).is_some_and(|window| {
        window.is_focused().unwrap_or(false)
            && window.is_visible().unwrap_or(false)
            && !window.is_minimized().unwrap_or(false)
    })
}

fn state(app: &AppHandle) -> Option<tauri::State<'_, Notifications>> {
    app.try_state::<Notifications>()
}

/// The app came to the foreground: shown notifications and the Dock badge go, and the window
/// reads the permission again. Called on the main thread, so the sink work runs elsewhere.
pub(crate) fn came_forward(app: &AppHandle) {
    let app = app.clone();
    tauri::async_runtime::spawn_blocking(move || {
        if let Some(notifications) = state(&app) {
            notifications.remove(None);
        }
        let _ = app.emit(FOREGROUND_EVENT, ());
    });
}

/// A notification was clicked: show and focus the window, reopening it if it was closed under the
/// continue policy, and open its Session. Clicking never answers anything. The Session waits until
/// the window takes it, which it does on the event and once it starts listening.
#[cfg_attr(
    not(any(target_os = "macos", windows)),
    allow(dead_code, reason = "only the macOS and Windows sinks report clicks")
)]
pub(crate) fn clicked(app: &AppHandle, session_id: String) {
    if let Some(notifications) = state(app) {
        notifications.clicked(session_id);
    }
    crate::window_close::reopen(app);
    let _ = app.emit(CLICKED_EVENT, ());
}

pub(crate) fn on_window_event(window: &tauri::Window, event: &tauri::WindowEvent) {
    if matches!(event, tauri::WindowEvent::Focused(true)) && window.label() == MAIN_WINDOW {
        came_forward(window.app_handle());
    }
}

async fn blocking<T: Send + 'static>(
    app: AppHandle,
    work: impl FnOnce(&AppHandle, &Notifications) -> T + Send + 'static,
) -> Result<T, String> {
    crate::background_worker::run("Notification worker failed", move || {
        let notifications = state(&app).ok_or("Notifications are unavailable.")?;
        Ok(work(&app, &notifications))
    })
    .await?
}

#[tauri::command]
pub(crate) async fn notification_permission(app: AppHandle) -> Result<Permission, String> {
    blocking(app, |_, notifications| notifications.permission()).await
}

#[tauri::command]
pub(crate) async fn request_notification_permission(app: AppHandle) -> Result<Permission, String> {
    blocking(app, |_, notifications| notifications.request_permission()).await
}

#[tauri::command]
pub(crate) async fn deliver_notification(
    app: AppHandle,
    notification: Notification,
) -> Result<Delivery, String> {
    blocking(app, move |app, notifications| {
        notifications.deliver(notification, || foreground(app))
    })
    .await?
}

/// The clicked notification's Session the window has not opened yet, taken once.
#[tauri::command]
pub(crate) fn take_notification_click(app: AppHandle) -> Option<String> {
    state(&app)?.take_clicked()
}

#[tauri::command]
pub(crate) async fn remove_notifications(
    app: AppHandle,
    session_id: Option<String>,
) -> Result<(), String> {
    blocking(app, move |_, notifications| {
        notifications.remove(session_id.as_deref())
    })
    .await
}

#[cfg(windows)]
pub(crate) mod windows;

#[cfg(target_os = "macos")]
mod macos {
    //! macOS's notification center and the Dock badge. Used only from an installed app bundle:
    //! `UNUserNotificationCenter` fails or ends the process in an unbundled binary.

    use super::{Notification, NotificationSink, Permission};
    use block2::RcBlock;
    use objc2::rc::{Retained, autoreleasepool};
    use objc2::runtime::{NSObject, NSObjectProtocol, ProtocolObject};
    use objc2::{AnyThread, MainThreadMarker, define_class, msg_send};
    use objc2_app_kit::NSApplication;
    use objc2_foundation::{NSArray, NSBundle, NSError, NSString};
    use objc2_user_notifications::{
        UNAuthorizationOptions, UNAuthorizationStatus, UNMutableNotificationContent,
        UNNotificationRequest, UNNotificationResponse, UNNotificationSettings,
        UNUserNotificationCenter, UNUserNotificationCenterDelegate,
    };
    use std::ptr::NonNull;
    use std::sync::{OnceLock, mpsc};
    use std::time::Duration;
    use tauri::AppHandle;

    /// The app handle a click is reported to.
    static APP: OnceLock<AppHandle> = OnceLock::new();
    /// A permission request waits for the person to answer macOS's dialog, but not forever.
    const ANSWER_LIMIT: Duration = Duration::from_secs(300);
    /// Reading the permission and showing a notification ask macOS nothing interactive, so a
    /// delivery holds a worker only briefly when the notification center does not answer.
    const REPLY_LIMIT: Duration = Duration::from_secs(10);

    /// An installed app: the main bundle is an `.app` with an identifier.
    pub(super) fn running_from_bundle() -> bool {
        let bundle = NSBundle::mainBundle();
        bundle.bundleIdentifier().is_some() && bundle.bundlePath().to_string().ends_with(".app")
    }

    define_class!(
        // A click on a notification opens its Session.
        #[unsafe(super(NSObject))]
        #[name = "ByteBiteNotificationDelegate"]
        struct Delegate;

        unsafe impl NSObjectProtocol for Delegate {}

        unsafe impl UNUserNotificationCenterDelegate for Delegate {
            #[unsafe(method(userNotificationCenter:didReceiveNotificationResponse:withCompletionHandler:))]
            fn did_receive(
                &self,
                _center: &UNUserNotificationCenter,
                response: &UNNotificationResponse,
                completion_handler: &block2::DynBlock<dyn Fn()>,
            ) {
                let session_id = response.notification().request().identifier().to_string();
                if let Some(app) = APP.get() {
                    super::clicked(app, session_id);
                }
                completion_handler.call(());
            }
        }
    );

    impl Delegate {
        fn new() -> Retained<Self> {
            let this = Self::alloc().set_ivars(());
            unsafe { msg_send![super(this), init] }
        }
    }

    pub(super) struct Center;

    impl Center {
        /// Installs the click delegate. The center keeps only a weak reference, so the delegate
        /// lives as long as the app.
        pub(super) fn start() -> Self {
            let delegate = Delegate::new();
            UNUserNotificationCenter::currentNotificationCenter()
                .setDelegate(Some(ProtocolObject::from_ref(&*delegate)));
            std::mem::forget(delegate);
            Self
        }
    }

    pub(crate) fn report_clicks_to(app: &AppHandle) {
        let _ = APP.set(app.clone());
    }

    fn permission_of(status: UNAuthorizationStatus) -> Permission {
        match status {
            UNAuthorizationStatus::NotDetermined => Permission::NotDetermined,
            UNAuthorizationStatus::Denied => Permission::Denied,
            _ => Permission::Authorized,
        }
    }

    fn settings_permission() -> Permission {
        let (send, answer) = mpsc::channel();
        let handler = RcBlock::new(move |settings: NonNull<UNNotificationSettings>| {
            let status = unsafe { settings.as_ref() }.authorizationStatus();
            let _ = send.send(permission_of(status));
        });
        UNUserNotificationCenter::currentNotificationCenter()
            .getNotificationSettingsWithCompletionHandler(&handler);
        answer
            .recv_timeout(REPLY_LIMIT)
            .unwrap_or(Permission::NotDetermined)
    }

    /// Runs on the main thread, where AppKit objects live.
    fn on_main(work: impl FnOnce(MainThreadMarker) + Send + 'static) {
        if let Some(app) = APP.get() {
            let _ = app.run_on_main_thread(move || {
                if let Some(mtm) = MainThreadMarker::new() {
                    work(mtm);
                }
            });
        }
    }

    fn request_permission() -> Permission {
        let (send, answer) = mpsc::channel();
        let handler = RcBlock::new(move |granted: objc2::runtime::Bool, _: *mut NSError| {
            let _ = send.send(granted.as_bool());
        });
        UNUserNotificationCenter::currentNotificationCenter()
            .requestAuthorizationWithOptions_completionHandler(
                UNAuthorizationOptions::Alert | UNAuthorizationOptions::Badge,
                &handler,
            );
        match answer.recv_timeout(ANSWER_LIMIT) {
            Ok(_) => settings_permission(),
            Err(_) => Permission::NotDetermined,
        }
    }

    fn show(notification: &Notification) -> Result<(), String> {
        let content = UNMutableNotificationContent::new();
        content.setTitle(&NSString::from_str(&notification.title));
        content.setBody(&NSString::from_str(&notification.body));
        // The Session id names the request, so a newer one replaces it and a click finds it.
        let request = UNNotificationRequest::requestWithIdentifier_content_trigger(
            &NSString::from_str(&notification.session_id),
            &content,
            None,
        );
        let (send, answer) = mpsc::channel();
        let handler = RcBlock::new(move |error: *mut NSError| {
            let message =
                unsafe { error.as_ref() }.map(|error| error.localizedDescription().to_string());
            let _ = send.send(message);
        });
        UNUserNotificationCenter::currentNotificationCenter()
            .addNotificationRequest_withCompletionHandler(&request, Some(&handler));
        match answer.recv_timeout(REPLY_LIMIT) {
            Ok(None) => Ok(()),
            Ok(Some(message)) => Err(message),
            Err(_) => Err("macOS did not answer the notification request.".into()),
        }
    }

    impl NotificationSink for Center {
        fn permission(&self) -> Permission {
            autoreleasepool(|_| settings_permission())
        }

        fn request_permission(&self) -> Permission {
            autoreleasepool(|_| request_permission())
        }

        fn show(&self, notification: &Notification) -> Result<(), String> {
            autoreleasepool(|_| show(notification))
        }

        fn remove(&self, session_ids: &[String]) {
            autoreleasepool(|_| {
                let identifiers: Vec<Retained<NSString>> = session_ids
                    .iter()
                    .map(|id| NSString::from_str(id))
                    .collect();
                UNUserNotificationCenter::currentNotificationCenter()
                    .removeDeliveredNotificationsWithIdentifiers(&NSArray::from_retained_slice(
                        &identifiers,
                    ));
            });
        }

        fn remove_all(&self) {
            autoreleasepool(|_| {
                UNUserNotificationCenter::currentNotificationCenter()
                    .removeAllDeliveredNotifications();
            });
        }

        fn set_badge(&self, count: usize) {
            on_main(move |mtm| {
                let label = (count > 0).then(|| NSString::from_str(&count.to_string()));
                NSApplication::sharedApplication(mtm)
                    .dockTile()
                    .setBadgeLabel(label.as_deref());
            });
        }
    }
}

/// The macOS and Windows sinks report clicks to the running app; other sinks need nothing.
/// Windows also takes the app's identity from it, so this comes before `for_this_build`.
pub(crate) fn report_clicks_to(_app: &AppHandle) {
    #[cfg(target_os = "macos")]
    macos::report_clicks_to(_app);
    #[cfg(windows)]
    self::windows::report_clicks_to(_app);
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{Arc, mpsc};
    use std::time::Duration;

    #[derive(Default)]
    struct Recorded {
        permission: Option<Permission>,
        requests: usize,
        shown: Vec<Notification>,
        removed: Vec<String>,
        removed_all: usize,
        badge: Option<usize>,
        fail: bool,
        /// Holds `show` until the test lets it finish, as macOS may.
        hold: Option<(mpsc::Sender<()>, mpsc::Receiver<()>)>,
    }

    struct Fake(Arc<Mutex<Recorded>>);

    impl NotificationSink for Fake {
        fn permission(&self) -> Permission {
            self.0
                .lock()
                .unwrap()
                .permission
                .unwrap_or(Permission::Authorized)
        }
        fn request_permission(&self) -> Permission {
            let mut recorded = self.0.lock().unwrap();
            recorded.requests += 1;
            recorded.permission = Some(Permission::Authorized);
            Permission::Authorized
        }
        fn show(&self, notification: &Notification) -> Result<(), String> {
            let hold = self.0.lock().unwrap().hold.take();
            if let Some((entered, release)) = hold {
                entered.send(()).unwrap();
                release.recv().unwrap();
            }
            let mut recorded = self.0.lock().unwrap();
            if recorded.fail {
                return Err("refused".into());
            }
            recorded.shown.push(notification.clone());
            Ok(())
        }
        fn remove(&self, session_ids: &[String]) {
            self.0
                .lock()
                .unwrap()
                .removed
                .extend_from_slice(session_ids);
        }
        fn remove_all(&self) {
            self.0.lock().unwrap().removed_all += 1;
        }
        fn set_badge(&self, count: usize) {
            self.0.lock().unwrap().badge = Some(count);
        }
    }

    fn notifications() -> (Notifications, Arc<Mutex<Recorded>>) {
        let recorded = Arc::new(Mutex::new(Recorded::default()));
        (
            Notifications::new(Box::new(Fake(recorded.clone()))),
            recorded,
        )
    }

    fn notification(session: &str, kind: &str) -> Notification {
        Notification {
            session_id: session.into(),
            kind: kind.into(),
            title: "Session completed".into(),
            body: format!("Title of {session}"),
        }
    }

    #[test]
    fn one_notification_per_session_and_the_badge_counts_them() {
        let (notifications, recorded) = notifications();
        let deliver = |session, kind| notifications.deliver(notification(session, kind), || false);
        assert_eq!(deliver("a", "completion"), Ok(Delivery::Shown));
        assert_eq!(deliver("b", "approval"), Ok(Delivery::Shown));
        assert_eq!(recorded.lock().unwrap().badge, Some(2));
        // A newer notification for the same Session replaces the older one.
        assert_eq!(deliver("a", "failure"), Ok(Delivery::Shown));
        assert_eq!(recorded.lock().unwrap().badge, Some(2));
        notifications.remove(Some("a"));
        assert_eq!(recorded.lock().unwrap().badge, Some(1));
        assert_eq!(recorded.lock().unwrap().removed, vec!["a".to_string()]);
        notifications.remove(None);
        let recorded = recorded.lock().unwrap();
        assert_eq!(recorded.badge, Some(0));
        assert_eq!(recorded.removed, vec!["a".to_string()]);
        assert_eq!(recorded.removed_all, 1);
    }

    #[test]
    fn nothing_is_shown_in_front_or_without_permission() {
        let (notifications, recorded) = notifications();
        assert_eq!(
            notifications.deliver(notification("a", "completion"), || true),
            Ok(Delivery::Foreground)
        );
        for permission in [
            Permission::NotDetermined,
            Permission::Denied,
            Permission::Unavailable,
        ] {
            recorded.lock().unwrap().permission = Some(permission);
            assert_eq!(
                notifications.deliver(notification("a", "completion"), || false),
                Ok(Delivery::NotAllowed)
            );
        }
        let recorded = recorded.lock().unwrap();
        assert!(recorded.shown.is_empty());
        assert_eq!(recorded.badge, None);
    }

    #[test]
    fn a_failed_delivery_changes_nothing_else() {
        let (notifications, recorded) = notifications();
        notifications
            .deliver(notification("a", "completion"), || false)
            .unwrap();
        recorded.lock().unwrap().fail = true;
        assert!(
            notifications
                .deliver(notification("b", "completion"), || false)
                .is_err()
        );
        assert_eq!(recorded.lock().unwrap().badge, Some(1));
        notifications.remove(Some("b"));
        assert!(
            recorded.lock().unwrap().removed.is_empty(),
            "b was never shown"
        );
    }

    #[test]
    fn macos_is_asked_only_while_the_permission_is_not_determined() {
        let (notifications, recorded) = notifications();
        recorded.lock().unwrap().permission = Some(Permission::Denied);
        assert_eq!(notifications.request_permission(), Permission::Denied);
        recorded.lock().unwrap().permission = Some(Permission::NotDetermined);
        assert_eq!(notifications.request_permission(), Permission::Authorized);
        assert_eq!(notifications.request_permission(), Permission::Authorized);
        assert_eq!(recorded.lock().unwrap().requests, 1);
        assert_eq!(
            Notifications::new(Box::new(Unavailable)).request_permission(),
            Permission::Unavailable
        );
    }

    #[test]
    fn coming_forward_while_showing_takes_the_notification_back() {
        let (notifications, recorded) = notifications();
        let calls = std::cell::Cell::new(0);
        // In the background when delivery starts, in front once macOS has shown it.
        let foreground = || {
            calls.set(calls.get() + 1);
            calls.get() > 1
        };
        assert_eq!(
            notifications.deliver(notification("a", "completion"), foreground),
            Ok(Delivery::Foreground)
        );
        let recorded = recorded.lock().unwrap();
        assert_eq!(recorded.removed, vec!["a".to_string()]);
        assert_eq!(recorded.badge, Some(0));
    }

    #[test]
    fn a_removal_while_showing_waits_for_nothing_and_takes_it_back() {
        let (notifications, recorded) = notifications();
        let notifications = Arc::new(notifications);
        let (entered, showing) = mpsc::channel();
        let (release, released) = mpsc::channel();
        recorded.lock().unwrap().hold = Some((entered, released));
        let delivering = {
            let notifications = notifications.clone();
            std::thread::spawn(move || {
                notifications.deliver(notification("a", "approval"), || false)
            })
        };
        showing.recv().unwrap();
        // Archiving the Session while macOS is still showing must not wait for macOS.
        let (removed, removal_done) = mpsc::channel();
        {
            let notifications = notifications.clone();
            std::thread::spawn(move || {
                notifications.remove(Some("a"));
                removed.send(()).unwrap();
            });
        }
        assert!(
            removal_done.recv_timeout(Duration::from_secs(5)).is_ok(),
            "the removal waited for the delivery"
        );
        release.send(()).unwrap();
        assert_eq!(delivering.join().unwrap(), Ok(Delivery::Removed));
        let recorded = recorded.lock().unwrap();
        assert_eq!(recorded.removed, vec!["a".to_string()]);
        assert_eq!(recorded.badge, Some(0));
        // Another Session's delivery is not taken back by that removal.
        drop(recorded);
        assert_eq!(
            notifications.deliver(notification("b", "approval"), || false),
            Ok(Delivery::Shown)
        );
    }

    #[test]
    fn removing_every_notification_clears_ones_an_earlier_run_left() {
        let (notifications, recorded) = notifications();
        notifications.remove(None);
        let recorded = recorded.lock().unwrap();
        assert_eq!(recorded.removed_all, 1);
        assert_eq!(recorded.badge, Some(0));
    }

    #[test]
    fn coming_forward_again_with_nothing_shown_asks_macos_nothing() {
        let (notifications, recorded) = notifications();
        notifications.remove(None);
        recorded.lock().unwrap().badge = None;
        // Every focus comes forward; with nothing shown there is nothing to remove or badge.
        notifications.remove(None);
        notifications.remove(None);
        assert_eq!(recorded.lock().unwrap().removed_all, 1);
        assert_eq!(recorded.lock().unwrap().badge, None);
        // Once something is shown, coming forward removes it again.
        notifications
            .deliver(notification("a", "completion"), || false)
            .unwrap();
        notifications.remove(None);
        assert_eq!(recorded.lock().unwrap().removed_all, 2);
        assert_eq!(recorded.lock().unwrap().badge, Some(0));
        // A request that failed here may still have reached macOS, so the next one clears it.
        recorded.lock().unwrap().fail = true;
        assert!(
            notifications
                .deliver(notification("b", "completion"), || false)
                .is_err()
        );
        notifications.remove(None);
        assert_eq!(recorded.lock().unwrap().removed_all, 3);
    }

    #[test]
    fn a_click_waits_until_the_window_takes_it_once() {
        let (notifications, _) = notifications();
        assert_eq!(notifications.take_clicked(), None);
        notifications.clicked("a".into());
        assert_eq!(notifications.take_clicked(), Some("a".into()));
        assert_eq!(notifications.take_clicked(), None);
    }
}
