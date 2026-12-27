//! The window's side of the appearance preferences: light or dark for native chrome and the
//! window material that shows through translucent surfaces. The webview paints the tokens; the
//! host owns only what the webview cannot draw.

#[cfg(target_os = "macos")]
use bytebite_code_contracts::Translucency;
use bytebite_code_contracts::{
    APPEARANCE_SETTING_KEY, AppearanceMode, AppearancePreferences, EngineUpdate,
};
use bytebite_code_engine::Engine;
#[cfg(target_os = "macos")]
use tauri::utils::config::WindowEffectsConfig;
#[cfg(target_os = "macos")]
use tauri::window::{Effect, EffectState};
use tauri::{Theme, WebviewWindow};
use tokio::sync::broadcast::error::RecvError;

#[cfg(windows)]
mod frame;
#[cfg(target_os = "linux")]
#[path = "window_appearance/gtk_frame.rs"]
mod frame;
#[cfg(target_os = "linux")]
pub(crate) mod wayland_blur;
#[cfg(any(windows, target_os = "linux"))]
pub use frame::{FrameStore, save_frame, show_restored};

/// Minimizing the HWND alone leaves WebView2 drawing and reporting a
/// visible document. An undecorated window can retain a nonzero client
/// area while iconic, so follow the actual minimize and restore state.
#[cfg(windows)]
pub(crate) fn follow_minimize(window: &WebviewWindow) {
    use std::sync::atomic::{AtomicBool, Ordering};
    let view = window.clone();
    let minimized = AtomicBool::new(false);
    window.on_window_event(move |event| {
        if let tauri::WindowEvent::Resized(size) = event {
            let hidden = view
                .is_minimized()
                .unwrap_or(size.width == 0 || size.height == 0);
            if minimized.swap(hidden, Ordering::Relaxed) != hidden {
                let _ = view.with_webview(move |platform| {
                    // SAFETY: Tauri runs the callback on the controller's UI
                    // thread. No COM reference escapes it.
                    let _ = unsafe { platform.controller().SetIsVisible(!hidden) };
                });
            }
        }
    });
}

/// The saved preferences, or the defaults when none are saved or the store is unavailable.
pub fn saved(engine: &Engine) -> AppearancePreferences {
    engine
        .read_settings()
        .ok()
        .and_then(|snapshot| {
            snapshot
                .settings
                .into_iter()
                .find(|setting| setting.key == APPEARANCE_SETTING_KEY)
        })
        .map(|setting| AppearancePreferences::from_setting(&setting.value))
        .unwrap_or_default()
}

/// AppKit restores the frame in screen coordinates and tracks subsequent moves and resizes.
#[cfg(target_os = "macos")]
pub fn show_restored(window: &WebviewWindow) -> tauri::Result<()> {
    let name = if crate::acceptance::ENABLED {
        let Ok(name) = std::env::var("BYTEBITE_CODE_ACCEPTANCE_LAYOUT") else {
            return window.show();
        };
        name
    } else {
        "ByteBiteMain".to_owned()
    };
    // Setup runs on the main thread. AppKit needs the window on a screen
    // to restore its origin. Order it in transparently until the frame is set.
    if let Ok(handle) = window.ns_window()
        && let Some(native) = unsafe { handle.cast::<objc2_app_kit::NSWindow>().as_ref() }
    {
        let alpha = native.alphaValue();
        native.setAlphaValue(0.);
        native.makeKeyAndOrderFront(None);
        let name = objc2_foundation::NSString::from_str(&name);
        native.setFrameUsingName(&name);
        native.setFrameAutosaveName(&name);
        native.setAlphaValue(alpha);
        return Ok(());
    }
    window.show()
}

fn apply_theme(window: &WebviewWindow, mode: AppearanceMode) {
    let theme = match mode {
        AppearanceMode::System => None,
        AppearanceMode::Light => Some(Theme::Light),
        AppearanceMode::Dark => Some(Theme::Dark),
    };
    let _ = window.set_theme(theme);
}

