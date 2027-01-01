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

/// Wait until the host closes the control socket or the shell exits.
fn wait_for_host_or_child(child: &mut std::process::Child, input: libc::c_int) -> io::Result<()> {
    if child.try_wait()?.is_some() {
        return Ok(());
    }
    #[cfg(target_os = "macos")]
    let notified = wait_with_kqueue(child.id(), input);
    #[cfg(target_os = "linux")]
    let notified = wait_with_pidfd(child.id(), input);
    #[cfg(not(any(target_os = "macos", target_os = "linux")))]
    let notified = Err(io::ErrorKind::Unsupported.into());
    // The shell already has its terminal. With no descriptor left, or on a
    // kernel or in a sandbox without process descriptors, look at it on a timer.
    notified.or_else(|_: io::Error| wait_polling(child, input))
}

/// Event-driven wait on both descriptors: the kqueue reports host input/EOF
/// and the shell's exit, whichever comes first.
#[cfg(target_os = "macos")]
fn wait_with_kqueue(pid: u32, input: libc::c_int) -> io::Result<()> {
    use std::{
        os::fd::{AsRawFd, FromRawFd, OwnedFd},
        ptr::null_mut,
    };
    // SAFETY: kqueue returns a fresh descriptor or -1.
    let raw = unsafe { libc::kqueue() };
    if raw < 0 {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: `raw` is a fresh descriptor owned by this value.
    let queue = unsafe { OwnedFd::from_raw_fd(raw) };
    let changes = [
        libc::kevent {
            ident: input as usize,
            filter: libc::EVFILT_READ,
            flags: libc::EV_ADD | libc::EV_ENABLE,
            fflags: 0,
            data: 0,
            udata: null_mut(),
        },
        libc::kevent {
            ident: pid as usize,
            filter: libc::EVFILT_PROC,
            flags: libc::EV_ADD | libc::EV_ONESHOT,
            fflags: libc::NOTE_EXIT,
            data: 0,
            udata: null_mut(),
        },
    ];
    // SAFETY: initialized changes and no receive list.
    let registered = unsafe {
        libc::kevent(
            queue.as_raw_fd(),
            changes.as_ptr(),
            changes.len() as libc::c_int,
            null_mut(),
            0,
            std::ptr::null(),
        )
    };
    if registered < 0 {
        let error = io::Error::last_os_error();
        if error.raw_os_error() == Some(libc::ESRCH) {
            // The shell exited before its process event could be registered.
            return Ok(());
        }
        return Err(error);
    }
    loop {
        // SAFETY: an all-zero kevent is a valid output buffer.
        let mut event: libc::kevent = unsafe { std::mem::zeroed() };
        // SAFETY: no changes, room for one event and no timeout: wait for
        // either the host's input/EOF or the shell's exit.
        let ready = unsafe {
            libc::kevent(
                queue.as_raw_fd(),
                std::ptr::null(),
                0,
                &mut event,
                1,
                std::ptr::null(),
            )
        };
        if ready > 0 {
            return Ok(());
        }
        if ready < 0 {
            let error = io::Error::last_os_error();
            if error.kind() != io::ErrorKind::Interrupted {
                return Err(error);
            }
        }
    }
}

/// Event-driven wait on the host descriptor and a pidfd for the shell.
#[cfg(target_os = "linux")]
fn wait_with_pidfd(pid: u32, input: libc::c_int) -> io::Result<()> {
    use std::os::fd::{AsRawFd, FromRawFd, OwnedFd};
    // SAFETY: pidfd_open returns a fresh descriptor or -1.
    let raw = unsafe { libc::syscall(libc::SYS_pidfd_open, pid, 0) };
    if raw < 0 {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: `raw` is a fresh pidfd owned by this value.
    let pidfd = unsafe { OwnedFd::from_raw_fd(raw as libc::c_int) };
    loop {
        let mut fds = [
            libc::pollfd {
                fd: input,
                events: libc::POLLIN,
                revents: 0,
            },
            libc::pollfd {
                fd: pidfd.as_raw_fd(),
                events: libc::POLLIN,
                revents: 0,
            },
        ];
        // SAFETY: two initialized descriptors, no timeout.
        let ready = unsafe { libc::poll(fds.as_mut_ptr(), fds.len() as libc::nfds_t, -1) };
        if ready > 0 {
            return Ok(());
        }
        if ready < 0 {
            let error = io::Error::last_os_error();
            if error.kind() != io::ErrorKind::Interrupted {
                return Err(error);
            }
        }
    }
}

/// Bounded polling where the system cannot report the shell's exit.
fn wait_polling(child: &mut std::process::Child, input: libc::c_int) -> io::Result<()> {
    loop {
        if child.try_wait()?.is_some() {
            return Ok(());
        }
        let mut event = libc::pollfd {
            fd: input,
            events: libc::POLLIN,
            revents: 0,
        };
        // SAFETY: one initialized poll descriptor.
        let ready = unsafe { libc::poll(&mut event, 1, 250) };
        if ready > 0 {
            return Ok(());
        }
        if ready < 0 {
            let error = io::Error::last_os_error();
            if error.kind() != io::ErrorKind::Interrupted {
                return Err(error);
            }
        }
    }
}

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
        let _ = wait_for_host_or_child(&mut child, 0);
    }
    let _ = child.kill();
    let _ = child.wait();
    #[cfg(target_os = "macos")]
    cleanup();
    sent
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        os::{fd::AsRawFd, unix::net::UnixStream},
        process::Command,
        time::{Duration, Instant},
    };

    fn child(script: &str) -> std::process::Child {
        Command::new("/bin/sh")
            .arg("-c")
            .arg(script)
            .spawn()
            .unwrap()
    }

    #[test]
    fn exits_when_the_child_ends_with_host_input_open() {
        let (_input, _peer) = UnixStream::pair().unwrap();
        let mut child = child("sleep 0.1");
        let started = Instant::now();
        wait_for_host_or_child(&mut child, _input.as_raw_fd()).unwrap();
        assert!(started.elapsed() < Duration::from_secs(2));
        let _ = child.kill();
        let _ = child.wait();
    }

    /// Runs in a process of its own: the limit would also reach other tests.
    #[test]
    fn a_shell_outlives_a_missing_exit_notification() {
        const LIMITED: &str = "BYTEBITE_CODE_TEST_NO_DESCRIPTORS";
        if std::env::var_os(LIMITED).is_none() {
            let name = std::thread::current().name().unwrap().to_owned();
            let output = Command::new(std::env::current_exe().unwrap())
                .args(["--exact", &name, "--nocapture"])
                .env(LIMITED, "1")
                .output()
                .unwrap();
            assert!(output.status.success(), "{output:?}");
            return;
        }
        let (input, _peer) = UnixStream::pair().unwrap();
        let mut child = child("sleep 1");
        // The lowest free descriptor becomes the first one out of reach.
        let free = File::open("/dev/null").unwrap().as_raw_fd();
        let limit = libc::rlimit {
            rlim_cur: free as libc::rlim_t,
            rlim_max: free as libc::rlim_t,
        };
        // SAFETY: an initialized limit for this process alone.
        assert_eq!(unsafe { libc::setrlimit(libc::RLIMIT_NOFILE, &limit) }, 0);
        assert!(File::open("/dev/null").is_err());
        let started = Instant::now();
        wait_for_host_or_child(&mut child, input.as_raw_fd()).unwrap();
        assert!(started.elapsed() > Duration::from_millis(500));
        assert!(child.try_wait().unwrap().is_some());
    }

    #[test]
    fn exits_when_the_host_closes_while_the_child_runs() {
        let (input, peer) = UnixStream::pair().unwrap();
        let mut child = child("sleep 30");
        drop(peer);
        let started = Instant::now();
        wait_for_host_or_child(&mut child, input.as_raw_fd()).unwrap();
        assert!(started.elapsed() < Duration::from_secs(2));
        let _ = child.kill();
        let _ = child.wait();
    }
}
