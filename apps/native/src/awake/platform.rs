//! Real platform assertions, ported from `apps/desktop/src-tauri/src/keep_awake.rs` so the native
//! binary can hold the same idle-sleep protection without depending on Tauri.
//!
//! Only compiled when neither `cfg(test)` nor the `acceptance` feature is enabled.

use super::SleepAssertions;

#[cfg(target_os = "macos")]
#[derive(Default)]
pub(super) struct PlatformAssertions;

#[cfg(target_os = "macos")]
impl SleepAssertions for PlatformAssertions {
    type Held = u32;

    fn acquire(&mut self, name: &str) -> Result<u32, String> {
        iokit::acquire(name)
    }

    fn release(&mut self, held: u32) {
        iokit::release(held);
    }
}

#[cfg(windows)]
#[derive(Default)]
pub(super) struct PlatformAssertions;

#[cfg(windows)]
impl SleepAssertions for PlatformAssertions {
    type Held = power_request::Held;

    fn acquire(&mut self, name: &str) -> Result<power_request::Held, String> {
        power_request::acquire(name)
    }

    fn release(&mut self, held: power_request::Held) {
        power_request::release(held);
    }
}

#[cfg(not(any(target_os = "macos", windows, target_os = "linux")))]
#[derive(Default)]
pub(super) struct PlatformAssertions;

#[cfg(target_os = "linux")]
#[derive(Clone, Default)]
pub(super) struct PlatformAssertions(gio::Cancellable);

#[cfg(target_os = "linux")]
impl super::deferred::Inhibitor for PlatformAssertions {
    fn cancel(&mut self) {
        use gio::prelude::CancellableExt;
        std::mem::take(&mut self.0).cancel();
    }
}

#[cfg(target_os = "linux")]
impl SleepAssertions for PlatformAssertions {
    type Held = std::os::fd::OwnedFd;

    fn acquire(&mut self, name: &str) -> Result<Self::Held, String> {
        use gio::{self, prelude::*};
        use glib::{ToVariant, variant::Handle};
        use std::os::fd::FromRawFd;

        // Only inhibit logind's automatic idle action. A sleep inhibitor would interfere with
        // deliberate suspend requests, including closing a lid.
        let failure = |_| "Could not inhibit idle sleep through systemd-logind.".to_owned();
        let bus = gio::bus_get_sync(gio::BusType::System, Some(&self.0)).map_err(failure)?;
        let (reply, fds) = bus
            .call_with_unix_fd_list_sync(
                Some("org.freedesktop.login1"),
                "/org/freedesktop/login1",
                "org.freedesktop.login1.Manager",
                "Inhibit",
                Some(&("idle", "ByteBite Code", name, "block").to_variant()),
                None,
                gio::DBusCallFlags::NONE,
                2000,
                None::<&gio::UnixFDList>,
                Some(&self.0),
            )
            .map_err(failure)?;
        let Some((Handle(index),)) = reply.get::<(Handle,)>() else {
            return Err("No idle inhibitor returned by systemd-logind.".into());
        };
        if !(0..fds.length()).contains(&index) {
            return Err("Invalid idle inhibitor returned by systemd-logind.".into());
        }
        let fd = fds.get(index).map_err(failure)?;
        // SAFETY: g_unix_fd_list_get returns a fresh, owned descriptor.
        Ok(unsafe { Self::Held::from_raw_fd(fd) })
    }

    fn release(&mut self, held: Self::Held) {
        drop(held);
    }
}

#[cfg(not(any(target_os = "macos", windows, target_os = "linux")))]
impl SleepAssertions for PlatformAssertions {
    type Held = ();

    fn acquire(&mut self, _name: &str) -> Result<(), String> {
        Err("Keep awake is not available on this platform yet.".into())
    }

    fn release(&mut self, _held: ()) {}
}

#[cfg(target_os = "macos")]
mod iokit {
    use std::ffi::c_void;

    type CFStringRef = *const c_void;
    const UTF8: u32 = 0x0800_0100;
    /// `kIOPMAssertionLevelOn`.
    const LEVEL_ON: u32 = 255;

    #[link(name = "CoreFoundation", kind = "framework")]
    unsafe extern "C" {
        fn CFStringCreateWithBytes(
            allocator: *const c_void,
            bytes: *const u8,
            length: isize,
            encoding: u32,
            external: u8,
        ) -> CFStringRef;
        fn CFRelease(value: *const c_void);
    }

    #[link(name = "IOKit", kind = "framework")]
    unsafe extern "C" {
        fn IOPMAssertionCreateWithName(
            kind: CFStringRef,
            level: u32,
            name: CFStringRef,
            id: *mut u32,
        ) -> i32;
        fn IOPMAssertionRelease(id: u32) -> i32;
    }

