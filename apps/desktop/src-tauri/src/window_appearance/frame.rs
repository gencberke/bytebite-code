//! Keep Win32 workspace coordinates together. SetWindowPlacement also
//! moves a window back on screen when its old monitor is no longer present.
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use tauri::{AppHandle, Manager, WebviewWindow};
use windows_sys::Win32::{
    Foundation::RECT,
    UI::WindowsAndMessaging::{
        GetWindowPlacement, SW_SHOWMAXIMIZED, SW_SHOWNORMAL, SetWindowPlacement, WINDOWPLACEMENT,
        WPF_RESTORETOMAXIMIZED,
    },
};

pub struct FrameStore(PathBuf);

impl FrameStore {
    pub fn new(folder: &Path) -> Self {
        Self(folder.join("window-frame.json"))
    }
}

#[derive(Serialize, Deserialize)]
struct Frame {
    left: i32,
    top: i32,
    width: i32,
    height: i32,
    maximized: bool,
}

impl Frame {
    fn placement(self) -> Option<WINDOWPLACEMENT> {
        if !(1..=65535).contains(&self.width) || !(1..=65535).contains(&self.height) {
            return None;
        }
        Some(WINDOWPLACEMENT {
            length: size_of::<WINDOWPLACEMENT>() as u32,
            showCmd: if self.maximized {
                SW_SHOWMAXIMIZED
            } else {
                SW_SHOWNORMAL
            } as u32,
            rcNormalPosition: RECT {
                left: self.left,
                top: self.top,
                right: self.left.checked_add(self.width)?,
                bottom: self.top.checked_add(self.height)?,
            },
            ..Default::default()
        })
    }
}

fn enabled() -> bool {
    !crate::acceptance::ENABLED || std::env::var_os("BYTEBITE_CODE_ACCEPTANCE_LAYOUT").is_some()
}

pub fn show_restored(window: &WebviewWindow) -> tauri::Result<()> {
    if enabled()
        && let Some(store) = window.try_state::<FrameStore>()
        && let Ok(bytes) = std::fs::read(&store.0)
        && let Ok(frame) = serde_json::from_slice::<Frame>(&bytes)
        && let Some(placement) = frame.placement()
        && let Ok(hwnd) = window.hwnd()
        // SAFETY: the main thread owns this window and the initialized placement.
        && unsafe { SetWindowPlacement(hwnd.0, &placement) } != 0
    {
        return Ok(());
    }
    window.show()
}

pub fn save_frame(app: &AppHandle) {
    if !enabled() {
        return;
    }
    let Some(store) = app.try_state::<FrameStore>() else {
        return;
    };
    let Some(window) = app.get_webview_window("main") else {
        return;
    };
    let Ok(hwnd) = window.hwnd() else { return };
    let mut placement = WINDOWPLACEMENT {
        length: size_of::<WINDOWPLACEMENT>() as u32,
        ..Default::default()
    };
    // SAFETY: this is the main window's close/exit callback. The output buffer lives through the call.
    if unsafe { GetWindowPlacement(hwnd.0, &mut placement) } == 0 {
        return;
    }
    let rect = placement.rcNormalPosition;
    let frame = Frame {
        left: rect.left,
        top: rect.top,
        width: rect.right.saturating_sub(rect.left),
        height: rect.bottom.saturating_sub(rect.top),
        maximized: placement.showCmd == SW_SHOWMAXIMIZED as u32
            || placement.flags & WPF_RESTORETOMAXIMIZED != 0,
    };
    // Restoration is optional. Never let a failed save block shutdown.
    let temp = store
        .0
        .with_extension(format!("{}.tmp", std::process::id()));
    if let Ok(mut file) = std::fs::File::create_new(&temp) {
        let written = serde_json::to_writer(&mut file, &frame).is_ok();
        drop(file);
        if !written || std::fs::rename(&temp, &store.0).is_err() {
            let _ = std::fs::remove_file(temp);
        }
    }
}
