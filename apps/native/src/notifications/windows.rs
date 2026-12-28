//! Windows toasts from an installed app (W5). Windows shows a desktop app's toasts only under an
//! AppUserModelID that a Start menu shortcut carries; the installer puts the bundle identifier on
//! the app's shortcut, so a build without that shortcut, such as a development binary, reports
//! notifications as unavailable and never calls the toast platform.
//!
//! Windows has no permission prompt: the person allows or blocks the app in Settings › System ›
//! Notifications, which the notifier's setting reports. A toast is tagged by its Session in one
//! group, so a newer one replaces it and removal finds it; its click handler lives as long as the
//! toast is tracked and reports the Session while the app runs. An unpackaged app uses an overlay
//! on its taskbar button for the number of Sessions needing attention.

use super::{Notification, NotificationSink, Permission};
use async_channel::Sender;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};
use windows::Data::Xml::Dom::XmlDocument;
use windows::Foundation::TypedEventHandler;
use windows::UI::Notifications::{
    NotificationSetting, ToastNotification, ToastNotificationManager, ToastNotifier,
};
use windows::Win32::Foundation::PROPERTYKEY;
use windows::Win32::System::Com::StructuredStorage::{PropVariantClear, PropVariantToStringAlloc};
use windows::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, CoCreateInstance, IPersistFile, STGM_READ,
};
use windows::Win32::System::Com::{CoIncrementMTAUsage, CoTaskMemFree};
use windows::Win32::UI::Shell::PropertiesSystem::{
    GPS_DEFAULT, IPropertyStore, SHGetPropertyStoreFromParsingName,
};
use windows::Win32::UI::Shell::{IShellLinkW, ITaskbarList3, ShellLink, TaskbarList};
use windows::core::Interface;
use windows::core::{GUID, HSTRING, IInspectable};

/// Every Session's toast shares one group; the Session id is its tag.
const GROUP: &str = "sessions";
/// `PKEY_AppUserModel_ID`: the AppUserModelID a shortcut carries.
const APP_USER_MODEL_ID: PROPERTYKEY = PROPERTYKEY {
    fmtid: GUID::from_u128(0x9f4c2855_9f79_4b39_a8d0_e1d42de1d5f3),
    pid: 5,
};

/// The toast platform for an identity Windows knows.
struct Registered {
    id: HSTRING,
    notifier: ToastNotifier,
}

pub(crate) struct Center {
    clicks: Sender<String>,
    badges: Sender<usize>,
    /// Decided on first use, off the main thread: whether the installer's shortcut names this
    /// app's identity.
    registered: OnceLock<Option<Registered>>,
    /// The toasts this run shows, by Session. A toast's click handler lives as long as it does.
    toasts: Mutex<BTreeMap<String, ToastNotification>>,
}

impl Center {
    pub(super) fn start(clicks: Sender<String>, badges: Sender<usize>) -> Self {
        Self {
            clicks,
            badges,
            registered: OnceLock::new(),
            toasts: Mutex::default(),
        }
    }

    fn registered(&self) -> Option<&Registered> {
        self.registered
            .get_or_init(|| {
                // Workers have no COM apartment of their own; the process MTA serves them.
                unsafe { CoIncrementMTAUsage() }.ok()?;
                if !installed_shortcut(super::IDENTIFIER, "ByteBite Code Native") {
                    return None;
                }
                let id = HSTRING::from(super::IDENTIFIER);
                let notifier = ToastNotificationManager::CreateToastNotifierWithId(&id).ok()?;
                Some(Registered { id, notifier })
            })
            .as_ref()
    }

    fn forget(&self, session_id: &str) -> Option<ToastNotification> {
        self.toasts.lock().ok()?.remove(session_id)
    }
}

/// The installer's Start menu shortcut, for the current user or every user, directly under
/// Programs or in a Start menu folder, carrying this app's identity.
fn installed_shortcut(identifier: &str, product_name: &str) -> bool {
    let file = format!("{product_name}.lnk");
    ["APPDATA", "ProgramData"]
        .into_iter()
        .filter_map(std::env::var_os)
        .map(|root| PathBuf::from(root).join(r"Microsoft\Windows\Start Menu\Programs"))
        .flat_map(|programs| {
            let folders = std::fs::read_dir(&programs)
                .into_iter()
                .flatten()
                .flatten()
                .map(|entry| entry.path())
                .filter(|path| path.is_dir());
            std::iter::once(programs.clone())
                .chain(folders)
                .map(|folder| folder.join(&file))
                .collect::<Vec<_>>()
        })
        .any(|shortcut| shortcut_identity(&shortcut).as_deref() == Some(identifier))
}

