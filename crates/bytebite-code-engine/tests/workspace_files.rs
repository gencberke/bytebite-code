use base64::Engine as _;
use bytebite_code_contracts::{
    Command, ListWorkspaceDirectoryRequest, ReadWorkspaceFileRequest,
    WorkspaceDirectoryEntryKind as Kind, WorkspaceDirectoryOutcome as Outcome,
    WorkspaceDirectoryPage, WorkspaceFileContent as Content, WorkspaceFileRead,
    WorkspaceIgnoreState as Ignore, WorkspaceImageFailure as ImageFailure,
    WorkspaceTextLimit as Limit,
};
use bytebite_code_engine::{Engine, ProviderRegistry};
use bytebite_code_provider_test_support::ProcessProvider;
use image::{DynamicImage, ImageFormat};
#[cfg(unix)]
use std::{
    ffi::CString,
    os::unix::{ffi::OsStrExt, fs::symlink},
};
use std::{
    fs,
    io::{Cursor, Write},
    path::{Path, PathBuf},
    sync::Arc,
};
use tempfile::TempDir;

/// A link to the folder `target` that the Files browser must not follow: a
/// symbolic link on Unix, a junction on Windows, where a symbolic link needs
/// a privilege.
fn folder_link(target: &Path, link: &Path) {
    #[cfg(unix)]
    symlink(target, link).unwrap();
    #[cfg(windows)]
    junction::create(target, link);
}

/// Remove a link made by [`folder_link`] and never what it names.
fn remove_folder_link(link: &Path) {
    #[cfg(unix)]
    fs::remove_file(link).unwrap();
    #[cfg(windows)]
    fs::remove_dir(link).unwrap();
}

#[cfg(windows)]
mod junction;

struct Session {
    engine: Engine,
    id: String,
    root: PathBuf,
}

impl Session {
    fn new(root: &Path, control: &Path, managed: bool) -> Self {
        let mut peer = ProcessProvider::new(PathBuf::from(
            std::env::var_os("BYTEBITE_CODE_FAKE_PROVIDER").unwrap(),
        ));
        peer.scenario = "queue".into();
        peer.control_dir = Some(control.into());
        let engine = if managed {
            Engine::open_with_managed_workspaces(
                PathBuf::new(),
                ProviderRegistry::new("default", Arc::new(peer)).unwrap(),
                control.join("store"),
            )
        } else {
            Engine::new(root.into(), Arc::new(peer))
        };
        let receipt = engine.dispatch(Command::StartSession {
            command_id: "start".into(),
            text: "Read workspace".into(),
            expected_draft_revision: None,
        });
        assert!(receipt.accepted, "{receipt:?}");
        let id = receipt.session_id.unwrap();
        let root = PathBuf::from(engine.read_session_control(&id).unwrap().summary.workspace);
        Self { engine, id, root }
    }

    async fn list(&self, path: &str, cursor: Option<String>) -> WorkspaceDirectoryPage {
        self.engine
            .read_workspace_directory(ListWorkspaceDirectoryRequest {
                session_id: self.id.clone(),
                path: path.into(),
                cursor,
            })
            .await
    }

    async fn file(
        &self,
        path: &str,
        line: Option<u32>,
        end_line: Option<u32>,
        cursor: Option<String>,
    ) -> WorkspaceFileRead {
        self.engine
            .read_workspace_file(ReadWorkspaceFileRequest {
                table_source: None,
                known_image_sha256: None,
                session_id: self.id.clone(),
                path: path.into(),
                line,
                end_line,
                cursor,
            })
            .await
    }

    async fn content(&self, path: &str) -> Content {
        self.file(path, None, None, None).await.content
    }
}

fn sandbox() -> (TempDir, PathBuf, PathBuf) {
    let temp = tempfile::tempdir().unwrap();
    let root = bytebite_code_contracts::path_spelling::canonical(temp.path()).unwrap();
    let workspace = root.join("workspace");
    let control = root.join("control");
    fs::create_dir(&workspace).unwrap();
    fs::create_dir(&control).unwrap();
    (temp, workspace, control)
}

/// End the queued Turn `text` and wait for its provider to exit. On Windows
/// a running provider's current folder keeps the workspace from being
/// renamed, as the user meets it during a Turn.
#[cfg(windows)]
async fn finish_turn(engine: &Engine, session: &str, text: &str, control: &Path) {
    fs::write(control.join(format!("continue-{text}")), "").unwrap();
    tokio::time::timeout(std::time::Duration::from_secs(10), async {
        loop {
            let state = engine.read_session_control(session).unwrap();
            if state.summary.latest_turn_status == bytebite_code_contracts::TurnStatus::Completed
                && !state.runtime_present
            {
                break;
            }
            tokio::time::sleep(std::time::Duration::from_millis(10)).await;
        }
    })
    .await
    .expect("the Turn ended");
}

fn git(root: &Path, args: &[&str]) {
    let output = std::process::Command::new("git")
        .arg("-C")
        .arg(root)
        .arg("-c")
        .arg("user.name=Workspace test")
        .arg("-c")
        .arg("user.email=workspace@example.invalid")
        .args(args)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&output.stderr)
    );
}

