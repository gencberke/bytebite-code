//! Reading the CPU time and memory of the processes the app owns (resource usage,
//! GEN-44). The coalition field groups members of one launchd coalition,
//! Linux subreaper tree or Windows Job Object.

use std::collections::HashSet;

/// What one pass reads of one owned process.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ProcessReading {
    pub pid: u32,
    pub unique_id: u64,
    pub pid_version: u32,
    pub coalition: u64,
    /// User and system time since the process started, in nanoseconds.
    pub cpu_ns: u64,
    /// Physical footprint on macOS, RSS on Linux, private usage on Windows, in bytes.
    pub footprint: u64,
}

/// One pass: the owned processes it read, and how many it could not read.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ProcessPass {
    pub readings: Vec<ProcessReading>,
    pub unread: u32,
}

/// The app's own processes: its coalition when the app owns it (launched as an app,
/// so WebKit's helpers for its window share it), or else only this process.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AppProcesses {
    Coalition(u64),
    Process(u32),
}

/// How sampling should pace itself, as T3 Code does: often on power, less on
/// battery, least when the system asks apps to save energy or runs hot.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PowerState {
    Plugged,
    Battery,
    Constrained,
}

/// The coalition an owned-runtime record names, once its root is known.
pub fn recorded_coalition(token: &str) -> Option<u64> {
    #[derive(serde::Deserialize)]
    struct Record {
        root: Option<Root>,
    }
    #[derive(serde::Deserialize)]
    struct Root {
        coalition: u64,
    }
    serde_json::from_str::<Record>(token)
        .ok()?
        .root
        .map(|root| root.coalition)
        .filter(|coalition| *coalition != 0)
}

#[cfg(target_os = "macos")]
pub use mac::{app_processes, power_state, read_owned};

#[cfg(target_os = "macos")]
mod mac {
    use super::*;
    use std::{
        ffi::{c_char, c_void},
        io,
        mem::size_of,
        sync::OnceLock,
    };

    /// `PROC_UID_ONLY`: the processes of one user.
    const PROC_UID_ONLY: u32 = 4;
    /// `PROC_PIDCOALITIONINFO`.
    const COALITION_INFO: i32 = 20;
    /// `PROC_PIDUNIQIDENTIFIERINFO`.
    const UNIQUE_INFO: i32 = 17;

    #[repr(C)]
    #[derive(Default)]
    struct UniqueInfo {
        uuid: [u8; 16],
        unique_id: u64,
        parent_unique_id: u64,
        pid_version: i32,
        original_parent_version: i32,
        reserved: [u64; 2],
    }

    fn info<T: Default>(pid: u32, flavor: i32) -> Option<T> {
        let mut value = T::default();
        let size = size_of::<T>() as i32;
        let read = unsafe {
            libc::proc_pidinfo(pid as i32, flavor, 0, (&mut value as *mut T).cast(), size)
        };
        (read == size).then_some(value)
    }

    fn coalition(pid: u32) -> Option<u64> {
        info::<[u64; 5]>(pid, COALITION_INFO).map(|ids| ids[0])
    }

    /// Mach time to nanoseconds: rusage times are Mach ticks on Apple silicon.
    fn timebase() -> (u64, u64) {
        #[repr(C)]
        struct Timebase {
            numer: u32,
            denom: u32,
        }
        unsafe extern "C" {
            fn mach_timebase_info(info: *mut Timebase) -> i32;
        }
        static TIMEBASE: OnceLock<(u64, u64)> = OnceLock::new();
        *TIMEBASE.get_or_init(|| {
            let mut info = Timebase { numer: 0, denom: 0 };
            if unsafe { mach_timebase_info(&mut info) } == 0 && info.denom != 0 {
                (info.numer as u64, info.denom as u64)
            } else {
                (1, 1)
            }
        })
    }

    fn read(pid: u32, coalition: u64) -> Option<ProcessReading> {
        let before = info::<UniqueInfo>(pid, UNIQUE_INFO)?;
        let mut usage: libc::rusage_info_v2 = unsafe { std::mem::zeroed() };
        let result = unsafe {
            libc::proc_pid_rusage(
                pid as i32,
                libc::RUSAGE_INFO_V2,
                (&mut usage as *mut libc::rusage_info_v2).cast(),
            )
        };
        let after = info::<UniqueInfo>(pid, UNIQUE_INFO)?;
        // The PID may have been reused between the calls: never mix two processes.
        if result != 0
            || before.unique_id != after.unique_id
            || before.pid_version != after.pid_version
        {
            return None;
        }
        let (numer, denom) = timebase();
        let ticks = usage.ri_user_time.saturating_add(usage.ri_system_time);
        Some(ProcessReading {
            pid,
            unique_id: after.unique_id,
            pid_version: after.pid_version as u32,
            coalition,
            cpu_ns: (ticks as u128 * numer as u128 / denom as u128) as u64,
            footprint: usage.ri_phys_footprint,
        })
    }

