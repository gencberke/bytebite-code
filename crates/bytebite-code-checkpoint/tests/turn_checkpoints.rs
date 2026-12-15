#![cfg(unix)]

use bytebite_code_checkpoint::{
    GitRepository, TurnChangesKind, TurnChangesSummary, TurnCheckpoint, TurnCheckpointBudget,
    TurnCheckpointStore, compare_turn_checkpoints, compare_turn_checkpoints_with_budget,
};
use std::{
    fs,
    os::unix::{ffi::OsStrExt, fs::PermissionsExt},
    path::{Path, PathBuf},
    process::Command,
    sync::{Mutex, MutexGuard},
    time::{Duration, Instant},
};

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
        let serial = FIXTURES.lock().unwrap_or_else(|error| error.into_inner());
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path().canonicalize().unwrap().join("working tree");
        let state = temp.path().join("state: temporary");
        fs::create_dir(&root).unwrap();
        git(&root, &["init", "--quiet", "--initial-branch=main"]);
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
                    .as_bytes()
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
fn unborn_endpoints_and_first_commit_preserve_untracked_and_literal_paths() {
    let f = Fixture::new();
    fs::write(f.root.join(".git/info/exclude"), "ignored*\n").unwrap();
    let before = f.snapshot();
    assert_eq!(before.head_oid(), None);
    f.put("ignored-large", "ignored\n");
    let path = "café \t with \"quotes\"\n";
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
    std::os::unix::fs::symlink(&outside, f.root.join("folder")).unwrap();
    assert_eq!(
        f.summary(&before),
        summary(2, 1, 1, TurnChangesKind::Edited, None)
    );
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
    std::os::unix::fs::symlink(&f.root, &alias).unwrap();
    let alias_repository = GitRepository::discover(&alias).unwrap().unwrap();
    assert_eq!(alias_repository.root(), f.repository.root());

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
    let budget = TurnCheckpointBudget::new(start + Duration::from_millis(65));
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
