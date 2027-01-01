use super::*;
use sha2::{Digest, Sha256};
use std::fs;
struct Host {
    io: RemoteIo,
    root: PathBuf,
    _temp: tempfile::TempDir,
}
impl Host {
    fn new() -> Self {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path().canonicalize().unwrap().join("project");
        fs::create_dir(&root).unwrap();
        Self {
            io: RemoteIo::new(),
            root,
            _temp: temp,
        }
    }
    async fn run(&self, call: Call) -> Result<Reply> {
        self.io.call("device", "a", &self.root, call).await
    }
    async fn begin(&self, bytes: &[u8], expected_version: Option<String>) -> String {
        let Reply::Transfer { transfer_id, .. } = self
            .run(Call::UploadStart {
                session_id: "s".into(),
                path: "bytes".into(),
                size: bytes.len() as u64,
                sha256: format!("{:x}", Sha256::digest(bytes)),
                expected_version,
            })
            .await
            .unwrap()
        else {
            panic!()
        };
        transfer_id
    }
    async fn chunk(&self, id: &str, offset: u64, bytes: &[u8]) -> Result<Reply> {
        self.run(Call::UploadChunk {
            session_id: "s".into(),
            transfer_id: id.into(),
            offset,
            data: STANDARD.encode(bytes),
        })
        .await
    }
    async fn commit(&self, id: &str) -> Result<Reply> {
        self.run(Call::UploadCommit {
            session_id: "s".into(),
            transfer_id: id.into(),
        })
        .await
    }
}
fn status(id: &str, upload: bool) -> Call {
    Call::TransferStatus {
        session_id: "s".into(),
        transfer_id: id.into(),
        upload,
    }
}
fn download(id: &str, offset: u64) -> Call {
    Call::DownloadChunk {
        session_id: "s".into(),
        transfer_id: id.into(),
        offset,
    }
}
fn inspect(path: &str) -> Call {
    Call::FileInspect {
        session_id: "s".into(),
        path: path.into(),
    }
}

#[tokio::test]
async fn binary_round_trip_resumes_exactly_and_checks_owner_and_direction() {
    let host = Host::new();
    let data = (0..=255u8)
        .cycle()
        .take(192 * 1024 + 17)
        .collect::<Vec<_>>();
    let id = host.begin(&data, None).await;
    assert!(host.chunk(&id, 0, &data).await.is_err());
    host.chunk(&id, 0, &data[..17]).await.unwrap();
    host.io.disconnect("a");
    assert!(
        host.io
            .call("other", "b", &host.root, status(&id, true))
            .await
            .is_err()
    );
    assert!(host.run(status(&id, false)).await.is_err());
    assert!(matches!(
        host.io
            .call("device", "b", &host.root, status(&id, true))
            .await
            .unwrap(),
        Reply::Transfer { offset: 17, .. }
    ));
    assert!(host.chunk(&id, 0, &data[..17]).await.is_err());
    host.chunk(&id, 17, &data[17..]).await.unwrap();
    host.commit(&id).await.unwrap();
    assert_eq!(fs::read(host.root.join("bytes")).unwrap(), data);
    let Reply::Transfer {
        transfer_id,
        sha256,
        ..
    } = host
        .run(Call::DownloadStart {
            session_id: "s".into(),
            path: "bytes".into(),
        })
        .await
        .unwrap()
    else {
        panic!()
    };
    assert_eq!(sha256, format!("{:x}", Sha256::digest(&data)));
    let Reply::Chunk {
        data: first,
        next_offset,
        ..
    } = host.run(download(&transfer_id, 0)).await.unwrap()
    else {
        panic!()
    };
    host.io.disconnect("a");
    let mut result = STANDARD.decode(first).unwrap();
    let mut offset = next_offset;
    assert_eq!(result.len(), 48 * 1024);
    while offset < data.len() as u64 {
        let Reply::Chunk {
            data: part,
            next_offset,
            ..
        } = host
            .io
            .call("device", "b", &host.root, download(&transfer_id, offset))
            .await
            .unwrap()
        else {
            panic!()
        };
        let part = STANDARD.decode(part).unwrap();
        assert!(!part.is_empty() && part.len() <= 48 * 1024);
        result.extend(part);
        assert_eq!(next_offset, result.len() as u64);
        offset = next_offset;
    }
    assert_eq!(result, data);
    fs::write(host.root.join("bytes"), b"changed").unwrap();
    assert!(host.run(download(&transfer_id, 0)).await.is_err());
    host.run(Call::TransferCancel {
        session_id: "s".into(),
        transfer_id,
        upload: false,
    })
    .await
    .unwrap();
    assert!(!host.io.has_live_work());
}

