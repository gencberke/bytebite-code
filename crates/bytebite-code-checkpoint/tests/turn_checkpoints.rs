//! Turn checkpoints against real Git on every platform. The fixtures keep
//! Git's line-ending conversion off, so a case means the same on each; the
//! cases of a checkout that converts them, and of what Windows has in place
//! of symbolic links, are at the end.
use bytebite_code_checkpoint::{
    GitRepository, TurnChangesKind, TurnChangesSummary, TurnCheckpoint, TurnCheckpointBudget,
    TurnCheckpointStore, TurnFile, compare_turn_checkpoints, compare_turn_checkpoints_with_budget,
};
#[cfg(unix)]
use std::os::unix::fs::PermissionsExt;
use std::{
    fs,
    path::{Path, PathBuf},
    process::Command,
    sync::{Mutex, MutexGuard},
    time::{Duration, Instant},
};

#[cfg(windows)]
#[path = "junction/mod.rs"]
mod junction;

static FIXTURES: Mutex<()> = Mutex::new(());

struct Fixture {
    store: TurnCheckpointStore,
    repository: GitRepository,
    root: PathBuf,
    state: PathBuf,
    _temp: tempfile::TempDir,
    _serial: MutexGuard<'static, ()>,
}

impl Fixture {
    fn new() -> Self {
        Self::converting(false)
    }

    /// A repository whose checkout converts line endings, as Git for
    /// Windows does by default, when `autocrlf` holds.
    fn converting(autocrlf: bool) -> Self {
        let serial = FIXTURES.lock().unwrap_or_else(|error| error.into_inner());
        let temp = tempfile::tempdir().unwrap();
        let root = bytebite_code_contracts::path_spelling::canonical(temp.path())
            .unwrap()
            .join("working tree");
        let state = temp.path().join(STATE);
        fs::create_dir(&root).unwrap();
        git(&root, &["init", "--quiet", "--initial-branch=main"]);
        git(
            &root,
            &[
                "config",
                "core.autocrlf",
                if autocrlf { "true" } else { "false" },
            ],
        );
        let repository = GitRepository::discover_for_turn(&root, &TurnCheckpointBudget::default())
            .unwrap()
            .unwrap();
        let store = TurnCheckpointStore::open(&state).unwrap();
        Self {
            root,
            state,
            store,
            repository,
            _temp: temp,
            _serial: serial,
        }
    }

    /// A link at `link`, from the working tree, to the folder `target`: a
    /// symbolic link on Unix, a junction on Windows. Removed when dropped.
    fn link(&self, target: &Path, link: impl AsRef<Path>) -> Link {
        let link = self.root.join(link);
        #[cfg(unix)]
        std::os::unix::fs::symlink(target, &link).unwrap();
        #[cfg(windows)]
        junction::create(target, &link);
        Link(link)
    }

    fn put(&self, path: &str, bytes: impl AsRef<[u8]>) {
        fs::write(self.root.join(path), bytes).unwrap();
    }

    fn git(&self, args: &[&str]) -> String {
        git(&self.root, args)
    }

    fn commit(&self, name: &str, date: &str) {
        self.git(&["add", "-A"]);
        run_git(&self.root, &["commit", "-qm", name], Some(date));
    }

    fn snapshot(&self) -> TurnCheckpoint {
        self.store
            .capture(&self.repository, &TurnCheckpointBudget::default())
            .unwrap()
    }

    fn compare(&self, before: &TurnCheckpoint, after: &TurnCheckpoint) -> TurnChangesSummary {
        compare_turn_checkpoints(&self.repository, before, after).unwrap()
    }

    fn summary(&self, before: &TurnCheckpoint) -> TurnChangesSummary {
        self.compare(before, &self.snapshot())
    }

    fn attempts(&self) -> usize {
        fs::read_dir(self.state.join("turn-checkpoints"))
            .unwrap()
            .filter(|entry| {
                entry
                    .as_ref()
                    .unwrap()
                    .file_name()
                    .as_encoded_bytes()
                    .starts_with(b"attempt-")
            })
            .count()
    }

    fn user_state(&self, paths: &[&str]) -> (Vec<u8>, Vec<u8>, String, Vec<Vec<u8>>) {
        (
            fs::read(self.root.join(".git/index")).unwrap(),
            fs::read(self.root.join(".git/HEAD")).unwrap(),
            self.git(&["for-each-ref", "--format=%(refname) %(objectname)"]),
            paths
                .iter()
                .map(|path| fs::read(self.root.join(path)).unwrap())
                .collect(),
        )
    }
}

/// A link a test made, removed before the folders around it.
struct Link(PathBuf);