#[tokio::test]
async fn a_range_read_is_bounded_and_confined() {
    let (_temp, root, control) = sandbox();
    let session = Session::new(&root, &control, false);
    fs::write(root.join("take.wav"), b"0123456789").unwrap();
    fs::write(control.join("secret.wav"), "outside").unwrap();
    folder_link(&control, &root.join("escape"));
    let read = |path: &str, start, limit| {
        session.engine.read_workspace_file_range(
            session.id.clone(),
            path.into(),
            start,
            limit,
            None,
        )
    };
    assert_eq!(read("take.wav", 0, 4).await, Ok((b"0123".to_vec(), 10)));
    assert_eq!(read("take.wav", 8, 4).await, Ok((b"89".to_vec(), 10)));
    assert_eq!(read("take.wav", 10, 4).await, Ok((vec![], 10)));
    assert_eq!(read("take.wav", 99, 4).await, Ok((vec![], 10)));
    assert_eq!(read("take.wav", u64::MAX, 4).await, Ok((vec![], 10)));
    assert_eq!(read("take.wav", 0, 0).await, Ok((vec![], 10)));
    assert_eq!(
        read("../control/secret.wav", 0, 4).await,
        Err(Content::OutsideWorkspace)
    );
    assert!(read("escape/secret.wav", 0, 4).await.is_err());
    assert_eq!(read("gone.wav", 0, 4).await, Err(Content::Missing));
}

#[tokio::test]
async fn non_git_managed_reads_and_hostile_paths_are_confined() {
    let (_temp, root, control) = sandbox();
    let session = Session::new(&root, &control, true);
    let root = &session.root;
    fs::create_dir(root.join("nested")).unwrap();
    fs::create_dir(root.join(".hidden")).unwrap();
    fs::create_dir(root.join(".git")).unwrap();
    fs::write(root.join(".git/config"), "metadata").unwrap();
    fs::write(root.join("nested/.dot"), "inside").unwrap();
    fs::write(control.join("secret"), "outside").unwrap();
    folder_link(&control, &root.join("escape"));
    // A link inside the workspace; on Windows a junction, which names a folder.
    #[cfg(unix)]
    symlink("nested/.dot", root.join("internal")).unwrap();
    #[cfg(windows)]
    folder_link(&root.join("nested"), &root.join("internal"));
    // Windows has no FIFO; a special file there is a reparse point that is
    // not a link, which a test cannot make without a driver or socket.
    #[cfg(unix)]
    {
        let fifo = CString::new(root.join("pipe").as_os_str().as_bytes()).unwrap();
        // SAFETY: the path is a live, NUL-terminated C string.
        assert_eq!(unsafe { libc::mkfifo(fifo.as_ptr(), 0o600) }, 0);
    }
    let page = session.list("", None).await;
    assert_eq!(page.outcome, Outcome::Ready);
    let mut expected = vec![
        (".hidden", Kind::Directory, Ignore::Unknown),
        ("nested", Kind::Directory, Ignore::Unknown),
        ("escape", Kind::Symlink, Ignore::Unknown),
        ("internal", Kind::Symlink, Ignore::Unknown),
    ];
    if cfg!(unix) {
        expected.push(("pipe", Kind::Other, Ignore::Unknown));
    }
    assert_eq!(
        page.entries
            .iter()
            .map(|row| (row.name.as_str(), row.kind, row.ignored))
            .collect::<Vec<_>>(),
        expected
    );
    let nested = session.list("./nested/", None).await;
    assert_eq!(nested.path, "nested");
    assert_eq!(nested.entries[0].path, "nested/.dot");
    assert_eq!(
        session.list("escape", None).await.outcome,
        Outcome::NotDirectory
    );
    assert_eq!(
        session.list("missing", None).await.outcome,
        Outcome::Missing
    );
    assert_eq!(
        session.list(".git", None).await.outcome,
        Outcome::OutsideWorkspace
    );
    let absolute = root.join("nested/.dot");
    let result = session
        .file(absolute.to_str().unwrap(), None, None, None)
        .await;
    assert_eq!(result.path, "nested/.dot");
    assert_eq!(result.workspace_binding, page.workspace_binding);
    assert!(matches!(result.content, Content::TextComplete { ref text, .. } if text == "inside"));
    #[cfg(unix)]
    assert_eq!(session.content("pipe").await, Content::RestrictedPath);
    for (path, content) in [
        ("escape/secret", Content::Symlink),
        ("internal", Content::Symlink),
        ("internal/.dot", Content::Symlink),
        ("nested", Content::IsDirectory),
        (".GIT/config", Content::RestrictedPath),
        ("missing", Content::Missing),
        ("../secret", Content::OutsideWorkspace),
        ("nested/../../secret", Content::OutsideWorkspace),
        ("bad\0path", Content::OutsideWorkspace),
        ("//server/path", Content::OutsideWorkspace),
        ("file://server/path", Content::OutsideWorkspace),
        (
            control.join("secret").to_str().unwrap(),
            Content::OutsideWorkspace,
        ),
        (
            control.join("absent").to_str().unwrap(),
            Content::OutsideWorkspace,
        ),
    ] {
        let result = session.file(path, None, None, None).await;
        assert_eq!(result.content, content, "{path}");
        assert_eq!(result.size_bytes, None);
        assert_eq!(result.revision, None);
        if content == Content::OutsideWorkspace {
            assert_eq!(result.path, path);
        }
    }
    assert_eq!(
        session
            .file("nested/.dot", Some(3), Some(2), None)
            .await
            .content,
        Content::InvalidPosition
    );
    session.engine.shutdown().await;
}

