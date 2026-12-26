//! Creating a process: suspended, inside its job, with only its listed
//! handles, then resumed through its own primary thread.
use std::{
    ffi::OsStr,
    io,
    marker::PhantomData,
    os::windows::{
        ffi::OsStrExt,
        io::{AsRawHandle, FromRawHandle, OwnedHandle},
    },
    path::Path,
    ptr::{null, null_mut},
    sync::Mutex,
    time::Duration,
};
use windows_sys::Win32::{
    Foundation::{HANDLE, HANDLE_FLAG_INHERIT, SetHandleInformation, WAIT_OBJECT_0},
    System::Console::{COORD, ClosePseudoConsole, CreatePseudoConsole, HPCON, ResizePseudoConsole},
    System::Threading::{
        CREATE_NO_WINDOW, CREATE_SUSPENDED, CREATE_UNICODE_ENVIRONMENT, CreateProcessW,
        DeleteProcThreadAttributeList, EXTENDED_STARTUPINFO_PRESENT, GetExitCodeProcess,
        InitializeProcThreadAttributeList, LPPROC_THREAD_ATTRIBUTE_LIST,
        PROC_THREAD_ATTRIBUTE_HANDLE_LIST, PROC_THREAD_ATTRIBUTE_JOB_LIST,
        PROC_THREAD_ATTRIBUTE_PSEUDOCONSOLE, PROCESS_INFORMATION, ResumeThread,
        STARTF_USESTDHANDLES, STARTUPINFOEXW, STARTUPINFOW, UpdateProcThreadAttribute,
        WaitForSingleObject,
    },
};

/// Held around every creation, so no two creations of this crate overlap the
/// moments their handles are inheritable.
static CREATION: Mutex<()> = Mutex::new(());

/// What to create.
pub struct Start<'a> {
    /// The executable's full path, a `.exe`. Nothing is searched for.
    pub application: &'a Path,
    /// From [`crate::command_line`].
    pub command_line: Vec<u16>,
    /// From [`crate::Environment::block`].
    pub environment: &'a [u16],
    /// The child's working folder.
    pub directory: &'a Path,
    /// Standard input, output and error: three distinct handles, the only
    /// ones the child inherits. The caller closes its copies once created.
    pub stdio: [&'a OwnedHandle; 3],
    /// The job the child is a member of from its creation.
    pub job: &'a OwnedHandle,
}

/// A created process that has not run yet.
pub struct Suspended {
    pub process: OwnedHandle,
    pub thread: PrimaryThread,
    pub pid: u32,
}

/// The primary thread `CreateProcessW` returned for a suspended process.
pub struct PrimaryThread(OwnedHandle);

impl PrimaryThread {
    /// Let the process run. It was suspended exactly once; anything else
    /// fails with an error that carries no OS error code.
    pub fn resume(&self) -> io::Result<()> {
        // SAFETY: the handle is the primary thread `CreateProcessW` returned,
        // with the suspend-resume right it grants.
        match unsafe { ResumeThread(self.0.as_raw_handle()) } {
            1 => Ok(()),
            u32::MAX => Err(io::Error::last_os_error()),
            _ => Err(io::Error::other("the process was not held suspended once")),
        }
    }
}

/// Create `start` suspended, inside its job, without a console window,
/// inheriting exactly its three standard handles.
pub fn start_suspended(start: Start<'_>) -> io::Result<Suspended> {
    create(
        start.application,
        start.command_line,
        start.environment,
        start.directory,
        start.job,
        ConsoleMode::Stdio(start.stdio),
    )
}

