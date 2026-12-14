//! Which process holds a loopback TCP connection (GEN-300): the agent endpoint
//! accepts a credential only on a connection its runtime's root process, or
//! a process the root started, holds. It reads descriptors as `lsof` does,
//! through `proc_pidinfo` and `proc_pidfdinfo`, which need no privilege for
//! the user's own processes. Only the root and the processes below it are
//! inspected, never the whole process table: the root first, which holds the
//! connection unless the provider runs behind a wrapper, then its children
//! and theirs, at most [`DESCENDANT_DEPTH`] levels and
//! [`PROCESSES_INSPECTED`] processes. Each costs two calls to size and read
//! its descriptor list plus one call per socket until the connection is
//! found, newest first. A process is listed for its children (one kernel
//! scan of the process table) only while the budget has room, for no more
//! children than that room, and each child listed costs one identity read,
//! so a refusal that walks the whole budget makes at most 64 descriptor
//! reads, 63 listings and 63 identity reads. These are blocking system
//! calls: callers on an async runtime run a lookup on a blocking thread.
use sphyrna_provider::RootProcess;
use std::net::SocketAddr;

/// How many levels below the root process a lookup looks: enough for a
/// shell or npm wrapper that starts the provider, which starts its own
/// helper, with room to spare.
pub const DESCENDANT_DEPTH: usize = 4;

/// The most processes, the root included, one lookup inspects.
pub const PROCESSES_INSPECTED: usize = 64;

/// The process with `pid` as it runs now.
pub fn running_process(pid: u32) -> Option<RootProcess> {
    imp::running_process(pid)
}

/// Whether `root`, and not a later process reusing its PID, or a process
/// below it holds the TCP connection whose local end is `client` and whose
/// remote end is `server`. Every process trusted is named by its unique ID,
/// checked before and after its descriptors are read, and a child counts
/// only when the kernel records that exact parent for it. IPv4 only,
/// including IPv4 on a dual-stack socket.
pub fn holds_connection(root: RootProcess, client: SocketAddr, server: SocketAddr) -> bool {
    match (client, server) {
        (SocketAddr::V4(client), SocketAddr::V4(server)) => {
            imp::holds_connection(root, client, server)
        }
        _ => false,
    }
}