    /// This user's processes; the snapshot is sized from the kernel's own count.
    fn user_pids() -> io::Result<Vec<u32>> {
        let uid = unsafe { libc::getuid() };
        let bytes = unsafe { libc::proc_listpids(PROC_UID_ONLY, uid, std::ptr::null_mut(), 0) };
        if bytes <= 0 {
            return Err(io::Error::last_os_error());
        }
        // Room for processes started between the two calls.
        let mut pids = vec![0i32; bytes as usize / size_of::<i32>() + 256];
        let capacity = (pids.len() * size_of::<i32>()) as i32;
        let read =
            unsafe { libc::proc_listpids(PROC_UID_ONLY, uid, pids.as_mut_ptr().cast(), capacity) };
        if read <= 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(pids[..read as usize / size_of::<i32>()]
            .iter()
            .filter(|pid| **pid > 0)
            .map(|pid| *pid as u32)
            .collect())
    }

    /// One pass over this user's processes: every process in `coalitions`, and the
    /// process `extra` whatever its coalition. A process that ends mid-pass or refuses
    /// to be read is counted in `unread`; only a failed listing fails the pass.
    pub fn read_owned(coalitions: &HashSet<u64>, extra: Option<u32>) -> io::Result<ProcessPass> {
        let mut pass = ProcessPass::default();
        for pid in user_pids()? {
            let Some(coalition) = coalition(pid) else {
                // Gone before it could be asked; whether it was owned is unknown.
                continue;
            };
            if !coalitions.contains(&coalition) && extra != Some(pid) {
                continue;
            }
            match read(pid, coalition) {
                Some(reading) => pass.readings.push(reading),
                None => pass.unread += 1,
            }
        }
        Ok(pass)
    }

    pub fn app_processes() -> AppProcesses {
        let pid = std::process::id();
        // launchd starts an app it opens with a coalition of its own; any other parent,
        // such as a terminal, shares the parent's coalition, which is not the app's.
        if unsafe { libc::getppid() } == 1
            && let Some(coalition) = coalition(pid)
        {
            return AppProcesses::Coalition(coalition);
        }
        AppProcesses::Process(pid)
    }

    type CFTypeRef = *const c_void;

    #[link(name = "CoreFoundation", kind = "framework")]
    unsafe extern "C" {
        fn CFStringGetCString(
            value: CFTypeRef,
            buffer: *mut c_char,
            size: isize,
            encoding: u32,
        ) -> u8;
    }

    #[link(name = "IOKit", kind = "framework")]
    unsafe extern "C" {
        fn IOPSGetProvidingPowerSourceType(snapshot: CFTypeRef) -> CFTypeRef;
    }

    #[link(name = "Foundation", kind = "framework")]
    unsafe extern "C" {}

    #[link(name = "objc")]
    unsafe extern "C" {
        fn objc_getClass(name: *const c_char) -> *mut c_void;
        fn sel_registerName(name: *const c_char) -> *mut c_void;
        fn objc_msgSend();
    }

    unsafe extern "C" {
        fn notify_register_check(name: *const c_char, token: *mut i32) -> u32;
        fn notify_get_state(token: i32, state: *mut u64) -> u32;
    }

    fn on_battery() -> bool {
        let source = unsafe { IOPSGetProvidingPowerSourceType(std::ptr::null()) };
        if source.is_null() {
            return false;
        }
        let mut buffer = [0 as c_char; 32];
        let ok = unsafe { CFStringGetCString(source, buffer.as_mut_ptr(), 32, 0x0800_0100) };
        ok != 0
            && unsafe { std::ffi::CStr::from_ptr(buffer.as_ptr()) }.to_bytes() == b"Battery Power"
    }