fn shortcut_identity(shortcut: &Path) -> Option<String> {
    if !shortcut.is_file() {
        return None;
    }
    unsafe {
        // Read the installer link without resolving it interactively or
        // executing it. A matching ID alone could belong to a different build.
        let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER).ok()?;
        let persist: IPersistFile = link.cast().ok()?;
        persist.Load(&HSTRING::from(shortcut), STGM_READ).ok()?;
        let mut path = vec![0u16; 32768];
        link.GetPath(&mut path, std::ptr::null_mut(), 0).ok()?;
        let target = String::from_utf16(&path[..path.iter().position(|c| *c == 0)?]).ok()?;
        if !Path::new(&target).is_absolute()
            || target.starts_with(r"\")
            || std::fs::canonicalize(target).ok()?
                != std::fs::canonicalize(std::env::current_exe().ok()?).ok()?
        {
            return None;
        }
        let store: IPropertyStore =
            SHGetPropertyStoreFromParsingName(&HSTRING::from(shortcut), None, GPS_DEFAULT).ok()?;
        let mut value = store.GetValue(&APP_USER_MODEL_ID).ok()?;
        let text = PropVariantToStringAlloc(&value);
        let _ = PropVariantClear(&mut value);
        let text = text.ok()?;
        let identity = text.to_string().ok();
        CoTaskMemFree(Some(text.0 as *const _));
        identity
    }
}

fn escape(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&apos;")
}

fn toast(
    notification: &Notification,
    clicks: Sender<String>,
) -> windows::core::Result<ToastNotification> {
    let content = format!(
        "<toast launch=\"{}\"><visual><binding template=\"ToastGeneric\"><text>{}</text><text>{}</text></binding></visual></toast>",
        escape(&notification.session_id),
        escape(notification.title),
        escape(&notification.body),
    );
    let document = XmlDocument::new()?;
    document.LoadXml(&HSTRING::from(content))?;
    let toast = ToastNotification::CreateToastNotification(&document)?;
    toast.SetTag(&HSTRING::from(&notification.session_id))?;
    toast.SetGroup(&HSTRING::from(GROUP))?;
    // Nothing is delivered after Quit; a toast an earlier run left need not outlive a restart.
    toast.SetExpiresOnReboot(true)?;
    let session_id = notification.session_id.clone();
    toast.Activated(&TypedEventHandler::<ToastNotification, IInspectable>::new(
        move |_, _| {
            let _ = clicks.try_send(session_id.clone());
            Ok(())
        },
    ))?;
    Ok(toast)
}

impl NotificationSink for Center {
    fn permission(&self) -> Permission {
        let Some(registered) = self.registered() else {
            return Permission::Unavailable;
        };
        match registered.notifier.Setting() {
            Ok(NotificationSetting::Enabled) => Permission::Authorized,
            Ok(_) => Permission::Denied,
            Err(_) => Permission::Unavailable,
        }
    }

    /// Windows never asks: the setting is already decided.
    fn request_permission(&self) -> Permission {
        self.permission()
    }

    fn show(&self, notification: &Notification) -> Result<(), String> {
        let registered = self
            .registered()
            .ok_or("Notifications are unavailable in this build.")?;
        let failed = |error: windows::core::Error| {
            format!("Windows did not show the notification: {}", error.message())
        };
        let toast = toast(notification, self.clicks.clone()).map_err(failed)?;
        registered.notifier.Show(&toast).map_err(failed)?;
        if let Ok(mut toasts) = self.toasts.lock() {
            toasts.insert(notification.session_id.clone(), toast);
        }
        Ok(())
    }

    fn remove(&self, session_ids: &[String]) {
        let Some(registered) = self.registered() else {
            return;
        };
        let history = ToastNotificationManager::History().ok();
        let group = HSTRING::from(GROUP);
        for session_id in session_ids {
            if let Some(toast) = self.forget(session_id) {
                let _ = registered.notifier.Hide(&toast);
            }
            if let Some(history) = &history {
                let _ = history.RemoveGroupedTagWithId(
                    &HSTRING::from(session_id),
                    &group,
                    &registered.id,
                );
            }
        }
    }

