//! Which process holds a loopback TCP connection (GEN-300): the agent endpoint
//! accepts a credential only on a connection its runtime's root process holds.
//! It reads the process's descriptors as `lsof` does, through `proc_pidinfo`
//! and `proc_pidfdinfo`, which need no privilege for the user's own
//! processes. Only the one named process is inspected, never the whole
//! process table, so a lookup costs two calls to size and read its
//! descriptor list plus one call per socket it holds until the connection is
//! found, newest first. These are blocking system calls: callers on an async
//! runtime run a lookup on a blocking thread.
use sphyrna_provider::RootProcess;
use std::net::SocketAddr;

/// The process with `pid` as it runs now.
pub fn running_process(pid: u32) -> Option<RootProcess> {
    imp::running_process(pid)
}

/// Whether `process`, and not a later process reusing its PID, holds the TCP
/// connection whose local end is `client` and whose remote end is `server`.
/// IPv4 only, including IPv4 on a dual-stack socket.
pub fn holds_connection(process: RootProcess, client: SocketAddr, server: SocketAddr) -> bool {
    match (client, server) {
        (SocketAddr::V4(client), SocketAddr::V4(server)) => {
            imp::holds_connection(process, client, server)
        }
        _ => false,
    }
}

#[cfg(target_os = "macos")]
mod imp {
    use super::RootProcess;
    use std::mem::size_of;
    use std::net::{Ipv4Addr, SocketAddrV4};

    const PROC_PIDT_UNIQUEINFO: i32 = 17;
    const PROC_PIDFDSOCKETINFO: i32 = 3;
    const SOCKINFO_IN: i32 = 1;
    const SOCKINFO_TCP: i32 = 2;
    const INI_IPV4: u8 = 0x1;

    /// `struct proc_uniqidentifierinfo`.
    #[repr(C)]
    #[derive(Default)]
    struct UniqueInfo {
        uuid: [u8; 16],
        unique_id: u64,
        parent_unique_id: u64,
        pid_version: i32,
        original_parent_version: i32,
        reserved: [u64; 2],
    }

    /// The leading part of `struct in_sockinfo`, the same for TCP sockets,
    /// whose `struct tcp_sockinfo` begins with it. Ports and addresses are in
    /// network byte order.
    #[repr(C)]
    struct InSockInfo {
        foreign_port: i32,
        local_port: i32,
        generation: u64,
        flags: u32,
        flow: u32,
        version_flags: u8,
        ttl: u8,
        reserved: u32,
        /// `struct in4in6_addr`: three words of padding, then the address.
        foreign_address: [u32; 4],
        local_address: [u32; 4],
    }

    /// `struct socket_fdinfo`: `struct proc_fileinfo`, then `struct
    /// socket_info` up to its protocol union, which is padded past the size
    /// of the largest member the kernel copies.
    #[repr(C)]
    struct SocketFdInfo {
        file: [u64; 3],
        /// `struct vinfo_stat`.
        stat: [u64; 17],
        socket: u64,
        control_block: u64,
        socket_type: i32,
        protocol: i32,
        family: i32,
        options_to_error: [i16; 8],
        out_of_band_mark: u32,
        /// `struct sockbuf_info` for receiving and sending.
        buffers: [u32; 12],
        kind: i32,
        reserved: u32,
        internet: InSockInfo,
        rest_of_union: [u8; 1024],
    }

    fn unique_id(pid: u32) -> Option<u64> {
        let mut info = UniqueInfo::default();
        let size = size_of::<UniqueInfo>() as i32;
        let read = unsafe {
            libc::proc_pidinfo(
                pid as i32,
                PROC_PIDT_UNIQUEINFO,
                0,
                (&mut info as *mut UniqueInfo).cast(),
                size,
            )
        };
        (read == size).then_some(info.unique_id)
    }

    pub(super) fn running_process(pid: u32) -> Option<RootProcess> {
        unique_id(pid).map(|unique_id| RootProcess { pid, unique_id })
    }

