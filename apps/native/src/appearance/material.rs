//! The system's sidebar material behind a translucent window, as in the beta.
//! GPUI's own blurred window removes the material's tint, and with it the
//! contrast of text over a bright desktop.
use gpui::Window;
use objc2::rc::Retained;
use objc2_app_kit::{
    NSAppearance, NSAppearanceCustomization, NSAppearanceNameAqua, NSAppearanceNameDarkAqua,
    NSAutoresizingMaskOptions, NSView, NSVisualEffectBlendingMode, NSVisualEffectMaterial,
    NSVisualEffectState, NSVisualEffectView, NSWindowOrderingMode,
};
use objc2_foundation::MainThreadMarker;
use raw_window_handle::{HasWindowHandle, RawWindowHandle};

/// Kept while the window is translucent.
pub(super) struct Material(Retained<NSVisualEffectView>);

impl Material {
    pub(super) fn new(window: &Window) -> Option<Self> {
        let handle = HasWindowHandle::window_handle(window).ok()?;
        let RawWindowHandle::AppKit(handle) = handle.as_raw() else {
            return None;
        };
        let main = MainThreadMarker::new()?;
        // SAFETY: GPUI keeps this view alive while its window exists, and both
        // are used on the main thread only.
        let drawn = unsafe { handle.ns_view.cast::<NSView>().as_ref() };
        // SAFETY: The view stays in its window for the length of this call.
        let content = unsafe { drawn.superview() }?;
        let view = NSVisualEffectView::new(main);
        view.setFrame(content.bounds());
        view.setAutoresizingMask(
            NSAutoresizingMaskOptions::ViewWidthSizable
                | NSAutoresizingMaskOptions::ViewHeightSizable,
        );
        view.setMaterial(NSVisualEffectMaterial::Sidebar);
        view.setBlendingMode(NSVisualEffectBlendingMode::BehindWindow);
        // A window in the background keeps the contrast of its text.
        view.setState(NSVisualEffectState::Active);
        content.addSubview_positioned_relativeTo(&view, NSWindowOrderingMode::Below, None);
        Some(Self(view))
    }

    /// The app's own light or dark mode can differ from the system's.
    pub(super) fn follow(&self, dark: bool) {
        // SAFETY: AppKit defines both names for as long as the process runs.
        let name = unsafe {
            if dark {
                NSAppearanceNameDarkAqua
            } else {
                NSAppearanceNameAqua
            }
        };
        self.0
            .setAppearance(NSAppearance::appearanceNamed(name).as_deref());
    }
}

impl Drop for Material {
    fn drop(&mut self) {
        self.0.removeFromSuperview();
    }
}