impl Drop for Link {
    fn drop(&mut self) {
        #[cfg(unix)]
        let _ = fs::remove_file(&self.0);
        #[cfg(windows)]
        let _ = fs::remove_dir(&self.0);
    }
}

fn git(root: &Path, args: &[&str]) -> String {
    run_git(root, args, None)
}

fn run_git(root: &Path, args: &[&str], date: Option<&str>) -> String {
    let mut command = Command::new("git");
    command
        .current_dir(root)
        .args([
            "-c",
            "user.name=Turn Test",
            "-c",
            "user.email=turn@example.invalid",
            "-c",
            "commit.gpgSign=false",
            "-c",
            "core.longpaths=true",
        ])
        .args(args);
    if let Some(date) = date {
        command
            .env("GIT_AUTHOR_DATE", date)
            .env("GIT_COMMITTER_DATE", date);
    }
    let output = command.output().unwrap();
    assert!(
        output.status.success(),
        "{args:?}: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8(output.stdout).unwrap()
}

/// The app state folder; a Windows name cannot hold a colon.
#[cfg(unix)]
const STATE: &str = "state: temporary";
#[cfg(windows)]
const STATE: &str = "state; temporary";
/// A name Git must quote; Windows names cannot hold a tab, newline or `"`.
#[cfg(unix)]
const LITERAL: &str = "café \t with \"quotes\"\n";
#[cfg(windows)]
const LITERAL: &str = "café ; with 'quotes' #";

const OLD: &str = "2001-01-01T12:00:00Z";
const RECENT: &str = "2090-01-01T12:00:00Z";

fn summary(
    files: u32,
    additions: u64,
    deletions: u64,
    kind: TurnChangesKind,
    path: Option<&str>,
) -> TurnChangesSummary {
    TurnChangesSummary {
        file_count: files,
        additions,
        deletions,
        kind: Some(kind),
        single_path: path.map(str::to_owned),
        files: Vec::new(),
    }
}

#[test]
fn dirty_baseline_excludes_preexisting_edits_and_counts_only_net_change() {
    let f = Fixture::new();
    f.put("tracked", "original\n");
    f.commit("initial", OLD);
    f.put("tracked", "before turn\n");
    let before = f.snapshot();
    let state = f.user_state(&["tracked"]);
    assert_eq!(f.summary(&before), TurnChangesSummary::default());
    assert_eq!(f.user_state(&["tracked"]), state);

    f.put("tracked", "before turn\n  \n");
    assert_eq!(
        f.summary(&before),
        summary(1, 1, 0, TurnChangesKind::Edited, Some("tracked"))
    );
    f.put("tracked", "before turn\n");
    assert_eq!(f.summary(&before), TurnChangesSummary::default());
}

#[test]
fn files_to_look_at_are_named_apart_from_the_other_changes() {
    let f = Fixture::new();
    fs::create_dir(f.root.join("out")).unwrap();
    f.put("out/chart.png", b"\0old");
    f.put("gone.pdf", b"\0gone");
    f.put("code.rs", "one\n");
    f.commit("initial", OLD);
    let before = f.snapshot();
    f.put("out/chart.png", b"\0newer");
    f.put("out/The [final] deck.PPTX", b"\0deck bytes");
    let file = |path: &str, size| TurnFile {
        path: path.into(),
        size,
    };
    let files = vec![
        file("out/The [final] deck.PPTX", 11),
        file("out/chart.png", 6),
    ];
    let only_files = TurnChangesSummary {
        files: files.clone(),
        ..Default::default()
    };
    assert_eq!(f.summary(&before), only_files);

    f.put("code.rs", "one\ntwo\n");
    let mut expected = summary(1, 1, 0, TurnChangesKind::Edited, Some("code.rs"));
    expected.files = files.clone();
    assert_eq!(f.summary(&before), expected);

    // A deleted document has nothing to open, so it stays an ordinary change.
    fs::remove_file(f.root.join("gone.pdf")).unwrap();
    let mut expected = summary(2, 1, 0, TurnChangesKind::Edited, None);
    expected.files = files;
    assert_eq!(f.summary(&before), expected);
}

#[test]
fn files_beyond_the_saved_bound_count_as_ordinary_changes() {
    let f = Fixture::new();
    let before = f.snapshot();
    for index in 0..30 {
        f.put(&format!("{index:02}.png"), b"\0");
    }
    let found = f.summary(&before);
    assert_eq!((found.files.len(), found.file_count), (24, 6));
}

#[test]
fn unborn_endpoints_and_first_commit_preserve_untracked_and_literal_paths() {
    let f = Fixture::new();
    fs::write(f.root.join(".git/info/exclude"), "ignored*\n").unwrap();
    let before = f.snapshot();
    assert_eq!(before.head_oid(), None);
    f.put("ignored-large", "ignored\n");
    let path = LITERAL;
    f.put(path, "first\nsecond\n");
    let expected = summary(1, 2, 0, TurnChangesKind::Added, Some(path));
    assert_eq!(f.summary(&before), expected);
    f.commit("first commit", OLD);
    let after = f.snapshot();
    assert!(after.head_oid().is_some());
    assert_eq!(f.compare(&before, &after), expected);
    fs::remove_file(f.root.join(path)).unwrap();
    assert_eq!(
        f.summary(&after),
        summary(1, 0, 2, TurnChangesKind::Deleted, Some(path))
    );
}

#[test]
fn staging_content_does_not_change_the_worktree_measurement() {
    let f = Fixture::new();
    f.put("tracked", "base\n");
    f.commit("initial", OLD);
    f.put("tracked", "dirty\n");
    let before = f.snapshot();
    f.git(&["add", "tracked"]);
    let state = f.user_state(&["tracked"]);
    assert_eq!(f.summary(&before), TurnChangesSummary::default());
    assert_eq!(f.user_state(&["tracked"]), state);
    assert_eq!(f.attempts(), 1);
    drop(before);
    assert_eq!(f.attempts(), 0);
}

#[test]
fn capture_includes_empty_intent_to_add_files() {
    let f = Fixture::new();
    let before = f.snapshot();
    f.put("pending", b"");
    f.git(&["add", "--intent-to-add", "pending"]);
    let state = f.user_state(&["pending"]);
    assert_eq!(
        f.summary(&before),
        summary(1, 0, 0, TurnChangesKind::Added, Some("pending"))
    );
    assert_eq!(f.user_state(&["pending"]), state);
}

#[test]
fn git_clean_contents_can_still_have_a_raw_worktree_change() {
    let f = Fixture::new();
    f.git(&["config", "core.autocrlf", "false"]);
    f.put(".gitattributes", "tracked text eol=crlf\n");
    f.put("tracked", b"content\r\n");
    f.commit("normalize content", OLD);
    let before = f.snapshot();

    f.put("tracked", b"content\n");
    f.git(&["update-index", "--assume-unchanged", "tracked"]);
    assert!(f.git(&["diff-files", "--name-only"]).is_empty());
    let state = f.user_state(&["tracked"]);
    assert_eq!(
        f.summary(&before),
        summary(1, 1, 1, TurnChangesKind::Edited, Some("tracked"))
    );
    assert_eq!(f.user_state(&["tracked"]), state);
}

#[test]
fn case_only_rename_replaces_the_index_spelling() {
    let f = Fixture::new();
    f.put("tracked", "content\n");
    f.commit("initial", OLD);
    let before = f.snapshot();

    fs::rename(f.root.join("tracked"), f.root.join("TRaCked")).unwrap();
    let state = f.user_state(&["TRaCked"]);
    assert_eq!(
        f.summary(&before),
        summary(2, 1, 1, TurnChangesKind::Edited, None)
    );
    assert_eq!(f.user_state(&["TRaCked"]), state);
}

#[test]
fn replacing_a_tracked_parent_with_a_symlink_removes_its_children() {
    let f = Fixture::new();
    fs::create_dir(f.root.join("folder")).unwrap();
    f.put("folder/tracked", "inside\n");
    f.commit("initial", OLD);
    let before = f.snapshot();

    let outside = f.root.parent().unwrap().join("outside");
    fs::create_dir(&outside).unwrap();
    fs::write(outside.join("tracked"), "outside\nsecret\n").unwrap();
    fs::remove_dir_all(f.root.join("folder")).unwrap();
    let link = f.link(&outside, "folder");
    assert_eq!(
        f.summary(&before),
        summary(2, 1, 1, TurnChangesKind::Edited, None)
    );
    drop(link);
}

#[test]
fn many_clean_tracked_paths_leave_room_for_changes() {
    let f = Fixture::new();
    fs::create_dir_all(f.root.join("deep/tree")).unwrap();
    for index in 0..4200 {
        f.put(&format!("deep/tree/file-{index}"), "original\n");
    }
    f.commit("large index", OLD);
    let before = f.snapshot();

    f.put("deep/tree/file-900", "staged\n");
    f.git(&["add", "deep/tree/file-900"]);
    f.put("deep/tree/file-900", "working\ntree\n");
    assert_eq!(
        f.summary(&before),
        summary(1, 2, 1, TurnChangesKind::Edited, Some("deep/tree/file-900"))
    );
}

/// Unix only: an executable bit and a symbolic link to a file, neither of
/// which a Windows checkout records (links there are junctions to folders,
/// covered at the end).
#[cfg(unix)]
#[test]
fn binaries_modes_symlinks_and_renames_use_git_tree_semantics() {
    let f = Fixture::new();
    f.put("binary", b"one\0two");
    f.put("script", "echo hello\n");
    f.put("rename", "old name\n");
    f.commit("initial", OLD);
    let original = f.snapshot();

    f.put("binary", b"three\0four");
    assert_eq!(
        f.summary(&original),
        summary(1, 0, 0, TurnChangesKind::Edited, Some("binary"))
    );
    f.put("binary", b"one\0two");
    fs::set_permissions(f.root.join("script"), fs::Permissions::from_mode(0o755)).unwrap();
    assert_eq!(
        f.summary(&original),
        summary(1, 0, 0, TurnChangesKind::Edited, Some("script"))
    );
    fs::set_permissions(f.root.join("script"), fs::Permissions::from_mode(0o644)).unwrap();

    let outside = f.root.parent().unwrap().join("outside");
    fs::write(&outside, "first\nsecond\nthird\n").unwrap();
    std::os::unix::fs::symlink(&outside, f.root.join("link")).unwrap();
    assert_eq!(
        f.summary(&original),
        summary(1, 1, 0, TurnChangesKind::Added, Some("link"))
    );
    let linked = f.snapshot();
    fs::write(&outside, "changed\n").unwrap();
    assert_eq!(f.summary(&linked), TurnChangesSummary::default());
    fs::remove_file(f.root.join("link")).unwrap();

    fs::rename(f.root.join("rename"), f.root.join("new-name")).unwrap();
    assert_eq!(
        f.summary(&original),
        summary(2, 1, 1, TurnChangesKind::Edited, None)
    );
    f.put("script", "changed\n");
    assert_eq!(
        f.summary(&original),
        summary(3, 2, 2, TurnChangesKind::Edited, None)
    );
}

#[test]
fn head_movement_suppresses_imports_and_keeps_local_dropped_and_dirty_paths() {
    let f = Fixture::new();
    f.put("shared", "initial\n");
    f.commit("initial", OLD);
    let base = f.git(&["rev-parse", "HEAD"]);
    f.git(&["checkout", "-qb", "import"]);
    f.put("imported", "clean import\n");
    f.put("shared", "imported version\n");
    f.commit("import", OLD);
    f.git(&["checkout", "-q", "main"]);
    let before = f.snapshot();
    f.git(&["merge", "--ff-only", "import"]);
    assert_eq!(f.summary(&before), TurnChangesSummary::default());
    f.put("shared", "dirty after import\nextra\n");
    assert_eq!(
        f.summary(&before),
        summary(1, 2, 1, TurnChangesKind::Edited, Some("shared"))
    );
    f.git(&["restore", "shared"]);

    f.put("local", "locally committed\n");
    f.commit("local", RECENT);
    let after = f.snapshot();
    assert_eq!(
        f.compare(&before, &after),
        summary(1, 1, 0, TurnChangesKind::Added, Some("local"))
    );
    f.git(&["reset", "--hard", base.trim()]);
    assert_eq!(
        f.summary(&after),
        summary(3, 1, 3, TurnChangesKind::Edited, None)
    );

    f.put("shared", "dirty before import\n");
    let dirty_before = f.snapshot();
    f.git(&["restore", "shared"]);
    f.git(&["merge", "--ff-only", "import"]);
    assert_eq!(
        f.summary(&dirty_before),
        summary(1, 1, 1, TurnChangesKind::Edited, Some("shared"))
    );
}

#[test]
fn a_commit_in_the_same_second_as_the_baseline_keeps_its_paths() {
    let f = Fixture::new();
    f.put("tracked", "initial\n");
    f.commit("initial", OLD);
    // Git records whole seconds. Use a baseline taken part way into a second
    // so a commit stamped with that same second precedes it by milliseconds.
    let before = loop {
        let before = f.snapshot();
        if !before.captured_at_ms().is_multiple_of(1000) {
            break before;
        }
    };
    let second = before.captured_at_ms() / 1000;
    f.put("local", "committed during the Turn\n");
    f.commit("local", &format!("{second} +0000"));
    let after = f.snapshot();
    assert_ne!(before.head_oid(), after.head_oid());
    assert_eq!(
        f.compare(&before, &after),
        summary(1, 1, 0, TurnChangesKind::Added, Some("local"))
    );
}

#[test]
fn replacing_a_tracked_file_with_a_directory_removes_the_file_and_adds_its_children() {
    let f = Fixture::new();
    f.put("config", "one\ntwo\n");
    f.commit("initial", OLD);
    let before = f.snapshot();

    fs::remove_file(f.root.join("config")).unwrap();
    fs::create_dir(f.root.join("config")).unwrap();
    f.put("config/settings.toml", "key = 1\n");
    let state = f.user_state(&["config/settings.toml"]);
    assert_eq!(
        f.summary(&before),
        summary(2, 1, 2, TurnChangesKind::Edited, None)
    );
    assert_eq!(f.user_state(&["config/settings.toml"]), state);
}

#[test]
fn recent_remerge_keeps_resolution_paths_and_ignores_clean_imports() {
    let f = Fixture::new();
    f.put("conflict", "base\n");
    f.commit("initial", OLD);
    f.git(&["checkout", "-qb", "import"]);
    f.put("conflict", "theirs\n");
    f.put("imported", "clean\n");
    f.commit("import", OLD);
    f.git(&["checkout", "-q", "main"]);
    f.put("conflict", "ours\n");
    f.commit("diverge", OLD);
    let before = f.snapshot();
    let merge = Command::new("git")
        .current_dir(&f.root)
        .args(["merge", "--no-commit", "import"])
        .output()
        .unwrap();
    assert!(!merge.status.success());
    f.put("conflict", "resolved\n");
    f.commit("resolve", RECENT);
    assert_eq!(
        f.summary(&before),
        summary(1, 1, 1, TurnChangesKind::Edited, Some("conflict"))
    );
}

#[test]
fn workspace_identity_rejects_unsupported_paths_and_distinguishes_linked_trees() {
    let f = Fixture::new();
    f.put("tracked", "initial\n");
    f.commit("initial", OLD);
    let alias = f.root.parent().unwrap().join("alias");
    let link = f.link(&f.root, &alias);
    let alias_repository = GitRepository::discover(&alias).unwrap().unwrap();
    assert_eq!(alias_repository.root(), f.repository.root());
    drop(link);

    let nested = f.root.join("nested");
    fs::create_dir(&nested).unwrap();
    let nested = GitRepository::discover(&nested).unwrap().unwrap();
    assert!(
        f.store
            .capture(&nested, &TurnCheckpointBudget::default())
            .is_err()
    );
    assert!(GitRepository::discover(&f.state).unwrap().is_none());

    let linked = f.root.parent().unwrap().join("linked");
    f.git(&["worktree", "add", "-qb", "linked", linked.to_str().unwrap()]);
    let linked = GitRepository::discover(&linked).unwrap().unwrap();
    assert_ne!(linked.root(), f.repository.root());
    let before = f.snapshot();
    let other = f
        .store
        .capture(&linked, &TurnCheckpointBudget::default())
        .unwrap();
    assert!(compare_turn_checkpoints(&f.repository, &before, &other).is_err());
}

#[test]
fn byte_limit_timeout_and_cancellation_clean_up_and_preserve_user_state() {
    let f = Fixture::new();
    f.put("tracked", "initial\n");
    f.commit("initial", OLD);
    let before = f.snapshot();
    let state = f.user_state(&["tracked"]);
    let large = f.root.join("oversized");
    fs::File::create(&large)
        .unwrap()
        .set_len(65 * 1024 * 1024)
        .unwrap();
    let result = f
        .store
        .capture(&f.repository, &TurnCheckpointBudget::default());
    assert!(result.unwrap_err().to_string().contains("byte limit"));
    assert_eq!(f.attempts(), 1);
    assert_eq!(f.user_state(&["tracked"]), state);
    assert_eq!(fs::metadata(&large).unwrap().len(), 65 * 1024 * 1024);
    fs::remove_file(&large).unwrap();

    for index in 0..256 {
        f.put(&format!("file-{index}"), "data\n");
    }
    let start = Instant::now();
    // A tmpfs checkout can complete this entire capture in under 65 ms.
    // Give it less than the cost of starting the required Git processes.
    let budget = TurnCheckpointBudget::new(start + Duration::from_millis(1));
    let result = f.store.capture(&f.repository, &budget);
    assert!(result.unwrap_err().to_string().contains("timed out"));
    assert!(start.elapsed() < Duration::from_secs(2));
    assert_eq!(f.attempts(), 1);
    assert_eq!(f.user_state(&["tracked"]), state);
    assert_eq!(fs::read(f.root.join("file-255")).unwrap(), b"data\n");

    let after = f.snapshot();
    let cancelled = TurnCheckpointBudget::default();
    cancelled.cancel();
    assert!(
        compare_turn_checkpoints_with_budget(&f.repository, &before, &after, &cancelled)
            .unwrap_err()
            .to_string()
            .contains("cancelled")
    );
    drop((before, after));
    assert_eq!(f.attempts(), 0);
}

#[test]
fn startup_reaps_dead_attempts_without_reaping_live_endpoints() {
    let f = Fixture::new();
    let state = f.root.parent().unwrap().join("recovered state");
    let orphan = state.join("turn-checkpoints/attempt-crashed/objects");
    fs::create_dir_all(&orphan).unwrap();
    fs::write(orphan.join("partial"), "interrupted capture").unwrap();
    let store = TurnCheckpointStore::open(&state).unwrap();
    assert!(!orphan.exists());
    let endpoint = store
        .capture(&f.repository, &TurnCheckpointBudget::default())
        .unwrap();
    drop(store);
    assert!(TurnCheckpointStore::open(&state).is_err());
    drop(endpoint);
    TurnCheckpointStore::open(&state).unwrap();
}

#[test]
fn oversized_head_movement_fails_the_whole_comparison_and_reaps_its_scratch() {
    use std::io::Write;
    use std::process::Stdio;

    let f = Fixture::new();
    f.put("tracked", "initial\n");
    f.commit("initial", OLD);
    let before = f.snapshot();
    let mut fast_import = Command::new("git")
        .current_dir(&f.root)
        .args(["fast-import", "--quiet"])
        .stdin(Stdio::piped())
        .spawn()
        .unwrap();
    let mut input = fast_import.stdin.take().unwrap();
    for i in 0..257 {
        let parent = if i == 0 {
            format!("from {}\n", before.head_oid().unwrap())
        } else {
            String::new()
        };
        write!(input, "commit refs/heads/import\ncommitter Turn Test <turn@example.invalid> 978350400 +0000\ndata 4\nnext\n{parent}M 100644 inline tracked\ndata 4\nnew\n\n").unwrap();
    }
    drop(input);
    assert!(fast_import.wait().unwrap().success());
    f.git(&["merge", "--ff-only", "import"]);
    let after = f.snapshot();
    let state = f.user_state(&["tracked"]);
    let error = compare_turn_checkpoints(&f.repository, &before, &after).unwrap_err();
    assert!(error.to_string().contains("history commit limit"));
    assert_eq!(f.attempts(), 2);
    assert_eq!(f.user_state(&["tracked"]), state);
    drop((before, after));
    assert_eq!(f.attempts(), 0);
}

/// Set in the process [`the_store_of_a_killed_owner_is_refused_then_recovered`]
/// starts: the app state folder it opens the store in.
const OWNER_STATE: &str = "BYTEBITE_CODE_TEST_TURN_STORE_STATE";
/// The workspace that process captures.
const OWNER_WORKSPACE: &str = "BYTEBITE_CODE_TEST_TURN_STORE_WORKSPACE";

/// Another app process that owns the store and is killed while it holds an
/// endpoint: until it ends, opening the store is refused rather than let reap
/// its attempts; once it is killed the lease is free, and opening the store
/// reaps what it left.
#[test]
fn the_store_of_a_killed_owner_is_refused_then_recovered() {
    if let Some(state) = std::env::var_os(OWNER_STATE) {
        let workspace = PathBuf::from(std::env::var_os(OWNER_WORKSPACE).unwrap());
        let budget = TurnCheckpointBudget::default();
        let repository = GitRepository::discover_for_turn(&workspace, &budget)
            .unwrap()
            .unwrap();
        let store = TurnCheckpointStore::open(Path::new(&state)).unwrap();
        let _endpoint = store.capture(&repository, &budget).unwrap();
        fs::write(Path::new(&state).join("ready"), "").unwrap();
        std::thread::sleep(Duration::from_secs(120));
        return;
    }
    let f = Fixture::new();
    f.put("tracked", "initial\n");
    f.commit("initial", OLD);
    let state = f.root.parent().unwrap().join("other owner");
    fs::create_dir(&state).unwrap();
    let owner = Owner(
        Command::new(std::env::current_exe().unwrap())
            .args([
                "the_store_of_a_killed_owner_is_refused_then_recovered",
                "--exact",
                "--test-threads=1",
            ])
            .env(OWNER_STATE, &state)
            .env(OWNER_WORKSPACE, &f.root)
            .stdout(std::process::Stdio::null())
            .spawn()
            .unwrap(),
    );
    let start = Instant::now();
    while !state.join("ready").exists() {
        assert!(
            start.elapsed() < Duration::from_secs(60),
            "owner never ready"
        );
        std::thread::sleep(Duration::from_millis(20));
    }
    let store = state.join("turn-checkpoints");
    let attempts = || {
        fs::read_dir(&store)
            .unwrap()
            .filter(|entry| {
                entry
                    .as_ref()
                    .unwrap()
                    .file_name()
                    .as_encoded_bytes()
                    .starts_with(b"attempt-")
            })
            .count()
    };
    assert_eq!(attempts(), 1);
    assert!(TurnCheckpointStore::open(&state).is_err());
    assert_eq!(attempts(), 1);

    drop(owner);
    let reopened = TurnCheckpointStore::open(&state).unwrap();
    assert_eq!(attempts(), 0);
    reopened
        .capture(&f.repository, &TurnCheckpointBudget::default())
        .unwrap();
}

/// The other owner's process, killed and collected when dropped.
struct Owner(std::process::Child);

impl Drop for Owner {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

/// What a checkout that converts line endings and the links Windows has in
/// place of symbolic links mean to a Turn checkpoint. A checkpoint holds the
/// working tree's raw bytes, so in a checkout whose index holds LF and whose
/// files hold CRLF the files differ from the index, yet a Turn compares its
/// two checkpoints, not either one with the index.
#[cfg(windows)]
mod windows {
    use super::*;
    use std::os::windows::fs::OpenOptionsExt;

    /// Every file under the repository's `.git`, by name, with its bytes.
    fn git_files(f: &Fixture) -> Vec<(PathBuf, Vec<u8>)> {
        let git = f.root.join(".git");
        let mut files = Vec::new();
        let mut pending = vec![git.clone()];
        while let Some(folder) = pending.pop() {
            for entry in fs::read_dir(folder).unwrap() {
                let path = entry.unwrap().path();
                if path.is_dir() {
                    pending.push(path);
                } else {
                    let bytes = fs::read(&path).unwrap();
                    files.push((path.strip_prefix(&git).unwrap().to_owned(), bytes));
                }
            }
        }
        files.sort();
        files
    }

    fn crlf_checkout() -> Fixture {
        let f = Fixture::converting(true);
        f.put("a.txt", "one\r\ntwo\r\nthree\r\n");
        f.put("b.txt", "alpha\r\nbeta\r\n");
        f.commit("initial", OLD);
        // Git stored LF; the files keep CRLF.
        assert_eq!(f.git(&["cat-file", "blob", ":a.txt"]), "one\ntwo\nthree\n");
        assert_eq!(
            fs::read(f.root.join("a.txt")).unwrap(),
            b"one\r\ntwo\r\nthree\r\n"
        );
        f
    }

    #[test]
    fn a_crlf_checkout_measures_one_edited_line_of_one_file() {
        let f = crlf_checkout();
        let before = f.snapshot();
        f.put("a.txt", "one\r\nTWO\r\nthree\r\n");
        assert_eq!(
            f.summary(&before),
            summary(1, 1, 1, TurnChangesKind::Edited, Some("a.txt"))
        );
    }

    /// Nothing the Turn did not change appears, and neither capture nor
    /// comparison writes into the user's `.git`.
    #[test]
    fn a_crlf_turn_without_edits_records_no_change_and_leaves_git_untouched() {
        let f = crlf_checkout();
        f.put("b.txt", "alpha\r\nedited before the Turn\r\n");
        f.put("untracked.txt", "new\r\n");
        let git = git_files(&f);
        let before = f.snapshot();
        assert_eq!(f.summary(&before), TurnChangesSummary::default());
        assert_eq!(git_files(&f), git);
    }

    /// A checkpoint holds raw bytes, so a file whose only change is its line
    /// endings changed every line that changed them.
    #[test]
    fn a_change_of_line_endings_alone_edits_every_line() {
        let f = crlf_checkout();
        let before = f.snapshot();
        f.put("a.txt", "one\ntwo\nthree\n");
        assert_eq!(
            f.summary(&before),
            summary(1, 3, 3, TurnChangesKind::Edited, Some("a.txt"))
        );
    }

    /// A junction is recorded as a link to its target and never entered:
    /// what lies behind it does not count, before or after it changes.
    #[test]
    fn a_junction_made_during_the_turn_is_a_link_and_not_entered() {
        let f = Fixture::new();
        f.put("tracked", "initial\n");
        f.commit("initial", OLD);
        let outside = f.root.parent().unwrap().join("outside");
        fs::create_dir(&outside).unwrap();
        fs::write(outside.join("secret"), "one\ntwo\nthree\n").unwrap();
        let before = f.snapshot();
        let link = f.link(&outside, "linked");
        let expected = summary(1, 1, 0, TurnChangesKind::Added, Some("linked"));
        assert_eq!(f.summary(&before), expected);
        let linked = f.snapshot();
        fs::write(outside.join("secret"), "changed\n").unwrap();
        fs::write(outside.join("more"), "added\n").unwrap();
        assert_eq!(f.summary(&linked), TurnChangesSummary::default());
        assert_eq!(f.summary(&before), expected);
        drop(link);
    }

    #[test]
    fn a_file_replaced_by_a_junction_becomes_a_link() {
        let f = Fixture::new();
        f.put("config", "one\ntwo\n");
        f.commit("initial", OLD);
        let outside = f.root.parent().unwrap().join("outside");
        fs::create_dir(&outside).unwrap();
        fs::write(outside.join("inside"), "behind the junction\n").unwrap();
        let before = f.snapshot();
        fs::remove_file(f.root.join("config")).unwrap();
        let link = f.link(&outside, "config");
        assert_eq!(
            f.summary(&before),
            summary(1, 1, 2, TurnChangesKind::Edited, Some("config"))
        );
        drop(link);
    }

    #[test]
    fn paths_longer_than_260_characters_are_captured() {
        let f = Fixture::new();
        let folder = format!("{}/{}", "d".repeat(120), "e".repeat(120));
        fs::create_dir_all(f.root.join(&folder)).unwrap();
        let tracked = format!("{folder}/tracked-file.txt");
        let added = format!("{folder}/added-file.txt");
        assert!(f.root.join(&tracked).as_os_str().len() > 260);
        f.put(&tracked, "old\n");
        f.commit("initial", OLD);
        let before = f.snapshot();
        f.put(&tracked, "new\n");
        f.put(&added, "added\n");
        assert_eq!(
            f.summary(&before),
            summary(2, 2, 1, TurnChangesKind::Edited, None)
        );
    }

    /// A file another program holds open without sharing, or locks, cannot
    /// be read: the capture fails at once, as an unreadable entry does
    /// (Turn changes unavailable: capture failure), without waiting for it
    /// and without leaving scratch behind.
    #[test]
    fn a_file_held_exclusively_fails_capture_at_once() {
        let f = Fixture::new();
        f.put("tracked", "initial\n");
        f.commit("initial", OLD);
        let before = f.snapshot();
        f.put("tracked", "edited\n");
        let unshared = |path: &Path| {
            fs::OpenOptions::new()
                .read(true)
                .share_mode(0)
                .open(path)
                .unwrap()
        };
        let locked = |path: &Path| {
            let file = fs::OpenOptions::new()
                .read(true)
                .write(true)
                .open(path)
                .unwrap();
            file.lock().unwrap();
            file
        };
        let holders: [&dyn Fn(&Path) -> fs::File; 2] = [&unshared, &locked];
        for hold in holders {
            let holder = hold(&f.root.join("tracked"));
            let start = Instant::now();
            let result = f
                .store
                .capture(&f.repository, &TurnCheckpointBudget::default());
            let error = result.unwrap_err().to_string();
            assert!(error.contains("tracked"), "{error}");
            assert!(start.elapsed() < Duration::from_secs(2));
            assert_eq!(f.attempts(), 1);
            drop(holder);
        }
        assert_eq!(
            f.summary(&before),
            summary(1, 1, 1, TurnChangesKind::Edited, Some("tracked"))
        );
    }
}

#[test]
fn verified_tracked_bytes_leave_room_for_a_real_edit() {
    let f = Fixture::new();
    let mut body = vec![b'x'; 170 * 1024];
    for i in 0..500u32 {
        body[..4].copy_from_slice(&i.to_le_bytes());
        f.put(&format!("file-{i}"), &body);
    }
    f.put("tracked", "before\n");
    f.commit("large tracked tree", OLD);
    let before = f.snapshot();
    f.put("tracked", "after\n");
    assert_eq!(
        f.summary(&before),
        summary(1, 1, 1, TurnChangesKind::Edited, Some("tracked"))
    );
}

/// In a checkout that converts line endings every text file differs from
/// its LF index blob. A checkpoint records those files raw, but a
/// conversion alone is not an edit and does not use up the changed-path
/// limit. An edit that keeps the size and the modification time still shows,
/// because every file is compared by its bytes.
#[test]
fn a_converting_checkout_of_many_files_measures_only_the_real_edit() {
    let f = Fixture::converting(true);
    for index in 0..4200 {
        f.put(&format!("file-{index}.txt"), "one\r\ntwo\r\n");
    }
    f.commit("many converted files", OLD);
    assert_eq!(f.git(&["cat-file", "blob", ":file-0.txt"]), "one\ntwo\n");
    let before = f.snapshot();

    let edited = f.root.join("file-900.txt");
    let modified = fs::metadata(&edited).unwrap().modified().unwrap();
    f.put("file-900.txt", "one\r\nTWO\r\n");
    fs::File::options()
        .write(true)
        .open(&edited)
        .unwrap()
        .set_modified(modified)
        .unwrap();
    assert_eq!(
        f.summary(&before),
        summary(1, 1, 1, TurnChangesKind::Edited, Some("file-900.txt"))
    );
}
