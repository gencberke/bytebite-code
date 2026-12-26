//! Which process holds a loopback TCP connection (GEN-300): the agent endpoint
//! accepts a credential only on a connection its runtime's root process, or
//! a process the root started, holds. All platforms walk down from the root
//! with the same bounds, at most [`DESCENDANT_DEPTH`] levels and
//! [`PROCESSES_INSPECTED`] processes, and name every process by its PID with
//! a unique ID, so a later process reusing a PID is never taken for it. They
//! differ in how they learn who holds the connection:
//!
//! - macOS reads each inspected process's descriptors as `lsof` does, through
//!   `proc_pidinfo` and `proc_pidfdinfo`, which need no privilege for the
//!   user's own processes, and a child counts only when the kernel records
//!   that exact parent (by unique ID) for it. Only the root and the processes
//!   below it are inspected, never the whole process table: the root first,
//!   which holds the connection unless the provider runs behind a wrapper,
//!   then its children and theirs. Each costs two calls to size and read its
//!   descriptor list plus one call per socket until the connection is found,
//!   newest first. A process is listed for its children (one kernel scan of
//!   the process table) only while the budget has room, for no more children
//!   than that room, and each child listed costs one identity read, so a
//!   refusal that walks the whole budget makes at most 64 descriptor reads,
//!   63 listings and 63 identity reads.
//! - Linux matches the TCP tuple to its socket inode in procfs, then checks
//!   the descriptors of the root and its descendants with pidfds held.
//! - Windows reads the system's TCP table, which names the process that
//!   opened the connection and when, then looks for that process below the
//!   root. Windows records only a parent's PID, so a child counts when that
//!   PID names the parent while it still runs and the child was created no
//!   earlier than it. See the Windows module for what this admits.
//!
//! These are blocking system calls: callers on an async runtime run a lookup
//! on a blocking thread.
use bytebite_code_provider::RootProcess;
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
/// remote end is `server`. Every process trusted is named by its unique ID
/// (its creation time on Windows), checked before and after the connection
/// is looked up. A child counts on macOS only when the kernel records that
/// exact parent for it; on Windows when its recorded parent PID names the
/// parent while it runs and the child is no older than it. IPv4 only,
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
#[cfg_attr(
    not(any(target_os = "macos", target_os = "linux", windows)),
    allow(dead_code)
)]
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
/// parent right now, the parent still running, and the child was created no
/// earlier than it.
///
/// What this accepts that macOS would not: the table names the process that
/// opened the socket, not every process holding it, so a connection a
/// descendant opened and then handed to a process outside the tree (by
/// inheritance or duplication) still counts as the descendant's while it
/// runs. What it refuses that macOS accepts: a connection opened by a
/// process that has exited, held on by another, and a descendant whose
/// parent in the chain has exited (on macOS it is adopted by launchd and is
/// not found either).
///
/// A limit, not solved here: a process of the same user that can open the
/// provider's process can start a process that records the provider as its
/// parent (`PROC_THREAD_ATTRIBUTE_PARENT_PROCESS`), or duplicate the
/// provider's open socket, and then passes this check. The check keeps out
/// processes that cannot open the provider's process: those of other users,
/// and sandboxed or low-integrity ones.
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
    /// `MIB_TCP_STATE_ESTAB`.
    const ESTABLISHED: u32 = 5;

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
                    // Bounded by the buffer itself too, whatever size the
                    // call reports.
                    let written = (given as usize).min(buffer.len() * size_of::<u64>());
                    if count
                        .checked_mul(size_of::<Row>())
                        .and_then(|rows| rows.checked_add(offset))
                        .is_none_or(|end| end > written)
                    {
                        return None;
                    }
                    // SAFETY: `count` rows of this class after the count lie
                    // within `buffer`, checked just above; every bit pattern
                    // is a valid row of plain integers.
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

    /// One row of a TCP table as the decision reads it.
    #[derive(Clone, Copy)]
    pub(super) struct Row {
        pub(super) client: SocketAddrV4,
        pub(super) server: SocketAddrV4,
        pub(super) pid: u32,
        /// When the connection was opened, in 100 ns units since 1601.
        pub(super) opened: i64,
        pub(super) state: u32,
    }

    /// The process that opened the connection from `client` to `server`,
    /// and when: the first row of an established connection with that
    /// exact four-tuple and an owner. A row with no owner (PID 0) or in any
    /// other state, such as one an earlier connection with the same tuple
    /// left behind, is passed over.
    pub(super) fn opener(
        rows: impl IntoIterator<Item = Row>,
        client: SocketAddrV4,
        server: SocketAddrV4,
    ) -> Option<(u32, i64)> {
        rows.into_iter()
            .find(|row| {
                row.client == client
                    && row.server == server
                    && row.pid != 0
                    && row.state == ESTABLISHED
            })
            .map(|row| (row.pid, row.opened))
    }

    /// The process that opened the connection from `client` to `server`,
    /// and when, found in the IPv4 table or, for a dual-stack socket, the
    /// IPv6 one.
    fn connection(client: SocketAddrV4, server: SocketAddrV4) -> Option<(u32, i64)> {
        let address = |raw: u32| Ipv4Addr::from(raw.to_ne_bytes());
        let rows = table::<MIB_TCPROW_OWNER_MODULE>(AF_INET)?
            .into_iter()
            .map(|row| Row {
                client: SocketAddrV4::new(address(row.dwLocalAddr), port(row.dwLocalPort)),
                server: SocketAddrV4::new(address(row.dwRemoteAddr), port(row.dwRemotePort)),
                pid: row.dwOwningPid,
                opened: row.liCreateTimestamp,
                state: row.dwState,
            });
        if let Some(found) = opener(rows, client, server) {
            return Some(found);
        }
        let mapped = |raw: [u8; 16]| std::net::Ipv6Addr::from(raw).to_ipv4_mapped();
        let rows = table::<MIB_TCP6ROW_OWNER_MODULE>(AF_INET6)?
            .into_iter()
            .filter_map(|row| {
                Some(Row {
                    client: SocketAddrV4::new(mapped(row.ucLocalAddr)?, port(row.dwLocalPort)),
                    server: SocketAddrV4::new(mapped(row.ucRemoteAddr)?, port(row.dwRemotePort)),
                    pid: row.dwOwningPid,
                    opened: row.liCreateTimestamp,
                    state: row.dwState,
                })
            });
        opener(rows, client, server)
    }

    /// Which table lists the connection, for a test to report.
    #[cfg(test)]
    pub(super) fn table_of(
        client: std::net::SocketAddr,
        server: std::net::SocketAddr,
    ) -> &'static str {
        let (std::net::SocketAddr::V4(client), std::net::SocketAddr::V4(server)) = (client, server)
        else {
            return "no";
        };
        let address = |raw: u32| Ipv4Addr::from(raw.to_ne_bytes());
        let in_v4 = table::<MIB_TCPROW_OWNER_MODULE>(AF_INET).is_some_and(|rows| {
            rows.iter().any(|row| {
                SocketAddrV4::new(address(row.dwLocalAddr), port(row.dwLocalPort)) == client
                    && SocketAddrV4::new(address(row.dwRemoteAddr), port(row.dwRemotePort))
                        == server
            })
        });
        if in_v4 { "IPv4" } else { "IPv6" }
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

    /// The running processes whose recorded parent PID names `parent`
    /// while it still runs as itself, at most `limit` of them, whatever
    /// their age; [`accepts`] keeps those no older than `parent`.
    fn recorded_children(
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
            .take(limit)
            .collect()
    }

    /// Whether `owner`, as it runs now, opened a connection opened at
    /// `opened`. A process created after the connection was opened did not
    /// open it: the PID of the process that did has been reused. Creation
    /// times are precise 100 ns values, not steps of a coarser clock, and an
    /// owner created at the very instant counts, which admits only an opener
    /// that exited and a process reusing its PID created within that one
    /// 100 ns step.
    pub(super) fn opened_by(owner: RootProcess, opened: i64) -> bool {
        i64::try_from(owner.unique_id).is_ok_and(|created| created <= opened)
    }

    /// Whether `child`, whose recorded parent PID names `parent`, is
    /// `parent`'s child. A process whose parent exited before its PID was
    /// reused is older than the reuser, so it is not. A child created at the
    /// same instant counts, so a launcher's child is never refused for
    /// sharing its creation time; that admits only a predecessor that exited,
    /// its PID reused and the child created all within one 100 ns step.
    pub(super) fn descends_from(parent: RootProcess, child: RootProcess) -> bool {
        child.unique_id >= parent.unique_id
    }

    /// The whole decision apart from the system calls that gather its facts:
    /// whether `owner`, which opened a connection at `opened`, is `root` or a
    /// process below it. `recorded_children(parent, limit)` lists at most
    /// `limit` running processes whose recorded parent PID names `parent`
    /// while it runs. An older process listed takes a place of `limit`
    /// before it is dropped, so a parent with more listed processes than the
    /// budget's room can hide a younger one: the answer is then a refusal.
    pub(super) fn accepts(
        root: RootProcess,
        owner: RootProcess,
        opened: i64,
        mut recorded_children: impl FnMut(RootProcess, usize) -> Vec<RootProcess>,
    ) -> bool {
        opened_by(owner, opened)
            && super::walk(
                root,
                |process| process == owner,
                |parent, limit| {
                    recorded_children(parent, limit)
                        .into_iter()
                        .filter(|child| descends_from(parent, *child))
                        .collect()
                },
            )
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
        let mut processes = None;
        accepts(root, owner, opened, |parent, limit| {
            recorded_children(parent, limit, &mut processes)
        })
            // Checked again after the walk, as on macOS: the connection and
            // the process that opened it are still the ones found.
            && connection(client, server).is_some_and(|(again, _)| again == pid)
            && running_process(pid) == Some(owner)
    }
}