#[tokio::test]
async fn large_downloads_adapt_only_on_contiguous_reads_and_preserve_preview_retries() {
    let host = Host::new();
    let bytes = (0..=250u8)
        .cycle()
        .take(3 * 1024 * 1024)
        .collect::<Vec<_>>();
    fs::write(host.root.join("large"), &bytes).unwrap();
    let Reply::Transfer { transfer_id, .. } = host
        .run(Call::DownloadStart {
            session_id: "s".into(),
            path: "large".into(),
        })
        .await
        .unwrap()
    else {
        panic!()
    };
    let request = Request {
        reservation: Arc::new(()),
        device: "device".into(),
        connection: "a".into(),
        session: "s".into(),
        workspace: host.root.clone(),
        cancelled: AtomicBool::new(false),
    };
    let mut now = Instant::now();
    // (requested KiB, milliseconds since last offer, expected KiB).
    for (start, delay, length) in [
        (0u64, 0, 48u64),
        (48, 150, 48), // exact preview
        (96, 150, 96),
        (192, 150, 144),
        (336, 150, 192),
        (528, 150, 192),
        (720, 400, 192),
        (912, 600, 192),
        (1104, 601, 96),
        (1200, 399, 144),
        (1344, 601, 48),
        (1392, 700, 48),
        (1440, 150, 96),
        (1536, 150, 144),
        (1680, 150, 192),
        (1872, 2000, 48), // idle
        (1920, 150, 96),
        (2016, 150, 144),
        (2016, 150, 48), // lost reply
        (0, 150, 48),
        (48, 150, 48),   // replay the preview
        (2160, 150, 48), // jump back to the previous high-water mark
        (2208, 150, 96),
        (2304, 400, 96),
        (2400, 600, 96), // hold at both thresholds
    ] {
        now += Duration::from_millis(delay);
        let requested = start * 1024;
        let Reply::Chunk {
            offset,
            next_offset,
            data,
        } = host
            .io
            .file_with_clock(&request, download(&transfer_id, requested), || now)
            .unwrap()
        else {
            panic!()
        };
        assert_eq!(offset, requested);
        assert_eq!(next_offset, requested + length * 1024, "at {start} KiB");
        assert_eq!(
            STANDARD.decode(data).unwrap(),
            &bytes[offset as usize..next_offset as usize]
        );
    }
    assert!(
        host.run(download(&transfer_id, 2496 * 1024 + 1))
            .await
            .is_err()
    );
    let Reply::Transfer { offset, .. } = host.run(status(&transfer_id, false)).await.unwrap()
    else {
        panic!()
    };
    assert_eq!(offset, 2496 * 1024);
}

#[tokio::test]
async fn cancellation_frees_quota_only_when_the_last_worker_releases_its_snapshot() {
    let host = Host::new();
    let id = host.begin(b"a", None).await;
    for _ in 0..3 {
        host.begin(b"b", None).await;
    }
    // Pause a worker after claiming the transfer, before it can finish its
    // filesystem operation. Cancellation removes the public ID immediately.
    let worker = {
        let state = lock(&host.io.state);
        let Resource::Transfer(handle) = &state.active[&id].resource else {
            panic!()
        };
        handle.clone()
    };
    host.run(Call::TransferCancel {
        session_id: "s".into(),
        transfer_id: id.clone(),
        upload: true,
    })
    .await
    .unwrap();
    assert!(host.run(status(&id, true)).await.is_err());
    fs::write(host.root.join("snapshot"), b"next").unwrap();
    let start = Call::DownloadStart {
        session_id: "s".into(),
        path: "snapshot".into(),
    };
    assert_eq!(
        host.run(start.clone()).await.unwrap_err(),
        "File transfer quota reached"
    );
    drop(worker);
    assert!(matches!(
        host.run(start).await.unwrap(),
        Reply::Transfer { size: 4, .. }
    ));
}

