//! Keep awake (resource-usage-and-keep-awake spec, GEN-44): the host holds macOS's
//! prevent-idle-system-sleep assertion, or Windows' system-required power request, while the
//! saved mode wants it; neither keeps the display on. On holds it always,
//! Agent while a Session is working, Off never. The host follows the saved setting and the
//! Sessions' Turns on its own subscription to the engine's update stream, on one thread
//! that blocks on it, so nothing polls. The assertion belongs to this process: Quit
//! releases it, and the system drops it if the process ends any other way. No helper process.

use bytebite_code_contracts::{
    EngineUpdate, KEEP_AWAKE_SETTING_KEY, KeepAwakeMode, KeepAwakeState, KeepAwakeStatus,
    SessionSummary, SettingsSnapshot, TurnStatus,
};
use bytebite_code_engine::Engine;
use std::{
    collections::HashSet,
    sync::{Arc, Mutex, PoisonError},
};
use tauri::{AppHandle, Emitter};
use tokio::sync::broadcast::error::RecvError;

/// Tells the window the status changed (`STATUS_EVENT` in real-source/keep-awake-source.ts).
const STATUS_EVENT: &str = "keep-awake-changed";

/// The saved mode; an unreadable store means Off.
pub(crate) fn saved_mode(settings: &Result<SettingsSnapshot, String>) -> KeepAwakeMode {
    KeepAwakeMode::from_setting(settings.as_ref().ok().and_then(|snapshot| {
        snapshot
            .settings
            .iter()
            .find(|setting| setting.key == KEEP_AWAKE_SETTING_KEY)
            .map(|setting| &setting.value)
    }))
}

/// The platform's assertion. Tests use a fake; the app uses IOKit's or a Windows power request.
pub(crate) trait SleepAssertions {
    type Held;
    /// Ask the system to keep the computer from idle sleep, or say why it refused.
    fn acquire(&mut self, name: &str) -> Result<Self::Held, String>;
    fn release(&mut self, held: Self::Held);
}

/// The assertion's name, as `pmset -g assertions` or `powercfg /requests` lists it.
fn assertion_name(mode: KeepAwakeMode) -> &'static str {
    match (mode, cfg!(target_os = "macos")) {
        (KeepAwakeMode::On, true) => "ByteBite Code keeps this Mac awake (On)",
        (_, true) => "ByteBite Code keeps this Mac awake (Agent)",
        (KeepAwakeMode::On, false) => "ByteBite Code keeps this computer awake (On)",
        (_, false) => "ByteBite Code keeps this computer awake (Agent)",
    }
}

/// The policy: which mode is saved, whether a Session works, and the one assertion it holds.
pub(crate) struct KeepAwake<A: SleepAssertions> {
    assertions: A,
    mode: KeepAwakeMode,
    working: bool,
    held: Option<(KeepAwakeMode, A::Held)>,
    failure: Option<String>,
    revision: u32,
    ended: bool,
}

impl<A: SleepAssertions> KeepAwake<A> {
    /// Before the saved mode is read nothing is held: a fresh install changes nothing.
    pub(crate) fn new(assertions: A) -> Self {
        Self {
            assertions,
            mode: KeepAwakeMode::Off,
            working: false,
            held: None,
            failure: None,
            revision: 0,
            ended: false,
        }
    }

    pub(crate) fn status(&self) -> KeepAwakeStatus {
        KeepAwakeStatus {
            revision: self.revision,
            mode: self.mode,
            state: match (&self.held, &self.failure) {
                (Some(_), _) => KeepAwakeState::Held,
                (None, Some(_)) => KeepAwakeState::Failed,
                (None, None) => KeepAwakeState::Inactive,
            },
            reason: self.failure.clone(),
        }
    }

    /// Both inputs at once; returns the new status when anything changed.
    pub(crate) fn follow(&mut self, mode: KeepAwakeMode, working: bool) -> Option<KeepAwakeStatus> {
        if self.ended || (mode == self.mode && working == self.working) {
            return None;
        }
        self.mode = mode;
        self.working = working;
        self.apply();
        self.revision = self.revision.wrapping_add(1);
        Some(self.status())
    }

    #[cfg(test)]
    fn set_mode(&mut self, mode: KeepAwakeMode) -> Option<KeepAwakeStatus> {
        self.follow(mode, self.working)
    }

