//! Device-local chrome. Keep normal window bounds separate from maximization,
//! and user-selected widths separate from the current viewport's constraints.
use super::*;
use serde::{Deserialize, Serialize};
use std::{fs, io, path::Path, sync::Mutex};

const FILE: &str = "window-layout.json";
const MAX_BYTES: u64 = 1024 * 1024;

#[derive(Clone, Copy, Deserialize, Serialize)]
pub(super) struct Frame {
    display: Option<Uuid>,
    // Logical coordinates relative to the display, so moving a monitor
    // doesn't strand the window at its old global desktop coordinates.
    bounds: Bounds<Pixels>,
    maximized: bool,
}

#[derive(Deserialize, Serialize)]
#[serde(default)]
pub(crate) struct WindowLayout {
    pub(super) frame: Option<Frame>,
    pub(super) sidebar: bool,
    pub(super) sidebar_width: f32,
    pub(super) panel_width: f32,
    pub(super) collapsed: HashSet<String>,
}

impl Default for WindowLayout {
    fn default() -> Self {
        Self {
            frame: None,
            sidebar: true,
            sidebar_width: 280.,
            panel_width: 480.,
            collapsed: HashSet::new(),
        }
    }
}

impl WindowLayout {
    pub(crate) fn load(directory: &Path) -> Self {
        let path = directory.join(FILE);
        let mut layout = fs::symlink_metadata(&path)
            .ok()
            .filter(|m| m.is_file() && m.len() <= MAX_BYTES)
            .and_then(|_| fs::read(path).ok())
            .and_then(|bytes| serde_json::from_slice::<Self>(&bytes).ok())
            .unwrap_or_default();
        if !(220.0..=500.0).contains(&layout.sidebar_width) {
            layout.sidebar_width = Self::default().sidebar_width;
        }
        if !(chrome::MIN_PANEL..=900.).contains(&layout.panel_width) {
            layout.panel_width = Self::default().panel_width;
        }
        layout.collapsed.retain(|key| key.starts_with("projects:"));
        layout
    }

    pub(crate) fn placement(&self, cx: &App) -> (Option<DisplayId>, WindowBounds) {
        let saved = self.frame.and_then(|f| f.display).and_then(|id| {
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
        let frame = self.frame.filter(|f| {
            [f.bounds.size.width, f.bounds.size.height]
                .into_iter()
                .all(|n| (1.0..=65535.0).contains(&n.as_f32()))
        });
        let preferred = frame.map_or(size(px(1280.), px(850.)), |f| f.bounds.size);
        let width = preferred.width.max(px(800.)).min(area.size.width);
        let height = preferred.height.max(px(600.)).min(area.size.height);
        let free = size(area.size.width - width, area.size.height - height);
        let offset = if let Some(f) = frame.filter(|_| position) {
            point(
                f.bounds.origin.x.max(px(0.)).min(free.width),
                f.bounds.origin.y.max(px(0.)).min(free.height),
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

    fn save(&self, directory: &Path) -> io::Result<()> {
        let mut file = tempfile::NamedTempFile::new_in(directory)?;
        serde_json::to_writer(file.as_file_mut(), self)?;
        if file.as_file().metadata()?.len() > MAX_BYTES {
            return Err(io::Error::other("Window layout is too large."));
        }
        file.as_file().sync_all()?;
        file.persist(directory.join(FILE))?;
        Ok(())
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
    frame: Option<Frame>,
    pending: Option<Task<()>>,
    revision: u64,
    written: Arc<Mutex<u64>>,
}

impl Store {
    pub(super) fn new(frame: Option<Frame>) -> Self {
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
        self.window_layout.frame = Some(Frame {
            display: display.uuid().ok(),
            bounds,
            maximized,
        });
    }

    fn layout_write(&mut self) -> impl FnOnce() + Send + 'static + use<> {
        let layout = WindowLayout {
            frame: self.window_layout.frame,
            sidebar: self.sidebar,
            sidebar_width: self.sidebar_width,
            panel_width: self.panel_width,
            collapsed: self
                .collapsed
                .iter()
                .filter(|key| key.starts_with("projects:"))
                .cloned()
                .collect(),
        };
        self.window_layout.revision += 1;
        let revision = self.window_layout.revision;
        let written = self.window_layout.written.clone();
        let directory = self.host.directory.clone();
        move || {
            // A delayed resize must never overwrite the final quit snapshot.
            if let Ok(mut current) = written.lock()
                && *current < revision
            {
                *current = revision;
                let _ = layout.save(&directory);
            }
        }
    }

    pub(super) fn schedule_layout(&mut self, window: &Window, cx: &mut Cx) {
        self.window_layout.pending = Some(cx.spawn_in(window, async move |this, cx| {
            cx.background_executor()
                .timer(Duration::from_millis(350))
                .await;
            if let Ok(write) = this.update_in(cx, |this, window, cx| {
                this.capture_frame(window, cx);
                this.layout_write()
            }) {
                let _ = tokio::task::spawn_blocking(write).await;
            }
        }));
    }

    pub(super) fn flush_layout(&mut self) {
        self.window_layout.pending = None;
        self.layout_write()();
    }
}

#[cfg(test)]
mod tests {
    use super::{Frame, WindowLayout};
    use gpui::{Bounds, WindowBounds, point, px, size};
    use std::collections::HashSet;

    #[test]
    fn fits_changed_displays_without_replacing_the_preferred_widths() {
        let directory = tempfile::tempdir().unwrap();
        let layout = WindowLayout {
            frame: Some(Frame {
                display: None,
                bounds: Bounds::new(point(px(1900.), px(-80.)), size(px(1000.), px(850.))),
                maximized: true,
            }),
            sidebar: false,
            sidebar_width: 460.,
            panel_width: 790.,
            collapsed: HashSet::from(["projects:recents".into(), "projects:one".into()]),
        };
        layout.save(directory.path()).unwrap();
        let saved = WindowLayout::load(directory.path());
        let area = Bounds::new(point(px(-1200.), px(40.)), size(px(1200.), px(700.)));
        let restored = saved.fit(area, true);
        assert_eq!(
            restored.get_bounds(),
            Bounds::new(point(px(-1000.), px(40.)), size(px(1000.), px(700.)))
        );
        assert_eq!(
            matches!(restored, WindowBounds::Maximized(_)),
            cfg!(target_os = "windows")
        );
        assert_eq!(
            saved.fit(area, false).get_bounds().origin,
            point(px(-1100.), px(40.))
        );
        assert!(!saved.sidebar);
        assert_eq!((saved.sidebar_width, saved.panel_width), (460., 790.));
        assert_eq!(saved.collapsed, layout.collapsed);
    }
}