/// A ConPTY owned by the host. Its pipes are consumed by the console host,
/// never inherited by the process attached to it.
pub struct PseudoConsole(HPCON);
impl PseudoConsole {
    pub fn new(
        input: &OwnedHandle,
        output: &OwnedHandle,
        cols: i16,
        rows: i16,
    ) -> io::Result<Self> {
        let mut console = 0;
        // SAFETY: both pipe handles remain open for creation and the result
        // is owned only on success. HRESULT is negative on failure.
        let result = unsafe {
            CreatePseudoConsole(
                COORD { X: cols, Y: rows },
                input.as_raw_handle(),
                output.as_raw_handle(),
                0,
                &mut console,
            )
        };
        if result < 0 {
            return Err(io::Error::other("Could not create pseudoconsole"));
        }
        Ok(Self(console))
    }
    pub fn resize(&self, cols: i16, rows: i16) -> bool {
        // SAFETY: self owns the live console throughout this operation.
        unsafe { ResizePseudoConsole(self.0, COORD { X: cols, Y: rows }) >= 0 }
    }
    /// Same suspended launch and atomic Job assignment as start_suspended.
    pub fn start_suspended(
        &self,
        application: &Path,
        command_line: Vec<u16>,
        environment: &[u16],
        directory: &Path,
        job: &OwnedHandle,
    ) -> io::Result<Suspended> {
        create(
            application,
            command_line,
            environment,
            directory,
            job,
            ConsoleMode::Pty(self),
        )
    }
}
impl Drop for PseudoConsole {
    fn drop(&mut self) {
        // SAFETY: this is the sole owner of the console.
        unsafe { ClosePseudoConsole(self.0) }
    }
}
enum ConsoleMode<'a> {
    Stdio([&'a OwnedHandle; 3]),
    Pty(&'a PseudoConsole),
}

fn create(
    application: &Path,
    mut command_line: Vec<u16>,
    environment: &[u16],
    directory: &Path,
    job: &OwnedHandle,
    mode: ConsoleMode<'_>,
) -> io::Result<Suspended> {
    let application = native_executable(application)?;
    let directory = wide(directory.as_os_str(), "working folder")?;
    let terminated = |block: &[u16]| block.len() >= 2 && block.ends_with(&[0, 0]);
    if !terminated(environment) || command_line.last() != Some(&0) {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "the command line or environment block is not terminated",
        ));
    }
    let inherited: [HANDLE; 3];
    let jobs: [HANDLE; 1] = [job.as_raw_handle()];
    let mut attributes = AttributeList::new(2)?;
    attributes.set(PROC_THREAD_ATTRIBUTE_JOB_LIST, &jobs)?;
    let mut startup = STARTUPINFOEXW::default();
    startup.StartupInfo.cb = size_of::<STARTUPINFOEXW>() as u32;
    let (stdio, window_flag) = match mode {
        ConsoleMode::Stdio(stdio) => {
            inherited = stdio.map(|handle| handle.as_raw_handle());
            if inherited[0] == inherited[1]
                || inherited[0] == inherited[2]
                || inherited[1] == inherited[2]
            {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidInput,
                    "the three standard handles must be three different handles",
                ));
            }
            attributes.set(PROC_THREAD_ATTRIBUTE_HANDLE_LIST, &inherited)?;
            startup.StartupInfo.dwFlags = STARTF_USESTDHANDLES;
            startup.StartupInfo.hStdInput = inherited[0];
            startup.StartupInfo.hStdOutput = inherited[1];
            startup.StartupInfo.hStdError = inherited[2];
            (Some(stdio), CREATE_NO_WINDOW)
        }
        ConsoleMode::Pty(console) => {
            // SAFETY: unlike a handle list, this attribute takes HPCON by
            // value. The borrowed console outlives CreateProcessW.
            let set = unsafe {
                UpdateProcThreadAttribute(
                    attributes.as_ptr(),
                    0,
                    PROC_THREAD_ATTRIBUTE_PSEUDOCONSOLE as usize,
                    console.0 as *const _,
                    size_of::<HPCON>(),
                    null_mut(),
                    null_mut(),
                )
            };
            if set == 0 {
                return Err(io::Error::last_os_error());
            }
            // Explicit null standard handles let ConPTY supply all three
            // streams even when the host itself has redirected stdio.
            startup.StartupInfo.dwFlags = STARTF_USESTDHANDLES;
            (None, 0)
        }
    };
    startup.lpAttributeList = attributes.as_ptr();
    let mut information = PROCESS_INFORMATION::default();
    let failure = {
        // The lock guards no data a panic could leave half-written.
        let _creating = CREATION.lock().unwrap_or_else(|poison| poison.into_inner());
        let _inheritable = stdio
            .as_ref()
            .map(|handles| Inheritable::set(handles))
            .transpose()?;
        // SAFETY: every string is NUL-terminated (the environment block
        // doubly) and outlives the call; `command_line` is writable as the
        // call requires; `startup` is a complete STARTUPINFOEXW whose list
        // and handles stay alive until the call returns; `information`
        // receives the result.
        let created = unsafe {
            CreateProcessW(
                application.as_ptr(),
                command_line.as_mut_ptr(),
                null(),
                null(),
                i32::from(stdio.is_some()),
                CREATE_SUSPENDED
                    | window_flag
                    | CREATE_UNICODE_ENVIRONMENT
                    | EXTENDED_STARTUPINFO_PRESENT,
                environment.as_ptr().cast(),
                directory.as_ptr(),
                (&raw const startup).cast::<STARTUPINFOW>(),
                &mut information,
            )
        };
        // Read before `_inheritable` resets the flags and the last error.
        (created == 0).then(io::Error::last_os_error)
    };
    if let Some(error) = failure {
        return Err(error);
    }
    // SAFETY: on success both handles are new and owned by nothing else.
    let (process, thread) = unsafe {
        (
            OwnedHandle::from_raw_handle(information.hProcess),
            OwnedHandle::from_raw_handle(information.hThread),
        )
    };
    Ok(Suspended {
        process,
        thread: PrimaryThread(thread),
        pid: information.dwProcessId,
    })
}