    /// The process's socket descriptors, newest first: the listing comes in
    /// ascending order, and a connection opened for this request is most
    /// often one of the highest. One query sizes the list.
    fn socket_descriptors(pid: u32) -> Option<Vec<i32>> {
        let entry = size_of::<libc::proc_fdinfo>();
        // Descriptors opened between sizing and listing can fill the list;
        // sizing again covers them.
        for _ in 0..3 {
            // With no buffer the kernel answers with room for every open
            // descriptor and some to spare.
            let needed = unsafe {
                libc::proc_pidinfo(
                    pid as i32,
                    libc::PROC_PIDLISTFDS,
                    0,
                    std::ptr::null_mut(),
                    0,
                )
            };
            if needed <= 0 {
                return None;
            }
            let capacity = needed as usize / entry + 1;
            let mut entries: Vec<libc::proc_fdinfo> = Vec::with_capacity(capacity);
            let bytes = (capacity * entry) as i32;
            let read = unsafe {
                libc::proc_pidinfo(
                    pid as i32,
                    libc::PROC_PIDLISTFDS,
                    0,
                    entries.as_mut_ptr().cast(),
                    bytes,
                )
            };
            if read <= 0 {
                return None;
            }
            if read >= bytes {
                continue;
            }
            unsafe { entries.set_len(read as usize / entry) };
            return Some(
                entries
                    .iter()
                    .rev()
                    .filter(|entry| entry.proc_fdtype == libc::PROX_FDTYPE_SOCKET as u32)
                    .map(|entry| entry.proc_fd)
                    .collect(),
            );
        }
        None
    }

    fn connection(pid: u32, descriptor: i32) -> Option<(SocketAddrV4, SocketAddrV4)> {
        let mut info: SocketFdInfo = unsafe { std::mem::zeroed() };
        let read = unsafe {
            libc::proc_pidfdinfo(
                pid as i32,
                descriptor,
                PROC_PIDFDSOCKETINFO,
                (&mut info as *mut SocketFdInfo).cast(),
                size_of::<SocketFdInfo>() as i32,
            )
        };
        let needed = std::mem::offset_of!(SocketFdInfo, rest_of_union);
        if read < needed as i32
            || !matches!(info.kind, SOCKINFO_IN | SOCKINFO_TCP)
            || info.protocol != libc::IPPROTO_TCP
            || info.internet.version_flags & INI_IPV4 == 0
        {
            return None;
        }
        let address = |words: [u32; 4]| Ipv4Addr::from(words[3].to_ne_bytes());
        let port = |port: i32| u16::from_be(port as u16);
        Some((
            SocketAddrV4::new(
                address(info.internet.local_address),
                port(info.internet.local_port),
            ),
            SocketAddrV4::new(
                address(info.internet.foreign_address),
                port(info.internet.foreign_port),
            ),
        ))
    }

    pub(super) fn holds_connection(
        process: RootProcess,
        client: SocketAddrV4,
        server: SocketAddrV4,
    ) -> bool {
        let current = || unique_id(process.pid) == Some(process.unique_id);
        // Checked on both sides of the scan, so the descriptors read belong
        // to this process even if its PID is reused meanwhile.
        current()
            && socket_descriptors(process.pid).is_some_and(|descriptors| {
                descriptors
                    .into_iter()
                    .any(|descriptor| connection(process.pid, descriptor) == Some((client, server)))
            })
            && current()
    }
}

#[cfg(not(target_os = "macos"))]
mod imp {
    use super::RootProcess;
    use std::net::SocketAddrV4;

    pub(super) fn running_process(_: u32) -> Option<RootProcess> {
        None
    }

    pub(super) fn holds_connection(_: RootProcess, _: SocketAddrV4, _: SocketAddrV4) -> bool {
        false
    }
}

#[cfg(all(test, target_os = "macos"))]
mod tests {
    use super::*;
    use std::io::Read;
    use std::net::{TcpListener, TcpStream};
    use std::process::{Command, Stdio};
    use std::time::Instant;

    #[test]
    fn a_process_holds_its_own_connection_and_not_another_process_connection() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let server = listener.local_addr().unwrap();
        let own = running_process(std::process::id()).unwrap();

        let stream = TcpStream::connect(server).unwrap();
        let (_accepted, client) = listener.accept().unwrap();
        assert_eq!(stream.local_addr().unwrap(), client);
        let started = Instant::now();
        assert!(holds_connection(own, client, server));
        eprintln!("one lookup took {:?}", started.elapsed());
        // The same local end towards another server is a different connection.
        let elsewhere = SocketAddr::from(([127, 0, 0, 1], server.port().wrapping_add(1)));
        assert!(!holds_connection(own, client, elsewhere));
        // A process reusing the PID is not the named process.
        let replaced = RootProcess {
            unique_id: own.unique_id + 1,
            ..own
        };
        assert!(!holds_connection(replaced, client, server));

        // A connection another process opened is not ours, and is that one's.
        let mut child = Command::new("/usr/bin/nc")
            .args(["127.0.0.1", &server.port().to_string()])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let (mut accepted, from_child) = listener.accept().unwrap();
        assert!(!holds_connection(own, from_child, server));
        let other = running_process(child.id()).unwrap();
        assert!(holds_connection(other, from_child, server));
        assert!(!holds_connection(other, client, server));
        child.kill().unwrap();
        child.wait().unwrap();
        let _ = accepted.read(&mut [0; 1]);
        assert!(!holds_connection(other, from_child, server));
    }
}