    #[cfg(test)]
    fn set_working(&mut self, working: bool) -> Option<KeepAwakeStatus> {
        self.follow(self.mode, working)
    }

    /// Quit: release now and take no input after it.
    pub(crate) fn end(&mut self) {
        self.ended = true;
        if let Some((_, held)) = self.held.take() {
            self.assertions.release(held);
        }
    }

    /// A change of mode or working set: acquire, keep or release. A refusal is tried again
    /// at the next change, never in a loop.
    fn apply(&mut self) {
        let wanted = match self.mode {
            KeepAwakeMode::On => true,
            KeepAwakeMode::Agent => self.working,
            KeepAwakeMode::Off => false,
        };
        // The name says the mode; a mode change replaces the assertion, never holding two.
        if let Some((held_for, held)) = self.held.take() {
            if wanted && held_for == self.mode {
                self.held = Some((held_for, held));
                return;
            }
            self.assertions.release(held);
        }
        self.failure = None;
        if wanted {
            match self.assertions.acquire(assertion_name(self.mode)) {
                Ok(held) => self.held = Some((self.mode, held)),
                Err(reason) => self.failure = Some(reason),
            }
        }
    }
}

/// The Sessions the sidebar shows working: their latest Turn runs or is stopping. A Turn
/// waiting for an approval or an answer still runs; a background task, a held queue, an
/// armed limit resume and a restart countdown have no running Turn.
#[derive(Default)]
pub(crate) struct WorkingSessions(HashSet<String>);

impl WorkingSessions {
    pub(crate) fn from_sessions(sessions: &[SessionSummary]) -> Self {
        Self(
            sessions
                .iter()
                .filter(|session| working(session))
                .map(|session| session.id.clone())
                .collect(),
        )
    }

    pub(crate) fn any(&self) -> bool {
        !self.0.is_empty()
    }

    pub(crate) fn observe(&mut self, update: &EngineUpdate) {
        match update {
            EngineUpdate::SessionChanged { session } if working(session) => {
                self.0.insert(session.id.clone());
            }
            EngineUpdate::SessionChanged { session } => {
                self.0.remove(&session.id);
            }
            EngineUpdate::SessionRemoved { session_id }
            | EngineUpdate::SessionArchived { session_id } => {
                self.0.remove(session_id);
            }
            _ => {}
        }
    }
}

fn working(session: &SessionSummary) -> bool {
    matches!(
        session.latest_turn_status,
        TurnStatus::Working | TurnStatus::Stopping
    )
}

/// The host's Keep awake, shared by its thread, the window's read and Quit.
pub(crate) struct KeepAwakeHost(Arc<Mutex<KeepAwake<PlatformAssertions>>>);

impl KeepAwakeHost {
    /// Starts following the engine; the status reaches the window as it changes.
    pub(crate) fn start(engine: Engine, app: AppHandle) -> Self {
        let state = Arc::new(Mutex::new(KeepAwake::new(PlatformAssertions)));
        let shared = state.clone();
        let spawned = std::thread::Builder::new()
            .name("keep-awake".into())
            .spawn(move || {
                follow_engine(&engine, &shared, |status| {
                    let _ = app.emit(STATUS_EVENT, status);
                })
            });
        if spawned.is_err() {
            // Without the thread nothing is ever acquired; the app works on as with Off.
            state.lock().unwrap_or_else(PoisonError::into_inner).end();
        }
        Self(state)
    }

    pub(crate) fn status(&self) -> KeepAwakeStatus {
        self.0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .status()
    }

    /// Quit: no assertion remains when the process exits.
    pub(crate) fn end(&self) {
        self.0.lock().unwrap_or_else(PoisonError::into_inner).end();
    }
}