/// Windows opens `.git` by its short name too, such as `GIT~1`; that name
/// is restricted like the folder's own.
#[cfg(windows)]
#[tokio::test]
async fn the_short_name_of_the_git_folder_is_restricted_like_its_name() {
    let (_temp, root, control) = sandbox();
    let session = Session::new(&root, &control, true);
    let root = &session.root;
    fs::create_dir(root.join(".git")).unwrap();
    fs::write(root.join(".git/config"), "metadata").unwrap();
    if !root.join("GIT~1").join("config").exists() {
        eprintln!("skipped: this volume gives `.git` no short name GIT~1");
        session.engine.shutdown().await;
        return;
    }
    assert_eq!(
        session.list("GIT~1", None).await.outcome,
        Outcome::OutsideWorkspace
    );
    assert_eq!(
        session.content("GIT~1/config").await,
        Content::RestrictedPath
    );
    assert_eq!(
        session.content("git~1/CONFIG").await,
        Content::RestrictedPath
    );
    session.engine.shutdown().await;
}

#[tokio::test]
async fn git_worktree_merges_only_absent_direct_deletions_and_classifies_ignore_rules() {
    let (_temp, repo, control) = sandbox();
    git(&repo, &["init", "-q"]);
    fs::create_dir(repo.join("nested")).unwrap();
    for path in ["deleted", "recreated", "nested/lost", "nested/keep"] {
        fs::write(repo.join(path), "before\n").unwrap();
    }
    fs::write(repo.join(".gitignore"), "*.tmp\nignored-dir/\n").unwrap();
    git(&repo, &["add", "."]);
    git(&repo, &["commit", "-qm", "baseline"]);
    let rules = control.join("outside-excludes");
    fs::write(&rules, "external-rule\n").unwrap();
    git(
        &repo,
        &["config", "core.excludesFile", rules.to_str().unwrap()],
    );
    fs::write(repo.join(".git/info/exclude"), "local-rule\n").unwrap();
    for name in ["external-rule", "local-rule"] {
        fs::write(repo.join(name), "").unwrap();
    }
    let main = Session::new(&repo, &control, false);
    let page = main.list("", None).await;
    let ignore = |name| {
        page.entries
            .iter()
            .find(|row| row.name == name)
            .unwrap()
            .ignored
    };
    assert_eq!(ignore("external-rule"), Ignore::NotIgnored);
    assert_eq!(ignore("local-rule"), Ignore::Ignored);
    main.engine.shutdown().await;
    let root = repo.with_file_name("linked workspace");
    git(
        &repo,
        &["worktree", "add", "--detach", root.to_str().unwrap()],
    );
    let session = Session::new(&root, &control, false);
    git(&root, &["rm", "recreated"]);
    fs::write(root.join("recreated"), "new file").unwrap();
    fs::remove_file(root.join("deleted")).unwrap();
    fs::remove_file(root.join("nested/lost")).unwrap();
    fs::write(root.join("name with space.tmp"), "ignored").unwrap();
    // A colon cannot be part of a Windows file name.
    #[cfg(unix)]
    fs::write(root.join(":(exclude)literal.tmp"), "ignored").unwrap();
    fs::create_dir(root.join("ignored-dir")).unwrap();
    let page = session.list("", None).await;
    assert_eq!(page.outcome, Outcome::Ready);
    let find = |name| page.entries.iter().find(|row| row.name == name).unwrap();
    assert_eq!(find("deleted").kind, Kind::Deleted);
    assert_eq!(find("recreated").kind, Kind::File);
    assert_eq!(find("name with space.tmp").ignored, Ignore::Ignored);
    assert_eq!(find("ignored-dir").ignored, Ignore::Ignored);
    #[cfg(unix)]
    assert_eq!(find(":(exclude)literal.tmp").ignored, Ignore::Ignored);
    assert_eq!(find(".gitignore").ignored, Ignore::NotIgnored);
    assert!(
        page.entries
            .iter()
            .all(|row| row.name != ".git" && row.name != "lost")
    );
    let nested = session.list("nested", None).await;
    assert_eq!(
        nested
            .entries
            .iter()
            .find(|row| row.name == "lost")
            .unwrap()
            .kind,
        Kind::Deleted
    );
    git(&root, &["rm", "nested/keep"]);
    assert!(!root.join("nested").exists());
    assert!(
        session
            .list("", None)
            .await
            .entries
            .iter()
            .all(|row| row.name != "nested")
    );
    session.engine.shutdown().await;
}

