use super::*;
use std::{fs, time::Duration};

const NOW: u64 = 1_800_000_000_000;
const CLAUDE: &str = "projects/sample/3709ed62-d0bf-4921-8178-ea355a45ae90.jsonl";

fn fixture(root: &Path, relative: &str, modified_ms: u64) {
    let path = root.join(relative);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(&path, [0xff]).unwrap();
    fs::File::options()
        .write(true)
        .open(path)
        .unwrap()
        .set_modified(UNIX_EPOCH + Duration::from_millis(modified_ms))
        .unwrap();
}

fn scan(root: &Path, layout: TranscriptLayout) -> Result<Discovery, WorkspaceEntryError> {
    let home = OpenWorkspace::open(&root.canonicalize().unwrap())?;
    discover(&home, layout, NOW, Instant::now() + Duration::from_secs(5))
}

#[test]
fn codex_uses_recent_modification_time_and_stable_order_only_in_date_folders() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    let first = "sessions/2024/02/29/rollout-old.jsonl";
    let second = "sessions/2026/03/01/rollout-a.jsonl";
    let third = "sessions/2026/03/01/rollout-b.jsonl";
    fixture(root, first, NOW);
    fixture(root, third, NOW - RECENT_MS);
    fixture(root, second, NOW - RECENT_MS);
    fixture(
        root,
        "sessions/2026/03/01/rollout-stale.jsonl",
        NOW - RECENT_MS - 2000,
    );
    fixture(root, "sessions/2026/03/01/rollout-future.jsonl", NOW + 2000);
    fixture(root, "sessions/2025/02/29/rollout-invalid.jsonl", NOW);
    fixture(root, "sessions/2026/03/01/extra/rollout-nested.jsonl", NOW);
    fixture(root, "sessions/2026/03/01/other.jsonl", NOW);
    let found = scan(root, TranscriptLayout::Codex).unwrap();
    assert!(!found.partial);
    assert_eq!(
        found
            .entries
            .iter()
            .map(|entry| entry.path.as_path())
            .collect::<Vec<_>>(),
        [first, second, third].map(Path::new)
    );
    assert_eq!(found.entries[0].size, 1);
    assert_eq!(found.entries[0].modified_ms, NOW as i64);
}

#[test]
fn claude_ignores_nested_agents_and_tracks_replacement_for_admission() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    fixture(root, CLAUDE, NOW);
    fixture(
        root,
        "projects/sample/subagents/3709ed62-d0bf-4921-8178-ea355a45ae90.jsonl",
        NOW,
    );
    fixture(root, "projects/sample/other.jsonl", NOW);
    let found = scan(root, TranscriptLayout::Claude).unwrap();
    assert_eq!(found.entries.len(), 1);
    let candidate = &found.entries[0];
    assert_eq!(candidate.path, Path::new(CLAUDE));
    fs::write(root.join(CLAUDE), b"changed").unwrap();
    let home = OpenWorkspace::open(&root.canonicalize().unwrap()).unwrap();
    assert_ne!(
        candidate.revision,
        home.entry(&candidate.path, false).unwrap().revision
    );
}

#[test]
fn missing_source_is_empty_but_expired_scan_is_partial_and_wrong_root_is_an_error() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    let empty = scan(root, TranscriptLayout::Codex).unwrap();
    assert!(!empty.partial && empty.entries.is_empty());
    let home = OpenWorkspace::open(&root.canonicalize().unwrap()).unwrap();
    let expired = discover(&home, TranscriptLayout::Codex, NOW, Instant::now()).unwrap();
    assert!(expired.partial && expired.entries.is_empty());
    fs::write(root.join("sessions"), b"wrong type").unwrap();
    assert!(matches!(
        scan(root, TranscriptLayout::Codex),
        Err(WorkspaceEntryError::NotDirectory)
    ));
}

#[cfg(unix)]
#[test]
fn redirected_files_and_directories_never_become_candidates() {
    use std::os::unix::fs::symlink;
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    fixture(root, CLAUDE, NOW);
    symlink(root.join("projects/sample"), root.join("projects/alias")).unwrap();
    symlink(
        root.join(CLAUDE),
        root.join("projects/sample/13a99488-88a9-4b59-a48f-1dd86b643107.jsonl"),
    )
    .unwrap();
    let found = scan(root, TranscriptLayout::Claude).unwrap();
    assert_eq!(found.skipped, 2);
    assert_eq!(found.entries.len(), 1);
    assert_eq!(found.entries[0].path, Path::new(CLAUDE));
    symlink(root.join("projects"), root.join("sessions")).unwrap();
    assert!(matches!(
        scan(root, TranscriptLayout::Codex),
        Err(WorkspaceEntryError::Symlink)
    ));
}

#[cfg(any(target_os = "linux", windows))]
#[test]
fn non_unicode_names_do_not_hide_sibling_histories_or_change_workspace_listing() {
    use bytebite_code_checkpoint::workspace_tree::walk_directory;
    use std::ffi::OsString;
    #[cfg(unix)]
    use std::os::unix::ffi::OsStringExt;
    #[cfg(windows)]
    use std::os::windows::ffi::OsStringExt;

    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    fixture(root, CLAUDE, NOW);
    #[cfg(unix)]
    let invalid = OsString::from_vec(b"bad-\xff".to_vec());
    #[cfg(windows)]
    let invalid = OsString::from_wide(&[0xd800]);
    fs::create_dir(root.join("projects").join(&invalid)).unwrap();
    fs::write(root.join("projects/sample").join(invalid), []).unwrap();

    let found = scan(root, TranscriptLayout::Claude).unwrap();
    assert_eq!(found.skipped, 2);
    assert_eq!(found.entries.len(), 1);
    assert_eq!(found.entries[0].path, Path::new(CLAUDE));

    let home = OpenWorkspace::open(&root.canonicalize().unwrap()).unwrap();
    let directory = home.entry(Path::new("projects"), true).unwrap();
    let deadline = Instant::now() + Duration::from_secs(5);
    assert!(matches!(
        walk_directory(&directory, deadline, |_, _| Ok(())),
        Err(WorkspaceEntryError::Io)
    ));
}