/// Reads the saved mode and the working Sessions, then applies each change the engine
/// publishes. A gap in the stream reads both again.
fn follow_engine<A: SleepAssertions>(
    engine: &Engine,
    state: &Mutex<KeepAwake<A>>,
    publish: impl Fn(KeepAwakeStatus),
) {
    let lock = || state.lock().unwrap_or_else(PoisonError::into_inner);
    loop {
        // Subscribe before reading the settings, so no saved change falls between them.
        let subscription = engine.subscribe();
        let mut events = subscription.events;
        let mut sessions = WorkingSessions::from_sessions(&subscription.snapshot.sessions);
        let settings = engine.read_settings();
        let settings_sequence = settings.as_ref().map_or(0, |snapshot| snapshot.sequence);
        let mut mode = saved_mode(&settings);
        if let Some(status) = lock().follow(mode, sessions.any()) {
            publish(status);
        }
        loop {
            let event = match events.blocking_recv() {
                Ok(event) => event,
                Err(RecvError::Lagged(_)) => break,
                Err(RecvError::Closed) => return,
            };
            match &event.update {
                // A change older than the read above is already in it.
                EngineUpdate::SettingChanged { setting }
                    if setting.key == KEEP_AWAKE_SETTING_KEY
                        && event.sequence > settings_sequence =>
                {
                    mode = KeepAwakeMode::from_setting(Some(&setting.value));
                }
                EngineUpdate::SettingRemoved { key }
                    if key == KEEP_AWAKE_SETTING_KEY && event.sequence > settings_sequence =>
                {
                    mode = KeepAwakeMode::Off;
                }
                update => sessions.observe(update),
            }
            if let Some(status) = lock().follow(mode, sessions.any()) {
                publish(status);
            }
        }
    }
}

/// The window's read when it connects; later changes arrive as `STATUS_EVENT`.
#[tauri::command]
pub(crate) fn read_keep_awake(host: tauri::State<'_, KeepAwakeHost>) -> KeepAwakeStatus {
    host.status()
}

#[cfg(target_os = "macos")]
pub(crate) struct PlatformAssertions;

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
pub(crate) struct PlatformAssertions;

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

#[cfg(not(any(target_os = "macos", windows)))]
pub(crate) struct PlatformAssertions;

#[cfg(target_os = "linux")]
impl SleepAssertions for PlatformAssertions {
    type Held = std::os::fd::OwnedFd;

