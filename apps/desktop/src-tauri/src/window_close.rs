//! Closing the last window, reopening and explicit Quit (window-close-and-quit spec, GEN-76).
//! Window visibility and application lifetime are independent: with the close preference
//! on, closing the last window on macOS only hides it and the same engine keeps working. Explicit
//! Quit, and a close with the preference off, take the one awaited shutdown path in `main`.

use bytebite_code_contracts::SettingsSnapshot;
use bytebite_code_engine::{Engine, ErrorLog, LocalError};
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

/// Whether a hidden window can come back and the application can still be quit: macOS
/// has Dock activation and the application menu's Quit. Elsewhere a hidden last window
/// would leave a process the user can neither show nor quit, so a close shuts down.
pub(crate) const CAN_REOPEN_IN_BACKGROUND: bool = cfg!(target_os = "macos");

/// `live_work` is asked only when the close would shut down, so a hiding close does not
/// take the engine lock a second time on the UI thread.
pub(crate) fn close_action(
    keep_running: bool,
    can_reopen: bool,
    live_work: impl FnOnce() -> bool,
) -> CloseAction {
    if keep_running && can_reopen {
        CloseAction::Hide
    } else if live_work() {
        CloseAction::Confirm
    } else {
        CloseAction::ShutDown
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
/// The window confirmed a close and asked to exit; the exit request has not run yet.
const EXIT_PENDING: u8 = 1;
const CLOSING: u8 = 2;
const CLOSED: u8 = 3;

/// The application's lifetime once the user asked it to end.
#[derive(Default)]
pub(crate) struct Lifetime(AtomicU8);

impl Lifetime {
    /// A confirmed close: from now on activation shows nothing, while the exit request
    /// that follows still starts the one shutdown.
    pub(crate) fn exit_confirmed(&self) {
        let _ = self
            .0
            .compare_exchange(RUNNING, EXIT_PENDING, Ordering::SeqCst, Ordering::SeqCst);
    }

    pub(crate) fn exit_requested(&self) -> ExitStep {
        match self
            .0
            .try_update(Ordering::SeqCst, Ordering::SeqCst, |state| {
                matches!(state, RUNNING | EXIT_PENDING).then_some(CLOSING)
            }) {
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
    match close_action(
        keep_running(engine.read_settings()),
        CAN_REOPEN_IN_BACKGROUND,
        || engine.has_live_work(),
    ) {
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
    // A Dock activation that arrives before the exit request must not show the window again.
    crate::app_updates::exit_transition(&app, Lifetime::exit_confirmed);
    if let Some(window) = app.get_webview_window(MAIN_WINDOW) {
        let _ = window.hide();
    }
    app.exit(0);
}

/// On Windows opening the application again starts a second process, which would meet a
/// history store the first one owns. It hands the launch to the running application, which
/// shows its window as on activation, and ends. A test build has one store per run, so two
/// of them are two applications and stay apart.
#[cfg(windows)]
pub(crate) fn hand_second_launch_to_first(
    builder: tauri::Builder<tauri::Wry>,
) -> tauri::Builder<tauri::Wry> {
    if crate::acceptance::ENABLED {
        return builder;
    }
    builder.plugin(tauri_plugin_single_instance::init(
        |app, _arguments, _directory| reopen(app),
    ))
}

/// Dock activation or opening the application again shows the window on the current state.
#[cfg_attr(
    not(any(target_os = "macos", windows)),
    allow(
        dead_code,
        reason = "only macOS and Windows report opening a running application again"
    )
)]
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
    // The app is in front again, whether or not macOS reports the focus change.
    crate::notifications::came_forward(app);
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
            crate::app_updates::exit_transition(app, Lifetime::exit_confirmed);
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
    use bytebite_code_contracts::Setting;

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
        let live = || true;
        let quiet = || false;
        assert_eq!(close_action(true, true, live), CloseAction::Hide);
        assert_eq!(close_action(true, true, quiet), CloseAction::Hide);
        assert_eq!(close_action(false, true, live), CloseAction::Confirm);
        assert_eq!(close_action(false, true, quiet), CloseAction::ShutDown);
    }

    #[test]
    fn a_hiding_close_does_not_ask_for_live_work() {
        let asked = std::cell::Cell::new(false);
        let action = close_action(true, true, || {
            asked.set(true);
            true
        });
        assert_eq!(action, CloseAction::Hide);
        assert!(
            !asked.get(),
            "live work is asked only when closing shuts down"
        );
    }

    #[test]
    fn without_reopen_and_quit_a_close_shuts_down_even_when_kept_running() {
        // A hidden window there could be neither shown again nor quit.
        assert_eq!(close_action(true, false, || true), CloseAction::Confirm);
        assert_eq!(close_action(true, false, || false), CloseAction::ShutDown);
        assert_eq!(CAN_REOPEN_IN_BACKGROUND, cfg!(target_os = "macos"));
    }

    #[test]
    fn a_confirmed_close_stops_reopen_and_still_runs_the_one_shutdown() {
        let lifetime = Lifetime::default();
        lifetime.exit_confirmed();
        assert!(
            lifetime.closing(),
            "a reopen before the exit request shows nothing"
        );
        assert_eq!(lifetime.exit_requested(), ExitStep::Start);
        assert_eq!(lifetime.exit_requested(), ExitStep::Join);
        lifetime.exit_confirmed();
        assert_eq!(
            lifetime.exit_requested(),
            ExitStep::Join,
            "a late confirm joins"
        );
        lifetime.cleaned_up();
        assert_eq!(lifetime.exit_requested(), ExitStep::Exit);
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