#[tokio::test]
async fn conflict_bad_hash_cancellation_and_revocation_preserve_original() {
    let host = Host::new();
    let target = host.root.join("bytes");
    fs::write(&target, b"original").unwrap();
    let Reply::File {
        version: Some(version),
        ..
    } = host.run(inspect("bytes")).await.unwrap()
    else {
        panic!()
    };
    let corrupt = host.begin(b"xyz", Some(version.clone())).await;
    host.chunk(&corrupt, 0, b"bad").await.unwrap();
    assert!(host.commit(&corrupt).await.is_err());
    assert_eq!(fs::read(&target).unwrap(), b"original");
    host.run(Call::TransferCancel {
        session_id: "s".into(),
        transfer_id: corrupt.clone(),
        upload: true,
    })
    .await
    .unwrap();
    assert!(host.commit(&corrupt).await.is_err());
    let conflict = host.begin(b"xyz", Some(version)).await;
    host.chunk(&conflict, 0, b"xyz").await.unwrap();
    fs::write(&target, b"edited externally").unwrap();
    assert!(host.commit(&conflict).await.is_err());
    assert_eq!(fs::read(&target).unwrap(), b"edited externally");
    let Reply::File { version, .. } = host.run(inspect("bytes")).await.unwrap() else {
        panic!()
    };
    let pending = host.begin(b"xyz", version.clone()).await;
    host.chunk(&pending, 0, b"xyz").await.unwrap();
    host.io.revoke("device");
    assert!(host.commit(&pending).await.is_err());
    assert_eq!(fs::read(&target).unwrap(), b"edited externally");
    let ok = host.begin(b"verified", version).await;
    host.chunk(&ok, 0, b"verified").await.unwrap();
    host.commit(&ok).await.unwrap();
    assert_eq!(fs::read(target).unwrap(), b"verified");
}

#[tokio::test]
async fn path_policy_directory_listing_and_moved_root() {
    let host = Host::new();
    for path in [
        "../outside",
        "C:/temp",
        "/etc",
        "a\\b",
        "a//b",
        "name.",
        "a:b",
        "NUL.txt",
        "COM¹",
        ".Git/config",
        "x/./y",
        "",
    ] {
        assert!(host.run(inspect(path)).await.is_err(), "{path}");
    }
    let outside = host._temp.path().join("outside");
    fs::write(&outside, b"private").unwrap();
    fs::hard_link(&outside, host.root.join("alias")).unwrap();
    assert!(host.run(inspect("alias")).await.is_err());
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(&outside, host.root.join("link")).unwrap();
        std::os::unix::fs::symlink(host._temp.path(), host.root.join("folder")).unwrap();
        assert!(host.run(inspect("link")).await.is_err());
        assert!(host.run(inspect("folder/outside")).await.is_err());
    }
    fs::write(host.root.join("safe"), b"hello").unwrap();
    let Reply::Directory { items, .. } = host
        .run(Call::FileList {
            session_id: "s".into(),
            path: String::new(),
            after: None,
        })
        .await
        .unwrap()
    else {
        panic!()
    };
    assert_eq!(items.len(), 1);
    assert_eq!(items[0].name, "safe");
    let id = host.begin(b"", None).await;
    fs::rename(&host.root, host._temp.path().join("old")).unwrap();
    fs::create_dir(&host.root).unwrap();
    assert!(host.commit(&id).await.is_err());
    assert!(!host.root.join("bytes").exists());
    assert_eq!(fs::read(outside).unwrap(), b"private");
}

