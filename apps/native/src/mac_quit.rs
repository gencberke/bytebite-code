//! A Dock or system Quit enters AppKit directly, before GPUI's quit
//! observer (which runs too late to decline termination).
use crate::Desktop;
use async_channel::Sender;
use gpui::{App, Entity, Window};
use objc2::{
    MainThreadMarker, ffi,
    runtime::{AnyClass, AnyObject, Sel},
    sel,
};
use objc2_app_kit::{NSApplication, NSApplicationTerminateReply as Reply};
use std::{cell::Cell, sync::OnceLock};

static REQUEST: OnceLock<Sender<()>> = OnceLock::new();
thread_local! {
    static PENDING: Cell<bool> = const { Cell::new(false) };
}

extern "C-unwind" fn should_terminate(_: &AnyObject, _: Sel, _: &NSApplication) -> Reply {
    // Cancelling here would also cancel logout even when no work is at risk.
    // Coalesce requests until the desktop has actually made its decision.
    if let Some(request) = REQUEST.get()
        && !request.is_closed()
    {
        if !PENDING.replace(true) && request.try_send(()).is_err() {
            PENDING.set(false);
            return Reply::TerminateCancel;
        }
        return Reply::TerminateLater;
    }
    Reply::TerminateNow
}

fn reply(allow: bool) -> bool {
    if !PENDING.replace(false) {
        return false;
    }
    // As in GPUI's own quit path, release the borrow of App before AppKit
    // calls back into the application to close its windows.
    dispatch2::DispatchQueue::main().exec_async(move || {
        let mtm = MainThreadMarker::new().expect("AppKit reply on the main queue");
        NSApplication::sharedApplication(mtm).replyToApplicationShouldTerminate(allow);
    });
    true
}

pub(super) fn show_about() {
    if let Some(mtm) = MainThreadMarker::new() {
        NSApplication::sharedApplication(mtm).orderFrontStandardAboutPanel(None);
    }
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
                std::mem::transmute::<
                    extern "C-unwind" fn(&AnyObject, Sel, &NSApplication) -> Reply,
                    objc2::runtime::Imp,
                >(method),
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
                    let desktop = desktop.upgrade()?;
                    desktop.update(cx, |this, cx| {
                        if !window.is_visible() {
                            this.reopen(window, cx);
                        }
                        if !window.has_active_prompt() {
                            this.request_close(true, window, cx);
                        }
                    });
                    if !desktop.read(cx).closing() {
                        return None;
                    }
                    // Only watch while AppKit is waiting. A refusal can arrive
                    // after a prompt or after the final panel save.
                    let (cancel, cancelled) = async_channel::bounded(1);
                    let watch = cx.observe(&desktop, move |desktop, cx| {
                        if !desktop.read(cx).closing() {
                            let _ = cancel.try_send(());
                        }
                    });
                    Some((watch, cancelled))
                });
                if let Ok(Some((_watch, cancelled))) = result {
                    let _ = cancelled.recv().await;
                }
                reply(false);
            }
        })
        .detach();
}

pub(super) fn permit() -> bool {
    if let Some(request) = REQUEST.get() {
        request.close();
    }
    reply(true)
}