    fn acquire(&mut self, name: &str) -> Result<Self::Held, String> {
        use gtk::{
            gio::{self, prelude::*},
            glib::{ToVariant, variant::Handle},
        };
        use std::os::fd::FromRawFd;

        // Only inhibit logind's automatic idle action. A sleep inhibitor would
        // interfere with deliberate suspend requests, including closing a lid.
        let failure = |_| "Could not inhibit idle sleep through systemd-logind.".to_owned();
        let bus =
            gio::bus_get_sync(gio::BusType::System, gio::Cancellable::NONE).map_err(failure)?;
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
                gio::Cancellable::NONE,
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

#[cfg(test)]
mod tests {
    use super::*;
    use bytebite_code_contracts::{Setting, SettingsSnapshot};
    use std::{cell::RefCell, rc::Rc};

    /// Records what the policy asked of the system; refuses while `refuse` holds a reason.
    #[derive(Clone, Default)]
    struct Fake {
        log: Rc<RefCell<Vec<String>>>,
        live: Rc<RefCell<HashSet<u32>>>,
        refuse: Rc<RefCell<Option<String>>>,
        next: Rc<RefCell<u32>>,
    }

    impl SleepAssertions for Fake {
        type Held = u32;
        fn acquire(&mut self, name: &str) -> Result<u32, String> {
            if let Some(reason) = self.refuse.borrow().clone() {
                self.log.borrow_mut().push(format!("refused {name}"));
                return Err(reason);
            }
            let id = {
                let mut next = self.next.borrow_mut();
                *next += 1;
                *next
            };
            self.live.borrow_mut().insert(id);
            self.log.borrow_mut().push(format!("acquire {name}"));
            Ok(id)
        }
        fn release(&mut self, held: u32) {
            assert!(self.live.borrow_mut().remove(&held), "released twice");
            self.log.borrow_mut().push("release".into());
        }
    }

    fn take(fake: &Fake) -> Vec<String> {
        std::mem::take(&mut *fake.log.borrow_mut())
    }

    fn saved(value: Option<serde_json::Value>) -> Result<SettingsSnapshot, String> {
        Ok(SettingsSnapshot {
            sequence: 1,
            settings: value
                .map(|value| Setting {
                    key: KEEP_AWAKE_SETTING_KEY.into(),
                    value,
                })
                .into_iter()
                .collect(),
        })
    }

    #[test]
    fn no_value_an_unknown_value_or_an_unreadable_store_means_off() {
        assert_eq!(saved_mode(&saved(None)), KeepAwakeMode::Off);
        assert_eq!(
            saved_mode(&saved(Some("always".into()))),
            KeepAwakeMode::Off
        );
        assert_eq!(saved_mode(&saved(Some(true.into()))), KeepAwakeMode::Off);
        assert_eq!(
            saved_mode(&Err("store unavailable".into())),
            KeepAwakeMode::Off
        );
        assert_eq!(saved_mode(&saved(Some("on".into()))), KeepAwakeMode::On);
        assert_eq!(
            saved_mode(&saved(Some("agent".into()))),
            KeepAwakeMode::Agent
        );
    }

    #[test]
    fn off_never_acquires_and_on_holds_whatever_works() {
        let fake = Fake::default();
        let mut keep = KeepAwake::new(fake.clone());
        assert_eq!(keep.follow(KeepAwakeMode::Off, true), Some(keep.status()));
        assert_eq!(
            keep.set_working(false).map(|s| s.state),
            Some(KeepAwakeState::Inactive)
        );
        assert!(take(&fake).is_empty(), "Off acquires nothing");

        let status = keep.set_mode(KeepAwakeMode::On).unwrap();
        assert_eq!(status.state, KeepAwakeState::Held);
        assert_eq!(
            take(&fake),
            [format!("acquire {}", assertion_name(KeepAwakeMode::On))]
        );
        keep.set_working(true);
        keep.set_working(false);
        assert!(
            take(&fake).is_empty(),
            "On holds one assertion through work"
        );

        assert_eq!(
            keep.set_mode(KeepAwakeMode::Off).unwrap().state,
            KeepAwakeState::Inactive
        );
        assert_eq!(take(&fake), ["release"]);
        assert!(fake.live.borrow().is_empty());
    }

    #[test]
    fn agent_holds_exactly_while_a_session_works() {
        let fake = Fake::default();
        let mut keep = KeepAwake::new(fake.clone());
        keep.follow(KeepAwakeMode::Agent, false);
        assert_eq!(keep.status().state, KeepAwakeState::Inactive);
        assert!(take(&fake).is_empty());

        keep.set_working(true);
        assert_eq!(keep.status().state, KeepAwakeState::Held);
        assert_eq!(
            take(&fake),
            [format!("acquire {}", assertion_name(KeepAwakeMode::Agent))]
        );
        assert_eq!(keep.set_working(true), None, "no change, nothing asked");

        keep.set_working(false);
        assert_eq!(keep.status().state, KeepAwakeState::Inactive);
        assert_eq!(take(&fake), ["release"], "released at once when work ends");
    }

    #[test]
    fn a_mode_change_replaces_the_assertion_and_never_holds_two() {
        let fake = Fake::default();
        let mut keep = KeepAwake::new(fake.clone());
        keep.follow(KeepAwakeMode::Agent, true);
        keep.set_mode(KeepAwakeMode::On);
        assert_eq!(
            take(&fake),
            [
                format!("acquire {}", assertion_name(KeepAwakeMode::Agent)),
                "release".into(),
                format!("acquire {}", assertion_name(KeepAwakeMode::On))
            ]
        );
        assert_eq!(fake.live.borrow().len(), 1);
    }

    #[test]
    fn a_refusal_fails_keeps_the_mode_and_is_tried_again_at_the_next_change() {
        let fake = Fake::default();
        *fake.refuse.borrow_mut() =
            Some("macOS refused the sleep assertion (kIOReturnNotPermitted).".into());
        let mut keep = KeepAwake::new(fake.clone());
        let status = keep.follow(KeepAwakeMode::On, false).unwrap();
        assert_eq!(status.mode, KeepAwakeMode::On, "the mode stays as chosen");
        assert_eq!(status.state, KeepAwakeState::Failed);
        assert_eq!(
            status.reason.as_deref(),
            Some("macOS refused the sleep assertion (kIOReturnNotPermitted).")
        );
        assert_eq!(take(&fake).len(), 1, "one attempt, no retry loop");

        *fake.refuse.borrow_mut() = None;
        let status = keep.set_working(true).unwrap();
        assert_eq!(
            status.state,
            KeepAwakeState::Held,
            "a change of the working set tries again"
        );
        assert_eq!(status.reason, None);
    }

    #[test]
    fn quit_releases_and_no_later_change_acquires() {
        let fake = Fake::default();
        let mut keep = KeepAwake::new(fake.clone());
        keep.follow(KeepAwakeMode::On, false);
        keep.end();
        assert!(
            fake.live.borrow().is_empty(),
            "no assertion remains after Quit"
        );
        assert_eq!(keep.set_working(true), None);
        assert_eq!(keep.set_mode(KeepAwakeMode::Agent), None);
        assert!(fake.live.borrow().is_empty());
        assert_eq!(
            take(&fake),
            [
                format!("acquire {}", assertion_name(KeepAwakeMode::On)),
                "release".into()
            ]
        );
    }

    #[test]
    fn revisions_grow_with_each_change() {
        let mut keep = KeepAwake::new(Fake::default());
        let first = keep.follow(KeepAwakeMode::On, false).unwrap().revision;
        let second = keep.set_mode(KeepAwakeMode::Off).unwrap().revision;
        assert!(second > first);
    }

    /// The real IOKit assertion: `pmset` lists it by name while held and not after release.
    #[cfg(target_os = "macos")]
    #[test]
    fn the_platform_assertion_is_listed_while_held_and_gone_after_release() {
        let name = format!("ByteBite Code keep-awake test {}", std::process::id());
        let listed = || {
            let output = std::process::Command::new("/usr/bin/pmset")
                .args(["-g", "assertions"])
                .output()
                .expect("pmset runs");
            String::from_utf8_lossy(&output.stdout).contains(&name)
        };
        let mut platform = PlatformAssertions;
        let held = platform.acquire(&name).expect("macOS grants the assertion");
        assert!(listed(), "held: pmset lists it");
        platform.release(held);
        assert!(!listed(), "released: pmset no longer lists it");
    }

    /// The real power request: Windows creates, sets, clears and closes it. Reading it back
    /// with `powercfg /requests` needs an administrator, so the API's answers stand for it.
    #[cfg(windows)]
    #[test]
    fn the_platform_power_request_is_set_and_then_cleared() {
        let name = format!("ByteBite Code keep-awake test {}", std::process::id());
        let mut platform = PlatformAssertions;
        let held = platform
            .acquire(&name)
            .expect("Windows grants the power request");
        assert!(
            power_request::release(held),
            "Windows cleared and closed it"
        );
        let second = platform
            .acquire(&name)
            .expect("a released request can be taken again");
        platform.release(second);
    }

    fn summary(id: &str, status: TurnStatus) -> SessionSummary {
        serde_json::from_value(serde_json::json!({
            "id": id,
            "title": id,
            "workspace": "/w",
            "provider": "Codex",
            "providerInstance": "default",
            "providerConversationReference": null,
            "createdAtMs": 0.0,
            "lastActivityAtMs": 0.0,
            "latestTurnStatus": status,
            "latestModelSelection": { "provider": "Codex", "model": "m", "effort": null },
            "pendingRequests": 0
        }))
        .expect("a Session summary")
    }

    #[test]
    fn working_follows_the_sidebar_a_waiting_turn_counts_background_work_does_not() {
        let mut waiting = summary("waiting", TurnStatus::Working);
        waiting.pending_requests = 1;
        let mut background = summary("background", TurnStatus::Completed);
        background.queue.paused = true;
        let mut sessions = WorkingSessions::from_sessions(&[
            waiting,
            background,
            summary("stopping", TurnStatus::Stopping),
        ]);
        assert!(sessions.any());

        sessions.observe(&EngineUpdate::SessionChanged {
            session: summary("waiting", TurnStatus::Completed),
        });
        assert!(sessions.any(), "the stopping Turn still works");
        sessions.observe(&EngineUpdate::SessionArchived {
            session_id: "stopping".into(),
        });
        assert!(!sessions.any());

        sessions.observe(&EngineUpdate::SessionChanged {
            session: summary("limited", TurnStatus::Failed),
        });
        assert!(!sessions.any(), "an armed limit resume is not work");
        sessions.observe(&EngineUpdate::SessionChanged {
            session: summary("new", TurnStatus::Working),
        });
        assert!(sessions.any());
        sessions.observe(&EngineUpdate::SessionRemoved {
            session_id: "new".into(),
        });
        assert!(!sessions.any());
    }
}
