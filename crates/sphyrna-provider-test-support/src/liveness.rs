//! Whether a process a test spawned or observed can still run code, and
//! ending one the way a crash or the system would.

#[cfg(unix)]
use std::process::{Command, Stdio};

/// The `ps` state of `pid`, empty once the process table no longer lists it.
/// Failing liveness asserts print it so a report shows how the process stood.
#[cfg(unix)]
pub fn process_state(pid: u32) -> String {
    let output = Command::new("/bin/ps")
        .args(["-p", &pid.to_string(), "-o", "stat="])
        .output()
        .expect("run /bin/ps");
    String::from_utf8_lossy(&output.stdout).trim().to_owned()
}

/// Whether `pid` can still run code. Owned-work cleanup returns once no owned
/// process is a live member of the job's coalition. A process it killed can
/// then still be in the kernel's exit path, which `ps` marks with the `E` flag
/// (for example `?E` while a large address space is torn down) before it turns
/// into a zombie (`Z`). Neither an exiting process nor a zombie runs code
/// again, so both count as gone (GEN-177). `kill(pid, 0)` is no substitute: it
/// also succeeds for both.
#[cfg(unix)]
pub fn process_alive(pid: u32) -> bool {
    let state = process_state(pid);
    !state.is_empty() && !state.starts_with('Z') && !state.contains('E')
}

/// Whether `pid` is still in the process table, as `kill -0` answers it: a
/// zombie counts.
#[cfg(unix)]
pub fn process_exists(pid: u32) -> bool {
    Command::new("/bin/kill")
        .args(["-0", &pid.to_string()])
        .stderr(Stdio::null())
        .status()
        .unwrap()
        .success()
}

/// End `pid` at once with `SIGKILL`; whether the signal was delivered.
#[cfg(unix)]
pub fn kill_process(pid: u32) -> bool {
    Command::new("/bin/kill")
        .args(["-KILL", &pid.to_string()])
        .status()
        .unwrap()
        .success()
}

/// How `pid` stands, empty once no process has that id: `running`, or
/// `exited` while a handle still keeps the ended process's record.
#[cfg(windows)]
pub fn process_state(pid: u32) -> String {
    match system::Process::open(pid, system::SYNCHRONIZE) {
        None => String::new(),
        Some(process) if process.running() => "running".into(),
        Some(_) => "exited".into(),
    }
}

/// Whether `pid` can still run code: it exists and has not exited.
#[cfg(windows)]
pub fn process_alive(pid: u32) -> bool {
    system::Process::open(pid, system::SYNCHRONIZE).is_some_and(|process| process.running())
}

/// Whether `pid` has not exited. Windows keeps no zombie that can be told
/// apart from a running process by id, so this is [`process_alive`].
#[cfg(windows)]
pub fn process_exists(pid: u32) -> bool {
    process_alive(pid)
}

/// End `pid` at once, as Task Manager does; whether it was ended.
#[cfg(windows)]
pub fn kill_process(pid: u32) -> bool {
    system::Process::open(pid, system::PROCESS_TERMINATE).is_some_and(|process| process.terminate())
}

/// The few kernel32 calls these need, declared here so the test support adds
/// no dependency.
#[cfg(windows)]
mod system {
    use std::ffi::c_void;

    pub const SYNCHRONIZE: u32 = 0x0010_0000;
    pub const PROCESS_TERMINATE: u32 = 0x0001;
    const WAIT_TIMEOUT: u32 = 0x0000_0102;

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn OpenProcess(access: u32, inherit: i32, pid: u32) -> *mut c_void;
        fn WaitForSingleObject(handle: *mut c_void, milliseconds: u32) -> u32;
        fn TerminateProcess(handle: *mut c_void, exit_code: u32) -> i32;
        fn CloseHandle(handle: *mut c_void) -> i32;
    }

    /// An open handle to a process, closed when dropped.
    pub struct Process(*mut c_void);

    impl Process {
        pub fn open(pid: u32, access: u32) -> Option<Self> {
            // SAFETY: OpenProcess takes no pointers; a null result is checked.
            let handle = unsafe { OpenProcess(access, 0, pid) };
            (!handle.is_null()).then_some(Self(handle))
        }

        pub fn running(&self) -> bool {
            // SAFETY: the handle is open and was opened with SYNCHRONIZE.
            unsafe { WaitForSingleObject(self.0, 0) == WAIT_TIMEOUT }
        }

        pub fn terminate(&self) -> bool {
            // SAFETY: the handle is open and was opened with PROCESS_TERMINATE.
            unsafe { TerminateProcess(self.0, 1) != 0 }
        }
    }

    impl Drop for Process {
        fn drop(&mut self) {
            // SAFETY: the handle is open and owned by this value alone.
            unsafe { CloseHandle(self.0) };
        }
    }
}
