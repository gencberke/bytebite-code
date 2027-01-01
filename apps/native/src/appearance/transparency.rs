//! Whether the system asks for less transparency. Only Session details are
//! glass in the window (D-105), and they are opaque then.

/// Cheap enough to read each time the window comes forward. Nothing says when
/// it changes.
#[cfg(target_os = "macos")]
pub(super) fn is_reduced() -> bool {
    objc2_app_kit::NSWorkspace::sharedWorkspace().accessibilityDisplayShouldReduceTransparency()
}

/// The switch "Transparency effects" under Accessibility and Colors.
#[cfg(target_os = "windows")]
pub(super) fn is_reduced() -> bool {
    use windows_sys::{
        Win32::System::Registry::{HKEY_CURRENT_USER, RRF_RT_REG_DWORD, RegGetValueW},
        w,
    };
    let mut enabled = 1u32;
    let mut size = size_of::<u32>() as u32;
    // SAFETY: The names end with a zero, and `size` is the size of `enabled`.
    let result = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            w!("Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize"),
            w!("EnableTransparency"),
            RRF_RT_REG_DWORD,
            std::ptr::null_mut(),
            (&raw mut enabled).cast(),
            &mut size,
        )
    };
    result == 0 && enabled == 0
}

/// Linux desktops share no such switch. High contrast is the nearest wish
/// that GNOME and the desktops around it keep.
#[cfg(target_os = "linux")]
pub(super) fn is_reduced() -> bool {
    use gio::prelude::SettingsExt;
    const SCHEMA: &str = "org.gnome.desktop.a11y.interface";
    let known = gio::SettingsSchemaSource::default()
        .and_then(|source| source.lookup(SCHEMA, true))
        .is_some_and(|schema| schema.has_key("high-contrast"));
    known && gio::Settings::new(SCHEMA).boolean("high-contrast")
}

#[cfg(not(any(target_os = "macos", target_os = "windows", target_os = "linux")))]
pub(super) fn is_reduced() -> bool {
    false
}
