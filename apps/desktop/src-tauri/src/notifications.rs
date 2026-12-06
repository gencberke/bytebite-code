//! Native Session notifications (notifications spec, GEN-41). The window decides what deserves a
//! notification; the host owns the system permission, delivery, removal, the Dock badge, clicks and
//! the moment the app comes forward. Delivery goes through a sink: macOS's notification center only
//! from an installed app bundle, a recording sink in acceptance builds, and otherwise none, which
//! reports notifications as unavailable in this build.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::sync::Mutex;
use tauri::{AppHandle, Emitter, Manager};

/// Reports a clicked notification's Session to the window.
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
}

/// Where notifications go. Calls may block (a permission dialog waits for the user), so the host
/// makes them off the main thread and off the async runtime's workers.
pub(crate) trait NotificationSink: Send + Sync {
    fn permission(&self) -> Permission;
    fn request_permission(&self) -> Permission;
    fn show(&self, notification: &Notification) -> Result<(), String>;
    fn remove(&self, session_ids: &[String]);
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
    fn set_badge(&self, _: usize) {}
}

/// The notifications currently shown, at most one per Session; the Dock badge counts them.
pub(crate) struct Notifications {
    sink: Box<dyn NotificationSink>,
    shown: Mutex<BTreeMap<String, Notification>>,
}

impl Notifications {
    pub(crate) fn new(sink: Box<dyn NotificationSink>) -> Self {
        Self {
            sink,
            shown: Mutex::default(),
        }
    }

    /// The sink this build uses: recording in acceptance builds, macOS's center from a bundle.
    pub(crate) fn for_this_build() -> Self {
        if let Some(sink) = crate::acceptance::notification_sink() {
            return Self::new(sink);
        }
        #[cfg(target_os = "macos")]
        if macos::running_from_bundle() {
            return Self::new(Box::new(macos::Center::start()));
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
    /// macOS does not allow it. A failed delivery changes nothing else.
    pub(crate) fn deliver(
        &self,
        notification: Notification,
        foreground: bool,
    ) -> Result<Delivery, String> {
        if foreground {
            return Ok(Delivery::Foreground);
        }
        if self.sink.permission() != Permission::Authorized {
            return Ok(Delivery::NotAllowed);
        }
        let mut shown = self
            .shown
            .lock()
            .map_err(|_| "Notifications are unavailable.")?;
        self.sink.show(&notification)?;
        shown.insert(notification.session_id.clone(), notification);
        self.sink.set_badge(shown.len());
        Ok(Delivery::Shown)
    }

    /// Removes one Session's notification, or every one when `session_id` is `None`.
    pub(crate) fn remove(&self, session_id: Option<&str>) {
        let Ok(mut shown) = self.shown.lock() else {
            return;
        };
        let removed: Vec<String> = match session_id {
            Some(id) => shown
                .remove_entry(id)
                .map(|(id, _)| id)
                .into_iter()
                .collect(),
            None => std::mem::take(&mut *shown).into_keys().collect(),
        };
        if removed.is_empty() {
            return;
        }
        self.sink.remove(&removed);
        self.sink.set_badge(shown.len());
    }
}

/// The app is in front when its window is shown, not minimized and focused; a hidden window,
/// one closed under the continue policy, a minimized one or another app in front is background.
/// Window getters wait for the main thread, so this is never called on it.
fn foreground(app: &AppHandle) -> bool {
    app.get_webview_window(MAIN_WINDOW).is_some_and(|window| {
        window.is_visible().unwrap_or(false)
            && !window.is_minimized().unwrap_or(false)
            && window.is_focused().unwrap_or(false)
    })
}

fn state(app: &AppHandle) -> Option<tauri::State<'_, Notifications>> {
    app.try_state::<Notifications>()
}

/// The app came to the foreground: shown notifications and the Dock badge go, and the window
/// reads the permission again.
pub(crate) fn came_forward(app: &AppHandle) {
    if let Some(notifications) = state(app) {
        notifications.remove(None);
    }
    let _ = app.emit(FOREGROUND_EVENT, ());
}

/// A notification was clicked: show and focus the window, reopening it if it was closed under the
/// continue policy, and open its Session. Clicking never answers anything.
pub(crate) fn clicked(app: &AppHandle, session_id: String) {
    crate::window_close::reopen(app);
    let _ = app.emit(CLICKED_EVENT, session_id);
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
        notifications.deliver(notification, foreground(app))
    })
    .await?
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

#[cfg(target_os = "macos")]
mod macos {
    //! macOS's notification center and the Dock badge. Used only from an installed app bundle:
    //! `UNUserNotificationCenter` fails or ends the process in an unbundled binary.

    use super::{Notification, NotificationSink, Permission};
    use block2::RcBlock;
    use objc2::rc::Retained;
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
    /// A request for a permission that never answers must not hold a worker forever.
    const ANSWER_LIMIT: Duration = Duration::from_secs(300);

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
            .recv_timeout(ANSWER_LIMIT)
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

    impl NotificationSink for Center {
        fn permission(&self) -> Permission {
            settings_permission()
        }

        fn request_permission(&self) -> Permission {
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

        fn show(&self, notification: &Notification) -> Result<(), String> {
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
            match answer.recv_timeout(ANSWER_LIMIT) {
                Ok(None) => Ok(()),
                Ok(Some(message)) => Err(message),
                Err(_) => Err("macOS did not answer the notification request.".into()),
            }
        }

        fn remove(&self, session_ids: &[String]) {
            let identifiers: Vec<Retained<NSString>> = session_ids
                .iter()
                .map(|id| NSString::from_str(id))
                .collect();
            UNUserNotificationCenter::currentNotificationCenter()
                .removeDeliveredNotificationsWithIdentifiers(&NSArray::from_retained_slice(
                    &identifiers,
                ));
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

/// The macOS sink reports clicks to the running app; other sinks need nothing.
pub(crate) fn report_clicks_to(_app: &AppHandle) {
    #[cfg(target_os = "macos")]
    macos::report_clicks_to(_app);
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;

    #[derive(Default)]
    struct Recorded {
        permission: Option<Permission>,
        requests: usize,
        shown: Vec<Notification>,
        removed: Vec<String>,
        badge: Option<usize>,
        fail: bool,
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
        let deliver = |session, kind| notifications.deliver(notification(session, kind), false);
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
        assert_eq!(recorded.removed, vec!["a".to_string(), "b".to_string()]);
    }

    #[test]
    fn nothing_is_shown_in_front_or_without_permission() {
        let (notifications, recorded) = notifications();
        assert_eq!(
            notifications.deliver(notification("a", "completion"), true),
            Ok(Delivery::Foreground)
        );
        for permission in [
            Permission::NotDetermined,
            Permission::Denied,
            Permission::Unavailable,
        ] {
            recorded.lock().unwrap().permission = Some(permission);
            assert_eq!(
                notifications.deliver(notification("a", "completion"), false),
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
            .deliver(notification("a", "completion"), false)
            .unwrap();
        recorded.lock().unwrap().fail = true;
        assert!(
            notifications
                .deliver(notification("b", "completion"), false)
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
}