/// Breadth first from `root`: whether `holds` is true for it or a process
/// below it, at most [`DESCENDANT_DEPTH`] levels and [`PROCESSES_INSPECTED`]
/// processes in all. A process listed counts against that budget as soon as
/// it is listed, so a listing asks for no more children than the budget has
/// room for, and once it is spent nothing more is listed. `children` returns
/// at most the number of processes it is given.
#[cfg_attr(not(any(target_os = "macos", windows)), allow(dead_code))]
fn walk(
    root: RootProcess,
    mut holds: impl FnMut(RootProcess) -> bool,
    mut children: impl FnMut(RootProcess, usize) -> Vec<RootProcess>,
) -> bool {
    let mut level = vec![root];
    // Processes inspected or listed for inspection.
    let mut counted = 1;
    for depth in 0..=DESCENDANT_DEPTH {
        let mut below = Vec::new();
        for process in level {
            if holds(process) {
                return true;
            }
            let room = PROCESSES_INSPECTED - counted;
            if depth < DESCENDANT_DEPTH && room > 0 {
                let listed = children(process, room);
                counted += listed.len().min(room);
                below.extend(listed.into_iter().take(room));
            }
        }
        if below.is_empty() {
            return false;
        }
        level = below;
    }
    false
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

    fn unique_info(pid: u32) -> Option<UniqueInfo> {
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
        (read == size).then_some(info)
    }

    fn unique_id(pid: u32) -> Option<u64> {
        unique_info(pid).map(|info| info.unique_id)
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

    /// The running processes whose parent is exactly `parent`, at most
    /// `limit` of them.
    fn children(parent: RootProcess, limit: usize) -> Vec<RootProcess> {
        const PROC_PPID_ONLY: u32 = 6;
        if limit == 0 {
            return Vec::new();
        }
        let mut pids = vec![0i32; limit];
        let bytes = (limit * size_of::<i32>()) as i32;
        let read = unsafe {
            libc::proc_listpids(PROC_PPID_ONLY, parent.pid, pids.as_mut_ptr().cast(), bytes)
        };
        if read <= 0 {
            return Vec::new();
        }
        pids.truncate(read as usize / size_of::<i32>());
        pids.into_iter()
            .filter(|pid| *pid > 0)
            .filter_map(|pid| {
                let info = unique_info(pid as u32)?;
                // A PID listed under a reused parent PID has another parent.
                (info.parent_unique_id == parent.unique_id).then_some(RootProcess {
                    pid: pid as u32,
                    unique_id: info.unique_id,
                })
            })
            .collect()
    }

    /// Whether `process` itself holds the connection.
    fn holds_itself(process: RootProcess, client: SocketAddrV4, server: SocketAddrV4) -> bool {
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

    pub(super) fn holds_connection(
        root: RootProcess,
        client: SocketAddrV4,
        server: SocketAddrV4,
    ) -> bool {
        super::walk(
            root,
            |process| holds_itself(process, client, server),
            children,
        )
    }
}

/// Windows (platform seam 3). The system's TCP table names the process that
/// opened each connection and when; that process is then looked for below
/// the root with the same walk and bounds as on macOS. A process is its PID
/// with its creation time, and Windows records only a parent's PID, which a
/// later process can reuse, so a child counts only when that PID names the
/// parent right now, the parent still running, and the child is younger
/// than it.
///
/// What this accepts that macOS would not: the table names the process that
/// opened the socket, not every process holding it, so a connection a
/// descendant opened and then handed to a process outside the tree (by
/// inheritance or duplication) still counts as the descendant's while it
/// runs. What it refuses that macOS accepts: a connection opened by a
/// process that has exited, held on by another, and a descendant whose
/// parent in the chain has exited (on macOS it is adopted by launchd and is
/// not found either).
#[cfg(windows)]
mod imp {
    use super::RootProcess;
    use crate::windows::{creation_time, exited, open_process};
    use std::{
        mem::size_of,
        net::{Ipv4Addr, SocketAddrV4},
        os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle},
    };
    use windows_sys::Win32::{
        Foundation::{ERROR_INSUFFICIENT_BUFFER, INVALID_HANDLE_VALUE, NO_ERROR},
        NetworkManagement::IpHelper::{
            GetExtendedTcpTable, MIB_TCP6ROW_OWNER_MODULE, MIB_TCPROW_OWNER_MODULE,
            TCP_TABLE_OWNER_MODULE_CONNECTIONS,
        },
        System::Diagnostics::ToolHelp::{
            CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW,
            TH32CS_SNAPPROCESS,
        },
    };

    const AF_INET: u32 = 2;
    const AF_INET6: u32 = 23;

    pub(super) fn running_process(pid: u32) -> Option<RootProcess> {
        let process = open_process(pid).ok()??;
        if exited(&process) {
            return None;
        }
        Some(RootProcess {
            pid,
            unique_id: creation_time(&process).ok()?,
        })
    }

    /// The rows of one TCP table of the family `family`, each `Row` sized as
    /// the table class lays it out. The table is sized by a first call and
    /// read again if connections opened in between outgrew it.
    fn table<Row: Copy>(family: u32) -> Option<Vec<Row>> {
        let mut size = 0u32;
        for _ in 0..4 {
            // A buffer of u64 is aligned for every row; the count leads it.
            let mut buffer = vec![0u64; (size as usize).div_ceil(size_of::<u64>()).max(1)];
            let mut given = (buffer.len() * size_of::<u64>()) as u32;
            // SAFETY: `buffer` is `given` bytes long and writable; the call
            // writes at most that and reports the size it needs otherwise.
            let result = unsafe {
                GetExtendedTcpTable(
                    buffer.as_mut_ptr().cast(),
                    &mut given,
                    0,
                    family,
                    TCP_TABLE_OWNER_MODULE_CONNECTIONS,
                    0,
                )
            };
            match result {
                NO_ERROR => {
                    // The table: a u32 count, then the rows, aligned for them.
                    let count = buffer[0] as u32 as usize;
                    let offset = size_of::<u32>().next_multiple_of(align_of::<Row>());
                    if offset + count * size_of::<Row>() > given as usize {
                        return None;
                    }
                    // SAFETY: the call wrote `count` rows of this class after
                    // the count, within the bytes it reported.
                    let rows = unsafe {
                        std::slice::from_raw_parts(
                            buffer.as_ptr().cast::<u8>().add(offset).cast::<Row>(),
                            count,
                        )
                    };
                    return Some(rows.to_vec());
                }
                ERROR_INSUFFICIENT_BUFFER => size = given + 4096,
                _ => return None,
            }
        }
        None
    }

    fn port(raw: u32) -> u16 {
        u16::from_be(raw as u16)
    }

    /// The process that opened the connection from `client` to `server`,
    /// and when the connection was opened (100 ns units since 1601), found
    /// in the IPv4 table or, for a dual-stack socket, the IPv6 one.
    fn connection(client: SocketAddrV4, server: SocketAddrV4) -> Option<(u32, i64)> {
        let address = |raw: u32| Ipv4Addr::from(raw.to_ne_bytes());
        let found = table::<MIB_TCPROW_OWNER_MODULE>(AF_INET)?
            .into_iter()
            .find(|row| {
                SocketAddrV4::new(address(row.dwLocalAddr), port(row.dwLocalPort)) == client
                    && SocketAddrV4::new(address(row.dwRemoteAddr), port(row.dwRemotePort))
                        == server
            })
            .map(|row| (row.dwOwningPid, row.liCreateTimestamp));
        if found.is_some() {
            return found;
        }
        let mapped = |raw: [u8; 16]| std::net::Ipv6Addr::from(raw).to_ipv4_mapped();
        table::<MIB_TCP6ROW_OWNER_MODULE>(AF_INET6)?
            .into_iter()
            .find(|row| {
                mapped(row.ucLocalAddr) == Some(*client.ip())
                    && port(row.dwLocalPort) == client.port()
                    && mapped(row.ucRemoteAddr) == Some(*server.ip())
                    && port(row.dwRemotePort) == server.port()
            })
            .map(|row| (row.dwOwningPid, row.liCreateTimestamp))
    }

    /// Every process with the PID of its parent, as recorded at its start.
    fn parents() -> Option<Vec<(u32, u32)>> {
        // SAFETY: plain call; the result is checked.
        let raw = unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) };
        if raw == INVALID_HANDLE_VALUE {
            return None;
        }
        // SAFETY: a valid result is a new handle that nothing else owns.
        let snapshot = unsafe { OwnedHandle::from_raw_handle(raw) };
        let mut entry = PROCESSENTRY32W {
            dwSize: size_of::<PROCESSENTRY32W>() as u32,
            ..Default::default()
        };
        let mut processes = Vec::new();
        // SAFETY: `snapshot` is live; `entry` is a sized PROCESSENTRY32W.
        let mut listed = unsafe { Process32FirstW(snapshot.as_raw_handle(), &mut entry) } != 0;
        while listed {
            processes.push((entry.th32ProcessID, entry.th32ParentProcessID));
            // SAFETY: as for `Process32FirstW`.
            listed = unsafe { Process32NextW(snapshot.as_raw_handle(), &mut entry) } != 0;
        }
        Some(processes)
    }

    /// The running children of `parent`, at most `limit`: processes whose
    /// recorded parent PID names `parent` while it still runs as itself,
    /// and that are younger than it. A process whose parent exited before
    /// its PID was reused is older than the reuser, so it is not taken.
    fn children(
        parent: RootProcess,
        limit: usize,
        processes: &mut Option<Option<Vec<(u32, u32)>>>,
    ) -> Vec<RootProcess> {
        if limit == 0 || running_process(parent.pid) != Some(parent) {
            return Vec::new();
        }
        let Some(processes) = processes.get_or_insert_with(parents) else {
            return Vec::new();
        };
        processes
            .iter()
            .filter(|(pid, recorded)| *recorded == parent.pid && *pid != parent.pid)
            .filter_map(|(pid, _)| running_process(*pid))
            .filter(|child| child.unique_id > parent.unique_id)
            .take(limit)
            .collect()
    }

    pub(super) fn holds_connection(
        root: RootProcess,
        client: SocketAddrV4,
        server: SocketAddrV4,
    ) -> bool {
        let Some((pid, opened)) = connection(client, server) else {
            return false;
        };
        let Some(owner) = running_process(pid) else {
            return false;
        };
        // A process created after the connection was opened did not open
        // it: the PID of the process that did has been reused.
        let Ok(created) = i64::try_from(owner.unique_id) else {
            return false;
        };
        if created > opened {
            return false;
        }
        let mut processes = None;
        super::walk(
            root,
            |process| process == owner,
            |parent, limit| children(parent, limit, &mut processes),
        )
            // Checked again after the walk, as on macOS: the connection and
            // the process that opened it are still the ones found.
            && connection(client, server).is_some_and(|(again, _)| again == pid)
            && running_process(pid) == Some(owner)
    }
}

