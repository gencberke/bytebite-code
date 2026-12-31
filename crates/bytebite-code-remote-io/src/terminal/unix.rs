use super::*;
use bytebite_code_runtime::{Job, RootExit};
use rustix::event::{FdSetElement, fd_set_insert, fd_set_num_elements, select};
use rustix::fs::{OFlags, fcntl_getfl, fcntl_setfl};
use rustix::net::{RecvAncillaryBuffer, RecvAncillaryMessage, RecvFlags, recvmsg};
use std::{
    io::{self, IoSliceMut},
    mem::MaybeUninit,
    os::{fd::AsRawFd, unix::net::UnixStream},
};

pub(super) struct Process {
    _control: UnixStream,
    master: File,
    job: Job,
}
impl Process {
    pub(super) fn start(r: &Request, cols: u16, rows: u16) -> io::Result<(Self, File, File)> {
        let exe = std::env::current_exe()?;
        let parent = exe.parent().ok_or_else(|| io::Error::other(FAILED))?;
        let launcher = [
            parent.join("bytebite-code-launcher"),
            parent.join("../bytebite-code-launcher"),
        ]
        .into_iter()
        .find(|p| p.is_file())
        .ok_or_else(|| io::Error::other(FAILED))?;
        #[cfg(test)]
        let values = &[
            (
                "HOME",
                r.workspace
                    .to_str()
                    .ok_or_else(|| io::Error::other(FAILED))?,
            ),
            ("SHELL", "/bin/sh"),
            ("ENV", ""),
        ][..];
        #[cfg(not(test))]
        let values = &[][..];
        let (job, input, output) = tokio::runtime::Handle::current()
            .block_on(Job::spawn_with_environment(
                &launcher,
                &r.workspace,
                &["--remote-pty"],
                None,
                None,
                values,
            ))
            .map_err(io::Error::other)?;
        let mut control = input.into_std()?;
        let socket = output.into_std()?;
        control.set_nonblocking(false)?;
        socket.set_nonblocking(false)?;
        socket.set_read_timeout(Some(Duration::from_secs(5)))?;
        r.check().map_err(io::Error::other)?;
        control.write_all(&cols.to_be_bytes())?;
        control.write_all(&rows.to_be_bytes())?;
        // The private launch socket conveys the actual master, never a reopenable
        // /dev path. Keeping the control stream open ties the job to this host.
        let mut space = [MaybeUninit::uninit(); rustix::cmsg_space!(ScmRights(1))];
        let mut ancillary = RecvAncillaryBuffer::new(&mut space);
        let mut ready = [0];
        #[cfg(target_os = "linux")]
        let flags = RecvFlags::CMSG_CLOEXEC;
        #[cfg(not(target_os = "linux"))]
        let flags = RecvFlags::empty();
        let result = recvmsg(
            &socket,
            &mut [IoSliceMut::new(&mut ready)],
            &mut ancillary,
            flags,
        )?;
        if result.bytes != 1 || ready != *b"P" {
            return Err(io::Error::other(FAILED));
        }
        let master = ancillary
            .drain()
            .find_map(|m| match m {
                RecvAncillaryMessage::ScmRights(mut fds) => fds.next().map(File::from),
                _ => None,
            })
            .ok_or_else(|| io::Error::other(FAILED))?;
        rustix::io::fcntl_setfd(&master, rustix::io::FdFlags::CLOEXEC)?;
        // File clones share status flags. Both I/O threads therefore wait
        // for readiness on WouldBlock, including the output reader.
        fcntl_setfl(&master, fcntl_getfl(&master)? | OFlags::NONBLOCK)?;
        let reader = master.try_clone()?;
        let writer = master.try_clone()?;
        Ok((
            Self {
                _control: control,
                master,
                job,
            },
            reader,
            writer,
        ))
    }
    pub(super) fn resize(&self, cols: u16, rows: u16) -> bool {
        let size = libc::winsize {
            ws_col: cols,
            ws_row: rows,
            ws_xpixel: 0,
            ws_ypixel: 0,
        };
        // SAFETY: the PTY is live and the winsize remains valid across ioctl.
        unsafe { libc::ioctl(self.master.as_raw_fd(), libc::TIOCSWINSZ, &size) == 0 }
    }
    pub(super) fn root_exit(&self) -> RootExit {
        self.job.root_exit()
    }
}

// select also supports terminal descriptors on macOS. Rustix sizes the
// set for the actual descriptor, even above the usual FD_SETSIZE.
pub(super) fn ready(file: &File, writing: bool) -> io::Result<()> {
    let fd = file.as_raw_fd();
    let mut set = vec![FdSetElement::default(); fd_set_num_elements(1, fd + 1)];
    fd_set_insert(&mut set, fd);
    let (read, write) = if writing {
        (None, Some(set.as_mut_slice()))
    } else {
        (Some(set.as_mut_slice()), None)
    };
    // SAFETY: file keeps the only descriptor in either set live.
    unsafe { select(fd + 1, read, write, None, None) }?;
    Ok(())
}
