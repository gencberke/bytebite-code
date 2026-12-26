//! GTK sizes are logical pixels. Let the compositor choose placement, also
//! after a monitor change. Wayland does not expose global window positions.
use gtk::prelude::{GtkWindowExt, WidgetExt};
use serde::{Deserialize, Serialize};
use std::{
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
};
use tauri::{AppHandle, Manager, WebviewWindow};

#[derive(Clone, Copy, Serialize, Deserialize)]
struct Frame {
    width: i32,
    height: i32,
    maximized: bool,
}

impl Frame {
    fn observe(&mut self, width: i32, height: i32, maximized: bool) {
        self.maximized = maximized;
        if !maximized && valid_size(width, height) {
            self.width = width;
            self.height = height;
        }
    }
}

fn valid_size(width: i32, height: i32) -> bool {
    (800..=16384).contains(&width) && (600..=16384).contains(&height)
}

pub struct FrameStore {
    path: PathBuf,
    frame: Arc<Mutex<Option<Frame>>>,
}

impl FrameStore {
    pub fn new(folder: &Path) -> Self {
        Self {
            path: folder.join("window-frame.json"),
            frame: Arc::default(),
        }
    }
}

pub fn show_restored(window: &WebviewWindow) -> tauri::Result<()> {
    if (!crate::acceptance::ENABLED
        || std::env::var_os("BYTEBITE_CODE_ACCEPTANCE_LAYOUT").is_some())
        && let Some(store) = window.try_state::<FrameStore>()
        && let Ok(native) = window.gtk_window()
    {
        let frame = std::fs::read(&store.path)
            .ok()
            .and_then(|bytes| serde_json::from_slice::<Frame>(&bytes).ok())
            .filter(|frame| valid_size(frame.width, frame.height))
            .unwrap_or(Frame {
                width: 1280,
                height: 850,
                maximized: false,
            });
        native.resize(frame.width, frame.height);
        if frame.maximized {
            native.maximize();
        }
        let current = store.frame.clone();
        *current
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = Some(frame);
        native.connect_size_allocate(move |native, _| {
            if let Ok(mut current) = current.lock()
                && let Some(frame) = current.as_mut()
            {
                let (width, height) = native.size();
                frame.observe(width, height, native.is_maximized());
            }
        });
    }
    window.show()
}

pub fn save_frame(app: &AppHandle) {
    let Some(store) = app.try_state::<FrameStore>() else {
        return;
    };
    let Some(frame) = store.frame.lock().ok().and_then(|frame| *frame) else {
        return;
    };
    let temp = store
        .path
        .with_extension(format!("{}.tmp", std::process::id()));
    if let Ok(mut file) = std::fs::File::create_new(&temp) {
        let written = serde_json::to_writer(&mut file, &frame).is_ok();
        drop(file);
        if !written || std::fs::rename(&temp, &store.path).is_err() {
            let _ = std::fs::remove_file(temp);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn maximized_and_empty_allocations_preserve_the_last_normal_size() {
        let mut frame = Frame {
            width: 1280,
            height: 850,
            maximized: false,
        };
        frame.observe(960, 710, false);
        frame.observe(0, 0, false);
        frame.observe(1920, 1080, true);
        assert_eq!((frame.width, frame.height), (960, 710));
        assert!(frame.maximized);
    }
}