#[tokio::test]
async fn directory_pages_reject_changed_replaced_and_cross_session_workspaces() {
    let (_temp, root, control) = sandbox();
    let session = Session::new(&root, &control, false);
    fs::create_dir(root.join("dir")).unwrap();
    for index in 0..510 {
        fs::write(root.join(format!("item-{index:03}")), "").unwrap();
    }
    fs::write(root.join("Zulu"), "").unwrap();
    fs::write(root.join("alpha"), "").unwrap();
    let first = session.list("", None).await;
    assert_eq!(first.entries[0].name, "dir");
    assert_eq!(first.entries[1].name, "alpha");
    assert_eq!(first.entries.len(), 250);
    assert_eq!(first.total_known, Some(513));
    let other_id = session
        .engine
        .dispatch(Command::StartSession {
            command_id: "another".into(),
            text: "Other session".into(),
            expected_draft_revision: None,
        })
        .session_id
        .unwrap();
    assert_eq!(
        session
            .engine
            .read_workspace_directory(ListWorkspaceDirectoryRequest {
                session_id: other_id.clone(),
                path: "".into(),
                cursor: first.next_cursor.clone(),
            })
            .await
            .outcome,
        Outcome::StaleCursor
    );
    let second = session.list("", first.next_cursor.clone()).await;
    assert_eq!(
        session.list("", first.next_cursor).await.entries,
        second.entries
    );
    assert_eq!(second.revision, first.revision);
    assert_eq!(second.entries.len(), 250);
    let third = session.list("", second.next_cursor.clone()).await;
    assert_eq!(third.entries.len(), 13);
    assert!(third.next_cursor.is_none());
    fs::write(root.join("new"), "").unwrap();
    assert_eq!(
        session.list("", second.next_cursor).await.outcome,
        Outcome::StaleCursor
    );
    let old = root.with_file_name("old");
    #[cfg(windows)]
    for (id, text) in [
        (&session.id, "Read workspace"),
        (&other_id, "Other session"),
    ] {
        finish_turn(&session.engine, id, text, &control).await;
    }
    fs::rename(&root, &old).unwrap();
    assert_eq!(
        session.list("", None).await.outcome,
        Outcome::WorkspaceUnavailable
    );
    folder_link(&old, &root);
    assert_eq!(
        session.content("item-000").await,
        Content::WorkspaceUnavailable
    );
    remove_folder_link(&root);
    fs::create_dir(&root).unwrap();
    assert_eq!(
        session.list("", None).await.outcome,
        Outcome::WorkspaceUnavailable
    );
    fs::remove_dir(&root).unwrap();
    fs::rename(old, &root).unwrap();
    assert_eq!(session.list("", None).await.outcome, Outcome::Ready);
    session.engine.shutdown().await;
}

#[tokio::test]
async fn a_new_session_reads_a_rebuilt_folder_while_the_old_session_refuses_it() {
    let (_temp, root, control) = sandbox();
    let first = Session::new(&root, &control, false);
    fs::write(root.join("before"), "").unwrap();
    assert_eq!(first.list("", None).await.outcome, Outcome::Ready);

    #[cfg(windows)]
    finish_turn(&first.engine, &first.id, "Read workspace", &control).await;
    fs::rename(&root, root.with_file_name("removed")).unwrap();
    fs::create_dir(&root).unwrap();
    fs::write(root.join("after"), "after\n").unwrap();
    let rebuilt = Session {
        engine: first.engine.clone(),
        id: first
            .engine
            .dispatch(Command::StartSession {
                command_id: "rebuilt".into(),
                text: "Rebuilt folder".into(),
                expected_draft_revision: None,
            })
            .session_id
            .unwrap(),
        root: root.clone(),
    };
    let page = rebuilt.list("", None).await;
    assert_eq!(page.outcome, Outcome::Ready);
    assert_eq!(page.entries[0].name, "after");
    assert!(matches!(
        rebuilt.content("after").await,
        Content::TextComplete { .. }
    ));
    assert_eq!(
        first.list("", None).await.outcome,
        Outcome::WorkspaceUnavailable
    );
    assert_eq!(first.content("after").await, Content::WorkspaceUnavailable);
    first.engine.shutdown().await;
}

#[tokio::test]
async fn complete_text_preserves_utf8_line_boundaries_and_revision() {
    let (_temp, root, control) = sandbox();
    let session = Session::new(&root, &control, false);
    for (path, bytes, content) in [
        (
            "utf16",
            b"\xff\xfea\0".as_slice(),
            Content::UnsupportedEncoding,
        ),
        ("invalid", b"abc\xff", Content::UnsupportedEncoding),
        // Not "nul", which names a device on Windows.
        ("nul-byte", b"abc\0", Content::Binary),
        ("magic", b"%PDF-1.7", Content::Binary),
    ] {
        fs::write(root.join(path), bytes).unwrap();
        assert_eq!(session.content(path).await, content);
    }
    let body = format!("{}\r\nΩ\rthree\nfour", "a".repeat(65_535));
    fs::write(root.join("text"), format!("\u{feff}{body}")).unwrap();
    let first = session.file("text", None, None, None).await;
    let Content::TextComplete {
        text,
        start_byte: 3,
        end_byte: 65_538,
        start_line: 1,
        end_line: 1,
        total_lines: Some(4),
        eof: false,
        next_cursor: Some(cursor),
        ..
    } = first.content
    else {
        panic!("unexpected first piece")
    };
    assert_eq!(text.len(), 65_535);
    let second = session.file("text", None, None, Some(cursor.clone())).await;
    assert_eq!(first.revision, second.revision);
    assert!(
        matches!(second.content, Content::TextComplete { text, start_line: 1, end_line: 4, eof: true, next_cursor: None, .. } if text == "\r\nΩ\rthree\nfour")
    );
    assert!(
        matches!(session.file("text", Some(2), Some(3), None).await.content,
        Content::TextComplete { text, start_line: 2, end_line: 3, eof: false, next_cursor: None, .. } if text == "Ω\rthree\n")
    );
    assert!(
        matches!(session.file("text", Some(50), Some(70), None).await.content,
        Content::TextComplete { text, start_line: 4, end_line: 4, eof: true, clamped_line: Some(4), .. } if text == "four")
    );
    assert_eq!(
        session
            .file("text", Some(2), None, Some(cursor.clone()))
            .await
            .content,
        Content::StaleCursor
    );
    fs::write(root.join("text"), "edited").unwrap();
    assert_eq!(
        session.file("text", None, None, Some(cursor)).await.content,
        Content::StaleCursor
    );
    fs::write(root.join("trailing"), "one\n").unwrap();
    assert!(matches!(
        session
            .file("trailing", Some(1), Some(1), None)
            .await
            .content,
        Content::TextComplete {
            start_line: 1,
            end_line: 1,
            total_lines: Some(2),
            ..
        }
    ));
    let unicode = format!("{}💡z", "a".repeat(65_535));
    fs::write(root.join("unicode"), unicode).unwrap();
    assert!(
        matches!(session.content("unicode").await, Content::TextComplete { text, next_cursor: Some(_), .. } if text.len() == 65_535)
    );
    session.engine.shutdown().await;
}