/// Wait up to `limit` for `process` to exit; whether it has.
pub fn wait(process: &OwnedHandle, limit: Duration) -> bool {
    // Never `u32::MAX`, which waits forever.
    let milliseconds = limit.as_millis().min(u128::from(u32::MAX - 1)) as u32;
    // SAFETY: `process` is a live process handle; without the synchronize
    // right the wait fails, which reads as not exited.
    unsafe { WaitForSingleObject(process.as_raw_handle(), milliseconds) == WAIT_OBJECT_0 }
}

/// The exit code of a process that has exited.
pub fn exit_code(process: &OwnedHandle) -> io::Result<u32> {
    let mut code = 0u32;
    // SAFETY: `process` is a live process handle and `code` a valid place.
    if unsafe { GetExitCodeProcess(process.as_raw_handle(), &mut code) } == 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(code)
}

/// The NUL-terminated name of a native executable given by its full path:
/// a batch file would run through `cmd.exe`, and a bare name be searched for.
fn native_executable(application: &Path) -> io::Result<Vec<u16>> {
    let native = application.is_absolute()
        && application
            .extension()
            .is_some_and(|extension| extension.eq_ignore_ascii_case("exe"));
    if !native {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            format!(
                "{} is not a Windows executable named by its full path",
                application.display()
            ),
        ));
    }
    wide(application.as_os_str(), "executable path")
}

fn wide(value: &OsStr, what: &str) -> io::Result<Vec<u16>> {
    let wide: Vec<u16> = value.encode_wide().chain([0]).collect();
    if wide[..wide.len() - 1].contains(&0) {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            format!("the {what} contains a NUL character"),
        ));
    }
    Ok(wide)
}

/// A process-and-thread attribute list, deleted when dropped. It points into
/// the values given to `set`, which the lifetime keeps alive.
struct AttributeList<'a> {
    buffer: Vec<usize>,
    values: PhantomData<&'a [HANDLE]>,
}

impl<'a> AttributeList<'a> {
    fn new(count: u32) -> io::Result<Self> {
        let mut size = 0usize;
        // SAFETY: with a null list the call only reports the size it needs.
        unsafe { InitializeProcThreadAttributeList(null_mut(), count, 0, &mut size) };
        if size == 0 {
            return Err(io::Error::last_os_error());
        }
        let mut buffer = vec![0usize; size.div_ceil(size_of::<usize>())];
        // SAFETY: `buffer` is pointer-aligned and at least `size` bytes long.
        if unsafe {
            InitializeProcThreadAttributeList(buffer.as_mut_ptr().cast(), count, 0, &mut size)
        } == 0
        {
            // Not initialized, so not deleted: the buffer is simply freed.
            return Err(io::Error::last_os_error());
        }
        Ok(Self {
            buffer,
            values: PhantomData,
        })
    }

    fn as_ptr(&mut self) -> LPPROC_THREAD_ATTRIBUTE_LIST {
        self.buffer.as_mut_ptr().cast()
    }

