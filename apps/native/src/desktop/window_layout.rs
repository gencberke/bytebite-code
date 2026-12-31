//! Device-local chrome. Keep normal window bounds separate from maximization,
//! and user-selected widths separate from the current viewport's constraints.
use super::*;
use bytebite_code_native_client::device_preferences::{
    DevicePreferences, SavedBounds, SavedFrame, SavedLayout, SavedOrigin, SavedSize,
};
use std::sync::Mutex;

pub(crate) struct WindowLayout {
    pub(super) saved: SavedLayout,
    pub(super) filters: activity::ActivityFilters,
}

impl WindowLayout {
    pub(crate) fn load(preferences: &DevicePreferences) -> Self {
        let mut layout = preferences.layout();
        if !(220.0..=500.0).contains(&layout.sidebar_width) {
            layout.sidebar_width = SavedLayout::default().sidebar_width;
        }
        if !(chrome::MIN_PANEL..=900.).contains(&layout.panel_width) {
            layout.panel_width = SavedLayout::default().panel_width;
        }
        layout.collapsed.retain(|key| key.starts_with("projects:"));
        Self {
            saved: layout,
            filters: preferences.filters(),
        }
    }

    pub(crate) fn placement(&self, cx: &App) -> (Option<DisplayId>, WindowBounds) {
        let saved = self.saved.frame.and_then(|f| f.display).and_then(|id| {
            cx.displays()
                .into_iter()
                .find(|d| d.uuid().ok() == Some(id))
        });
        let position = saved.is_some() && !cfg!(target_os = "linux");
        let Some(display) = saved.or_else(|| cx.primary_display()) else {
            return (
                None,
                WindowBounds::centered(None, size(px(1280.), px(850.)), cx),
            );
        };
        let bounds = self.fit(display.visible_bounds(), position);
        (Some(display.id()), bounds)
    }

    fn fit(&self, area: Bounds<Pixels>, position: bool) -> WindowBounds {
        let frame = self.saved.frame.filter(|f| {
            [f.bounds.size.width, f.bounds.size.height]
                .into_iter()
                .all(|n| (1.0..=65535.0).contains(&n))
        });
        let preferred = frame.map_or(size(px(1280.), px(850.)), |f| {
            size(px(f.bounds.size.width), px(f.bounds.size.height))
        });
        let width = preferred.width.max(px(800.)).min(area.size.width);
        let height = preferred.height.max(px(600.)).min(area.size.height);
        let free = size(area.size.width - width, area.size.height - height);
        let offset = if let Some(f) = frame.filter(|_| position) {
            point(
                px(f.bounds.origin.x).max(px(0.)).min(free.width),
                px(f.bounds.origin.y).max(px(0.)).min(free.height),
            )
        } else {
            point(free.width / 2., free.height / 2.)
        };
        let bounds = Bounds::new(area.origin + offset, size(width, height));
        if frame.is_some_and(|f| f.maximized) && cfg!(target_os = "windows") {
            WindowBounds::Maximized(bounds)
        } else {
            WindowBounds::Windowed(bounds)
        }
    }
}

// GPUI reports a minimized maximized window as Windowed. Windows retains
// the intended restore state separately from the normal rectangle.
#[cfg(target_os = "windows")]
fn restore_maximized(window: &Window) -> bool {
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    use windows::Win32::{
        Foundation::HWND,
        UI::WindowsAndMessaging::{GetWindowPlacement, WINDOWPLACEMENT, WPF_RESTORETOMAXIMIZED},
    };
    let Ok(handle) = HasWindowHandle::window_handle(window) else {
        return false;
    };
    let RawWindowHandle::Win32(handle) = handle.as_raw() else {
        return false;
    };
    let mut placement = WINDOWPLACEMENT {
        length: size_of::<WINDOWPLACEMENT>() as u32,
        ..Default::default()
    };
    // SAFETY: GPUI owns the live window on this thread and the initialized
    // placement buffer remains valid throughout the call.
    unsafe {
        GetWindowPlacement(HWND(handle.hwnd.get() as *mut _), &mut placement).is_ok()
            && placement.flags.contains(WPF_RESTORETOMAXIMIZED)
    }
}

pub(super) struct Store {
    frame: Option<SavedFrame>,
    pending: Option<Task<()>>,
    revision: u64,
    written: Arc<Mutex<u64>>,
}

impl Store {
    pub(super) fn new(frame: Option<SavedFrame>) -> Self {
        Self {
            frame,
            pending: None,
            revision: 0,
            written: Default::default(),
        }
    }
}

