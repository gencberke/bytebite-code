//! Whether a process a test spawned or observed can still run code, and
//! ending one the way a crash or the system would.

use std::path::Path;
#[cfg(unix)]
use std::process::{Command, Stdio};

/// A sleeping process unrelated to any provider, so a test can check that
/// cleanup leaves it alone. Ended when dropped.
///
/// It inherits no handle of the test. On Windows `std::process::Command`
/// starts a child that inherits every handle inheritable at that moment, and
/// the runtime makes a provider's pipe ends inheritable while it creates the
/// provider: a bystander started then would hold another test's provider
/// output open for as long as it sleeps.
pub struct Bystander(system_bystander::Process);

impl Bystander {
    /// Sleep for `seconds`. Windows has no sleep program, so there `peer`, a
    /// scripted peer, sleeps instead.
    pub fn start(peer: &Path, seconds: u64) -> Self {
        Self(system_bystander::Process::start(peer, seconds))
    }

    pub fn id(&self) -> u32 {
        self.0.id()
    }
}

#[cfg(unix)]
mod system_bystander {
    use super::*;

    pub struct Process(std::process::Child);

    impl Process {
        pub fn start(_peer: &Path, seconds: u64) -> Self {
            Self(
                Command::new("/bin/sleep")
                    .arg(seconds.to_string())
                    .spawn()
                    .unwrap(),
            )
        }

        pub fn id(&self) -> u32 {
            self.0.id()
        }
    }

    impl Drop for Process {
        fn drop(&mut self) {
            let _ = self.0.kill();
            let _ = self.0.wait();
        }
    }
}

#[cfg(windows)]
mod system_bystander {
    use super::*;

    pub struct Process {
        process: system::Process,
        id: u32,
    }

    impl Process {
        pub fn start(peer: &Path, seconds: u64) -> Self {
            let (process, id) = system::start_without_handles(
                peer,
                &format!(
                    "\"{}\" {} {seconds}",
                    peer.display(),
                    crate::staged_launch::SLEEP_ARGUMENT
                ),
            )
            .unwrap_or_else(|error| panic!("start {}: {error}", peer.display()));
            Self { process, id }
        }

        pub fn id(&self) -> u32 {
            self.id
        }
    }

    impl Drop for Process {
        fn drop(&mut self) {
            self.process.terminate();
            self.process.wait();
        }
    }
}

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

