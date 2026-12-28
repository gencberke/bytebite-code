//! Establish the controller's restrictions before navigating even to the
//! trusted checks. All COM calls and callbacks are on the owning UI thread.
//! Callbacks hold only a weak view so closing the card cannot revive a tab.

use super::SharedGate;
use std::rc::{Rc, Weak};
use webview2_com::{
    CallDevToolsProtocolMethodCompletedHandler, DevToolsProtocolEventReceivedEventHandler,
    LaunchingExternalUriSchemeEventHandler,
    Microsoft::Web::WebView2::Win32::{
        ICoreWebView2_11, ICoreWebView2_13, ICoreWebView2_18, ICoreWebView2_22,
        ICoreWebView2Controller4, ICoreWebView2DevToolsProtocolEventReceiver,
        ICoreWebView2Settings4,
    },
    NavigationStartingEventHandler, ProcessFailedEventHandler, take_pwstr,
};
use windows::{
    Win32::Foundation::E_INVALIDARG,
    core::{BOOL, HSTRING, Interface, PWSTR, Result, w},
};
use wry::{WebView, WebViewExtWindows};

const PICKER: &str = "Page.setInterceptFileChooserDialog";
// Chromium 159 handles the boolean in InspectorPageAgent. The newer
// browser-side 'mode' argument would be silently ignored by that runtime.
const CANCEL: &str = r#"{"enabled":true,"cancel":true}"#;
const INVALID_CANCEL: &str = r#"{"enabled":true,"cancel":"invalid"}"#;

#[derive(Clone)]
struct Guard {
    view: Weak<WebView>,
    gate: SharedGate,
}

impl Guard {
    fn fail(&self) {
        self.gate.lock().expect("page isolation").fail();
    }

    // Using a fixed set of commands avoids exposing a debugger transport to
    // page code. No debugger listener or remote port is opened.
    fn command(
        &self,
        session: Option<&str>,
        name: &str,
        params: &str,
        expect_success: bool,
        then: impl FnOnce(&Self) + 'static,
    ) {
        let Some(view) = self.view.upgrade() else {
            return;
        };
        let next = self.clone();
        let callback =
            CallDevToolsProtocolMethodCompletedHandler::create(Box::new(move |result, json| {
                if next.view.upgrade().is_none()
                    || next.gate.lock().expect("page isolation").loaded().is_err()
                {
                    return Ok(());
                }
                let accepted = if expect_success {
                    result.is_ok()
                        && matches!(
                            serde_json::from_str::<serde_json::Value>(&json),
                            Ok(serde_json::Value::Object(ref object)) if object.is_empty()
                        )
                } else {
                    // Accept only the typed invalid-parameter error. COM
                    // versions may carry it in the HRESULT or CDP payload.
                    result.is_err_and(|error| {
                        error.code() == E_INVALIDARG
                            || serde_json::from_str::<serde_json::Value>(&json)
                                .is_ok_and(|value| value["code"] == -32602)
                    })
                };
                if accepted {
                    then(&next);
                } else {
                    next.fail();
                }
                Ok(())
            }));
        let method = HSTRING::from(name);
        let arguments = HSTRING::from(params);
        // SAFETY: the view owns a live STA controller. WebView2 retains the
        // completion callback; borrowed strings are valid throughout the call.
        let sent = unsafe {
            if let Some(session) = session {
                view.webview().cast::<ICoreWebView2_11>().and_then(|web| {
                    web.CallDevToolsProtocolMethodForSession(
                        &HSTRING::from(session),
                        &method,
                        &arguments,
                        &callback,
                    )
                })
            } else {
                view.webview()
                    .CallDevToolsProtocolMethod(&method, &arguments, &callback)
            }
        };
        if sent.is_err() {
            self.fail();
        }
    }

    fn cancel_pickers(&self, session: Option<String>, then: impl FnOnce(&Self) + 'static) {
        // An unknown optional field can be silently ignored. Require that
        // changing only the type of 'cancel' changes rejection to success.
        let target = session.clone();
        self.command(
            session.as_deref(),
            PICKER,
            INVALID_CANCEL,
            false,
            move |guard| {
                guard.command(target.as_deref(), PICKER, CANCEL, true, then);
            },
        );
    }

