//! The Job Object a process is created in.
use std::{
    ffi::OsStr,
    io,
    os::windows::{
        ffi::OsStrExt,
        io::{AsRawHandle, FromRawHandle, OwnedHandle},
    },
    ptr::{null, null_mut},
};
use windows_sys::Win32::{
    Foundation::{ERROR_ALREADY_EXISTS, GetLastError},
    System::JobObjects::{
        CreateJobObjectW, JOB_OBJECT_LIMIT_DIE_ON_UNHANDLED_EXCEPTION,
        JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE, JOBOBJECT_BASIC_ACCOUNTING_INFORMATION,
        JOBOBJECT_EXTENDED_LIMIT_INFORMATION, JobObjectBasicAccountingInformation,
        JobObjectExtendedLimitInformation, QueryInformationJobObject, SetInformationJobObject,
        TerminateJobObject,
    },
};

/// A new job, named or not, that no process can leave: it allows no
/// breakaway, so everything its members start joins it too. Closing its last
/// handle ends every member; a member that crashes ends without an error
/// dialog. A name that already exists is refused with `AlreadyExists`, so the
/// job is always new and the caller's handle the only one.
pub fn create_job(name: Option<&OsStr>) -> io::Result<OwnedHandle> {
    let name: Option<Vec<u16>> = name.map(|name| name.encode_wide().chain([0]).collect());
    if name
        .as_ref()
        .is_some_and(|name| name[..name.len() - 1].contains(&0))
    {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "the job name contains a NUL character",
        ));
    }
    // SAFETY: the name is NUL-terminated and outlives the call; null
    // attributes give a handle no child inherits.
    let raw =
        unsafe { CreateJobObjectW(null(), name.as_ref().map_or(null(), |name| name.as_ptr())) };
    if raw.is_null() {
        return Err(io::Error::last_os_error());
    }
    // Only a name can already exist; an unnamed job's success is not
    // promised to reset the thread's last error.
    // SAFETY: no call since `CreateJobObjectW` has changed the last error.
    let existed = name.is_some() && unsafe { GetLastError() } == ERROR_ALREADY_EXISTS;
    // SAFETY: a non-null result is a new handle that nothing else owns.
    let job = unsafe { OwnedHandle::from_raw_handle(raw) };
    if existed {
        return Err(io::Error::new(
            io::ErrorKind::AlreadyExists,
            "the job name is already in use",
        ));
    }
    set_limits(&job, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE)?;
    Ok(job)
}

/// Let a writer finish even if the app quits or crashes. Set this while
/// suspended, after creation has succeeded and before the first write.
pub fn allow_finish_on_close(job: &OwnedHandle) -> io::Result<()> {
    set_limits(job, 0)
}

fn set_limits(job: &OwnedHandle, flags: u32) -> io::Result<()> {
    let mut limits = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
    limits.BasicLimitInformation.LimitFlags = flags | JOB_OBJECT_LIMIT_DIE_ON_UNHANDLED_EXCEPTION;
    // SAFETY: `limits` is a valid value of the class named, of the size given.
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
    Ok(())
}

/// End every process of `job` with `exit_code`. Ending a job with no process
/// left succeeds.
pub fn terminate_job(job: &OwnedHandle, exit_code: u32) -> io::Result<()> {
    // SAFETY: `job` is a live job handle; the call fails without the
    // terminate right, which the result reports.
    if unsafe { TerminateJobObject(job.as_raw_handle(), exit_code) } == 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(())
}

/// Live members, including descendants of a root process that has already exited.
pub fn active_processes(job: &OwnedHandle) -> io::Result<u32> {
    let mut accounting = JOBOBJECT_BASIC_ACCOUNTING_INFORMATION::default();
    // SAFETY: `accounting` is a valid value of the class named, of the size given.
    if unsafe {
        QueryInformationJobObject(
            job.as_raw_handle(),
            JobObjectBasicAccountingInformation,
            (&mut accounting as *mut JOBOBJECT_BASIC_ACCOUNTING_INFORMATION).cast(),
            size_of::<JOBOBJECT_BASIC_ACCOUNTING_INFORMATION>() as u32,
            null_mut(),
        )
    } == 0
    {
        return Err(io::Error::last_os_error());
    }
    Ok(accounting.ActiveProcesses)
}
