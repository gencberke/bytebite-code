//! This mode itself runs under Job. Its stdio is the launcher's existing
//! private socket pair, never a pathname selected by a terminal client.
use std::{
    fs::File,
    io::{self, Read},
    os::{
        fd::{AsRawFd, FromRawFd},
        unix::process::CommandExt,
    },
    path::PathBuf,
    process::Command,
    ptr,
};

fn send_master(master: &File) -> io::Result<()> {
    let mut ready = b'P';
    let mut vec = libc::iovec {
        iov_base: (&raw mut ready).cast(),
        iov_len: 1,
    };
    // SAFETY: the aligned buffer is sized for exactly one descriptor. The
    // iovec, header, control data and master remain valid until sendmsg returns.
    unsafe {
        let mut message: libc::msghdr = std::mem::zeroed();
        let bytes = size_of::<libc::c_int>() as u32;
        let mut buffer = [0usize; 8];
        let length = libc::CMSG_SPACE(bytes) as usize;
        assert!(length <= size_of_val(&buffer));
        message.msg_iov = &mut vec;
        message.msg_iovlen = 1;
        message.msg_control = buffer.as_mut_ptr().cast();
        message.msg_controllen = length as _;
        let header = libc::CMSG_FIRSTHDR(&message);
        (*header).cmsg_level = libc::SOL_SOCKET;
        (*header).cmsg_type = libc::SCM_RIGHTS;
        (*header).cmsg_len = libc::CMSG_LEN(bytes) as _;
        libc::CMSG_DATA(header)
            .cast::<libc::c_int>()
            .write_unaligned(master.as_raw_fd());
        if libc::sendmsg(1, &message, 0) != 1 {
            return Err(io::Error::last_os_error());
        }
    }
    Ok(())
}

pub fn run() -> io::Result<()> {
    let mut frame = [0; 4];
    // Reject anything but private sockets, including direct invocation with
    // inherited terminal stdio. Dimensions come from the authenticated host.
    for fd in [0, 1] {
        // SAFETY: peer storage and its length are writable, fd is borrowed.
        unsafe {
            let mut peer: libc::sockaddr_storage = std::mem::zeroed();
            let mut len = size_of_val(&peer) as libc::socklen_t;
            if libc::getpeername(fd, (&raw mut peer).cast(), &mut len) != 0
                || peer.ss_family as i32 != libc::AF_UNIX
            {
                return Err(io::Error::other("Expected a terminal control socket"));
            }
        }
    }
    io::stdin().read_exact(&mut frame)?;
    let cols = u16::from_be_bytes([frame[0], frame[1]]);
    let rows = u16::from_be_bytes([frame[2], frame[3]]);
    if !(1..=512).contains(&cols) || !(1..=256).contains(&rows) {
        return Err(io::Error::other("Invalid terminal dimensions"));
    }
    #[cfg(target_os = "macos")]
    let cleanup = bytebite_code_runtime::remote_pty_watchdog()?;
    let mut size = libc::winsize {
        ws_col: cols,
        ws_row: rows,
        ws_xpixel: 0,
        ws_ypixel: 0,
    };
    let mut master = -1;
    let mut slave = -1;
    // SAFETY: output descriptors and geometry are valid. No path buffer or
    // terminal attributes are supplied. Only successful opens transfer ownership.
    let (master, slave) = unsafe {
        if libc::openpty(
            &mut master,
            &mut slave,
            ptr::null_mut(),
            ptr::null_mut(),
            &raw mut size,
        ) < 0
        {
            return Err(io::Error::last_os_error());
        }
        (File::from_raw_fd(master), File::from_raw_fd(slave))
    };
    for fd in [&master, &slave] {
        // SAFETY: live descriptors, no pointer arguments. The shell receives only
        // duplicates of the slave via its stdio, never the master.
        if unsafe { libc::fcntl(fd.as_raw_fd(), libc::F_SETFD, libc::FD_CLOEXEC) } < 0 {
            return Err(io::Error::last_os_error());
        }
    }
    let shell = std::env::var_os("SHELL")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute() && p.is_file())
        .unwrap_or_else(|| {
            PathBuf::from(if cfg!(target_os = "macos") {
                "/bin/zsh"
            } else {
                "/bin/sh"
            })
        });
    let mut command = Command::new(shell);
    command
        .arg("-l")
        .env("TERM", "xterm-256color")
        .env("COLORTERM", "truecolor")
        .stdin(slave.try_clone()?)
        .stdout(slave.try_clone()?)
        .stderr(slave);
    // SAFETY: after fork only async-signal-safe operations on standard input,
    // already duped to the slave, before exec.
    unsafe {
        command.pre_exec(|| {
            if libc::setsid() < 0 || libc::ioctl(0, libc::TIOCSCTTY as _, 0) < 0 {
                return Err(io::Error::last_os_error());
            }
            Ok(())
        });
    }
    let mut child = command.spawn()?;
    drop(command);
    let sent = send_master(&master);
    drop(master);
    if sent.is_ok() {
        // Monitor EOF even while a foreground program is blocked on PTY I/O.
        loop {
            if matches!(child.try_wait(), Ok(Some(_)) | Err(_)) {
                break;
            }
            let mut event = libc::pollfd {
                fd: 0,
                events: libc::POLLIN,
                revents: 0,
            };
            // SAFETY: one initialized poll descriptor.
            let rc = unsafe { libc::poll(&mut event, 1, 250) };
            if rc > 0 || (rc < 0 && io::Error::last_os_error().kind() != io::ErrorKind::Interrupted)
            {
                break;
            }
        }
    }
    let _ = child.kill();
    let _ = child.wait();
    #[cfg(target_os = "macos")]
    cleanup();
    sent
}