#[tokio::test]
async fn shutdown_fences_a_pending_admission() {
    let host = Host::new();
    let permits = host.io.files.clone().acquire_many_owned(2).await.unwrap();
    let call = host.run(Call::UploadStart {
        session_id: "s".into(),
        path: "bytes".into(),
        size: 0,
        sha256: format!("{:x}", Sha256::digest([])),
        expected_version: None,
    });
    tokio::pin!(call);
    tokio::select! {biased; _=&mut call=>panic!("unexpected admission"), _=tokio::task::yield_now()=>{}}
    host.io.shutdown();
    assert!(host.io.has_live_work());
    drop(permits);
    assert!(call.await.is_err());
    assert!(host.run(inspect("bytes")).await.is_err());
    assert!(!host.io.has_live_work());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn shell_leases_resize_and_revoke_the_whole_job() {
    let host = Host::new();
    let Reply::Terminal { terminal_id: id } = host
        .run(Call::TerminalOpen {
            session_id: "s".into(),
            label: "Build".into(),
            rows: 24,
            cols: 80,
        })
        .await
        .unwrap()
    else {
        panic!()
    };
    let attach = Call::TerminalAttach {
        session_id: "s".into(),
        terminal_id: id.clone(),
    };
    let resize = Call::TerminalResize {
        session_id: "s".into(),
        terminal_id: id.clone(),
        rows: 37,
        cols: 110,
    };
    for op in [attach.clone(), resize.clone()] {
        assert!(host.io.call("device", "b", &host.root, op).await.is_err());
    }
    host.io.disconnect("a");
    assert!(!host.io.activity()[0].attached);
    host.io
        .call("device", "b", &host.root, attach)
        .await
        .unwrap();
    host.io
        .call("device", "b", &host.root, resize)
        .await
        .unwrap();
    #[cfg(unix)]
    let command = "stty size; sleep 120 & echo $! > child; printf 'ready-%s\\n' 739\r";
    #[cfg(windows)]
    let command = "Write-Output ('ready-' + '739')\r";
    let input = Call::TerminalInput {
        session_id: "s".into(),
        terminal_id: id.clone(),
        data: STANDARD.encode(command),
    };
    assert!(host.run(input.clone()).await.is_err());
    host.io
        .call("device", "b", &host.root, input)
        .await
        .unwrap();
    let mut data = Vec::new();
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        let read = Call::TerminalRead {
            session_id: "s".into(),
            terminal_id: id.clone(),
            offset: data.len() as u64,
            wait: None,
        };
        let Reply::Output { data: chunk, .. } =
            host.io.call("device", "b", &host.root, read).await.unwrap()
        else {
            panic!()
        };
        data.extend(STANDARD.decode(chunk).unwrap());
        if String::from_utf8_lossy(&data).contains("ready-739") {
            break;
        }
        assert!(Instant::now() < deadline, "shell did not respond");
        tokio::time::sleep(Duration::from_millis(25)).await;
    }
    #[cfg(unix)]
    {
        assert!(String::from_utf8_lossy(&data).contains("37 110"));
        let pid = fs::read_to_string(host.root.join("child"))
            .unwrap()
            .trim()
            .parse::<i32>()
            .unwrap();
        assert!(pid > 1);
        // SAFETY: signal zero only checks whether the child is present.
        assert_eq!(unsafe { libc::kill(pid, 0) }, 0);
        host.io.revoke("device");
        let deadline = Instant::now() + Duration::from_secs(5);
        // SAFETY: no signal is delivered.
        while unsafe { libc::kill(pid, 0) } == 0 {
            assert!(
                Instant::now() < deadline,
                "background process survived revoke"
            );
            tokio::time::sleep(Duration::from_millis(25)).await;
        }
    }
    #[cfg(windows)]
    host.io.revoke("device");
    assert!(!host.io.has_live_work());
    assert!(
        host.run(Call::TerminalAttach {
            session_id: "s".into(),
            terminal_id: id
        })
        .await
        .is_err()
    );
}

#[tokio::test]
async fn revocation_during_admission_prevents_any_publication() {
    let host = Host::new();
    let io = host.io.clone();
    let call = Call::UploadStart {
        session_id: "s".into(),
        path: "bytes".into(),
        size: 0,
        sha256: format!("{:x}", Sha256::digest([])),
        expected_version: None,
    };
    assert!(
        io.call_if("device", "a", &host.root, Arc::new(()), call, || {
            io.revoke("device");
            true
        })
        .await
        .is_err()
    );
    assert!(io.activity().is_empty());
}

