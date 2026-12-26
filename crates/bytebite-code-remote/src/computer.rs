//! How this computer introduces itself: the name its owner already gave it and
//! whether it carries a battery. Both are display hints and never grant access.
use bytebite_code_contracts::RemoteDeviceKind;

/// Read once: the status poll asks for it every few seconds before sign-in.
pub(super) async fn name() -> Option<String> {
    static NAME: tokio::sync::OnceCell<Option<String>> = tokio::sync::OnceCell::const_new();
    NAME.get_or_init(read_name).await.clone()
}

async fn read_name() -> Option<String> {
    tokio::task::spawn_blocking(platform::name)
        .await
        .ok()
        .flatten()
        .map(|name| name.trim().chars().take(64).collect::<String>())
        .filter(|name| !name.is_empty())
}

pub(super) async fn kind() -> RemoteDeviceKind {
    match tokio::task::spawn_blocking(platform::battery).await {
        Ok(true) => RemoteDeviceKind::Laptop,
        _ => RemoteDeviceKind::Desktop,
    }
}

#[cfg(target_os = "macos")]
mod platform {
    fn output(program: &str, args: &[&str]) -> Option<String> {
        let output = std::process::Command::new(program)
            .args(args)
            .output()
            .ok()?;
        String::from_utf8(output.stdout).ok()
    }
    pub fn name() -> Option<String> {
        output("/usr/sbin/scutil", &["--get", "ComputerName"])
    }
    pub fn battery() -> bool {
        output("/usr/bin/pmset", &["-g", "batt"]).is_some_and(|s| s.contains("InternalBattery"))
    }
}

#[cfg(windows)]
mod platform {
    #[repr(C)]
    #[derive(Default)]
    struct PowerStatus {
        line: u8,
        battery: u8,
        percent: u8,
        saver: u8,
        remaining: u32,
        full: u32,
    }
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetSystemPowerStatus(status: *mut PowerStatus) -> i32;
    }
    pub fn name() -> Option<String> {
        std::env::var("COMPUTERNAME").ok()
    }
    pub fn battery() -> bool {
        const NONE: u8 = 128;
        const UNKNOWN: u8 = 255;
        let mut status = PowerStatus::default();
        // SAFETY: the pointer refers to a live value of the documented layout.
        let read = unsafe { GetSystemPowerStatus(&mut status) } != 0;
        read && status.battery != UNKNOWN && status.battery & NONE == 0
    }
}

#[cfg(not(any(target_os = "macos", windows)))]
mod platform {
    use std::fs;
    pub fn name() -> Option<String> {
        fs::read_to_string("/proc/sys/kernel/hostname").ok()
    }
    // Wireless mice and keyboards report a battery with the scope "Device".
    pub fn battery() -> bool {
        let read = |path: std::path::PathBuf| fs::read_to_string(path).unwrap_or_default();
        fs::read_dir("/sys/class/power_supply")
            .into_iter()
            .flatten()
            .flatten()
            .any(|supply| {
                read(supply.path().join("type")).trim() == "Battery"
                    && read(supply.path().join("scope")).trim() != "Device"
            })
    }
}