    fn set(&mut self, attribute: u32, values: &'a [HANDLE]) -> io::Result<()> {
        // SAFETY: the list is initialized; `values` outlives the list by its
        // lifetime, and its size in bytes is given.
        let set = unsafe {
            UpdateProcThreadAttribute(
                self.as_ptr(),
                0,
                attribute as usize,
                values.as_ptr().cast(),
                size_of_val(values),
                null_mut(),
                null(),
            )
        };
        if set == 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(())
    }
}

impl Drop for AttributeList<'_> {
    fn drop(&mut self) {
        // SAFETY: the list was initialized in `new` and is deleted once.
        unsafe { DeleteProcThreadAttributeList(self.as_ptr()) };
    }
}

/// The listed handles, inheritable only while the child is created, as the
/// handle list requires.
struct Inheritable<'a>(&'a [&'a OwnedHandle]);

impl<'a> Inheritable<'a> {
    fn set(handles: &'a [&'a OwnedHandle]) -> io::Result<Self> {
        let inheritable = Self(handles);
        for handle in handles {
            // SAFETY: `handle` is a live handle owned by the caller.
            if unsafe {
                SetHandleInformation(
                    handle.as_raw_handle(),
                    HANDLE_FLAG_INHERIT,
                    HANDLE_FLAG_INHERIT,
                )
            } == 0
            {
                return Err(io::Error::last_os_error());
            }
        }
        Ok(inheritable)
    }
}