#[tokio::test]
async fn limited_windows_report_exact_coverage_and_scan_exhaustion() {
    let (_temp, root, control) = sandbox();
    let session = Session::new(&root, &control, false);
    for ending in ["\n", "\r\n", "\r"] {
        fs::write(root.join("ends"), format!("x{ending}").repeat(20_000)).unwrap();
        let content = session.file("ends", Some(19_800), None, None).await.content;
        assert!(
            matches!(
                content,
                Content::TextWindow {
                    start_line: 19_600,
                    end_line: 20_000,
                    eof: false,
                    ..
                }
            ),
            "{ending:?}: {content:?}"
        );
    }
    let numbered = (1..=21_000)
        .map(|line| format!("{line}\r\n"))
        .collect::<String>();
    fs::write(root.join("dense"), &numbered).unwrap();
    assert!(
        matches!(session.file("dense", Some(900), None, None).await.content,
        Content::TextWindow { text, start_line: 700, end_line: 1100, limit_reason: Limit::LineLimit, eof: false, .. }
        if text.starts_with("700\r\n") && text.ends_with("1100\r\n"))
    );
    assert!(matches!(
        session
            .file("dense", Some(30_000), None, None)
            .await
            .content,
        Content::TextWindow {
            start_line: 20_801,
            end_line: 21_001,
            limit_reason: Limit::LineLimit,
            clamped_line: Some(21_001),
            eof: true,
            ..
        }
    ));
    assert!(matches!(
        session
            .file("dense", Some(900), Some(1300), None)
            .await
            .content,
        Content::TextWindow {
            start_line: 900,
            end_line: 1300,
            ..
        }
    ));
    // A CRLF straddles the reader's buffer boundary, followed by lone CR and LF.
    let mut file = fs::File::create(root.join("large")).unwrap();
    file.write_all(&vec![b'a'; 32_767]).unwrap();
    file.write_all("\r\nβ\rthird\nfourth\r".as_bytes()).unwrap();
    file.write_all(&vec![b'z'; 2 * 1024 * 1024]).unwrap();
    assert!(
        matches!(session.file("large", Some(3), None, None).await.content,
        Content::TextWindow { text, start_line: 1, end_line: 5, limit_reason: Limit::SizeLimit, partial_line: true, .. }
        if text.contains("\r\nβ\rthird\nfourth\r") && text.len() <= 256 * 1024)
    );
    assert!(matches!(
        session.file("large", Some(50), None, None).await.content,
        Content::TextWindow {
            end_line: 5,
            clamped_line: Some(5),
            partial_line: true,
            ..
        }
    ));
    // A deep requested line after a 64 MiB line is unknown even though the file has more bytes.
    let mut deep = fs::File::create(root.join("deep")).unwrap();
    let block = vec![b'x'; 1024 * 1024];
    for _ in 0..64 {
        deep.write_all(&block).unwrap();
    }
    deep.write_all(b"\nnot scanned").unwrap();
    let deep_read = session.file("deep", Some(2), None, None).await.content;
    assert!(
        matches!(
            deep_read,
            Content::TextWindow {
                beyond_scan_limit: true,
                eof: false,
                clamped_line: None,
                ..
            }
        ),
        "{deep_read:?}"
    );
    session.engine.shutdown().await;
}

#[tokio::test]
async fn image_refresh_compares_bytes_and_rechecks_changed_or_missing_files() {
    let (_temp, root, control) = sandbox();
    let session = Session::new(&root, &control, false);
    let path = root.join("test.png");
    let mut png = Cursor::new(Vec::new());
    DynamicImage::new_rgb8(3, 2)
        .write_to(&mut png, ImageFormat::Png)
        .unwrap();
    let mut bytes = png.into_inner();
    fs::write(&path, &bytes).unwrap();
    let Content::Image { source_sha256, .. } = session.content("test.png").await else {
        panic!("initial preview was not verified");
    };
    let request = ReadWorkspaceFileRequest {
        session_id: session.id.clone(),
        path: "test.png".into(),
        line: None,
        end_line: None,
        cursor: None,
        table_source: None,
        known_image_sha256: Some(source_sha256.clone()),
    };
    let cached = session.engine.read_workspace_file(request.clone()).await;
    assert_eq!(cached.content, Content::ImageUnchanged { source_sha256 });
    bytes[0] = 0;
    fs::write(&path, &bytes).unwrap();
    assert!(matches!(
        session
            .engine
            .read_workspace_file(request.clone())
            .await
            .content,
        Content::UnsupportedImage {
            reason: ImageFailure::DecodeFailed
        }
    ));
    fs::remove_file(path).unwrap();
    assert_eq!(
        session.engine.read_workspace_file(request).await.content,
        Content::Missing
    );
    session.engine.shutdown().await;
}