    struct CfString(CFStringRef);

    impl CfString {
        fn new(text: &str) -> Option<Self> {
            let value = unsafe {
                CFStringCreateWithBytes(
                    std::ptr::null(),
                    text.as_ptr(),
                    text.len() as isize,
                    UTF8,
                    0,
                )
            };
            (!value.is_null()).then_some(Self(value))
        }
    }

    impl Drop for CfString {
        fn drop(&mut self) {
            unsafe { CFRelease(self.0) }
        }
    }

    /// `kIOPMAssertionTypePreventUserIdleSystemSleep`: idle sleep only; the display may sleep.
    pub(super) fn acquire(name: &str) -> Result<u32, String> {
        let (Some(kind), Some(name)) = (
            CfString::new("PreventUserIdleSystemSleep"),
            CfString::new(name),
        ) else {
            return Err("macOS refused the sleep assertion (no memory).".into());
        };
        let mut id = 0;
        let result = unsafe { IOPMAssertionCreateWithName(kind.0, LEVEL_ON, name.0, &mut id) };
        if result == 0 {
            Ok(id)
        } else {
            Err(format!(
                "macOS refused the sleep assertion ({}).",
                return_name(result)
            ))
        }
    }

    pub(super) fn release(id: u32) {
        unsafe {
            IOPMAssertionRelease(id);
        }
    }

    /// IOKit's name for the common refusals, else the code.
    fn return_name(code: i32) -> String {
        match code as u32 {
            0xE000_02BC => "kIOReturnError".into(),
            0xE000_02BD => "kIOReturnNoMemory".into(),
            0xE000_02C1 => "kIOReturnNotPrivileged".into(),
            0xE000_02C2 => "kIOReturnBadArgument".into(),
            0xE000_02C7 => "kIOReturnUnsupported".into(),
            0xE000_02E2 => "kIOReturnNotPermitted".into(),
            other => format!("IOReturn {other:#010x}"),
        }
    }
}

/// A power request is per handle, not per thread, so any thread may set and clear it.
#[cfg(windows)]
mod power_request {
    use windows_sys::Win32::{
        Foundation::{CloseHandle, HANDLE, INVALID_HANDLE_VALUE},
        System::{
            Power::{
                PowerClearRequest, PowerCreateRequest, PowerRequestSystemRequired, PowerSetRequest,
            },
            Threading::{POWER_REQUEST_CONTEXT_SIMPLE_STRING, REASON_CONTEXT, REASON_CONTEXT_0},
        },
    };

    /// `POWER_REQUEST_CONTEXT_VERSION`.
    const CONTEXT_VERSION: u32 = 0;

    /// A set system-required request, cleared and closed by `release`.
    pub(crate) struct Held(HANDLE);

    // SAFETY: a power request handle is a kernel handle, usable from any thread.
    unsafe impl Send for Held {}

    /// `PowerRequestSystemRequired`: the system stays out of idle sleep; the display may sleep.
    pub(super) fn acquire(name: &str) -> Result<Held, String> {
        let mut reason: Vec<u16> = name.encode_utf16().chain([0]).collect();
        let context = REASON_CONTEXT {
            Version: CONTEXT_VERSION,
            Flags: POWER_REQUEST_CONTEXT_SIMPLE_STRING,
            Reason: REASON_CONTEXT_0 {
                SimpleReasonString: reason.as_mut_ptr(),
            },
        };
        // SAFETY: the context and its NUL-terminated reason live across the call, which copies them.
        let handle = unsafe { PowerCreateRequest(&context) };
        if handle == INVALID_HANDLE_VALUE || handle.is_null() {
            return Err(refused());
        }
        // SAFETY: `handle` is the power request just created.
        if unsafe { PowerSetRequest(handle, PowerRequestSystemRequired) } == 0 {
            let reason = refused();
            // SAFETY: closes the request this function owns.
            unsafe { CloseHandle(handle) };
            return Err(reason);
        }
        Ok(Held(handle))
    }

    /// Clears and closes the request; true when Windows confirmed both.
    pub(super) fn release(held: Held) -> bool {
        // SAFETY: `held` owns a set request; it is cleared and closed once, here.
        unsafe {
            let cleared = PowerClearRequest(held.0, PowerRequestSystemRequired) != 0;
            let closed = CloseHandle(held.0) != 0;
            cleared && closed
        }
    }

    fn refused() -> String {
        format!(
            "Windows refused the power request ({}).",
            std::io::Error::last_os_error()
        )
    }
}