impl Drop for Inheritable<'_> {
    fn drop(&mut self) {
        for handle in self.0 {
            // SAFETY: `handle` is a live handle owned by the caller.
            unsafe { SetHandleInformation(handle.as_raw_handle(), HANDLE_FLAG_INHERIT, 0) };
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Environment, command_line, create_job, null_device, pipe, terminate_job};
    use std::{os::windows::io::AsRawHandle, path::PathBuf};
    use windows_sys::Win32::{
        Foundation::{ERROR_BROKEN_PIPE, GetHandleInformation},
        System::JobObjects::IsProcessInJob,
        System::Pipes::PeekNamedPipe,
    };

    /// `sort.exe` reads its input to the end before it writes or exits, so
    /// it lives exactly as long as its input stays open.
    fn sort() -> PathBuf {
        PathBuf::from(std::env::var_os("SystemRoot").expect("SystemRoot is set"))
            .join("System32")
            .join("sort.exe")
    }

    /// A sort.exe in `job` whose input is the read end of a pipe whose write
    /// end the caller gets.
    fn start_sort(job: &OwnedHandle) -> (Suspended, OwnedHandle) {
        let (input, writer) = pipe().unwrap();
        let output = null_device(true).unwrap();
        let error = null_device(true).unwrap();
        let program = sort();
        let started = start_suspended(Start {
            application: &program,
            command_line: command_line(program.as_os_str(), []).unwrap(),
            environment: &Environment::inherited().block().unwrap(),
            directory: &std::env::temp_dir(),
            stdio: [&input, &output, &error],
            job,
        })
        .unwrap();
        (started, writer)
    }

    fn in_job(process: &OwnedHandle, job: &OwnedHandle) -> bool {
        let mut result = 0;
        // SAFETY: both handles are live; `result` is a valid BOOL.
        assert_ne!(
            unsafe { IsProcessInJob(process.as_raw_handle(), job.as_raw_handle(), &mut result) },
            0
        );
        result != 0
    }

    /// Another handle of the app that is inheritable at the moment of the
    /// start, as a provider's pipe end is while that provider is created,
    /// does not reach the child: once the app closes its copy, the pipe has
    /// no writer left although the child runs.
    #[test]
    fn a_child_inherits_only_its_listed_handles_and_is_in_its_job_before_it_runs() {
        let (bystander, bystander_writer) = pipe().unwrap();
        // SAFETY: a live handle this test owns.
        let marked = unsafe {
            SetHandleInformation(
                bystander_writer.as_raw_handle(),
                HANDLE_FLAG_INHERIT,
                HANDLE_FLAG_INHERIT,
            )
        };
        assert_ne!(marked, 0);
        let job = create_job(None).unwrap();
        let (started, input) = start_sort(&job);
        assert!(
            in_job(&started.process, &job),
            "not in its job when created"
        );
        started.thread.resume().unwrap();
        let again = started.thread.resume().unwrap_err();
        assert_eq!(again.raw_os_error(), None, "{again}");
        drop(bystander_writer);
        assert!(!wait(&started.process, Duration::ZERO), "the child ended");
        let mut available = 0u32;
        // SAFETY: a live pipe handle; only the count is asked for.
        let peeked = unsafe {
            PeekNamedPipe(
                bystander.as_raw_handle(),
                null_mut(),
                0,
                null_mut(),
                &mut available,
                null_mut(),
            )
        };
        let error = io::Error::last_os_error();
        assert!(
            peeked == 0 && error.raw_os_error() == Some(ERROR_BROKEN_PIPE as i32),
            "the child holds the app's other inheritable handle"
        );
        drop(input);
        assert!(wait(&started.process, Duration::from_secs(10)));
        assert_eq!(exit_code(&started.process).unwrap(), 0);
        terminate_job(&job, 1).unwrap();
    }

    #[test]
    fn a_writer_can_finish_after_the_supervisor_closes_the_job() {
        let job = create_job(None).unwrap();
        let (started, input) = start_sort(&job);
        crate::allow_finish_on_close(&job).unwrap();
        started.thread.resume().unwrap();
        drop(job);
        assert!(!wait(&started.process, Duration::from_millis(250)));
        drop(input);
        assert!(wait(&started.process, Duration::from_secs(10)));
        assert_eq!(exit_code(&started.process).unwrap(), 0);
    }

    #[test]
    fn ending_the_job_ends_its_child_with_the_code_given() {
        let job = create_job(None).unwrap();
        let (started, _input) = start_sort(&job);
        started.thread.resume().unwrap();
        terminate_job(&job, 7).unwrap();
        assert!(wait(&started.process, Duration::from_secs(10)));
        assert_eq!(exit_code(&started.process).unwrap(), 7);
    }

    #[test]
    fn only_a_native_executable_named_by_its_full_path_is_started() {
        let job = create_job(None).unwrap();
        let handles = [
            null_device(false).unwrap(),
            null_device(true).unwrap(),
            null_device(true).unwrap(),
        ];
        for application in ["C:\\Windows\\System32\\x.cmd", "sort.exe", "C:\\a.exe."] {
            let refused = start_suspended(Start {
                application: Path::new(application),
                command_line: command_line(OsStr::new(application), []).unwrap(),
                environment: &[0, 0],
                directory: &std::env::temp_dir(),
                stdio: [&handles[0], &handles[1], &handles[2]],
                job: &job,
            });
            // Refused by this crate, before the system is asked: no system code.
            assert_eq!(
                refused
                    .err()
                    .map(|error| (error.kind(), error.raw_os_error())),
                Some((io::ErrorKind::InvalidInput, None)),
                "{application}"
            );
        }
    }

    #[test]
    fn one_handle_in_two_standard_slots_is_refused_by_name() {
        let job = create_job(None).unwrap();
        let input = null_device(false).unwrap();
        let output = null_device(true).unwrap();
        let program = sort();
        let refused = start_suspended(Start {
            application: &program,
            command_line: command_line(program.as_os_str(), []).unwrap(),
            environment: &Environment::inherited().block().unwrap(),
            directory: &std::env::temp_dir(),
            stdio: [&input, &output, &output],
            job: &job,
        });
        let error = refused.err().expect("refused");
        assert_eq!(error.raw_os_error(), None);
        assert!(error.to_string().contains("different handles"), "{error}");
    }

    #[test]
    fn the_listed_handles_are_not_inheritable_once_the_child_exists() {
        let job = create_job(None).unwrap();
        let (input, _writer) = pipe().unwrap();
        let output = null_device(true).unwrap();
        let error = null_device(true).unwrap();
        let program = sort();
        let _started = start_suspended(Start {
            application: &program,
            command_line: command_line(program.as_os_str(), []).unwrap(),
            environment: &Environment::inherited().block().unwrap(),
            directory: &std::env::temp_dir(),
            stdio: [&input, &output, &error],
            job: &job,
        })
        .unwrap();
        for handle in [&input, &output, &error] {
            let mut flags = 0;
            // SAFETY: a live handle and a writable flags value.
            assert_ne!(
                unsafe { GetHandleInformation(handle.as_raw_handle(), &mut flags) },
                0
            );
            assert_eq!(flags & HANDLE_FLAG_INHERIT, 0);
        }
    }
}