    /// `NSProcessInfo.processInfo.lowPowerModeEnabled`.
    fn low_power_mode() -> bool {
        unsafe {
            let class = objc_getClass(c"NSProcessInfo".as_ptr());
            if class.is_null() {
                return false;
            }
            let send: unsafe extern "C" fn(*mut c_void, *mut c_void) -> *mut c_void =
                std::mem::transmute(objc_msgSend as unsafe extern "C" fn());
            let info = send(class, sel_registerName(c"processInfo".as_ptr()));
            if info.is_null() {
                return false;
            }
            // BOOL is one byte on both architectures.
            let enabled: unsafe extern "C" fn(*mut c_void, *mut c_void) -> i8 =
                std::mem::transmute(objc_msgSend as unsafe extern "C" fn());
            enabled(info, sel_registerName(c"isLowPowerModeEnabled".as_ptr())) != 0
        }
    }

    /// The system's thermal pressure: heavy or worse is NSProcessInfo's serious or critical.
    fn running_hot() -> bool {
        static TOKEN: OnceLock<Option<i32>> = OnceLock::new();
        let token = *TOKEN.get_or_init(|| {
            let mut token = 0;
            let status = unsafe {
                notify_register_check(
                    c"com.apple.system.thermalpressurelevel".as_ptr(),
                    &mut token,
                )
            };
            (status == 0).then_some(token)
        });
        let Some(token) = token else { return false };
        let mut level = 0;
        unsafe { notify_get_state(token, &mut level) == 0 && level >= 2 }
    }

    pub fn power_state() -> PowerState {
        if low_power_mode() || running_hot() {
            PowerState::Constrained
        } else if on_battery() {
            PowerState::Battery
        } else {
            PowerState::Plugged
        }
    }
}

#[cfg(windows)]
pub use windows::{app_processes, power_state, read_owned};