#[tokio::test]
async fn image_decoders_verify_formats_and_never_return_unsupported_bytes() {
    let (_temp, root, control) = sandbox();
    let session = Session::new(&root, &control, false);
    for (name, format) in [
        ("one", ImageFormat::Png),
        ("two", ImageFormat::Jpeg),
        ("three", ImageFormat::Gif),
        ("four", ImageFormat::WebP),
    ] {
        let image = DynamicImage::new_rgb8(3, 2);
        let mut bytes = Cursor::new(Vec::new());
        image.write_to(&mut bytes, format).unwrap();
        fs::write(root.join(name), bytes.into_inner()).unwrap();
        assert!(
            matches!(session.content(name).await, Content::Image { width: 3, height: 2, animated: false, mime_type, data_base64, .. }
            if mime_type == format.to_mime_type() && !data_base64.is_empty()),
            "{format:?}"
        );
    }
    let gif = fs::File::create(root.join("animated.gif")).unwrap();
    let mut encoder = image::codecs::gif::GifEncoder::new(gif);
    let frame = image::Frame::new(image::RgbaImage::new(4, 3));
    encoder.encode_frames([frame.clone(), frame]).unwrap();
    drop(encoder);
    assert!(
        matches!(session.content("animated.gif").await, Content::Image { width: 4, height: 3, animated: true, mime_type, .. } if mime_type == "image/png")
    );
    fs::write(root.join("bad.png"), b"\x89PNG\r\n\x1a\ntruncated").unwrap();
    fs::write(root.join("drawing.svg"), "<svg/>").unwrap();
    fs::File::create(root.join("too-big.webp"))
        .unwrap()
        .set_len(8 * 1024 * 1024 + 1)
        .unwrap();
    // A PNG with a valid CRC and a 4001 × 4000 IHDR. The pixel budget must
    // reject it before attempting to inflate the small placeholder body.
    let pixels = base64::engine::general_purpose::STANDARD
        .decode("iVBORw0KGgoAAAANSUhEUgAAD6EAAA+gCAIAAACO3x9rAAAADElEQVR4nGNgYGAAAAAEAAH2FzhVAAAAAElFTkSuQmCC")
        .unwrap();
    fs::write(root.join("pixels.png"), pixels).unwrap();
    for (name, reason) in [
        ("bad.png", ImageFailure::DecodeFailed),
        ("drawing.svg", ImageFailure::Svg),
        ("too-big.webp", ImageFailure::EncodedLimit),
        ("pixels.png", ImageFailure::PixelLimit),
    ] {
        assert_eq!(
            session.content(name).await,
            Content::UnsupportedImage { reason }
        );
    }
    session.engine.shutdown().await;
}

#[tokio::test]
async fn a_large_directory_never_returns_a_partially_sorted_page() {
    let (_temp, root, control) = sandbox();
    let session = Session::new(&root, &control, false);
    let folder = root.join("wide");
    fs::create_dir(&folder).unwrap();
    for index in 0..100_001 {
        fs::File::create(folder.join(index.to_string())).unwrap();
    }
    let page = session.list("wide", None).await;
    assert_eq!(page.outcome, Outcome::FolderLimit);
    assert!(page.entries.is_empty() && page.next_cursor.is_none() && page.total_known.is_none());
    session.engine.shutdown().await;
}

#[tokio::test]
async fn saved_workspace_binding_and_file_cursor_are_fresh_after_restart() {
    let (_temp, root, control) = sandbox();
    let session = Session::new(&root, &control, true);
    fs::write(session.root.join("big"), "a".repeat(80_000)).unwrap();
    let first = session.file("big", None, None, None).await;
    let Content::TextComplete {
        next_cursor: Some(cursor),
        ..
    } = first.content
    else {
        panic!("expected a continuation");
    };
    session.engine.shutdown().await;
    let Session { engine, id, root } = session;
    drop(engine);
    let mut peer = ProcessProvider::new(PathBuf::from(
        std::env::var_os("BYTEBITE_CODE_FAKE_PROVIDER").unwrap(),
    ));
    peer.scenario = "queue".into();
    peer.control_dir = Some(control.clone());
    let engine = Engine::open_with_managed_workspaces(
        PathBuf::new(),
        ProviderRegistry::new("default", Arc::new(peer)).unwrap(),
        control.join("store"),
    );
    let restarted = Session { engine, id, root };
    let old_cursor = restarted.file("big", None, None, Some(cursor)).await;
    assert_eq!(old_cursor.content, Content::StaleCursor);
    assert_ne!(first.workspace_binding, old_cursor.workspace_binding);
    assert!(matches!(
        restarted.content("big").await,
        Content::TextComplete { .. }
    ));
    let not_found = restarted
        .engine
        .read_workspace_directory(ListWorkspaceDirectoryRequest {
            session_id: "absent".into(),
            path: "".into(),
            cursor: None,
        })
        .await;
    assert_eq!(not_found.outcome, Outcome::SessionUnavailable);
    assert_eq!(not_found.workspace_binding, None);
    restarted.engine.shutdown().await;
}