#[cfg(not(any(target_os = "macos", windows)))]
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
    use std::time::{Duration, Instant};

    /// A process outside this one's tree holding a connection to `port`:
    /// started by a shell that exits at once, so launchd adopts it.
    fn detached_connection(port: u16) -> u32 {
        let output = Command::new("/bin/sh")
            .args([
                "-c",
                &format!("/usr/bin/nc -d 127.0.0.1 {port} >/dev/null 2>&1 & echo $!"),
            ])
            .output()
            .unwrap();
        String::from_utf8(output.stdout)
            .unwrap()
            .trim()
            .parse()
            .unwrap()
    }

    fn end(pid: u32) {
        unsafe { libc::kill(pid as i32, libc::SIGKILL) };
    }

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

        // A connection a process outside this one's tree opened is not ours,
        // and is that one's.
        let outsider = detached_connection(server.port());
        let (mut accepted, from_outsider) = listener.accept().unwrap();
        let started = Instant::now();
        assert!(!holds_connection(own, from_outsider, server));
        eprintln!(
            "a refusal walking this process's tree took {:?}",
            started.elapsed()
        );
        let other = running_process(outsider).unwrap();
        assert!(holds_connection(other, from_outsider, server));
        assert!(!holds_connection(other, client, server));
        end(outsider);
        let _ = accepted.read(&mut [0; 1]);
        assert!(!holds_connection(other, from_outsider, server));
    }

    /// The budget bounds what a refusal lists, not only what it inspects: a
    /// root with 20 children of 10 children each, none holding the
    /// connection, has 63 of its processes listed and nothing more (GEN-300,
    /// second outside review item 9).
    #[test]
    fn a_wide_tree_is_listed_no_further_than_the_budget() {
        let process = |pid: u32| RootProcess {
            pid,
            unique_id: u64::from(pid),
        };
        // Children of 1 are 100..120; children of 100 + n are 1000 + 10n...
        let tree = |parent: RootProcess, limit: usize| -> Vec<RootProcess> {
            let all: Vec<_> = match parent.pid {
                1 => (100..120).map(process).collect(),
                100..120 => {
                    let first = 1000 + 10 * (parent.pid - 100);
                    (first..first + 10).map(process).collect()
                }
                _ => vec![],
            };
            all.into_iter().take(limit).collect()
        };
        let (mut inspected, mut listings, mut listed) = (0, 0, 0);
        let found = walk(
            process(1),
            |_| {
                inspected += 1;
                false
            },
            |parent, limit| {
                listings += 1;
                let children = tree(parent, limit);
                listed += children.len();
                children
            },
        );
        assert!(!found);
        assert_eq!(inspected, PROCESSES_INSPECTED);
        assert_eq!(listed, PROCESSES_INSPECTED - 1);
        // The root and the first five of its children have room to list.
        assert_eq!(listings, 6);

        // A process within the budget is still found, breadth first.
        let holder = process(1004);
        assert!(walk(process(1), |candidate| candidate == holder, tree));
    }

    /// A parent chain longer than [`DESCENDANT_DEPTH`], or one that lists a
    /// process below itself again (a cycle the kernel's unique IDs rule out,
    /// held to anyway), ends the walk within its bounds: one process per
    /// level, the root and [`DESCENDANT_DEPTH`] levels below it, and a holder
    /// past the last level is not found.
    #[test]
    fn a_long_or_cyclic_chain_ends_within_the_depth() {
        let process = |pid: u32| RootProcess {
            pid,
            unique_id: u64::from(pid),
        };
        let mut inspected = 0;
        let chain = |parent: RootProcess, limit: usize| {
            vec![process(parent.pid + 1)]
                .into_iter()
                .take(limit)
                .collect()
        };
        let past_the_depth = process(1 + DESCENDANT_DEPTH as u32 + 1);
        let found = walk(
            process(1),
            |candidate| {
                inspected += 1;
                candidate == past_the_depth
            },
            chain,
        );
        assert!(!found);
        assert_eq!(inspected, DESCENDANT_DEPTH + 1);

        let (mut inspected, mut listings) = (0, 0);
        let found = walk(
            process(1),
            |_| {
                inspected += 1;
                false
            },
            |parent, limit| {
                listings += 1;
                // The process is listed as its own child, and its parent with it.
                vec![parent, process(1)].into_iter().take(limit).collect()
            },
        );
        assert!(!found);
        assert!(inspected <= PROCESSES_INSPECTED, "{inspected}");
        assert!(listings < PROCESSES_INSPECTED, "{listings}");
    }

    /// A provider started through a wrapper that does not `exec` it, such as
    /// an npm shim or a shell script, holds its connection below the root.
    #[test]
    fn a_connection_held_below_the_root_process_is_the_roots() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let server = listener.local_addr().unwrap();
        // The trailing command keeps the shell from replacing itself with nc.
        let mut wrapper = Command::new("/bin/sh")
            .args([
                "-c",
                &format!(
                    "/usr/bin/nc -d 127.0.0.1 {} >/dev/null; true",
                    server.port()
                ),
            ])
            .stdin(Stdio::null())
            .spawn()
            .unwrap();
        let (_accepted, client) = listener.accept().unwrap();
        let root = running_process(wrapper.id()).unwrap();
        let started = Instant::now();
        assert!(holds_connection(root, client, server));
        eprintln!(
            "a lookup one level below the root took {:?}",
            started.elapsed()
        );
        // Two levels below this test process.
        let own = running_process(std::process::id()).unwrap();
        assert!(holds_connection(own, client, server));
        // A reused root PID does not lend its children.
        let replaced = RootProcess {
            unique_id: root.unique_id + 1,
            ..root
        };
        assert!(!holds_connection(replaced, client, server));

        let child = Command::new("/usr/bin/pgrep")
            .args(["-P", &wrapper.id().to_string()])
            .output()
            .unwrap();
        let nc: u32 = String::from_utf8(child.stdout)
            .unwrap()
            .trim()
            .parse()
            .unwrap();
        end(nc);
        wrapper.wait().unwrap();
        let deadline = Instant::now() + Duration::from_secs(5);
        while holds_connection(own, client, server) {
            assert!(
                Instant::now() < deadline,
                "the ended process still holds it"
            );
            std::thread::sleep(Duration::from_millis(10));
        }
    }
}