/// Windows (platform seam 2). A coalition is the id of a Job Object this
/// process owns (see `Identity::coalition` in the runtime's Windows module),
/// found through the jobs this process registered when it started them; the
/// engine keeps only the number. Each pass lists those jobs' members, not
/// the user's whole process table, so its work grows with the owned
/// processes. A job this process does not own, or that has ended, reads as
/// empty.
#[cfg(windows)]
mod windows {
    use super::*;
    use crate::windows::{exited, in_job, open_process, owned_job, process_ids};
    use std::{
        io,
        mem::size_of,
        os::windows::io::{AsRawHandle, OwnedHandle},
    };
    use windows_sys::Win32::{
        Foundation::FILETIME,
        System::{
            Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS},
            ProcessStatus::{GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS_EX},
            Threading::GetProcessTimes,
        },
    };

    /// The coalition of a reading that belongs to no owned job, such as the
    /// app's own process: never the id of a job, which is at least 1.
    const NO_JOB: u64 = 0;

    fn ticks(time: FILETIME) -> u64 {
        (u64::from(time.dwHighDateTime) << 32) | u64::from(time.dwLowDateTime)
    }

    /// CPU time and memory of an open process. Memory is its private bytes
    /// (`PROCESS_MEMORY_COUNTERS_EX::PrivateUsage`, the commit charge Task
    /// Manager shows as "Commit size"): memory only it uses, resident or
    /// paged out, as macOS's physical footprint counts private and
    /// compressed memory, not the shared pages a working set includes.
    fn read(pid: u32, process: &OwnedHandle, coalition: u64) -> Option<ProcessReading> {
        let (mut created, mut ended, mut kernel, mut user) = Default::default();
        // SAFETY: `process` is a live handle with query access; each pointer
        // is a valid FILETIME.
        let timed = unsafe {
            GetProcessTimes(
                process.as_raw_handle(),
                &mut created,
                &mut ended,
                &mut kernel,
                &mut user,
            )
        };
        let mut memory = PROCESS_MEMORY_COUNTERS_EX {
            cb: size_of::<PROCESS_MEMORY_COUNTERS_EX>() as u32,
            ..Default::default()
        };
        // SAFETY: `memory` is a sized PROCESS_MEMORY_COUNTERS_EX, which the
        // call fills as far as `cb` says.
        let measured = unsafe {
            GetProcessMemoryInfo(
                process.as_raw_handle(),
                (&mut memory as *mut PROCESS_MEMORY_COUNTERS_EX).cast(),
                memory.cb,
            )
        };
        if timed == 0 || measured == 0 {
            return None;
        }
        Some(ProcessReading {
            pid,
            // The handle is held throughout, so the PID names one process.
            unique_id: ticks(created),
            pid_version: 0,
            coalition,
            // 100 ns units.
            cpu_ns: ticks(kernel)
                .saturating_add(ticks(user))
                .saturating_mul(100),
            footprint: memory.PrivateUsage as u64,
        })
    }

    /// One pass: every running member of each owned job in `coalitions`,
    /// and the process `extra`. A member listed that ends before it is
    /// read, or cannot be opened or read, is counted in `unread`: the
    /// listing proves it was owned, and macOS likewise counts an owned
    /// process that ends mid-pass. Only a process whose ownership is unknown
    /// is left out uncounted, as `extra` when it is gone. A job whose
    /// members cannot be listed fails the pass.
    pub fn read_owned(coalitions: &HashSet<u64>, extra: Option<u32>) -> io::Result<ProcessPass> {
        let mut pass = ProcessPass::default();
        for coalition in coalitions {
            let Some(job) = owned_job(*coalition) else {
                continue;
            };
            for pid in process_ids(&job)? {
                match open_process(pid) {
                    Ok(None) => pass.unread += 1,
                    Ok(Some(process)) => {
                        // A member that exited, or whose PID was reused,
                        // after the listing.
                        if exited(&process) || !in_job(&process, &job).unwrap_or(false) {
                            pass.unread += 1;
                            continue;
                        }
                        match read(pid, &process, *coalition) {
                            Some(reading) => pass.readings.push(reading),
                            None => pass.unread += 1,
                        }
                    }
                    Err(_) => pass.unread += 1,
                }
            }
        }
        if let Some(pid) = extra
            && !pass.readings.iter().any(|reading| reading.pid == pid)
        {
            match open_process(pid) {
                Ok(Some(process)) if !exited(&process) => match read(pid, &process, NO_JOB) {
                    Some(reading) => pass.readings.push(reading),
                    None => pass.unread += 1,
                },
                Ok(_) => {}
                Err(_) => pass.unread += 1,
            }
        }
        Ok(pass)
    }

    /// Only this process: the WebView2 processes that draw the window are
    /// started by the WebView2 runtime under its own browser process, and
    /// nothing in their identity says which app they serve, so they are not
    /// counted (the readout says the window is not counted).
    pub fn app_processes() -> AppProcesses {
        AppProcesses::Process(std::process::id())
    }

    /// Battery saver on is constrained; otherwise on battery or on mains.
    /// Windows offers no thermal state to a desktop app, so heat is not
    /// read. An unknown line status counts as mains.
    pub fn power_state() -> PowerState {
        let mut status = SYSTEM_POWER_STATUS::default();
        // SAFETY: `status` is a valid SYSTEM_POWER_STATUS to fill.
        if unsafe { GetSystemPowerStatus(&mut status) } == 0 {
            return PowerState::Plugged;
        }
        match (status.SystemStatusFlag, status.ACLineStatus) {
            (1, _) => PowerState::Constrained,
            (_, 0) => PowerState::Battery,
            _ => PowerState::Plugged,
        }
    }
}

#[cfg(target_os = "linux")]
pub use linux::{app_processes, power_state, read_owned};

#[cfg(target_os = "linux")]
mod linux {
    use super::*;
    use crate::linux::{
        owner,
        process::{Process, descendants},
    };
    use std::{fs, io};

    pub fn app_processes() -> AppProcesses {
        AppProcesses::Process(std::process::id())
    }

    pub fn power_state() -> PowerState {
        if fs::read_dir("/sys/class/power_supply")
            .into_iter()
            .flatten()
            .flatten()
            .any(|supply| {
                fs::read_to_string(supply.path().join("status"))
                    .is_ok_and(|s| s.trim() == "Discharging")
            })
        {
            PowerState::Battery
        } else {
            PowerState::Plugged
        }
    }