#[cfg(target_os = "macos")]
fn apply_material(window: &WebviewWindow, translucency: Translucency) {
    let material = match translucency {
        Translucency::Off => None,
        // The system's sidebar material (NSVisualEffectView): blurs the desktop once in
        // WindowServer without Liquid Glass's continuous idle GPU cost; the webview's CSS
        // opacity tokens set the 10% / 20% / 30% / 40% / 60% / 80% transparency level (GEN-47, D-66).
        Translucency::Min
        | Translucency::Low
        | Translucency::MediumLow
        | Translucency::Medium
        | Translucency::High
        | Translucency::Max => Some(Effect::Sidebar),
    };
    let effects = material.map(|effect| WindowEffectsConfig {
        effects: vec![effect],
        // Keep the material when the window is in the background, so text contrast stays put.
        state: Some(EffectState::Active),
        radius: None,
        color: None,
        interactive: false,
    });
    let opaque = effects.is_none();
    // Measurement builds only (GEN-228): keep the transparent window but drop the native
    // material, so a run can separate the material's cost from the window's transparency.
    #[cfg(feature = "measure")]
    let effects = if std::env::var_os("BYTEBITE_CODE_MEASURE_WINDOW_MATERIAL")
        .is_some_and(|value| value == "none")
    {
        None
    } else {
        effects
    };
    let _ = window.with_webview(move |view| {
        use objc2_app_kit::{NSColor, NSWindow};

        // Tauri calls this closure on the main thread. The webview owns this NSWindow
        // for the duration of the callback; never carry its pointer outside the closure.
        let Some(native) = (unsafe { view.ns_window().cast::<NSWindow>().as_ref() }) else {
            return;
        };
        // A visually solid but non-opaque window still makes WindowServer composite
        // the desktop underneath it. Use a real opaque backing until material is enabled.
        // With a material, fill the window with its own color at 1% alpha rather than
        // clear: a non-opaque, shadowed window with fully clear pixels makes WindowServer
        // redraw it about 55 times a second at rest (up to 75% device GPU on an M2),
        // and the faint fill brings that to zero without a visible change (GEN-228).
        let color = if opaque {
            NSColor::windowBackgroundColor()
        } else {
            NSColor::windowBackgroundColor().colorWithAlphaComponent(0.01)
        };
        // Measurement builds only (GEN-228): restore the fully clear backing, so a run
        // can reproduce the redraw cost the faint fill removes.
        #[cfg(feature = "measure")]
        let color = if !opaque
            && std::env::var_os("BYTEBITE_CODE_MEASURE_WINDOW_BACKGROUND")
                .is_some_and(|value| value == "clear")
        {
            NSColor::clearColor()
        } else {
            color
        };
        native.setBackgroundColor(Some(&color));
        native.setOpaque(opaque);
        // Measurement builds only (GEN-228): drop the window shadow, so a run can test
        // whether a non-opaque window's shadow keeps WindowServer compositing at rest.
        #[cfg(feature = "measure")]
        if std::env::var_os("BYTEBITE_CODE_MEASURE_WINDOW_SHADOW")
            .is_some_and(|value| value == "none")
        {
            native.setHasShadow(false);
        }
        // Measurement builds only (GEN-228): mark the window opaque while it keeps its
        // material, so a run can tell the window's opacity flag from what it draws.
        #[cfg(feature = "measure")]
        if std::env::var_os("BYTEBITE_CODE_MEASURE_WINDOW_OPAQUE")
            .is_some_and(|value| value == "true")
        {
            native.setOpaque(true);
        }
        #[cfg(feature = "acceptance")]
        {
            crate::acceptance::record_window_opacity(native.isOpaque());
            crate::acceptance::record_window_shadow(native.hasShadow());
        }
    });
    let _ = window.set_effects(effects);
}

/// Applies the saved preferences now and again whenever they change.
pub fn follow(engine: Engine, window: WebviewWindow) {
    // Subscribe before reading, so a change between the two is not missed.
    let mut events = engine.subscribe().events;
    let mut current = saved(&engine);
    apply_theme(&window, current.mode);
    #[cfg(target_os = "macos")]
    apply_material(&window, current.translucency);
    #[cfg(target_os = "linux")]
    let blur = wayland_blur::WindowBlur::attach(&window, current.translucent());
    tauri::async_runtime::spawn(async move {
        loop {
            let next = match events.recv().await {
                Ok(event) => match event.update {
                    EngineUpdate::SettingChanged { setting }
                        if setting.key == APPEARANCE_SETTING_KEY =>
                    {
                        AppearancePreferences::from_setting(&setting.value)
                    }
                    EngineUpdate::SettingRemoved { key } if key == APPEARANCE_SETTING_KEY => {
                        AppearancePreferences::default()
                    }
                    _ => continue,
                },
                Err(RecvError::Lagged(_)) => saved(&engine),
                Err(RecvError::Closed) => break,
            };
            if next.mode != current.mode {
                apply_theme(&window, next.mode);
            }
            // Tauri replaces the native material view on every set_effects call; stepping between
            // the levels keeps the same NSVisualEffectView backing and changes only CSS alpha.
            #[cfg(target_os = "macos")]
            if next.translucent() != current.translucent() {
                apply_material(&window, next.translucency);
            }
            #[cfg(target_os = "linux")]
            if next.translucent() != current.translucent() {
                blur.set(&window, next.translucent());
            }
            current = next;
        }
    });
}