    fn remove_all(&self) {
        let Some(registered) = self.registered() else {
            return;
        };
        let toasts = self
            .toasts
            .lock()
            .map(|mut toasts| std::mem::take(&mut *toasts))
            .unwrap_or_default();
        for toast in toasts.values() {
            let _ = registered.notifier.Hide(toast);
        }
        if let Ok(history) = ToastNotificationManager::History() {
            let _ = history.ClearWithId(&registered.id);
        }
    }

    fn set_badge(&self, count: usize) {
        let _ = self.badges.try_send(count);
    }
}

// Use the borrowed GPUI handle only in its own window update. Explorer
// copies the icon, so release it before returning to the event loop.
pub(super) fn taskbar_count(window: &gpui::Window, count: usize) {
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    use windows::Win32::{
        Foundation::HWND,
        UI::WindowsAndMessaging::{CreateIcon, DestroyIcon, HICON},
    };
    let Ok(handle) = HasWindowHandle::window_handle(window) else {
        return;
    };
    let RawWindowHandle::Win32(handle) = handle.as_raw() else {
        return;
    };
    let hwnd = HWND(handle.hwnd.get() as *mut _);
    unsafe {
        let Ok(bar): windows::core::Result<ITaskbarList3> =
            CoCreateInstance(&TaskbarList, None, CLSCTX_INPROC_SERVER)
        else {
            return;
        };
        if bar.HrInit().is_err() {
            return;
        }
        let icon = if let Some(pixels) = overlay(count) {
            // 32x32 single-bit mask and a 32-bit BGRA image.
            let mask = [0u8; 128];
            let Ok(icon) = CreateIcon(None, 32, 32, 1, 32, mask.as_ptr(), pixels.as_ptr()) else {
                return;
            };
            icon
        } else {
            HICON::default()
        };
        let _ = bar.SetOverlayIcon(hwnd, icon, &HSTRING::from(count.to_string()));
        if count > 0 {
            let _ = DestroyIcon(icon);
        }
    }
}

fn overlay(count: usize) -> Option<Vec<u8>> {
    if count == 0 {
        return None;
    }
    // The taskbar can display as few as 16 physical pixels. Use a high
    // contrast, outlined counter with fixed strokes and no font dependency.
    const GLYPHS: [[u8; 5]; 11] = [
        [7, 5, 5, 5, 7],
        [2, 6, 2, 2, 7],
        [7, 1, 7, 4, 7],
        [7, 1, 7, 1, 7],
        [5, 5, 7, 1, 1],
        [7, 4, 7, 1, 7],
        [7, 4, 7, 5, 7],
        [7, 1, 2, 2, 2],
        [7, 5, 7, 5, 7],
        [7, 5, 7, 1, 7],
        [0, 2, 7, 2, 0],
    ];
    let mut pixels = vec![0; 32 * 32 * 4];
    let label: &[usize] = match count {
        1..=9 => &[count],
        10..=99 => &[count / 10, count % 10],
        _ => &[9, 9, 10],
    };
    let width = if label.len() == 3 { 2 } else { 4 };
    let left = (32 - (4 * label.len() - 1) * width) / 2;
    for y in 0..32usize {
        for x in 0..32usize {
            let dx = 2 * x.min(31 - x) + 1;
            let dy = 2 * y.min(31 - y) + 1;
            let radius = 20usize.saturating_sub(dx).pow(2) + 20usize.saturating_sub(dy).pow(2);
            if radius > 400 {
                continue;
            }
            let ink = if x >= left && (6..26).contains(&y) {
                let column = (x - left) / width;
                label.get(column / 4).is_some_and(|digit| {
                    column % 4 < 3 && GLYPHS[*digit][(y - 6) / 4] & (4 >> (column % 4)) != 0
                })
            } else {
                false
            };
            let tone = if ink || dx < 4 || dy < 4 || radius > 256 {
                22
            } else {
                250
            };
            let i = 4 * (32 * y + x);
            pixels[i..i + 4].copy_from_slice(&[tone, tone, tone, 255]);
        }
    }
    Some(pixels)
}
