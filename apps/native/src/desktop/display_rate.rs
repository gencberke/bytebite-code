//! After fast input GPUI shows the same frame again for a second, which keeps
//! a display with a variable refresh rate from slowing down. A display with a
//! single rate gains nothing, so there it only costs GPU time. On macOS the
//! window drops a repeat of the frame it shows, so there the display may slow
//! down between inputs.

use gpui::Window;

pub(super) fn follow(window: &Window) {
    window.set_fixed_display_rate(fixed(window));
}

#[cfg(target_os = "macos")]
fn fixed(window: &Window) -> bool {
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    let Ok(handle) = HasWindowHandle::window_handle(window) else {
        return false;
    };
    let RawWindowHandle::AppKit(handle) = handle.as_raw() else {
        return false;
    };
    // SAFETY: GPUI keeps this view alive while its window exists, and both
    // are used on the main thread only.
    let view = unsafe { handle.ns_view.cast::<objc2_app_kit::NSView>().as_ref() };
    let Some(screen) = view.window().and_then(|window| window.screen()) else {
        return false;
    };
    let (shortest, longest) = (
        screen.minimumRefreshInterval(),
        screen.maximumRefreshInterval(),
    );
    shortest > 0. && longest - shortest < 0.000_1
}

/// Windows and Linux do not say whether the rate can change.
#[cfg(not(target_os = "macos"))]
fn fixed(_: &Window) -> bool {
    false
}
