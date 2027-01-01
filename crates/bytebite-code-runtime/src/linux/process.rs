//! A pidfd pins the signal target across exit and PID reuse. Include the
//! pidfs inode (Linux 6.9+) in addition to the start tick in public identities.
use crate::Identity;
use std::{
    fs::{self, File},
    io,
    os::{
        fd::{AsRawFd, FromRawFd, RawFd},
        unix::fs::MetadataExt,
    },
};

pub(crate) struct Process {
    pub id: Identity,
    pub parent: u32,
    pub ticks: u64,
    pub pages: u64,
    fd: File,
}

/// Readable once the process exits.
impl AsRawFd for Process {
    fn as_raw_fd(&self) -> RawFd {
        self.fd.as_raw_fd()
    }
}

/// Whether a process could not be opened because it is gone. Another failure,
/// such as no descriptor left, tells nothing about the process.
pub(crate) fn gone(error: &io::Error) -> bool {
    error.kind() == io::ErrorKind::NotFound || error.raw_os_error() == Some(libc::ESRCH)
}

impl Process {
    pub fn open(pid: u32) -> io::Result<Self> {
        // SAFETY: pidfd_open returns a new descriptor or -1.
        let fd = unsafe { libc::syscall(libc::SYS_pidfd_open, pid, 0) };
        if fd < 0 {
            return Err(io::Error::last_os_error());
        }
        let fd = unsafe { File::from_raw_fd(fd as i32) };
        let stat = fs::read(format!("/proc/{pid}/stat"))?;
        // comm is arbitrary bytes and may itself contain spaces and ')'.
        let mut fields = stat
            .rsplitn(2, |b| *b == b')')
            .next()
            .unwrap_or_default()
            .split(|b| b.is_ascii_whitespace())
            .filter(|f| !f.is_empty());
        let invalid = || io::Error::new(io::ErrorKind::InvalidData, "Invalid Linux process data");
        let mut number = |skip| {
            fields
                .nth(skip)
                .and_then(|s| std::str::from_utf8(s).ok()?.parse::<u64>().ok())
                .ok_or_else(invalid)
        };
        let parent = number(1)? as u32;
        let ticks = number(9)?.saturating_add(number(0)?);
        let started = number(6)?;
        let pages = number(1)?;
        let unique_id = started.rotate_left(32) ^ fd.metadata()?.ino();
        let process = Self {
            fd,
            parent,
            ticks,
            pages,
            id: Identity {
                pid,
                unique_id,
                pid_version: 0,
                coalition: 0,
            },
        };
        if process.exited() {
            return Err(io::ErrorKind::NotFound.into());
        }
        Ok(process)
    }

    pub fn exited(&self) -> bool {
        let mut poll = libc::pollfd {
            fd: self.fd.as_raw_fd(),
            events: libc::POLLIN,
            revents: 0,
        };
        // SAFETY: a single initialized pollfd, with no wait.
        unsafe { libc::poll(&mut poll, 1, 0) > 0 }
    }

    pub fn signal(&self, signal: i32) -> io::Result<()> {
        // SAFETY: fd is a live pidfd and no siginfo payload is supplied.
        if unsafe {
            libc::syscall(
                libc::SYS_pidfd_send_signal,
                self.fd.as_raw_fd(),
                signal,
                std::ptr::null::<libc::siginfo_t>(),
                0,
            )
        } < 0
        {
            return Err(io::Error::last_os_error());
        }
        Ok(())
    }

    pub fn children(&self, limit: usize) -> io::Result<Vec<Self>> {
        let mut children = Vec::new();
        for thread in fs::read_dir(format!("/proc/{}/task", self.id.pid))? {
            let path = thread?.path().join("children");
            let listed = match fs::read_to_string(path) {
                Err(error) if error.kind() == io::ErrorKind::NotFound => continue,
                other => other?,
            };
            for pid in listed
                .split_ascii_whitespace()
                .filter_map(|p| p.parse().ok())
            {
                if let Ok(mut child) = Self::open(pid)
                    && child.parent == self.id.pid
                {
                    child.id.coalition = self.id.coalition;
                    children.push(child);
                    if children.len() == limit {
                        break;
                    }
                }
            }
            if children.len() == limit {
                break;
            }
        }
        if self.exited() {
            children.clear();
        }
        Ok(children)
    }
}

pub(crate) fn descendants(owner: &Identity) -> io::Result<Vec<Process>> {
    let mut root = match Process::open(owner.pid) {
        Ok(p) if p.id.unique_id == owner.unique_id => p,
        Ok(_) => return Ok(Vec::new()),
        Err(e) if gone(&e) => return Ok(Vec::new()),
        Err(e) => return Err(e),
    };
    root.id.coalition = owner.coalition;
    let mut pending = root.children(usize::MAX)?;
    let mut index = 0;
    while index < pending.len() {
        match pending[index].children(usize::MAX) {
            Ok(children) => pending.extend(children),
            Err(e) if e.kind() == io::ErrorKind::NotFound => (),
            Err(e) => return Err(e),
        }
        index += 1;
    }
    Ok(pending)
}
