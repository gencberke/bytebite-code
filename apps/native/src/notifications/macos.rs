//! macOS's notification center and the Dock badge. Used only from an installed app bundle:
//! `UNUserNotificationCenter` fails or ends the process in an unbundled binary.

use super::{Notification, NotificationSink, Permission};
use async_channel::{Receiver, Sender};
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

/// Installed before the delegate can receive a click.
static APP: OnceLock<Sender<String>> = OnceLock::new();
/// A permission request waits for the person to answer macOS's dialog, but not forever.
const ANSWER_LIMIT: Duration = Duration::from_secs(300);
/// Reading the permission and showing a notification ask macOS nothing interactive, so a
/// delivery holds a worker only briefly when the notification center does not answer.
const REPLY_LIMIT: Duration = Duration::from_secs(10);

/// An installed app: the main bundle is an `.app` with an identifier.
fn running_from_bundle() -> bool {
    let bundle = NSBundle::mainBundle();
    let Some(executable) = bundle.executablePath() else {
        return false;
    };
    let Ok(current) = std::env::current_exe().and_then(std::fs::canonicalize) else {
        return false;
    };
    bundle
        .bundleIdentifier()
        .is_some_and(|id| id.to_string() == super::IDENTIFIER)
        && bundle.bundlePath().to_string().ends_with(".app")
        && std::fs::canonicalize(executable.to_string()).is_ok_and(|path| path == current)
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
                let _ = app.try_send(session_id);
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

/// Register before GPUI finishes launching. A cold-start response can
/// precede the first window, so retain the receiver until Desktop is ready.
pub(super) fn activation() -> Option<Receiver<String>> {
    static CLICKS: OnceLock<Option<Receiver<String>>> = OnceLock::new();
    CLICKS
        .get_or_init(|| {
            autoreleasepool(|_| {
                if !running_from_bundle() {
                    return None;
                }
                let (click, clicks) = async_channel::unbounded();
                let _ = APP.set(click);
                let delegate = Delegate::new();
                UNUserNotificationCenter::currentNotificationCenter()
                    .setDelegate(Some(ProtocolObject::from_ref(&*delegate)));
                // The center keeps only a weak reference; the delegate lives for
                // the lifetime of the app.
                std::mem::forget(delegate);
                Some(clicks)
            })
        })
        .clone()
}

fn permission_of(status: UNAuthorizationStatus) -> Permission {
    match status {
        UNAuthorizationStatus::NotDetermined => Permission::NotDetermined,
        UNAuthorizationStatus::Denied => Permission::Denied,
        UNAuthorizationStatus::Authorized | UNAuthorizationStatus::Provisional => {
            Permission::Authorized
        }
        _ => Permission::Unavailable,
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
        .unwrap_or(Permission::Unavailable)
}

/// Runs on the main thread, where AppKit objects live.
fn on_main(work: impl FnOnce(MainThreadMarker) + Send + 'static) {
    dispatch2::DispatchQueue::main().exec_async(move || {
        if let Some(mtm) = MainThreadMarker::new() {
            work(mtm);
        }
    });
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
    content.setTitle(&NSString::from_str(notification.title));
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
            UNUserNotificationCenter::currentNotificationCenter().removeAllDeliveredNotifications();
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