    // /proc reports CPU in clock ticks and resident memory in pages.
    // RSS counts shared mappings in each process, unlike private memory.
    pub fn read_owned(coalitions: &HashSet<u64>, extra: Option<u32>) -> io::Result<ProcessPass> {
        // SAFETY: both sysconf selectors are constant and take no pointers.
        let ticks = unsafe { libc::sysconf(libc::_SC_CLK_TCK) };
        let pages = unsafe { libc::sysconf(libc::_SC_PAGESIZE) };
        if ticks <= 0 || pages <= 0 {
            return Err(io::Error::other("Linux accounting units unavailable"));
        }
        let mut seen = HashSet::new();
        let mut pass = ProcessPass::default();
        let mut append = |p: Process| {
            if !seen.insert(p.id.pid) {
                return;
            }
            if p.exited() {
                pass.unread += 1;
                return;
            }
            pass.readings.push(ProcessReading {
                pid: p.id.pid,
                unique_id: p.id.unique_id,
                pid_version: p.id.pid_version,
                coalition: p.id.coalition,
                cpu_ns: ((p.ticks as u128) * 1_000_000_000 / ticks as u128) as u64,
                footprint: p.pages.saturating_mul(pages as u64),
            });
        };
        for id in coalitions {
            if let Some(root) = owner(*id) {
                for p in descendants(&root)? {
                    append(p);
                }
            }
        }
        if let Some(pid) = extra
            && let Ok(p) = Process::open(pid)
        {
            append(p);
        }
        Ok(pass)
    }
}

#[cfg(not(any(target_os = "macos", target_os = "linux", windows)))]
pub fn read_owned(_: &HashSet<u64>, _: Option<u32>) -> std::io::Result<ProcessPass> {
    Err(std::io::Error::other(
        "Resource use can be read only on macOS",
    ))
}

#[cfg(not(any(target_os = "macos", target_os = "linux", windows)))]
pub fn app_processes() -> AppProcesses {
    AppProcesses::Process(std::process::id())
}

#[cfg(not(any(target_os = "macos", target_os = "linux", windows)))]
pub fn power_state() -> PowerState {
    PowerState::Plugged
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_record_names_its_coalition_only_once_its_root_is_known() {
        assert_eq!(
            recorded_coalition(
                r#"{"boot_session":"b","directory":"/d","target":"t","root":{"pid":1,"unique_id":2,"pid_version":3,"coalition":42}}"#
            ),
            Some(42)
        );
        assert_eq!(
            recorded_coalition(r#"{"boot_session":"b","directory":"/d","target":"t","root":null}"#),
            None
        );
        assert_eq!(recorded_coalition("not a record"), None);
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn one_pass_reads_this_process_and_a_child_in_no_owned_coalition_is_left_out() {
        let mut child = std::process::Command::new("/bin/sleep")
            .arg("5")
            .spawn()
            .unwrap();
        let own = std::process::id();
        let alone = read_owned(&HashSet::new(), Some(own)).unwrap();
        // The child shares this process's coalition: reading that coalition finds both.
        let coalition = alone.readings.first().map(|reading| reading.coalition);
        let together = read_owned(&HashSet::from_iter(coalition), None).unwrap();
        let _ = child.kill();
        let _ = child.wait();
        assert_eq!(alone.readings.len(), 1, "{alone:?}");
        let reading = alone.readings[0];
        assert_eq!(reading.pid, own);
        assert!(reading.footprint > 0 && reading.cpu_ns > 0, "{reading:?}");
        let pids: Vec<_> = together.readings.iter().map(|entry| entry.pid).collect();
        assert!(
            pids.contains(&own) && pids.contains(&child.id()),
            "{pids:?}"
        );
    }
}

/// The cost of one sample's platform work: run with
/// `cargo test -p bytebite-code-runtime --lib process_usage -- --ignored --nocapture`.
#[cfg(all(test, target_os = "macos"))]
mod cost {
    use super::*;

    #[test]
    #[ignore = "measurement"]
    fn one_pass_and_the_power_state() {
        let own = std::process::id();
        let coalitions = HashSet::from([1, 2, 3]);
        let mut passes = Vec::new();
        let mut powers = Vec::new();
        for _ in 0..200 {
            let start = std::time::Instant::now();
            let pass = read_owned(&coalitions, Some(own)).unwrap();
            passes.push(start.elapsed());
            assert!(!pass.readings.is_empty());
            let start = std::time::Instant::now();
            let _ = power_state();
            powers.push(start.elapsed());
        }
        passes.sort();
        powers.sort();
        let processes = {
            let uid = unsafe { libc::getuid() };
            (unsafe { libc::proc_listpids(4, uid, std::ptr::null_mut(), 0) }) as usize / 4
        };
        println!(
            "pass over ~{processes} user processes: median {:?}, p95 {:?}; power state: median {:?}, p95 {:?}",
            passes[100], passes[190], powers[100], powers[190]
        );
    }
}