// A file symbolic link needs a privilege on Windows and a FIFO does not
// exist there; a junction cannot stand for a file.
#[cfg(unix)]
#[tokio::test]
async fn git_listing_does_not_open_a_symlinked_repository_config() {
    let (_temp, root, control) = sandbox();
    git(&root, &["init", "-q"]);
    let session = Session::new(&root, &control, false);
    let external = control.join("external-config");
    let fifo = CString::new(external.as_os_str().as_bytes()).unwrap();
    // SAFETY: the path is a live, NUL-terminated C string.
    assert_eq!(unsafe { libc::mkfifo(fifo.as_ptr(), 0o600) }, 0);
    let config = root.join(".git/config");
    fs::remove_file(&config).unwrap();
    symlink(external, config).unwrap();
    fs::write(root.join("file"), "").unwrap();
    let page = session.list("", None).await;
    assert_eq!(page.outcome, Outcome::Ready);
    assert_eq!(page.entries[0].ignored, Ignore::Unknown);
    session.engine.shutdown().await;
}

#[tokio::test]
async fn git_listing_rejects_foreign_and_redirected_linked_worktree_markers() {
    let (_temp, root, control) = sandbox();
    let foreign = control.join("foreign");
    fs::create_dir(&foreign).unwrap();
    git(&foreign, &["init", "-q"]);
    fs::write(foreign.join("foreign-file"), "tracked").unwrap();
    git(&foreign, &["add", "."]);
    git(&foreign, &["commit", "-qm", "foreign baseline"]);

    let linked = control.join("linked");
    git(
        &foreign,
        &["worktree", "add", "--detach", linked.to_str().unwrap()],
    );
    let foreign_marker = fs::read(linked.join(".git")).unwrap();
    fs::write(root.join(".git"), &foreign_marker).unwrap();
    fs::write(root.join("local-only"), "").unwrap();
    let spoofed = Session::new(&root, &control, false);
    let page = spoofed.list("", None).await;
    assert_eq!(page.outcome, Outcome::Ready);
    assert_eq!(page.entries.len(), 1);
    assert_eq!(page.entries[0].name, "local-only");
    assert_eq!(page.entries[0].ignored, Ignore::Unknown);
    spoofed.engine.shutdown().await;

    // A path containing a symlink followed by '..' must not be normalized
    // into the legitimate administration directory before validation.
    let nested = control.join("nested");
    fs::create_dir(&nested).unwrap();
    folder_link(&nested, &foreign.join("redirect"));
    fs::write(
        linked.join(".git"),
        format!(
            "gitdir: {}/redirect/../.git/worktrees/linked\n",
            foreign.display()
        ),
    )
    .unwrap();
    fs::remove_file(linked.join("foreign-file")).unwrap();
    fs::write(linked.join("local-only"), "").unwrap();
    let redirected = Session::new(&linked, &control, false);
    let page = redirected.list("", None).await;
    assert_eq!(page.outcome, Outcome::Ready);
    assert_eq!(page.entries.len(), 1);
    assert_eq!(page.entries[0].name, "local-only");
    assert_eq!(page.entries[0].ignored, Ignore::Unknown);
    redirected.engine.shutdown().await;
}

// A file symbolic link needs a privilege on Windows; a junction cannot stand
// for a file.
#[cfg(unix)]
#[tokio::test]
async fn git_listing_does_not_read_a_symlinked_index() {
    let (_temp, root, control) = sandbox();
    git(&root, &["init", "-q"]);
    fs::write(root.join("kept"), "kept").unwrap();
    git(&root, &["add", "."]);
    git(&root, &["commit", "-qm", "workspace baseline"]);
    let foreign = control.join("foreign");
    fs::create_dir(&foreign).unwrap();
    git(&foreign, &["init", "-q"]);
    fs::write(foreign.join("foreign-name"), "tracked").unwrap();
    git(&foreign, &["add", "."]);
    git(&foreign, &["commit", "-qm", "foreign baseline"]);
    let session = Session::new(&root, &control, false);
    let index = root.join(".git/index");
    fs::remove_file(&index).unwrap();
    symlink(foreign.join(".git/index"), &index).unwrap();

    let page = session.list("", None).await;
    assert_eq!(page.outcome, Outcome::Ready);
    let names: Vec<_> = page
        .entries
        .iter()
        .map(|entry| entry.name.as_str())
        .collect();
    assert_eq!(names, ["kept"]);
    assert!(page.entries.iter().all(|entry| entry.kind != Kind::Deleted));
    session.engine.shutdown().await;
}

