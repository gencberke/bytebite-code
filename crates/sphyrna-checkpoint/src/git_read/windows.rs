//! Every process a read-only Git starts, held in one job (platform seam 9 on
//! Windows). `git` on the search path is often Git for Windows' launcher,
//! which starts the real Git with the same pipes, and Git starts a shell or
//! a helper the same way: ending the launcher alone leaves the pipes open.
//!
//! Git starts suspended, joins a new job that ends every member when it is
//! ended or closed, and only then runs, so nothing it starts escapes. This is
//! the local form of the helper-process constructor that seam 6 plans.
use std::{
    fs::File,
    io,
    os::windows::{
        io::{AsRawHandle, FromRawHandle, OwnedHandle},
        process::CommandExt,
    },
    process::{Child, Command},
    ptr::null,
};
use windows_sys::Win32::{
    Foundation::INVALID_HANDLE_VALUE,
    System::{
        Diagnostics::ToolHelp::{
            CreateToolhelp32Snapshot, TH32CS_SNAPTHREAD, THREADENTRY32, Thread32First, Thread32Next,
        },
        JobObjects::{
            AssignProcessToJobObject, CreateJobObjectW, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
            JOBOBJECT_EXTENDED_LIMIT_INFORMATION, JobObjectExtendedLimitInformation,
            SetInformationJobObject, TerminateJobObject,
        },
        Threading::{
            CREATE_NO_WINDOW, CREATE_SUSPENDED, OpenThread, ResumeThread, THREAD_SUSPEND_RESUME,
        },
    },
};

/// The job of one Git process and everything it starts. Dropping it ends
/// them all.
pub(super) struct ProcessTree {
    job: OwnedHandle,
}

impl ProcessTree {
    /// Start `command` without a console window inside a new job.
    pub(super) fn spawn(command: &mut Command) -> io::Result<(Child, Self)> {
        let tree = Self { job: job()? };
        command.creation_flags(CREATE_NO_WINDOW | CREATE_SUSPENDED);
        let mut child = command.spawn()?;
        // SAFETY: both handles are open for the duration of the call.
        let joined =
            unsafe { AssignProcessToJobObject(tree.job.as_raw_handle(), child.as_raw_handle()) }
                != 0;
        let started = if joined {
            resume(child.id())
        } else {
            Err(io::Error::last_os_error())
        };
        if let Err(error) = started {
            // Still suspended: it has started nothing.
            let _ = child.kill();
            let _ = child.wait();
            return Err(error);
        }
        Ok((child, tree))
    }

    /// End Git and every process in its job.
    pub(super) fn end(&self) {
        // SAFETY: the job handle is open; ending an empty job is harmless.
        unsafe { TerminateJobObject(self.job.as_raw_handle(), 1) };
    }
}

/// A new unnamed job whose members end when its last handle closes.
fn job() -> io::Result<OwnedHandle> {
    // SAFETY: no security attributes or name; a null result is an error.
    let raw = unsafe { CreateJobObjectW(null(), null()) };
    if raw.is_null() {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: a new handle that nothing else owns.
    let job = unsafe { OwnedHandle::from_raw_handle(raw) };
    let mut limits = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
    limits.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
    // SAFETY: `limits` is the structure this class reads, with its size.
    let set = unsafe {
        SetInformationJobObject(
            job.as_raw_handle(),
            JobObjectExtendedLimitInformation,
            (&raw const limits).cast(),
            size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32,
        )
    };
    if set == 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(job)
}

/// Resume the one thread of the suspended new process `process`.
fn resume(process: u32) -> io::Result<()> {
    // SAFETY: a snapshot of all threads; an invalid result is an error.
    let snapshot = unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPTHREAD, 0) };
    if snapshot == INVALID_HANDLE_VALUE {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: a new handle that nothing else owns, closed when this drops.
    let snapshot = unsafe { File::from_raw_handle(snapshot) };
    let mut entry = THREADENTRY32 {
        dwSize: size_of::<THREADENTRY32>() as u32,
        ..Default::default()
    };
    // SAFETY: `entry` is writable and carries its size.
    let mut more = unsafe { Thread32First(snapshot.as_raw_handle(), &mut entry) } != 0;
    while more {
        if entry.th32OwnerProcessID == process {
            // SAFETY: a plain open of a thread by id; null is an error.
            let thread = unsafe { OpenThread(THREAD_SUSPEND_RESUME, 0, entry.th32ThreadID) };
            if thread.is_null() {
                return Err(io::Error::last_os_error());
            }
            // SAFETY: a new handle that nothing else owns.
            let thread = unsafe { OwnedHandle::from_raw_handle(thread) };
            // SAFETY: the handle has resume access.
            if unsafe { ResumeThread(thread.as_raw_handle()) } == u32::MAX {
                return Err(io::Error::last_os_error());
            }
            return Ok(());
        }
        // SAFETY: as for the first entry.
        more = unsafe { Thread32Next(snapshot.as_raw_handle(), &mut entry) } != 0;
    }
    Err(io::Error::new(
        io::ErrorKind::NotFound,
        "the new Git process has no thread to start",
    ))
}