/// When `pid` started, as `ps` prints it; empty once no process has that id.
/// With the id it tells a process apart from a later one given the same id.
#[cfg(unix)]
pub fn process_birth(pid: u32) -> String {
    let output = Command::new("/bin/ps")
        .args(["-p", &pid.to_string(), "-o", "lstart="])
        .output()
        .unwrap();
    String::from_utf8_lossy(&output.stdout).trim().to_owned()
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

/// When `pid` started, in the kernel's 100 ns ticks; empty once no process
/// has that id. With the id it tells a process apart from a later one given
/// the same id.
#[cfg(windows)]
pub fn process_birth(pid: u32) -> String {
    system::Process::open(pid, system::PROCESS_QUERY_LIMITED_INFORMATION)
        .and_then(|process| process.creation_time())
        .map_or_else(String::new, |time| time.to_string())
}

/// The few kernel32 calls these need, declared here so the test support adds
/// no dependency.
#[cfg(windows)]
mod system {
    use std::{ffi::c_void, io, os::windows::ffi::OsStrExt, path::Path};

    pub const SYNCHRONIZE: u32 = 0x0010_0000;
    pub const PROCESS_TERMINATE: u32 = 0x0001;
    pub const PROCESS_QUERY_LIMITED_INFORMATION: u32 = 0x1000;
    const WAIT_TIMEOUT: u32 = 0x0000_0102;
    const INFINITE: u32 = u32::MAX;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    /// The exit code `kill_process` gives: 128 + SIGKILL, as a shell reports a killed child.
    const KILLED_EXIT_CODE: u32 = 137;

    #[repr(C)]
    struct StartupInfo {
        size: u32,
        reserved: *mut u16,
        desktop: *mut u16,
        title: *mut u16,
        x: u32,
        y: u32,
        x_size: u32,
        y_size: u32,
        x_count_chars: u32,
        y_count_chars: u32,
        fill_attribute: u32,
        flags: u32,
        show_window: u16,
        reserved2_size: u16,
        reserved2: *mut u8,
        input: *mut c_void,
        output: *mut c_void,
        error: *mut c_void,
    }

    #[repr(C)]
    struct ProcessInformation {
        process: *mut c_void,
        thread: *mut c_void,
        process_id: u32,
        thread_id: u32,
    }

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn OpenProcess(access: u32, inherit: i32, pid: u32) -> *mut c_void;
        fn WaitForSingleObject(handle: *mut c_void, milliseconds: u32) -> u32;
        fn TerminateProcess(handle: *mut c_void, exit_code: u32) -> i32;
        fn CloseHandle(handle: *mut c_void) -> i32;
        fn CreateProcessW(
            application: *const u16,
            command_line: *mut u16,
            process_attributes: *const c_void,
            thread_attributes: *const c_void,
            inherit_handles: i32,
            creation_flags: u32,
            environment: *const c_void,
            current_directory: *const u16,
            startup_info: *const StartupInfo,
            process_information: *mut ProcessInformation,
        ) -> i32;
        fn GetProcessTimes(
            handle: *mut c_void,
            creation: *mut u64,
            exit: *mut u64,
            kernel: *mut u64,
            user: *mut u64,
        ) -> i32;
    }

    /// Start `application` with `command_line`, inheriting no handle, and
    /// return the process and its id.
    pub fn start_without_handles(
        application: &Path,
        command_line: &str,
    ) -> io::Result<(Process, u32)> {
        let wide = |text: &std::ffi::OsStr| -> Vec<u16> { text.encode_wide().chain([0]).collect() };
        let application = wide(application.as_os_str());
        let mut command_line = wide(command_line.as_ref());
        // SAFETY: an all-zero STARTUPINFOW and PROCESS_INFORMATION are valid
        // values: null pointers and handles, zero sizes and flags.
        let mut startup: StartupInfo = unsafe { std::mem::zeroed() };
        startup.size = size_of::<StartupInfo>() as u32;
        let mut information: ProcessInformation = unsafe { std::mem::zeroed() };
        // SAFETY: both strings are NUL-terminated and outlive the call, the
        // command line is writable as the call requires, and the structures
        // are valid for the call's reads and writes.
        let created = unsafe {
            CreateProcessW(
                application.as_ptr(),
                command_line.as_mut_ptr(),
                std::ptr::null(),
                std::ptr::null(),
                0,
                CREATE_NO_WINDOW,
                std::ptr::null(),
                std::ptr::null(),
                &startup,
                &mut information,
            )
        };
        if created == 0 {
            return Err(io::Error::last_os_error());
        }
        // SAFETY: the thread handle is new and owned here alone.
        unsafe { CloseHandle(information.thread) };
        Ok((Process(information.process), information.process_id))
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
            unsafe { TerminateProcess(self.0, KILLED_EXIT_CODE) != 0 }
        }

        pub fn wait(&self) {
            // SAFETY: the handle is open and has SYNCHRONIZE access.
            unsafe { WaitForSingleObject(self.0, INFINITE) };
        }

        pub fn creation_time(&self) -> Option<u64> {
            let mut times = [0u64; 4];
            let [creation, exit, kernel, user] = &mut times;
            // SAFETY: the handle is open with PROCESS_QUERY_LIMITED_INFORMATION;
            // each pointer is to a FILETIME-sized u64 that outlives the call.
            let read = unsafe { GetProcessTimes(self.0, creation, exit, kernel, user) } != 0;
            read.then_some(times[0])
        }
    }

    impl Drop for Process {
        fn drop(&mut self) {
            // SAFETY: the handle is open and owned by this value alone.
            unsafe { CloseHandle(self.0) };
        }
    }
}