/// Linux lists established endpoints with their socket inode. Only inspect
/// descriptors below the credential's root. A connection seen in the
/// opposite direction belongs to the endpoint server, never its client.
#[cfg(target_os = "linux")]
mod imp {
    use super::{RootProcess, walk};
    use crate::linux::process::Process;
    use std::{
        fs,
        io::{BufRead, BufReader},
        net::SocketAddrV4,
        path::Path,
    };

    pub(super) fn running_process(pid: u32) -> Option<RootProcess> {
        Some(Process::open(pid).ok()?.id.root_process())
    }

    fn endpoint(address: SocketAddrV4, dual: bool) -> String {
        // /proc/net/tcp6 prints each 32-bit word in host byte order.
        let prefix = if dual {
            format!("{:016X}{:08X}", 0, u32::from_ne_bytes([0, 0, 255, 255]))
        } else {
            String::new()
        };
        format!(
            "{prefix}{:08X}:{:04X}",
            u32::from_ne_bytes(address.ip().octets()),
            address.port()
        )
    }
    fn socket(client: SocketAddrV4, server: SocketAddrV4) -> Option<String> {
        for (table, dual) in [("/proc/net/tcp", false), ("/proc/net/tcp6", true)] {
            let Ok(file) = fs::File::open(table) else {
                continue;
            };
            let local = endpoint(client, dual);
            let remote = endpoint(server, dual);
            for line in BufReader::new(file).lines().map_while(Result::ok) {
                let mut fields = line.split_ascii_whitespace();
                if fields.nth(1) == Some(local.as_str())
                    && fields.next() == Some(remote.as_str())
                    && fields.next() == Some("01")
                    && let Some(inode) = fields.nth(5)
                    && inode != "0"
                {
                    return Some(format!("socket:[{inode}]"));
                }
            }
        }
        None
    }