    fn start(&self) {
        self.cancel_pickers(None, |guard| {
            guard.command(
                None,
                "Target.setAutoAttach",
                r#"{"autoAttach":true,"waitForDebuggerOnStart":true,"flatten":true,"filter":[{"type":"iframe"}]}"#,
                true,
                |guard| {
                    let Some(view) = guard.view.upgrade() else { return };
                    let url = guard.gate.lock().expect("page isolation").secured();
                    if let Some(url) = url && view.load_url(&url).is_err() {
                        guard.fail();
                    }
                },
            );
        });
    }

    fn attached(&self, json: &str) {
        // Chromium may isolate the opaque frame in a separate renderer. It
        // must not start until that target, too, cancels file pickers.
        let Ok(event) = serde_json::from_str::<serde_json::Value>(json) else {
            return self.fail();
        };
        let Some(id) = event["sessionId"].as_str() else {
            return self.fail();
        };
        if event["targetInfo"]["type"] != "iframe" || event["waitingForDebugger"] != true {
            return self.fail();
        }
        let resume = id.to_owned();
        self.cancel_pickers(Some(id.to_owned()), move |guard| {
            guard.command(
                Some(&resume),
                "Runtime.runIfWaitingForDebugger",
                "{}",
                true,
                |_| {},
            );
        });
    }
}

pub(super) fn install(
    view: &Rc<WebView>,
    gate: SharedGate,
) -> Result<ICoreWebView2DevToolsProtocolEventReceiver> {
    let guard = Guard {
        view: Rc::downgrade(view),
        gate,
    };
    let web = view.webview();
    let mut token = 0;
    // SAFETY: WebView2 owns registrations for this controller's lifetime. No
    // navigation has started, all out-pointers are valid for their calls.
    unsafe {
        // Wry uses this interface to intercept subresources from all sources.
        web.cast::<ICoreWebView2_22>()?;
        let settings = web.Settings()?;
        settings.SetIsWebMessageEnabled(false)?;
        settings.SetAreHostObjectsAllowed(false)?;
        settings.SetAreDefaultScriptDialogsEnabled(false)?;
        settings.SetIsBuiltInErrorPageEnabled(false)?;
        settings
            .cast::<ICoreWebView2Settings4>()?
            .SetIsPasswordAutosaveEnabled(false)?;
        let controller = view.controller().cast::<ICoreWebView2Controller4>()?;
        controller.SetAllowExternalDrop(false)?;
        let mut private = BOOL::default();
        let mut objects = BOOL::default();
        let mut messages = BOOL::default();
        let mut drops = BOOL::default();
        web.cast::<ICoreWebView2_13>()?
            .Profile()?
            .IsInPrivateModeEnabled(&mut private)?;
        settings.AreHostObjectsAllowed(&mut objects)?;
        settings.IsWebMessageEnabled(&mut messages)?;
        controller.AllowExternalDrop(&mut drops)?;
        if !private.as_bool() || objects.as_bool() || messages.as_bool() || drops.as_bool() {
            return Err(windows::Win32::Foundation::E_ACCESSDENIED.into());
        }

        let frame = guard.clone();
        web.add_FrameNavigationStarting(
            &NavigationStartingEventHandler::create(Box::new(move |_, args| {
                if let Some(args) = args {
                    let mut uri = PWSTR::null();
                    let allowed = args.Uri(&mut uri).is_ok()
                        && frame
                            .gate
                            .lock()
                            .expect("page navigation")
                            .frame(&take_pwstr(uri));
                    args.SetCancel(!allowed)?;
                }
                Ok(())
            })),
            &mut token,
        )?;
        web.cast::<ICoreWebView2_18>()?
            .add_LaunchingExternalUriScheme(
                &LaunchingExternalUriSchemeEventHandler::create(Box::new(|_, args| {
                    if let Some(args) = args {
                        args.SetCancel(true)?;
                    }
                    Ok(())
                })),
                &mut token,
            )?;
        let process = guard.clone();
        web.add_ProcessFailed(
            &ProcessFailedEventHandler::create(Box::new(move |_, _| {
                process.fail();
                Ok(())
            })),
            &mut token,
        )?;
        let receiver = web.GetDevToolsProtocolEventReceiver(w!("Target.attachedToTarget"))?;
        let child = guard.clone();
        receiver.add_DevToolsProtocolEventReceived(
            &DevToolsProtocolEventReceivedEventHandler::create(Box::new(move |_, args| {
                let mut json = PWSTR::null();
                if let Some(args) = args
                    && args.ParameterObjectAsJson(&mut json).is_ok()
                {
                    child.attached(&take_pwstr(json));
                } else {
                    child.fail();
                }
                Ok(())
            })),
            &mut token,
        )?;
        guard.start();
        Ok(receiver)
    }
}