#[cfg(target_os = "linux")]
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn abrupt_host_exit_reaps_background_processes() {
    // Run just this test in a subprocess so a real host exit bypasses every
    // Rust destructor. The inner fixture reports its background PID first.
    const CHILD: &str = "BYTEBITE_TEST_PTY_CRASH_CHILD";
    if std::env::var_os(CHILD).is_some() {
        let host = Host::new();
        let Reply::Terminal { terminal_id } = host
            .run(Call::TerminalOpen {
                session_id: "s".into(),
                label: "Crash fixture".into(),
                rows: 24,
                cols: 80,
            })
            .await
            .unwrap()
        else {
            panic!()
        };
        host.run(Call::TerminalInput {
            session_id: "s".into(),
            terminal_id,
            data: STANDARD.encode("sleep 60 & echo $! > child\r"),
        })
        .await
        .unwrap();
        let deadline = Instant::now() + Duration::from_secs(5);
        let pid = loop {
            if let Some(pid) = fs::read_to_string(host.root.join("child"))
                .ok()
                .and_then(|text| text.trim().parse::<i32>().ok())
            {
                break pid;
            }
            assert!(
                Instant::now() < deadline,
                "background process failed to start"
            );
            tokio::time::sleep(Duration::from_millis(20)).await;
        };
        println!("child-pid={pid}");
        // Clean only the disposable project. Do not close the active job.
        host._temp.close().unwrap();
        std::process::exit(0);
    }
    let output = tokio::process::Command::new(std::env::current_exe().unwrap())
        .args([
            "--exact",
            "tests::abrupt_host_exit_reaps_background_processes",
            "--nocapture",
        ])
        .env(CHILD, "1")
        .kill_on_drop(true)
        .output()
        .await
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let text = String::from_utf8_lossy(&output.stdout);
    let pid = text
        .split_once("child-pid=")
        .unwrap()
        .1
        .lines()
        .next()
        .unwrap()
        .trim()
        .parse::<i32>()
        .unwrap();
    assert!(pid > 1);
    let deadline = Instant::now() + Duration::from_secs(5);
    // SAFETY: signal zero observes the PID without signaling it.
    while unsafe { libc::kill(pid, 0) } == 0 {
        assert!(
            Instant::now() < deadline,
            "background process survived host exit"
        );
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}

#[cfg(unix)]
#[tokio::test]
async fn uploads_keep_new_files_private_and_preserve_ordinary_executable_permissions() {
    use std::os::unix::fs::{MetadataExt, PermissionsExt};
    let host = Host::new();
    let target = host.root.join("bytes");
    let id = host.begin(b"first", None).await;
    host.chunk(&id, 0, b"first").await.unwrap();
    host.commit(&id).await.unwrap();
    assert_eq!(target.metadata().unwrap().mode() & 0o7777, 0o600);

    // The client cannot opt a new payload into setuid/setgid execution.
    fs::set_permissions(&target, fs::Permissions::from_mode(0o6750)).unwrap();
    let Reply::File { version, .. } = host.run(inspect("bytes")).await.unwrap() else {
        panic!()
    };
    let id = host.begin(b"replacement", version).await;
    host.chunk(&id, 0, b"replacement").await.unwrap();
    host.commit(&id).await.unwrap();
    assert_eq!(target.metadata().unwrap().mode() & 0o7777, 0o750);
    assert_eq!(fs::read(target).unwrap(), b"replacement");
    assert_eq!(fs::read_dir(&host.root).unwrap().count(), 1);
    assert_eq!(
        fs::read_dir(host.root.parent().unwrap()).unwrap().count(),
        1
    );
}

#[cfg(windows)]
#[tokio::test]
async fn refuses_to_replace_a_file_held_by_a_writer_even_with_delete_sharing() {
    let host = Host::new();
    let target = host.root.join("bytes");
    fs::write(&target, b"editor").unwrap();
    let _editor = fs::OpenOptions::new().write(true).open(&target).unwrap();
    let Reply::File { version, .. } = host.run(inspect("bytes")).await.unwrap() else {
        panic!()
    };
    let id = host.begin(b"upload", version).await;
    host.chunk(&id, 0, b"upload").await.unwrap();
    assert!(host.commit(&id).await.is_err());
    assert_eq!(fs::read(target).unwrap(), b"editor");
}

#[tokio::test]
async fn partition_detaches_without_losing_a_reserved_upload_or_renewing_its_lifetime() {
    let host = Host::new();
    let lease = Arc::new(());
    let held = Arc::downgrade(&lease);
    let call = Call::UploadStart {
        session_id: "s".into(),
        path: "bytes".into(),
        size: 3,
        sha256: format!("{:x}", Sha256::digest(b"abc")),
        expected_version: None,
    };
    let Reply::Transfer { transfer_id, .. } = host
        .io
        .call_if("device", "a", &host.root, lease, call, || true)
        .await
        .unwrap()
    else {
        panic!()
    };
    host.chunk(&transfer_id, 0, b"abc").await.unwrap();
    host.io.disconnect_all();
    let then = lock(&host.io.state).active[&transfer_id].touched;
    host.io.disconnect_all();
    assert_eq!(lock(&host.io.state).active[&transfer_id].touched, then);
    assert!(!host.io.activity()[0].attached);
    assert!(held.upgrade().is_some());
    assert!(matches!(
        host.io
            .call("device", "b", &host.root, status(&transfer_id, true))
            .await
            .unwrap(),
        Reply::Transfer { offset: 3, .. }
    ));
    host.io.revoke("device");
    assert!(held.upgrade().is_none());
    assert!(host.io.activity().is_empty());
    assert!(!host.root.join("bytes").exists());
}

/// The monotonic clock may not count sleep, so only the wall clock shows that
/// the window passed. Nothing may be resumed then, even before an upkeep pass.
#[tokio::test]
async fn a_detached_transfer_expires_across_a_sleep() {
    let host = Host::new();
    let id = host.begin(b"abc", None).await;
    host.io.disconnect("a");
    let slept = |time: Duration| {
        let mut state = lock(&host.io.state);
        let touched = &mut state.active.get_mut(&id).unwrap().touched;
        touched.wall = SystemTime::now() - time;
    };
    slept(EXPIRE - Duration::from_secs(60));
    host.run(status(&id, true)).await.unwrap();
    host.io.disconnect("a");
    // A sleeping computer may not count this wait either, so it stays short.
    assert!(host.io.next_expiry().unwrap() <= CLOCK_CHECK);
    slept(EXPIRE);
    assert_eq!(host.io.next_expiry(), Some(Duration::ZERO));
    assert_eq!(host.run(status(&id, true)).await.unwrap_err(), MISSING);
    assert!(!host.io.has_live_work());
}

#[cfg(target_os = "linux")]
#[tokio::test]
async fn extended_acls_never_turn_a_mask_into_group_access() {
    use rustix::{
        fs::{XattrFlags, fgetxattr_query, fsetxattr},
        io::Errno,
    };
    use std::os::unix::fs::MetadataExt;
    const ACCESS: &str = "system.posix_acl_access";
    const DEFAULT: &str = "system.posix_acl_default";

    // Linux POSIX ACL xattr ABI v2. The group has no permissions even
    // though the ACL mask (shown in the mode's group field) permits read.
    let mut acl = 2u32.to_le_bytes().to_vec();
    let host = Host::new();
    let target = host.root.join("bytes");
    fs::write(&target, b"keep").unwrap();
    let original = fs::File::open(&target).unwrap();
    let uid = original.metadata().unwrap().uid();
    for (tag, perm, id) in [
        (1u16, 7u16, u32::MAX),
        (2, 4, uid),
        (4, 0, u32::MAX),
        (16, 4, u32::MAX),
        (32, 0, u32::MAX),
    ] {
        acl.extend(tag.to_le_bytes());
        acl.extend(perm.to_le_bytes());
        acl.extend(id.to_le_bytes());
    }
    match fsetxattr(&original, ACCESS, &acl, XattrFlags::empty()) {
        Err(Errno::OPNOTSUPP) => return,
        result => result.unwrap(),
    }
    assert_eq!(target.metadata().unwrap().mode() & 0o070, 0o040);
    let Reply::File { version, .. } = host.run(inspect("bytes")).await.unwrap() else {
        panic!()
    };
    let id = host.begin(b"new", version).await;
    host.chunk(&id, 0, b"new").await.unwrap();
    assert!(host.commit(&id).await.unwrap_err().contains("ACL"));
    assert_eq!(fs::read(&target).unwrap(), b"keep");
    assert!(fgetxattr_query(fs::File::open(&target).unwrap(), ACCESS).is_ok());

    // Set default ACLs both where the named stage would be created and
    // where O_TMPFILE allocates the inode. A create stays owner-only and
    // carries no latent grants, regardless of the supported staging method.
    for path in [host.root.as_path(), host.root.parent().unwrap()] {
        fsetxattr(
            fs::File::open(path).unwrap(),
            DEFAULT,
            &acl,
            XattrFlags::empty(),
        )
        .unwrap();
    }
    fs::remove_file(&target).unwrap();
    let id = host.begin(b"new", None).await;
    host.chunk(&id, 0, b"new").await.unwrap();
    host.commit(&id).await.unwrap();
    let created = fs::File::open(&target).unwrap();
    assert_eq!(created.metadata().unwrap().mode() & 0o777, 0o600);
    assert_eq!(fgetxattr_query(created, ACCESS), Err(Errno::NODATA));

    // The destination is plain this time, but the new staging inode
    // inherits an ACL. Refuse before chmod can enable a named principal.
    let Reply::File { version, .. } = host.run(inspect("bytes")).await.unwrap() else {
        panic!()
    };
    let id = host.begin(b"unsafe", version).await;
    host.chunk(&id, 0, b"unsafe").await.unwrap();
    assert!(host.commit(&id).await.unwrap_err().contains("ACL"));
    assert_eq!(fs::read(&target).unwrap(), b"new");
    assert_eq!(
        fs::read_dir(host.root.parent().unwrap()).unwrap().count(),
        1
    );
}

// A real PTY with a known end to its login banner, no terminal echo, and
// no further output until we write a line or close the foreground reader.
#[cfg(unix)]
mod terminal_wait {
    use super::*;
    use tokio::time::timeout;

    const LIMIT: Duration = Duration::from_secs(2);

    fn read(id: &str, offset: u64) -> Call {
        Call::TerminalRead {
            session_id: "s".into(),
            terminal_id: id.into(),
            offset,
            wait: Some(true),
        }
    }

    fn input(id: &str, bytes: &[u8]) -> Call {
        Call::TerminalInput {
            session_id: "s".into(),
            terminal_id: id.into(),
            data: STANDARD.encode(bytes),
        }
    }

    async fn quiet(host: &Host) -> (String, u64) {
        let Reply::Terminal { terminal_id: id } = host
            .run(Call::TerminalOpen {
                session_id: "s".into(),
                label: "Wait".into(),
                cols: 80,
                rows: 24,
            })
            .await
            .unwrap()
        else {
            panic!()
        };
        host.run(input(
            &id,
            b"stty -echo; printf 'waiting-%s' 739; exec /bin/cat\r",
        ))
        .await
        .unwrap();
        let mut bytes = Vec::new();
        timeout(Duration::from_secs(5), async {
            while !bytes.ends_with(b"waiting-739") {
                let Reply::Output {
                    data,
                    exited: false,
                    ..
                } = host.run(read(&id, bytes.len() as u64)).await.unwrap()
                else {
                    panic!()
                };
                bytes.extend(STANDARD.decode(data).unwrap());
            }
        })
        .await
        .expect("quiet shell did not start");
        (id, bytes.len() as u64)
    }

    #[tokio::test]
    async fn quiet_read_wakes_on_input_then_eof_without_replaying_output() {
        let host = Host::new();
        let (id, mut offset) = quiet(&host).await;
        let pending = host.run(read(&id, offset));
        tokio::pin!(pending);
        assert!(
            timeout(Duration::from_millis(30), &mut pending)
                .await
                .is_err()
        );
        host.run(input(&id, b"hello\r")).await.unwrap();
        let Reply::Output {
            data, next_offset, ..
        } = timeout(LIMIT, pending).await.unwrap().unwrap()
        else {
            panic!()
        };
        let mut received = STANDARD.decode(data).unwrap();
        offset = next_offset;
        while !received.ends_with(b"\n") {
            let Reply::Output {
                data, next_offset, ..
            } = timeout(LIMIT, host.run(read(&id, offset)))
                .await
                .unwrap()
                .unwrap()
            else {
                panic!()
            };
            received.extend(STANDARD.decode(data).unwrap());
            offset = next_offset;
        }
        assert_eq!(received, b"hello\r\n");
        let pending = host.run(read(&id, offset));
        tokio::pin!(pending);
        tokio::select! {biased; _=&mut pending=>panic!("unexpected output"), _=tokio::task::yield_now()=>{}}
        host.run(input(&id, b"\x04")).await.unwrap();
        assert!(matches!(timeout(LIMIT,pending).await.unwrap().unwrap(),
            Reply::Output{exited:true,next_offset,..} if next_offset==offset));
    }

    /// Nothing asks about the shell here: its exit alone releases the job.
    #[tokio::test]
    async fn an_exited_shell_is_released_without_an_upkeep_pass() {
        let host = Host::new();
        let (id, _) = quiet(&host).await;
        let finished = || match &lock(&host.io.state).active[&id].resource {
            Resource::Terminal(terminal) => terminal.finished(),
            _ => panic!(),
        };
        assert!(!finished());
        let left = || lock(&host.io.state).active[&id].left();
        assert!(left() <= DETACH);
        host.run(input(&id, b"\x04")).await.unwrap();
        timeout(Duration::from_secs(5), async {
            while !finished() {
                tokio::time::sleep(Duration::from_millis(20)).await;
            }
        })
        .await
        .expect("the exit released nothing");
        assert!(left() > DETACH);
    }

    #[tokio::test]
    async fn detach_and_revoke_end_waits_without_lending_the_new_lease() {
        let host = Host::new();
        let (id, offset) = quiet(&host).await;
        let pending = host.run(read(&id, offset));
        tokio::pin!(pending);
        tokio::select! {biased; _=&mut pending=>panic!("unexpected output"), _=tokio::task::yield_now()=>{}}
        host.run(Call::TerminalDetach {
            session_id: "s".into(),
            terminal_id: id.clone(),
        })
        .await
        .unwrap();
        host.run(Call::TerminalAttach {
            session_id: "s".into(),
            terminal_id: id.clone(),
        })
        .await
        .unwrap();
        assert!(timeout(LIMIT, pending).await.unwrap().is_err());

        let pending = host.run(read(&id, offset));
        tokio::pin!(pending);
        tokio::select! {biased; _=&mut pending=>panic!("unexpected output"), _=tokio::task::yield_now()=>{}}
        host.io.revoke("device");
        assert_eq!(timeout(LIMIT, pending).await.unwrap().unwrap_err(), STALE);
        assert!(!host.io.has_live_work());
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn input_and_resize_admitted_before_detach_cannot_control_a_new_attachment() {
        let host = Host::new();
        let (id, offset) = quiet(&host).await;
        for call in [
            input(&id, b"stale\r"),
            Call::TerminalResize {
                session_id: "s".into(),
                terminal_id: id.clone(),
                cols: 120,
                rows: 40,
            },
        ] {
            // Reattach on the exact same authenticated connection during
            // admission, before the operation can reach its worker.
            let result = host
                .io
                .call_if("device", "a", &host.root, Arc::new(()), call, || {
                    tokio::task::block_in_place(|| {
                        tokio::runtime::Handle::current().block_on(async {
                            host.run(Call::TerminalDetach {
                                session_id: "s".into(),
                                terminal_id: id.clone(),
                            })
                            .await
                            .unwrap();
                            host.run(Call::TerminalAttach {
                                session_id: "s".into(),
                                terminal_id: id.clone(),
                            })
                            .await
                            .unwrap();
                        })
                    });
                    true
                })
                .await;
            assert!(result.is_err());
        }
        host.run(input(&id, b"current\r")).await.unwrap();
        let Reply::Output { data, .. } = timeout(LIMIT, host.run(read(&id, offset)))
            .await
            .unwrap()
            .unwrap()
        else {
            panic!()
        };
        assert!(b"current\r\n".starts_with(&STANDARD.decode(data).unwrap()));
    }

    #[tokio::test]
    async fn quiet_timeout_returns_an_empty_snapshot_at_the_same_offset() {
        let host = Host::new();
        let (id, offset) = quiet(&host).await;
        let request = Request {
            reservation: Arc::new(()),
            device: "device".into(),
            connection: "a".into(),
            session: "s".into(),
            workspace: host.root.clone(),
            cancelled: AtomicBool::new(false),
        };
        let lease = lock(&host.io.state).terminal_lease(&request, &read(&id, offset));
        let limit = Duration::from_millis(30);
        let started = Instant::now();
        let result = timeout(
            LIMIT,
            host.io
                .read_terminal(&request, &id, offset, Some((lease, limit))),
        )
        .await
        .unwrap()
        .unwrap();
        assert!(started.elapsed() >= limit);
        assert!(
            matches!(result,Reply::Output{next_offset,exited:false,gap:false,data,..} if next_offset==offset && data.is_empty())
        );
    }
}