    fn current(id: RootProcess) -> Option<Process> {
        Process::open(id.pid)
            .ok()
            .filter(|p| p.id.unique_id == id.unique_id)
    }
    pub(super) fn holds_connection(
        root: RootProcess,
        client: SocketAddrV4,
        server: SocketAddrV4,
    ) -> bool {
        let Some(origin) = current(root) else {
            return false;
        };
        let Some(socket) = socket(client, server) else {
            return false;
        };
        walk(
            root,
            |id| {
                let Some(process) = current(id) else {
                    return false;
                };
                fs::read_dir(format!("/proc/{}/fd", id.pid)).is_ok_and(|entries| {
                    entries.flatten().any(|fd| {
                        fs::read_link(fd.path()).is_ok_and(|link| link == Path::new(&socket))
                    })
                }) && !process.exited()
            },
            |id, room| {
                current(id)
                    .and_then(|p| p.children(room).ok())
                    .unwrap_or_default()
                    .into_iter()
                    .map(|p| p.id.root_process())
                    .collect()
            },
        ) && !origin.exited()
    }
}

#[cfg(not(any(target_os = "macos", target_os = "linux", windows)))]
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

/// The bounds of the shared walk, which every platform's lookup uses; no
/// system call.
#[cfg(test)]
mod walk_tests {
    use super::*;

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

#[cfg(all(test, windows))]
mod windows_tests {
    use super::{RootProcess, holds_connection, imp, running_process};
    use std::net::{Ipv4Addr, SocketAddr, SocketAddrV4, TcpListener, TcpStream};