#[tokio::test]
async fn workspace_mentions_use_only_the_saved_target_and_never_follow_links() {
    let (_temp, root, control) = sandbox();
    git(&root, &["init", "-q"]);
    fs::create_dir(root.join("docs")).unwrap();
    fs::write(root.join("docs/My [draft] #1.md"), "private contents").unwrap();
    fs::write(root.join("docs/hidden.tmp"), "ignored").unwrap();
    fs::write(root.join(".gitignore"), "*.tmp\nbuild/\n").unwrap();
    fs::create_dir(root.join("build")).unwrap();
    fs::write(root.join("build/generated"), "ignored").unwrap();
    fs::write(control.join("secret"), "outside").unwrap();
    folder_link(&control, &root.join("linked"));
    let session = Session::new(&root, &control, false);
    let owner = Some(session.id.clone());
    assert!(
        session
            .engine
            .read_workspace_mentions(owner.clone(), control.to_string_lossy().into_owned())
            .await
            .is_none()
    );
    let paths = session
        .engine
        .read_workspace_mentions(owner, session.root.to_string_lossy().into_owned())
        .await
        .unwrap();
    assert!(!paths.partial);
    assert_eq!(paths.folders, ["docs"]);
    assert_eq!(paths.files, [".gitignore", "docs/My [draft] #1.md"]);

    // The outer Git repository cannot classify ignored paths in an embedded one.
    let inner = root.join("nested");
    fs::create_dir(&inner).unwrap();
    git(&inner, &["init", "-q"]);
    fs::write(inner.join(".gitignore"), "private.env\n").unwrap();
    fs::write(inner.join("private.env"), "ignored").unwrap();
    let nested = session
        .engine
        .read_workspace_mentions(
            Some(session.id.clone()),
            session.root.to_string_lossy().into_owned(),
        )
        .await
        .unwrap();
    assert!(nested.partial);
    assert!(!nested.files.iter().any(|file| file.starts_with("nested/")));
    session.engine.shutdown().await;
}

#[tokio::test]
async fn structured_previews_are_bounded_and_reject_mixed_revisions() {
    use bytebite_code_contracts::WorkspacePreviewFormat as Format;
    let (_temp, root, control) = sandbox();
    let session = Session::new(&root, &control, false);
    fs::write(root.join("clip.mp4"), vec![0; 2 * 1024 * 1024]).unwrap();
    let clip = session.file("clip.mp4", None, None, None).await;
    assert_eq!(
        clip.content,
        Content::Preview {
            format: Format::Video
        }
    );
    let piece = || {
        session.engine.read_workspace_file_range(
            session.id.clone(),
            "clip.mp4".into(),
            4,
            usize::MAX,
            clip.revision.clone(),
        )
    };
    assert_eq!(piece().await.unwrap().0.len(), 1024 * 1024);
    fs::write(root.join("clip.mp4"), "changed").unwrap();
    assert_eq!(piece().await, Err(Content::StaleCursor));
    fs::write(root.join("book.pdf"), "%PDF-1.6").unwrap();
    assert_eq!(
        session.content("book.pdf").await,
        Content::Preview {
            format: Format::Pdf
        }
    );
    fs::write(root.join("values.csv"), "city,notes\nİzmir,\"a,b\"").unwrap();
    assert!(
        matches!(session.content("values.csv").await,Content::Table { rows, truncated:false } if rows[1] == ["İzmir","a,b"])
    );
    fs::write(root.join("points.tsv"), "x\ty\n".repeat(600)).unwrap();
    assert!(
        matches!(session.content("points.tsv").await,Content::Table { rows, truncated:true } if rows.len()==500)
    );
    fs::write(root.join("prices.csv"), "City;Price\nİzmir;1,50").unwrap();
    assert!(
        matches!(session.content("prices.csv").await,Content::Table {rows,..} if rows[1] == ["İzmir","1,50"])
    );
    assert!(matches!(
        session
            .file("prices.csv", Some(2), None, None)
            .await
            .content,
        Content::TextComplete { .. }
    ));
    let outside = control.join("outside.png");
    DynamicImage::new_rgb8(4, 4).save(&outside).unwrap();
    fs::write(root.join("shape.svg"), format!(r##"<svg xmlns="http://www.w3.org/2000/svg" width="8" height="8"><rect fill="red" width="8" height="8"/><image href="{}" width="8" height="8"/></svg>"##,outside.display())).unwrap();
    assert!(matches!(
        session.content("shape.svg").await,
        Content::UnsupportedImage {
            reason: ImageFailure::Svg
        }
    ));
    for element in [
        r##"<clipPath id="b"><rect width="2" height="2"/></clipPath><clipPath id="a"><rect width="4" height="4" clip-path="url(#b)"/></clipPath><rect width="8" height="8" clip-path="url(#a)"/>"##,
        r#"<pattern width="30000" height="30000"/>"#,
        r#"<rect width="8" height="8" style="filter:blur(5px)"/>"#,
    ] {
        fs::write(root.join("shape.svg"), format!(r#"<svg xmlns="http://www.w3.org/2000/svg" width="8" height="8"><rect width="8" height="8"/>{element}</svg>"#)).unwrap();
        assert!(matches!(
            session.content("shape.svg").await,
            Content::UnsupportedImage {
                reason: ImageFailure::Svg
            }
        ));
    }
    fs::write(root.join("shape.svg"), r#"<svg xmlns="http://www.w3.org/2000/svg" width="8" height="8"><rect fill="red" width="8" height="8"/></svg>"#).unwrap();
    let Content::Image { data_base64, .. } = session.content("shape.svg").await else {
        panic!("expected a raster preview")
    };
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(data_base64)
        .unwrap();
    assert_eq!(
        image::load_from_memory(&bytes)
            .unwrap()
            .to_rgb8()
            .get_pixel(2, 2)
            .0,
        [255, 0, 0]
    );
}
