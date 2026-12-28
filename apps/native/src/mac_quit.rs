//! A Dock or system Quit enters AppKit directly, before GPUI's quit
//! observer (which runs too late to decline termination).
use crate::Desktop;
use async_channel::Sender;
use gpui::{App, Entity, Window};
use objc2::{
    ffi,
    runtime::{AnyClass, AnyObject, Sel},
    sel,
};
use objc2_app_kit::{NSApplication, NSApplicationTerminateReply as Reply};
use std::sync::OnceLock;

static REQUEST: OnceLock<Sender<()>> = OnceLock::new();

extern "C-unwind" fn should_terminate(_: &AnyObject, _: Sel, _: &NSApplication) -> Reply {
    // Never call GPUI reentrantly from AppKit. A full channel means that a
    // request is already waiting for the main loop. Only a final, approved
    // shutdown closes the sender while the desktop is mounted.
    if let Some(request) = REQUEST.get()
        && !request.is_closed()
    {
        let _ = request.try_send(());
        return Reply::TerminateCancel;
    }
    Reply::TerminateNow
}

pub(super) fn install() -> anyhow::Result<()> {
    // GPUI 0.3 registers this class at load time. Add the optional delegate
    // method before NSApplication caches its selectors in setDelegate:.
    // Never replace an implementation if GPUI gains its own veto hook.
    let class = AnyClass::get(c"GPUIApplicationDelegate")
        .ok_or_else(|| anyhow::anyhow!("Missing GPUI application delegate"))?;
    let selector = sel!(applicationShouldTerminate:);
    let method: extern "C-unwind" fn(&AnyObject, Sel, &NSApplication) -> Reply = should_terminate;
    // SAFETY: NSApplicationDelegate returns NSUInteger (Q on both supported
    // macOS architectures), with self, _cmd and one NSApplication argument.
    // The implementation uses no instance storage and lives for the process.
    let added = class.instance_method(selector).is_none()
        && unsafe {
            ffi::class_addMethod(
                std::ptr::from_ref(class).cast_mut(),
                selector,
                std::mem::transmute::<_, objc2::runtime::Imp>(method),
                c"Q@:@".as_ptr(),
            )
            .as_bool()
        };
    anyhow::ensure!(added, "Could not install the desktop quit guard");
    Ok(())
}

pub(super) fn watch(desktop: &Entity<Desktop>, window: &mut Window, cx: &mut App) {
    let (tx, rx) = async_channel::bounded(1);
    REQUEST.set(tx).expect("one desktop per process");
    let desktop = desktop.downgrade();
    window
        .spawn(cx, async move |cx| {
            while rx.recv().await.is_ok() {
                let result = cx.update(|window, cx| {
                    desktop.update(cx, |this, cx| {
                        if !window.is_visible() {
                            cx.activate(true);
                            window.activate_window();
                        }
                        if !window.has_active_prompt() {
                            this.request_close(true, window, cx);
                        }
                    })
                });
                if !matches!(result, Ok(Ok(()))) {
                    break;
                }
            }
        })
        .detach();
}

pub(super) fn permit() {
    if let Some(request) = REQUEST.get() {
        request.close();
    }
}
