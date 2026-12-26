//! One single-threaded subreaper per launch. The provider may change
//! session, double-fork or become a subreaper itself. Every orphan still
//! returns here once its intermediate parents exit.
use std::{
    fs,
    io::{self, Read, Write},
    os::{
        fd::{AsRawFd, FromRawFd, OwnedFd},
        unix::{net::UnixStream, process::CommandExt},
    },
    process::Command,
};

pub(super) fn run() -> io::Result<()> {
    let mut args = std::env::args_os().skip(1);
    let missing = || io::Error::other("Invalid provider launcher arguments");
    let fd = args
        .next()
        .and_then(|v| v.to_str()?.parse::<i32>().ok())
        .filter(|fd| *fd >= 3)
        .ok_or_else(missing)?;
    let coalition = args
        .next()
        .and_then(|v| v.to_str()?.parse().ok())
        .ok_or_else(missing)?;

    let probe = args.next().ok_or_else(missing)? == "probe";
    let mut command = Command::new(args.next().ok_or_else(missing)?);
    // A provider using kill(0, ...) to stop its own workers must not
    // signal the subreaper. Its process group starts at the provider.
    command.args(args).process_group(0);
    let supervisor = std::process::id() as libc::pid_t;
    // SAFETY: require an inherited, open descriptor. Only this launcher
    // owns it. The provider must lose it as soon as it execs.
    if unsafe { libc::fcntl(fd, libc::F_SETFD, libc::FD_CLOEXEC) } < 0 {
        return Err(io::Error::last_os_error());
    }
    // Keep the control channel private to the launching process and its
    // child. Reject unrelated or non-socket descriptors on direct invocation.
    // SAFETY: SO_PEERCRED writes one initialized ucred and its byte length.
    unsafe {
        let mut peer: libc::ucred = std::mem::zeroed();
        let mut len = std::mem::size_of::<libc::ucred>() as libc::socklen_t;
        if libc::getsockopt(
            fd,
            libc::SOL_SOCKET,
            libc::SO_PEERCRED,
            (&mut peer as *mut libc::ucred).cast(),
            &mut len,
        ) != 0
            || peer.uid != libc::geteuid()
            || peer.pid != libc::getppid()
        {
            return Err(missing());
        }
        // An embedding host may ignore SIGCHLD, which would auto-reap the
        // children and invalidate our guarantee about direct child PIDs.
        if libc::signal(libc::SIGCHLD, libc::SIG_DFL) == libc::SIG_ERR {
            return Err(io::Error::last_os_error());
        }
    }
    // SAFETY: the launcher owns the inherited socket checked above.
    let mut control = unsafe { UnixStream::from_raw_fd(fd) };
    let mut recovery_key = [0; 32];
    control.read_exact(&mut recovery_key)?;
    // Abstract names are public. Authenticate each datagram before acting
    // and do not let a stalled client delay control socket handling.
    let recovery = std::os::unix::net::UnixDatagram::bind_addr(&super::address(coalition)?)?;
    recovery.set_nonblocking(true)?;
    // SAFETY: process-local flags. No pointer argument to prctl.
    if unsafe { libc::prctl(libc::PR_SET_CHILD_SUBREAPER, 1, 0, 0, 0) } < 0 {
        return Err(io::Error::last_os_error());
    }
    // Check that we can enumerate direct children before admitting work.
    fs::read_to_string("/proc/thread-self/children")?;
    // SAFETY: in the child between fork and exec perform only signal-safe
    // operations. Command::spawn waits for exec, so there is exactly one
    // reader for the authorization byte. EOF cancels an uncommitted start.
    unsafe {
        command.pre_exec(move || {
            // The kernel ends this root if the supervisor disappears.
            // A death between fork and prctl would deliver no signal, so
            // verify the parent after arming it, before reporting ready.
            if libc::prctl(libc::PR_SET_PDEATHSIG, libc::SIGKILL, 0, 0, 0) < 0 {
                return Err(io::Error::last_os_error());
            }
            if libc::getppid() != supervisor {
                return Err(io::Error::from_raw_os_error(libc::ECANCELED));
            }
            let pid = libc::getpid().to_be_bytes();
            let mut byte = 0u8;
            if libc::write(fd, pid.as_ptr().cast(), 4) != 4
                || libc::read(fd, (&mut byte as *mut u8).cast(), 1) != 1
                || byte != b'A'
            {
                return Err(io::Error::from_raw_os_error(libc::ECANCELED));
            }
            Ok(())
        });
    }
    let child = match command.spawn() {
        Ok(child) => child,
        Err(error) => {
            let _ = control.write_all(&error.raw_os_error().unwrap_or(libc::EIO).to_be_bytes());
            return Ok(());
        }
    };
    // Protocol clients need an exec error immediately. A probe reports it
    // through version_status instead, preserving its launch/error distinction.
    if !probe {
        let _ = control.write_all(&0_i32.to_be_bytes());
    }
    // SAFETY: stdin and stderr now belong to the provider. Keep stdout
    // open for a probe until the status message precedes EOF.
    unsafe {
        libc::close(0);
        libc::close(2);
        if !probe {
            libc::close(1);
        }
    }
    let mut pending_status = probe.then_some(child.id() as i32);
    let events = child_events();
    let mut stopping = events.is_err();
    loop {
        let mut status = 0;
        // SAFETY: status points at a writable int, and no other thread waits.
        let pid = unsafe { libc::waitpid(-1, &mut status, libc::WNOHANG) };
        if pid > 0 {
            if pending_status == Some(pid) {
                pending_status = None;
                let _ = control.write_all(&(-1_i32 - status).to_be_bytes());
                // SAFETY: stdout is held open only until this root status.
                unsafe {
                    libc::close(1);
                }
            }
            continue;
        }
        if pid < 0 {
            if io::Error::last_os_error().raw_os_error() == Some(libc::ECHILD) {
                return Ok(());
            }
            continue;
        }
        if stopping {
            // Only this thread can reap these direct children. Their PIDs
            // cannot be reused between enumeration and kill. Repeat after
            // reparenting, until waitpid proves that no descendant remains.
            if let Ok(list) = fs::read_to_string("/proc/thread-self/children") {
                for pid in list
                    .split_whitespace()
                    .filter_map(|p| p.parse::<i32>().ok())
                    .filter(|pid| *pid > 0)
                {
                    // SAFETY: the kernel supplied a positive direct child PID.
                    unsafe {
                        libc::kill(pid, libc::SIGKILL);
                    }
                }
            }
            std::thread::sleep(std::time::Duration::from_millis(2));
            continue;
        }
        let mut polls = [
            fd,
            recovery.as_raw_fd(),
            events.as_ref().unwrap().as_raw_fd(),
        ]
        .map(|fd| libc::pollfd {
            fd,
            events: libc::POLLIN,
            revents: 0,
        });
        // SAFETY: polls describes the control socket and signalfd.
        let n = unsafe { libc::poll(polls.as_mut_ptr(), 3, -1) };
        if n < 0 && io::Error::last_os_error().kind() == io::ErrorKind::Interrupted {
            continue;
        }
        if n < 0 || polls[0].revents != 0 {
            stopping = true;
            continue;
        }
        if polls[1].revents & libc::POLLIN != 0 {
            let mut bytes = [0; 33];
            stopping = recovery
                .recv(&mut bytes)
                .is_ok_and(|n| bytes[..n] == recovery_key);
            if stopping || polls[2].revents == 0 {
                continue;
            }
        }
        let mut event = [0u8; 128];
        // SAFETY: a signalfd_siginfo is exactly 128 bytes.
        let size = unsafe { libc::read(polls[2].fd, event.as_mut_ptr().cast(), 128) };
        stopping = size != 128
            || u32::from_ne_bytes(event[..4].try_into().unwrap()) != libc::SIGCHLD as u32;
    }
}

fn child_events() -> io::Result<OwnedFd> {
    // SAFETY: initialize the set before use, in the single-threaded
    // supervisor after spawn, leaving the child's signal mask unaffected.
    unsafe {
        let mut set = std::mem::zeroed();
        libc::sigemptyset(&mut set);
        libc::sigaddset(&mut set, libc::SIGCHLD);
        if libc::sigprocmask(libc::SIG_BLOCK, &set, std::ptr::null_mut()) < 0 {
            return Err(io::Error::last_os_error());
        }
        let fd = libc::signalfd(-1, &set, libc::SFD_CLOEXEC);
        if fd < 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(OwnedFd::from_raw_fd(fd))
    }
}
