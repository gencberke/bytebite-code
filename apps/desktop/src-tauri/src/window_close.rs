//! Closing the last window, reopening and explicit Quit (window-close-and-quit spec, GEN-76).
//! Window visibility and application lifetime are independent: with the close preference
//! on, closing the last window only hides it and the same engine keeps working. Explicit
//! Quit, and a close with the preference off, take the one awaited shutdown path in `main`.

use sphyrna_contracts::SettingsSnapshot;
use sphyrna_engine::{Engine, ErrorLog, LocalError};
use std::sync::atomic::{AtomicU8, Ordering};
use tauri::{AppHandle, Emitter, Manager, Window, WindowEvent};

/// The saved close preference. The window writes it through the settings store; the host
/// reads it at each close, so a change applies to the next close.
pub(crate) const KEEP_RUNNING_KEY: &str = "general.keepRunning";
/// Asks the window to confirm a close that would interrupt live work.
const CONFIRMATION_EVENT: &str = "window-close-confirmation";
const MAIN_WINDOW: &str = "main";

/// Continuation is on unless a saved `false` turns it off; an unreadable store keeps work running.
pub(crate) fn keep_running(settings: Result<SettingsSnapshot, String>) -> bool {
    settings
        .ok()
        .and_then(|snapshot| {
            snapshot
                .settings
                .into_iter()
                .find(|setting| setting.key == KEEP_RUNNING_KEY)
        })
        .and_then(|setting| setting.value.as_bool())
        .unwrap_or(true)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum CloseAction {
    /// Dismiss the window; the engine keeps its work.
    Hide,
    /// Ask first: shutting down now would interrupt live work.
    Confirm,
    /// Let the window close, which enters the shutdown path.
    ShutDown,
}

pub(crate) fn close_action(keep_running: bool, live_work: bool) -> CloseAction {
    match (keep_running, live_work) {
        (true, _) => CloseAction::Hide,
        (false, true) => CloseAction::Confirm,
        (false, false) => CloseAction::ShutDown,
    }
}

/// What an exit request does now.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ExitStep {
    /// Start the one shutdown.
    Start,
    /// A shutdown is already running; this request waits for it.
    Join,
    /// Cleanup finished; the process may exit.
    Exit,
}

const RUNNING: u8 = 0;
const CLOSING: u8 = 1;
const CLOSED: u8 = 2;

/// The application's lifetime once the user asked it to end.
#[derive(Default)]
pub(crate) struct Lifetime(AtomicU8);

impl Lifetime {
    pub(crate) fn exit_requested(&self) -> ExitStep {
        match self
            .0
            .compare_exchange(RUNNING, CLOSING, Ordering::SeqCst, Ordering::SeqCst)
        {
            Ok(_) => ExitStep::Start,
            Err(CLOSING) => ExitStep::Join,
            Err(_) => ExitStep::Exit,
        }
    }

    pub(crate) fn cleaned_up(&self) {
        self.0.store(CLOSED, Ordering::SeqCst);
    }

    pub(crate) fn closing(&self) -> bool {
        self.0.load(Ordering::SeqCst) != RUNNING
    }
}

fn record_failure(app: &AppHandle) {
    if let Some(Some(log)) = app.try_state::<Option<ErrorLog>>().as_deref() {
        log.record(LocalError::HostOperation);
    }
}

pub(crate) fn on_window_event(window: &Window, event: &WindowEvent) {
    let WindowEvent::CloseRequested { api, .. } = event else {
        return;
    };
    let app = window.app_handle();
    // During shutdown, and for any window but the last, a close is only a close.
    if app.state::<Lifetime>().closing() || app.webview_windows().len() > 1 {
        return;
    }
    let Some(engine) = app.try_state::<Engine>() else {
        return;
    };
    match close_action(keep_running(engine.read_settings()), engine.has_live_work()) {
        CloseAction::ShutDown => {}
        CloseAction::Hide => {
            api.prevent_close();
            // A window that cannot hide stays visible and usable.
            if window.hide().is_err() {
                record_failure(app);
            }
        }
        CloseAction::Confirm => {
            api.prevent_close();
            if window.emit(CONFIRMATION_EVENT, ()).is_err() {
                record_failure(app);
            }
        }
    }
}

/// The window confirmed a close that interrupts live work: dismiss it and shut down.
#[tauri::command]
pub(crate) fn confirm_window_close(app: AppHandle) {
    if let Some(window) = app.get_webview_window(MAIN_WINDOW) {
        let _ = window.hide();
    }
    app.exit(0);
}