    fn process(pid: u32, created: u64) -> RootProcess {
        RootProcess {
            pid,
            unique_id: created,
        }
    }

    fn row(port: u16, pid: u32, state: u32) -> imp::Row {
        imp::Row {
            client: SocketAddrV4::new(Ipv4Addr::LOCALHOST, port),
            server: SocketAddrV4::new(Ipv4Addr::LOCALHOST, 9000),
            pid,
            opened: 500,
            state,
        }
    }

    /// A row with no owner, or one in another state than established (here
    /// time-wait, 11), with the same four-tuple as the live connection does
    /// not hide the live connection's row.
    #[test]
    fn a_row_without_an_owner_or_not_established_is_passed_over() {
        let client = SocketAddrV4::new(Ipv4Addr::LOCALHOST, 50_000);
        let server = SocketAddrV4::new(Ipv4Addr::LOCALHOST, 9000);
        let rows = [
            row(50_001, 7, 5),
            row(50_000, 0, 5),
            row(50_000, 8, 11),
            row(50_000, 9, 5),
        ];
        assert_eq!(imp::opener(rows, client, server), Some((9, 500)));
        assert_eq!(imp::opener(rows[..3].to_vec(), client, server), None);
    }

    /// The process the table names is taken only if it existed when the
    /// connection was opened; at the very instant counts.
    #[test]
    fn an_owner_created_after_the_connection_did_not_open_it() {
        let root = process(1, 100);
        let owner = process(2, 200);
        let listing = |parent: RootProcess, limit: usize| -> Vec<RootProcess> {
            if parent.pid == 1 { vec![owner] } else { vec![] }
                .into_iter()
                .take(limit)
                .collect()
        };
        assert!(imp::accepts(root, owner, 250, listing));
        assert!(imp::accepts(root, owner, 200, listing));
        assert!(!imp::accepts(root, owner, 199, listing));
        // The root itself, by the same rule.
        assert!(imp::accepts(root, root, 100, listing));
        assert!(!imp::accepts(root, root, 99, listing));
    }