impl Desktop {
    pub(crate) fn capture_frame(&mut self, window: &Window, cx: &App) {
        let Some(display) = window.display(cx) else {
            return;
        };
        let state = window.window_bounds();
        let mut bounds = state.get_bounds();
        if bounds.size.width <= px(0.) || bounds.size.height <= px(0.) {
            return;
        }
        bounds.origin -= display.visible_bounds().origin;
        let maximized = matches!(state, WindowBounds::Maximized(_));
        #[cfg(target_os = "windows")]
        let maximized = maximized || restore_maximized(window);
        self.window_layout.frame = Some(SavedFrame {
            display: display.uuid().ok(),
            // Coordinates are relative to the display, even if it moves.
            bounds: SavedBounds {
                origin: SavedOrigin {
                    x: bounds.origin.x.as_f32(),
                    y: bounds.origin.y.as_f32(),
                },
                size: SavedSize {
                    width: bounds.size.width.as_f32(),
                    height: bounds.size.height.as_f32(),
                },
            },
            maximized,
        });
    }

    fn layout_write(&mut self, cx: &App) -> impl FnOnce() -> bool + Send + 'static + use<> {
        let layout = SavedLayout {
            frame: self.window_layout.frame,
            sidebar: self.state(cx).sidebar,
            sidebar_width: self.state(cx).sidebar_width,
            panel_width: self.panel_width,
            collapsed: self
                .sidebar
                .read(cx)
                .collapsed
                .iter()
                .filter(|key| key.starts_with("projects:"))
                .cloned()
                .collect(),
        };
        self.window_layout.revision += 1;
        let revision = self.window_layout.revision;
        let written = self.window_layout.written.clone();
        let preferences = self.host.device_preferences();
        move || {
            // A delayed resize must never overwrite the final quit snapshot.
            if let Ok(mut current) = written.lock()
                && *current < revision
            {
                *current = revision;
                return preferences.save_layout(&layout).is_ok();
            }
            false
        }
    }

    pub(super) fn schedule_layout(&mut self, window: &Window, cx: &mut Cx) {
        if self.close_phase.finishing() {
            return;
        }
        self.window_layout.pending = Some(cx.spawn_in(window, async move |this, cx| {
            cx.background_executor()
                .timer(Duration::from_millis(350))
                .await;
            if let Ok(write) = this.update_in(cx, |this, window, cx| {
                this.capture_frame(window, cx);
                this.layout_write(cx)
            }) {
                let _ = tokio::task::spawn_blocking(write).await;
            }
        }));
    }

    pub(super) fn flush_layout(&mut self, cx: &App) -> bool {
        self.window_layout.pending = None;
        self.layout_write(cx)()
    }
}

#[cfg(test)]
mod tests {
    use super::{
        DevicePreferences, SavedBounds, SavedFrame, SavedLayout, SavedOrigin, SavedSize,
        WindowLayout,
    };
    use gpui::{Bounds, WindowBounds, point, px, size};
    use std::collections::HashSet;

    #[test]
    fn fits_changed_displays_without_replacing_the_preferred_widths() {
        let (preferences, _directory) = DevicePreferences::temporary();
        let layout = SavedLayout {
            frame: Some(SavedFrame {
                display: None,
                bounds: SavedBounds {
                    origin: SavedOrigin { x: 1900., y: -80. },
                    size: SavedSize {
                        width: 1000.,
                        height: 850.,
                    },
                },
                maximized: true,
            }),
            sidebar: false,
            sidebar_width: 460.,
            panel_width: 790.,
            collapsed: HashSet::from(["projects:recents".into(), "projects:one".into()]),
        };
        preferences.save_layout(&layout).unwrap();
        let restored_layout = WindowLayout::load(&preferences);
        let area = Bounds::new(point(px(-1200.), px(40.)), size(px(1200.), px(700.)));
        let restored = restored_layout.fit(area, true);
        assert_eq!(
            restored.get_bounds(),
            Bounds::new(point(px(-1000.), px(40.)), size(px(1000.), px(700.)))
        );
        assert_eq!(
            matches!(restored, WindowBounds::Maximized(_)),
            cfg!(target_os = "windows")
        );
        assert_eq!(
            restored_layout.fit(area, false).get_bounds().origin,
            point(px(-1100.), px(40.))
        );
        assert!(!restored_layout.saved.sidebar);
        assert_eq!(
            (
                restored_layout.saved.sidebar_width,
                restored_layout.saved.panel_width
            ),
            (460., 790.)
        );
        assert_eq!(restored_layout.saved.collapsed, layout.collapsed);
    }
}