/// Dock activation or opening the application again shows the window on the current state.
pub(crate) fn reopen(app: &AppHandle) {
    // While Quit waits for cleanup, activation opens nothing.
    if app.state::<Lifetime>().closing() {
        return;
    }
    if let Some(window) = app.get_webview_window(MAIN_WINDOW) {
        let shown = window.show().and_then(|()| window.unminimize());
        let _ = window.set_focus();
        if shown.is_err() {
            record_failure(app);
        }
    }
}

/// Routes AppKit's terminate (Dock Quit, a quit Apple event) into the awaited shutdown.
/// Without it AppKit ends the process before owned work is stopped.
#[cfg(target_os = "macos")]
pub(crate) fn route_terminate_to_quit(app: &AppHandle) {
    use std::ffi::{c_char, c_void};
    use std::sync::OnceLock;

    static APP: OnceLock<AppHandle> = OnceLock::new();
    #[link(name = "objc")]
    unsafe extern "C" {
        fn objc_getClass(name: *const c_char) -> *mut c_void;
        fn sel_registerName(name: *const c_char) -> *mut c_void;
        fn object_getClass(object: *mut c_void) -> *mut c_void;
        fn class_replaceMethod(
            class: *mut c_void,
            selector: *mut c_void,
            implementation: *const c_void,
            types: *const c_char,
        ) -> *const c_void;
        fn objc_msgSend();
    }
    const NS_TERMINATE_CANCEL: usize = 0;
    extern "C" fn should_terminate(_: *mut c_void, _: *mut c_void, _: *mut c_void) -> usize {
        if let Some(app) = APP.get() {
            crate::acceptance::record_terminate_request();
            // The shutdown ends the process itself once owned work is stopped.
            app.exit(0);
        }
        NS_TERMINATE_CANCEL
    }
    if APP.set(app.clone()).is_err() {
        return;
    }
    // Tauri calls setup on the main thread after its application delegate is installed.
    unsafe {
        let send: unsafe extern "C" fn(*mut c_void, *mut c_void) -> *mut c_void =
            std::mem::transmute(objc_msgSend as unsafe extern "C" fn());
        let application = send(
            objc_getClass(c"NSApplication".as_ptr()),
            sel_registerName(c"sharedApplication".as_ptr()),
        );
        let delegate = send(application, sel_registerName(c"delegate".as_ptr()));
        if delegate.is_null() {
            record_failure(app);
            return;
        }
        // NSApplicationTerminateReply applicationShouldTerminate:(NSApplication *)sender
        class_replaceMethod(
            object_getClass(delegate),
            sel_registerName(c"applicationShouldTerminate:".as_ptr()),
            should_terminate as *const c_void,
            c"Q@:@".as_ptr(),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sphyrna_contracts::Setting;

    fn saved(settings: Vec<Setting>) -> Result<SettingsSnapshot, String> {
        Ok(SettingsSnapshot {
            sequence: 1,
            settings,
        })
    }

    #[test]
    fn continuation_is_on_unless_saved_off() {
        let value = |value| Setting {
            key: KEEP_RUNNING_KEY.into(),
            value,
        };
        assert!(keep_running(saved(vec![])), "no saved value");
        assert!(keep_running(saved(vec![value(true.into())])));
        assert!(!keep_running(saved(vec![value(false.into())])));
        assert!(
            keep_running(saved(vec![value("off".into())])),
            "not a boolean"
        );
        assert!(keep_running(Err("store unavailable".into())));
    }

    #[test]
    fn the_last_window_hides_asks_or_shuts_down() {
        assert_eq!(close_action(true, true), CloseAction::Hide);
        assert_eq!(close_action(true, false), CloseAction::Hide);
        assert_eq!(close_action(false, true), CloseAction::Confirm);
        assert_eq!(close_action(false, false), CloseAction::ShutDown);
    }

    #[test]
    fn repeated_quit_joins_the_one_shutdown() {
        let lifetime = Lifetime::default();
        assert!(!lifetime.closing());
        assert_eq!(lifetime.exit_requested(), ExitStep::Start);
        assert!(lifetime.closing(), "a reopen during shutdown shows nothing");
        assert_eq!(lifetime.exit_requested(), ExitStep::Join);
        assert_eq!(lifetime.exit_requested(), ExitStep::Join);
        lifetime.cleaned_up();
        assert_eq!(lifetime.exit_requested(), ExitStep::Exit);
    }
}