    /// A process whose recorded parent PID names the parent is its child
    /// only if it is no older than the parent: an older one is the orphan of
    /// a predecessor whose PID the parent reused. A launcher's child created
    /// at the same instant is its child.
    #[test]
    fn a_child_older_than_its_parent_is_not_its_child() {
        let root = process(1, 100);
        let wrapper = |created| process(2, created);
        let holder = process(3, 300);
        let listing = |wrapper: RootProcess| {
            move |parent: RootProcess, limit: usize| -> Vec<RootProcess> {
                match parent.pid {
                    1 => vec![wrapper],
                    2 => vec![holder],
                    _ => vec![],
                }
                .into_iter()
                .take(limit)
                .collect()
            }
        };
        assert!(imp::accepts(root, holder, 400, listing(wrapper(150))));
        assert!(imp::accepts(root, holder, 400, listing(wrapper(100))));
        assert!(!imp::accepts(root, holder, 400, listing(wrapper(99))));
        // Below an older wrapper too, the holder is not reached.
        let older_holder = process(3, 120);
        let listing = |parent: RootProcess, limit: usize| -> Vec<RootProcess> {
            match parent.pid {
                1 => vec![wrapper(150)],
                2 => vec![older_holder],
                _ => vec![],
            }
            .into_iter()
            .take(limit)
            .collect()
        };
        assert!(!imp::accepts(root, older_holder, 400, listing));
    }

    /// A client that is an IPv6 socket accepting IPv4 too (dual-stack),
    /// connected to the IPv4 listener through its v4-mapped address, is the
    /// IPv4 connection the listener sees, and is this process's.
    #[test]
    fn a_dual_stack_client_is_found_as_its_ipv4_connection() {
        use std::os::windows::io::FromRawSocket;
        use windows_sys::Win32::Networking::WinSock::{
            AF_INET6, IN6_ADDR, IN6_ADDR_0, INVALID_SOCKET, IPPROTO_IPV6, IPPROTO_TCP, IPV6_V6ONLY,
            SOCK_STREAM, SOCKADDR, SOCKADDR_IN6, connect, setsockopt, socket,
        };
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let server = listener.local_addr().unwrap();
        // SAFETY: plain call; the result is checked. The listener above has
        // started Winsock for this process.
        let raw = unsafe { socket(i32::from(AF_INET6), SOCK_STREAM, IPPROTO_TCP) };
        assert_ne!(raw, INVALID_SOCKET);
        // SAFETY: `raw` is a new socket nothing else owns; the stream closes it.
        let stream = unsafe { TcpStream::from_raw_socket(raw as u64) };
        let off: i32 = 0;
        // SAFETY: `raw` is live; the option value is a 4-byte integer.
        let set = unsafe {
            setsockopt(
                raw,
                IPPROTO_IPV6,
                IPV6_V6ONLY,
                (&off as *const i32).cast(),
                size_of::<i32>() as i32,
            )
        };
        assert_eq!(set, 0);
        let address = SOCKADDR_IN6 {
            sin6_family: AF_INET6,
            sin6_port: server.port().to_be(),
            sin6_addr: IN6_ADDR {
                u: IN6_ADDR_0 {
                    Byte: Ipv4Addr::LOCALHOST.to_ipv6_mapped().octets(),
                },
            },
            ..Default::default()
        };
        // SAFETY: `raw` is live; `address` is a complete SOCKADDR_IN6 of the
        // size given.
        let connected = unsafe {
            connect(
                raw,
                (&address as *const SOCKADDR_IN6).cast::<SOCKADDR>(),
                size_of::<SOCKADDR_IN6>() as i32,
            )
        };
        assert_eq!(connected, 0);
        let (_accepted, client) = listener.accept().unwrap();
        // The client's own end is IPv6; the listener sees IPv4.
        assert!(stream.local_addr().unwrap().is_ipv6());
        assert!(matches!(client, SocketAddr::V4(_)), "{client}");
        let own = running_process(std::process::id()).unwrap();
        assert!(holds_connection(own, client, server));
        let elsewhere = SocketAddr::from(([127, 0, 0, 1], server.port().wrapping_add(1)));
        assert!(!holds_connection(own, client, elsewhere));
        eprintln!(
            "dual-stack client listed in the {} table",
            imp::table_of(client, server)
        );
    }
}
