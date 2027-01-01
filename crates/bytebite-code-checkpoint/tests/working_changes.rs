// These run on Unix and Windows. A few fixtures Windows cannot make (a
// symbolic link, mode bits, a FIFO) stay Unix-only, and names with a tab,
// star, quote or colon have Windows stand-ins. Windows-only cases are in
// `windows_working_changes.rs`.
use bytebite_code_checkpoint::{
    read_saved_session_uncommitted_until, read_saved_session_workspace_change_counts,
    read_workspace_changes,
};
use bytebite_code_contracts::path_spelling::canonical;
use bytebite_code_contracts::{
    WorkspaceChangeLayer as Layer, WorkspaceChangesData, WorkspaceFileChange,
    WorkspacePatchAvailability as Availability,
};
use std::{fs, path::Path, process::Command};

/// A file name with characters Git quotes or matches as a pattern, as far as
/// the platform allows: Windows forbids a tab, `*`, `?`, `"`, `\` and `:`.
#[cfg(unix)]
fn awkward<'a>(unix: &'a str, _windows: &'a str) -> &'a str {
    unix
}
#[cfg(windows)]
fn awkward<'a>(_unix: &'a str, windows: &'a str) -> &'a str {
    windows
}

fn git(root: &Path, args: &[&str]) -> Vec<u8> {
    let result = Command::new("git")
        .arg("-C")
        .arg(root)
        .args(args)
        .env("GIT_OPTIONAL_LOCKS", "0")
        .output()
        .unwrap();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    result.stdout
}
fn repo() -> tempfile::TempDir {
    let temp = tempfile::tempdir().unwrap();
    git(temp.path(), &["init", "-q"]);
    git(temp.path(), &["config", "user.name", "ByteBite Code test"]);
    git(
        temp.path(),
        &["config", "user.email", "test@example.invalid"],
    );
    // The fixtures write LF files and compare bytes; Git for Windows turns
    // line-ending conversion on for the whole system.
    git(temp.path(), &["config", "core.autocrlf", "false"]);
    temp
}
fn files(root: &Path) -> Vec<bytebite_code_contracts::WorkspaceFileChange> {
    match read_workspace_changes(root).unwrap() {
        WorkspaceChangesData::Ready {
            files,
            truncated: false,
        } => files,
        state => panic!("Unexpected read: {state:?}"),
    }
}
fn identity(root: &Path) -> (Vec<u8>, Vec<u8>, Vec<u8>) {
    (
        fs::read(root.join(".git/index")).unwrap(),
        git(root, &["rev-parse", "HEAD"]),
        git(root, &["for-each-ref"]),
    )
}

fn row<'a>(
    changes: &'a [WorkspaceFileChange],
    path: &str,
    layer: Layer,
) -> &'a WorkspaceFileChange {
    changes
        .iter()
        .find(|file| file.path == path && file.layer == layer)
        .unwrap_or_else(|| panic!("Missing {layer:?} row for {path:?}"))
}

fn apply_row(
    destination: &Path,
    file: &WorkspaceFileChange,
    expected_stats: &[(u32, u32)],
    repo_path: &str,
) {
    assert_eq!(file.availability, Availability::Ready, "{file:?}");
    assert_eq!(
        (file.additions, file.deletions),
        (
            expected_stats.iter().map(|(add, _)| add).sum::<u32>(),
            expected_stats.iter().map(|(_, del)| del).sum::<u32>(),
        ),
        "{file:?}"
    );
    let patch = tempfile::NamedTempFile::new().unwrap();
    fs::write(patch.path(), file.patch.as_ref().unwrap()).unwrap();
    let patch = patch.path().to_str().unwrap();
    let expected: String = expected_stats
        .iter()
        .map(|(add, del)| format!("{add}\t{del}\t{repo_path}\0"))
        .collect();
    assert_eq!(
        git(destination, &["apply", "--numstat", "-z", patch]),
        expected.as_bytes()
    );
    git(destination, &["apply", patch]);
}

#[test]
fn chooser_counts_and_grouped_patches_match_individual_git_diffs() {
    let temp = repo();
    let root = canonical(temp.path()).unwrap();
    let paths = [
        "a",
        "b",
        "with space",
        awkward("with\tcontrol", "with Ω"),
        "z",
    ];
    for path in paths {
        fs::write(root.join(path), "before\n").unwrap();
    }
    fs::write(root.join("c-binary"), b"\0OLD").unwrap();
    git(&root, &["add", "-A"]);
    git(&root, &["commit", "-qm", "baseline"]);

    for path in paths {
        fs::write(root.join(path), format!("after for {path}\n")).unwrap();
    }
    fs::write(root.join("c-binary"), b"\0NEW").unwrap();
    fs::write(root.join("new"), "untracked\n").unwrap();
    let changes = files(&root);
    for path in paths {
        let expected = git(
            &root,
            &[
                "diff",
                "--no-color",
                "--src-prefix=a/",
                "--dst-prefix=b/",
                "--",
                path,
            ],
        );
        let change = row(&changes, path, Layer::Unstaged);
        assert_eq!(
            change.patch.as_deref().map(str::as_bytes),
            Some(expected.as_slice())
        );
        assert_eq!((change.additions, change.deletions), (1, 1));
    }
    assert_eq!(
        row(&changes, "c-binary", Layer::Unstaged).availability,
        Availability::Binary
    );
    let summary = read_saved_session_workspace_change_counts(&root).unwrap();
    let expected = WorkspaceChangesData::Ready {
        files: changes
            .into_iter()
            .map(|mut file| {
                file.patch = None;
                file
            })
            .collect(),
        truncated: false,
    };
    assert_eq!(summary, expected);
}

#[test]
fn staged_file_directory_replacements_copy_only_the_selected_path() {
    let source = repo();
    let destination = repo();
    let root = source.path();
    let applied = destination.path();
    let old = awkward("selected/Ω* [x]?\t\n\"\\", "selected/Ω [x] {y}");
    let old_child = format!("{old}/child");
    let new = "selected/dir";
    let new_child = "selected/dir/old";
    for dir in [root, applied] {
        fs::create_dir_all(dir.join(new)).unwrap();
        fs::write(dir.join(old), "old parent\n").unwrap();
        fs::write(dir.join(new_child), "old child\ntwo\n").unwrap();
        git(dir, &["add", "-A"]);
        git(dir, &["commit", "-qm", "baseline"]);
    }
    fs::remove_file(root.join(old)).unwrap();
    fs::create_dir(root.join(old)).unwrap();
    fs::write(root.join(&old_child), "new child\n").unwrap();
    fs::write(root.join(old).join("binary"), [0, 1, 2]).unwrap();
    fs::write(
        root.join(old).join("too-large"),
        vec![b'x'; 1024 * 1024 + 1],
    )
    .unwrap();
    fs::remove_dir_all(root.join(new)).unwrap();
    fs::write(root.join(new), "new parent\ntwo\nthree\n").unwrap();
    git(root, &["add", "-A"]);
    let before = identity(root);
    let changes = files(&root.join("selected"));
    assert_eq!(identity(root), before);
    assert_eq!(changes.len(), 6);
    let staged = |path: &str| {
        row(
            &changes,
            path.strip_prefix("selected/").unwrap(),
            Layer::Staged,
        )
    };
    apply_row(applied, staged(old), &[(0, 1)], old);
    assert!(!applied.join(old).exists());
    apply_row(applied, staged(&old_child), &[(1, 0)], &old_child);
    apply_row(applied, staged(new_child), &[(0, 2)], new_child);
    apply_row(applied, staged(new), &[(3, 0)], new);
    for path in [old_child.as_str(), new] {
        assert_eq!(
            fs::read(applied.join(path)).unwrap(),
            fs::read(root.join(path)).unwrap()
        );
    }
    let binary = format!("{old}/binary");
    let large = format!("{old}/too-large");
    assert_eq!(staged(&binary).availability, Availability::Binary);
    assert!(staged(&binary).patch.is_none());
    assert_eq!(staged(&large).availability, Availability::Large);
    assert!(staged(&large).patch.is_none());
}

#[test]
fn unstaged_file_directory_replacements_copy_only_the_selected_layer() {
    let source = repo();
    let destination = repo();
    let root = source.path();
    let applied = destination.path();
    for dir in [root, applied] {
        fs::create_dir(dir.join("dir")).unwrap();
        fs::write(dir.join("dir/old"), "old child\n").unwrap();
        fs::write(dir.join("file"), "old parent\n").unwrap();
        git(dir, &["add", "-A"]);
        git(dir, &["commit", "-qm", "baseline"]);
    }
    fs::remove_file(root.join("file")).unwrap();
    fs::create_dir(root.join("file")).unwrap();
    fs::write(root.join("file/new"), "new child\n").unwrap();
    fs::remove_dir_all(root.join("dir")).unwrap();
    fs::write(root.join("dir"), "new parent\n").unwrap();
    let changes = files(root);
    assert_eq!(changes.len(), 4);
    for (path, layer, stats) in [
        ("file", Layer::Unstaged, (0, 1)),
        ("file/new", Layer::Untracked, (1, 0)),
        ("dir/old", Layer::Unstaged, (0, 1)),
        ("dir", Layer::Untracked, (1, 0)),
    ] {
        apply_row(applied, row(&changes, path, layer), &[stats], path);
    }
    for path in ["dir", "file/new"] {
        assert_eq!(
            fs::read(applied.join(path)).unwrap(),
            fs::read(root.join(path)).unwrap()
        );
    }
}

#[test]
fn a_rename_reads_as_a_deletion_and_an_addition() {
    let temp = repo();
    let root = temp.path();
    fs::write(root.join("before.txt"), "moved\n").unwrap();
    git(root, &["add", "."]);
    git(root, &["commit", "-qm", "baseline"]);
    git(root, &["mv", "before.txt", "after.txt"]);
    let changes = files(root);
    assert_eq!(changes.len(), 2, "{changes:?}");
    let deleted = row(&changes, "before.txt", Layer::Staged);
    let added = row(&changes, "after.txt", Layer::Staged);
    assert_eq!(
        (&deleted.change, deleted.deletions),
        (&bytebite_code_contracts::WorkspaceChangeKind::Deleted, 1)
    );
    assert_eq!(
        (&added.change, added.additions),
        (&bytebite_code_contracts::WorkspaceChangeKind::Added, 1)
    );
}

#[test]
fn tracked_copy_uses_standard_prefixes_despite_repository_settings() {
    let source = repo();
    let destination = repo();
    let root = source.path();
    let applied = destination.path();
    // As a pattern the path would also match its neighbor.
    let path = awkward(":literal *[a]?", "[a]tch!");
    let neighbor = awkward(":literal matcha!", "atch!");
    for dir in [root, applied] {
        fs::write(dir.join(path), "before\n").unwrap();
        fs::write(dir.join(neighbor), "neighbor before\n").unwrap();
        git(dir, &["add", "-A"]);
        git(dir, &["commit", "-qm", "baseline"]);
    }
    fs::write(root.join(path), "after\n").unwrap();
    fs::write(root.join(neighbor), "neighbor after\n").unwrap();
    git(root, &["config", "diff.srcPrefix", "original/from/"]);
    git(root, &["config", "diff.dstPrefix", "changed/to/"]);
    for config in [None, Some("diff.mnemonicPrefix"), Some("diff.noPrefix")] {
        if let Some(key) = config {
            git(root, &["config", key, "true"]);
        }
        let changes = files(root);
        let file = row(&changes, path, Layer::Unstaged);
        let patch = file.patch.as_deref().unwrap();
        assert!(patch.starts_with(&format!("diff --git a/{path} b/{path}\n")));
        apply_row(applied, file, &[(1, 1)], path);
        assert_eq!(fs::read(applied.join(path)).unwrap(), b"after\n");
        assert_eq!(
            fs::read(applied.join(neighbor)).unwrap(),
            b"neighbor before\n"
        );
        git(applied, &["restore", "--", "."]);
    }
}

#[cfg(unix)]
#[test]
fn tracked_type_transitions_copy_both_sections_and_count_each_hunk() {
    use std::os::unix::fs::symlink;
    let source = repo();
    let destination = repo();
    let root = source.path();
    let applied = destination.path();
    let path = "shortcut";
    let target = "same content";
    for dir in [root, applied] {
        symlink(target, dir.join(path)).unwrap();
        git(dir, &["add", path]);
        git(dir, &["commit", "-qm", "baseline"]);
    }
    fs::remove_file(root.join(path)).unwrap();
    fs::write(root.join(path), target).unwrap();
    git(root, &["add", path]);
    fs::remove_file(root.join(path)).unwrap();
    symlink("another target", root.join(path)).unwrap();
    let changes = files(root);
    assert_eq!(changes.len(), 2);
    for layer in [Layer::Staged, Layer::Unstaged] {
        let file = row(&changes, path, layer);
        apply_row(applied, file, &[(0, 1), (1, 0)], path);
        if file.layer == Layer::Staged {
            assert!(fs::symlink_metadata(applied.join(path)).unwrap().is_file());
            assert_eq!(fs::read_to_string(applied.join(path)).unwrap(), target);
        }
    }
    assert_eq!(
        fs::read_link(applied.join(path)).unwrap(),
        Path::new("another target")
    );
}

#[test]
fn staged_unstaged_cancel_and_recreated_deletion_remain_distinct_without_mutation() {
    let temp = repo();
    let root = temp.path();
    fs::write(root.join("same.txt"), "original\n").unwrap();
    fs::write(root.join("gone.txt"), "deleted original\n").unwrap();
    fs::write(root.join(".gitignore"), "ignored.txt\nforced.txt\n").unwrap();
    fs::write(root.join("forced.txt"), "tracked\n").unwrap();
    git(root, &["add", "same.txt", "gone.txt", ".gitignore"]);
    git(root, &["add", "-f", "forced.txt"]);
    git(root, &["commit", "-qm", "baseline"]);
    fs::write(root.join("same.txt"), "staged\n").unwrap();
    git(root, &["add", "same.txt"]);
    fs::write(root.join("same.txt"), "original\n").unwrap();
    git(root, &["rm", "-q", "gone.txt"]);
    fs::write(root.join("gone.txt"), "recreated\n").unwrap();
    fs::write(root.join("ignored.txt"), "ignored\n").unwrap();
    fs::write(root.join("forced.txt"), "changed tracked\n").unwrap();
    let new = awkward("new\tfile.txt", "new Ω file.txt");
    fs::write(root.join(new), "new Ω\n").unwrap();
    let before = identity(root);
    let changes = files(root);
    assert_eq!(identity(root), before);
    assert_eq!(
        fs::read_to_string(root.join("same.txt")).unwrap(),
        "original\n"
    );
    let same: Vec<_> = changes
        .iter()
        .filter(|file| file.path == "same.txt")
        .collect();
    assert_eq!(same.len(), 2);
    assert!(same.iter().any(
        |file| file.layer == Layer::Staged && file.patch.as_ref().unwrap().contains("+staged")
    ));
    assert!(
        same.iter().any(|file| file.layer == Layer::Unstaged
            && file.patch.as_ref().unwrap().contains("-staged"))
    );
    let recreated: Vec<_> = changes
        .iter()
        .filter(|file| file.path == "gone.txt")
        .collect();
    assert_eq!(recreated.len(), 2);
    assert!(recreated.iter().any(|file| file.layer == Layer::Staged));
    assert!(recreated.iter().any(|file| file.layer == Layer::Untracked));
    assert!(!changes.iter().any(|file| file.path == "ignored.txt"));
    assert!(changes.iter().any(|file| file.path == "forced.txt"));
    assert!(
        changes
            .iter()
            .any(|file| file.path == new && file.patch.as_ref().unwrap().contains("+new Ω"))
    );
}

#[test]
fn unborn_nested_scope_and_no_git_are_truthful() {
    let temp = repo();
    let root = temp.path();
    fs::create_dir(root.join("selected")).unwrap();
    fs::write(root.join("selected/staged.txt"), "staged\n").unwrap();
    fs::write(root.join("selected/new.txt"), "new\n").unwrap();
    fs::write(root.join("outside.txt"), "outside\n").unwrap();
    git(root, &["add", "selected/staged.txt"]);
    let index = fs::read(root.join(".git/index")).unwrap();
    let changes = files(&root.join("selected"));
    assert_eq!(changes.len(), 2);
    assert!(
        changes
            .iter()
            .any(|file| file.path == "staged.txt" && file.layer == Layer::Staged)
    );
    assert!(
        changes
            .iter()
            .any(|file| file.path == "new.txt" && file.layer == Layer::Untracked)
    );
    assert_eq!(fs::read(root.join(".git/index")).unwrap(), index);
    let ordinary = tempfile::tempdir().unwrap();
    assert_eq!(
        read_workspace_changes(ordinary.path()).unwrap(),
        WorkspaceChangesData::NoGit
    );
    assert!(matches!(
        read_workspace_changes(&ordinary.path().join("missing")).unwrap(),
        WorkspaceChangesData::Unavailable { .. }
    ));
}

/// A link that must not be followed on Windows is a junction; see
/// `windows_working_changes.rs`.
#[test]
fn binary_large_and_symlink_do_not_masquerade_as_empty_or_follow_targets() {
    let temp = repo();
    let root = temp.path();
    let external = tempfile::tempdir().unwrap();
    fs::write(root.join("encoded.txt"), [0xff, b'\n']).unwrap();
    git(root, &["add", "encoded.txt"]);
    git(root, &["commit", "-qm", "non-UTF-8 baseline"]);
    fs::write(root.join("encoded.txt"), [0xfe, b'\n']).unwrap();
    fs::write(external.path().join("secret"), "outside-secret\n").unwrap();
    fs::write(root.join("binary"), [0, 1, 2]).unwrap();
    fs::write(root.join("large"), vec![b'x'; 1024 * 1024 + 1]).unwrap();
    #[cfg(unix)]
    std::os::unix::fs::symlink(external.path().join("secret"), root.join("link")).unwrap();
    let changes = files(root);
    assert!(changes.iter().any(|file| file.path == "encoded.txt"
        && file.availability == Availability::Binary
        && file.patch.is_none()));
    assert!(changes.iter().any(|file| file.path == "binary"
        && file.availability == Availability::Binary
        && file.patch.is_none()));
    assert!(changes.iter().any(|file| file.path == "large"
        && file.availability == Availability::Large
        && file.patch.is_none()));
    #[cfg(unix)]
    {
        let link = changes.iter().find(|file| file.path == "link").unwrap();
        assert!(!link.patch.as_ref().unwrap().contains("outside-secret"));
        assert!(link.patch.as_ref().unwrap().contains("/secret"));
    }
}

#[test]
fn configured_conversion_commands_are_refused_before_they_can_run() {
    let temp = repo();
    let root = temp.path();
    fs::write(root.join("tracked"), "before\n").unwrap();
    fs::write(root.join(".gitattributes"), "tracked filter=sentinel\n").unwrap();
    git(root, &["add", "."]);
    git(root, &["commit", "-qm", "baseline"]);
    git(
        root,
        &["config", "filter.sentinel.clean", "touch filter-ran; cat"],
    );
    fs::write(root.join("tracked"), "after\n").unwrap();
    let before = identity(root);
    assert!(matches!(
        read_workspace_changes(root).unwrap(),
        WorkspaceChangesData::Unavailable { .. }
    ));
    assert!(!root.join("filter-ran").exists());
    assert_eq!(identity(root), before);
}

#[test]
fn conflicts_are_visible_without_rewriting_the_index() {
    let temp = repo();
    let root = temp.path();
    fs::write(root.join("conflict.txt"), "base\n").unwrap();
    git(root, &["add", "."]);
    git(root, &["commit", "-qm", "base"]);
    git(root, &["checkout", "-qb", "other"]);
    fs::write(root.join("conflict.txt"), "other\n").unwrap();
    git(root, &["commit", "-qam", "other"]);
    git(root, &["checkout", "-q", "-"]);
    fs::write(root.join("conflict.txt"), "current\n").unwrap();
    git(root, &["commit", "-qam", "current"]);
    let merge = Command::new("git")
        .arg("-C")
        .arg(root)
        .args(["merge", "other"])
        .output()
        .unwrap();
    assert!(!merge.status.success());
    let before = identity(root);
    let changes = files(root);
    assert_eq!(changes.len(), 1);
    assert_eq!(changes[0].layer, Layer::Conflict);
    assert_eq!(changes[0].availability, Availability::Conflict);
    assert!(changes[0].patch.is_none());
    assert_eq!(identity(root), before);
}

#[test]
fn file_and_patch_budgets_are_explicit_and_never_return_partial_bodies() {
    let temp = repo();
    let root = temp.path();
    for i in 0..201 {
        fs::write(root.join(format!("file-{i:03}")), "new\n").unwrap();
    }
    match read_workspace_changes(root).unwrap() {
        WorkspaceChangesData::Ready { files, truncated } => {
            assert!(truncated);
            assert_eq!(files.len(), 200);
        }
        value => panic!("Unexpected state: {value:?}"),
    }
    let larger = repo();
    let body = format!("{}\n", "x".repeat(70)).repeat(3000);
    for i in 0..11 {
        fs::write(larger.path().join(format!("file-{i:03}")), &body).unwrap();
    }
    fs::write(larger.path().join("too-large-patch"), "x\n".repeat(100000)).unwrap();
    let changes = files(larger.path());
    assert!(
        changes
            .iter()
            .any(|value| value.availability == Availability::Large)
    );
    assert!(
        changes
            .iter()
            .filter(|value| value.availability == Availability::Large)
            .all(|value| value.patch.is_none())
    );
    assert!(
        changes
            .iter()
            .filter_map(|value| value.patch.as_ref())
            .map(String::len)
            .sum::<usize>()
            <= 2 * 1024 * 1024
    );
    assert!(
        changes
            .iter()
            .filter_map(|value| value.patch.as_ref())
            .all(|value| value.len() <= 256 * 1024)
    );
}

#[cfg(unix)]
#[test]
fn copied_untracked_patches_preserve_executable_and_symlink_modes() {
    use std::os::unix::fs::{PermissionsExt, symlink};
    let temp = repo();
    let root = temp.path();
    fs::write(root.join("run.sh"), "#!/bin/sh\necho exact\n").unwrap();
    fs::set_permissions(root.join("run.sh"), fs::Permissions::from_mode(0o755)).unwrap();
    symlink("run.sh", root.join("shortcut")).unwrap();
    let changes = files(root);
    let destination = repo();
    for file in &changes {
        let patch = tempfile::NamedTempFile::new().unwrap();
        fs::write(patch.path(), file.patch.as_ref().unwrap()).unwrap();
        git(
            destination.path(),
            &["apply", patch.path().to_str().unwrap()],
        );
    }
    let applied = destination.path();
    assert_ne!(
        fs::metadata(applied.join("run.sh"))
            .unwrap()
            .permissions()
            .mode()
            & 0o111,
        0
    );
    assert_eq!(
        fs::read(applied.join("run.sh")).unwrap(),
        fs::read(root.join("run.sh")).unwrap()
    );
    assert!(
        fs::symlink_metadata(applied.join("shortcut"))
            .unwrap()
            .file_type()
            .is_symlink()
    );
    assert_eq!(
        fs::read_link(applied.join("shortcut")).unwrap(),
        Path::new("run.sh")
    );
}

#[test]
fn saved_workspace_rejects_redirected_components_without_reading_another_repo() {
    use bytebite_code_checkpoint::read_saved_session_workspace_changes;
    let parent = tempfile::tempdir().unwrap();
    let parent = canonical(parent.path()).unwrap();
    let original = parent.join("original");
    let replacement = parent.join("replacement");
    fs::create_dir(&original).unwrap();
    fs::create_dir(&replacement).unwrap();
    git(&original, &["init", "-q"]);
    git(&replacement, &["init", "-q"]);
    fs::create_dir(original.join("nested")).unwrap();
    fs::create_dir(replacement.join("nested")).unwrap();
    fs::write(replacement.join("nested/other-repo.txt"), "other repo\n").unwrap();
    let saved = original.join("nested");
    assert!(matches!(
        read_saved_session_workspace_changes(&saved).unwrap(),
        WorkspaceChangesData::Ready { .. }
    ));
    fs::rename(&original, parent.join("moved")).unwrap();
    folder_link(&replacement, &original);
    assert!(matches!(
        read_saved_session_workspace_changes(&saved),
        Ok(WorkspaceChangesData::Unavailable { .. }) | Err(_)
    ));
    // General callers may still deliberately select a symlinked workspace.
    assert!(
        files(&saved)
            .iter()
            .any(|file| file.path == "other-repo.txt")
    );
    remove_folder_link(&original);
}

/// A link to the folder `target`: a symbolic link on Unix, a junction on
/// Windows, where a symbolic link needs a privilege.
fn folder_link(target: &Path, link: &Path) {
    #[cfg(unix)]
    std::os::unix::fs::symlink(target, link).unwrap();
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
#[path = "junction/mod.rs"]
mod junction;

#[cfg(unix)]
#[test]
fn saved_workspace_rejects_fifo_without_blocking() {
    use bytebite_code_checkpoint::read_saved_session_workspace_changes;
    use std::{ffi::CString, os::unix::ffi::OsStrExt, sync::mpsc, time::Duration};
    let parent = tempfile::tempdir().unwrap();
    let path = parent.path().canonicalize().unwrap().join("fifo");
    let c_path = CString::new(path.as_os_str().as_bytes()).unwrap();
    assert_eq!(unsafe { libc::mkfifo(c_path.as_ptr(), 0o600) }, 0);
    let (sender, receiver) = mpsc::channel();
    std::thread::spawn(move || {
        let _ = sender.send(read_saved_session_workspace_changes(&path));
    });
    assert!(matches!(
        receiver
            .recv_timeout(Duration::from_secs(2))
            .expect("FIFO query blocked"),
        Ok(WorkspaceChangesData::Unavailable { .. }) | Err(_)
    ));
}

#[test]
fn saved_workspace_supports_linked_worktree() {
    use bytebite_code_checkpoint::read_saved_session_workspace_changes;
    let temp = repo();
    fs::write(temp.path().join("tracked"), "base\n").unwrap();
    git(temp.path(), &["add", "tracked"]);
    git(temp.path(), &["commit", "-qm", "base"]);
    let parent = tempfile::tempdir().unwrap();
    let linked = canonical(parent.path()).unwrap().join("linked");
    git(
        temp.path(),
        &["worktree", "add", "-qb", "linked", linked.to_str().unwrap()],
    );
    fs::write(linked.join("tracked"), "changed\n").unwrap();
    assert!(
        matches!(read_saved_session_workspace_changes(&linked).unwrap(), WorkspaceChangesData::Ready { files, .. } if files.iter().any(|file| file.path == "tracked"))
    );
}

#[cfg(any(target_os = "macos", target_os = "linux"))]
#[test]
fn readable_workspace_under_search_only_ancestor_remains_accessible() {
    use bytebite_code_checkpoint::read_saved_session_workspace_changes;
    use std::os::unix::fs::PermissionsExt;

    // Root bypasses directory access permissions, so it cannot exercise this case.
    if unsafe { libc::geteuid() } == 0 {
        return;
    }
    let parent = tempfile::tempdir().unwrap();
    let ancestor = parent.path().canonicalize().unwrap().join("search-only");
    let workspace = ancestor.join("workspace");
    fs::create_dir_all(&workspace).unwrap();
    git(&workspace, &["init", "-q"]);
    fs::write(workspace.join("new.txt"), "content\n").unwrap();
    fs::set_permissions(&ancestor, fs::Permissions::from_mode(0o111)).unwrap();
    let saved = read_saved_session_workspace_changes(&workspace);
    let general = read_workspace_changes(&workspace);
    fs::set_permissions(&ancestor, fs::Permissions::from_mode(0o700)).unwrap();
    for result in [saved, general] {
        assert!(
            matches!(result, Ok(WorkspaceChangesData::Ready { files, .. }) if files.iter().any(|file| file.path == "new.txt"))
        );
    }
}

#[test]
fn sha256_and_reftable_repositories_read_in_linked_and_unborn_worktrees() {
    use bytebite_code_checkpoint::read_saved_session_workspace_changes;
    for (refs, objects) in [
        ("files", "sha256"),
        ("reftable", "sha1"),
        ("reftable", "sha256"),
    ] {
        let parent = tempfile::tempdir().unwrap();
        let parent = canonical(parent.path()).unwrap();
        let main = parent.join("main");
        fs::create_dir(&main).unwrap();
        git(
            &main,
            &[
                "init",
                "-q",
                &format!("--ref-format={refs}"),
                &format!("--object-format={objects}"),
            ],
        );
        git(&main, &["config", "user.name", "ByteBite Code test"]);
        git(&main, &["config", "user.email", "test@example.invalid"]);
        fs::write(main.join("staged.txt"), "staged\n").unwrap();
        git(&main, &["add", "staged.txt"]);
        let unborn = files(&main);
        assert_eq!(unborn.len(), 1, "{refs}/{objects}");
        assert_eq!(unborn[0].layer, Layer::Staged);
        git(&main, &["commit", "-qm", "base"]);
        let linked = parent.join("linked");
        git(
            &main,
            &[
                "worktree",
                "add",
                "-q",
                "--relative-paths",
                "-b",
                "linked",
                linked.to_str().unwrap(),
            ],
        );
        fs::write(linked.join("staged.txt"), "changed\n").unwrap();
        let before = fs::read(main.join(".git/worktrees/linked/index")).unwrap();
        match read_saved_session_workspace_changes(&linked).unwrap() {
            WorkspaceChangesData::Ready { files, .. } => {
                assert_eq!(files.len(), 1, "{refs}/{objects}");
                assert_eq!(files[0].layer, Layer::Unstaged);
                assert!(files[0].patch.as_ref().unwrap().contains("+changed"));
            }
            state => panic!("{refs}/{objects}: {state:?}"),
        }
        assert_eq!(
            fs::read(main.join(".git/worktrees/linked/index")).unwrap(),
            before
        );
        let orphan = parent.join("orphan");
        git(
            &main,
            &[
                "worktree",
                "add",
                "-q",
                "--orphan",
                "-b",
                "orphan",
                orphan.to_str().unwrap(),
            ],
        );
        fs::write(orphan.join("new.txt"), "new\n").unwrap();
        git(&orphan, &["add", "new.txt"]);
        let changes = files(&orphan);
        assert_eq!(changes.len(), 1, "{refs}/{objects}");
        assert_eq!(changes[0].layer, Layer::Staged);
    }
}

#[test]
fn included_or_per_worktree_filters_and_unknown_formats_are_unavailable() {
    let unavailable = |root: &Path| {
        matches!(
            read_workspace_changes(root).unwrap(),
            WorkspaceChangesData::Unavailable { .. }
        )
    };
    let included = repo();
    fs::write(
        included.path().join(".git/filters"),
        "[filter \"sentinel\"]\n\tclean = touch filter-ran; cat\n",
    )
    .unwrap();
    git(included.path(), &["config", "include.path", "filters"]);
    assert!(unavailable(included.path()));

    let worktree = repo();
    git(
        worktree.path(),
        &["config", "extensions.worktreeConfig", "true"],
    );
    git(
        worktree.path(),
        &["config", "--worktree", "filter.sentinel.process", "cat"],
    );
    assert!(unavailable(worktree.path()));

    let future = repo();
    git(
        future.path(),
        &["config", "core.repositoryformatversion", "1"],
    );
    git(
        future.path(),
        &["config", "extensions.futurestorage", "true"],
    );
    // Git itself may refuse the format first; either way nothing is read.
    assert!(matches!(
        read_workspace_changes(future.path()),
        Ok(WorkspaceChangesData::Unavailable { .. }) | Err(_)
    ));
    // An unknown extension in format version 0 is ignored, as Git does.
    let ignored = repo();
    git(
        ignored.path(),
        &["config", "extensions.futurestorage", "true"],
    );
    assert!(!unavailable(ignored.path()));
}

/// A `.git` marker copied from another repository's linked worktree must be
/// refused by its backlink before anything in the foreign common directory is
/// read: a malformed foreign `commondir` stays unread, so the marks quietly
/// fall back instead of failing on it.
#[cfg(unix)]
#[test]
fn a_copied_worktree_marker_is_refused_before_its_common_directory_is_read() {
    let foreign_dir = repo();
    let foreign = foreign_dir.path().canonicalize().unwrap();
    fs::write(foreign.join("foreign-file"), "tracked").unwrap();
    git(&foreign, &["add", "."]);
    git(&foreign, &["commit", "-qm", "foreign baseline"]);
    let linked_dir = tempfile::tempdir().unwrap();
    let linked = linked_dir.path().canonicalize().unwrap().join("linked");
    git(
        &foreign,
        &["worktree", "add", "--detach", linked.to_str().unwrap()],
    );
    let workspace_dir = tempfile::tempdir().unwrap();
    let workspace = workspace_dir.path().canonicalize().unwrap();
    fs::write(
        workspace.join(".git"),
        fs::read(linked.join(".git")).unwrap(),
    )
    .unwrap();
    fs::write(workspace.join("local-only"), "").unwrap();
    fs::write(foreign.join(".git/worktrees/linked/commondir"), b"\0\n").unwrap();

    let marks = bytebite_code_checkpoint::workspace_tree::OpenWorkspace::open(&workspace)
        .unwrap()
        .git_marks(
            "",
            ["local-only".to_string()].into_iter(),
            std::time::Instant::now() + std::time::Duration::from_secs(5),
        );
    let marks = marks.unwrap_or_else(|error| panic!("the foreign commondir was read: {error}"));
    assert_eq!(marks.ignored, None);
    assert!(marks.deleted.is_empty());
}

/// `folder/*` leaves the folder itself in, so what a later rule keeps in it
/// is not hidden with the folder.
#[test]
fn a_folder_with_only_its_contents_ignored_is_not_ignored_itself() {
    let temp = repo();
    let root = temp.path().canonicalize().unwrap();
    for folder in ["partly", "ignored"] {
        fs::create_dir(root.join(folder)).unwrap();
        fs::write(root.join(folder).join("kept"), "").unwrap();
        fs::write(root.join(folder).join("dropped"), "").unwrap();
    }
    fs::write(
        root.join(".gitignore"),
        "partly/*\n!partly/kept\nignored/\n",
    )
    .unwrap();
    let marks = |folder: &str, names: &[&str]| {
        let marks = bytebite_code_checkpoint::workspace_tree::OpenWorkspace::open(&root)
            .unwrap()
            .git_marks(
                folder,
                names.iter().map(ToString::to_string),
                std::time::Instant::now() + std::time::Duration::from_secs(5),
            )
            .unwrap();
        let mut ignored: Vec<_> = marks.ignored.unwrap().into_iter().collect();
        ignored.sort();
        ignored
    };
    assert_eq!(marks("", &["partly", "ignored"]), ["ignored"]);
    assert_eq!(
        marks("partly", &["partly/kept", "partly/dropped"]),
        ["partly/dropped"]
    );
}

/// Git lists composed names on macOS and matches its rules against those; the
/// marks are given under the names on disk.
#[cfg(target_os = "macos")]
#[test]
fn a_decomposed_name_is_marked_ignored_by_a_composed_rule() {
    let temp = repo();
    let root = temp.path().canonicalize().unwrap();
    let on_disk = "cafe\u{301}";
    fs::write(root.join(on_disk), "").unwrap();
    fs::write(root.join(".gitignore"), "caf\u{e9}\n").unwrap();
    for (setting, expected) in [("true", 1), ("false", 0)] {
        git(&root, &["config", "core.precomposeunicode", setting]);
        let marks = bytebite_code_checkpoint::workspace_tree::OpenWorkspace::open(&root)
            .unwrap()
            .git_marks(
                "",
                [on_disk.to_string()].into_iter(),
                std::time::Instant::now() + std::time::Duration::from_secs(5),
            )
            .unwrap();
        let ignored = marks.ignored.unwrap();
        assert_eq!(ignored.len(), expected, "{setting}");
        assert_eq!(ignored.contains(on_disk), expected == 1, "{setting}");
    }
}

#[test]
fn oversized_status_keeps_complete_rows_and_marks_the_list_partial() {
    let temp = repo();
    let root = temp.path();
    // Let Git for Windows enumerate the deep fixture in the control query.
    git(root, &["config", "core.longpaths", "true"]);
    let folder = "scope".repeat(35);
    let nested = root
        .join(&folder)
        .join("d".repeat(175))
        .join("x".repeat(175));
    fs::create_dir_all(&nested).unwrap();
    for i in 0..2100 {
        fs::write(nested.join(format!("file-{i:04}")), "added\n").unwrap();
    }
    let status = git(root, &["status", "--porcelain=v2", "-z", "-uall"]);
    assert!(status.len() > 1024 * 1024);
    let WorkspaceChangesData::Ready { files, truncated } =
        read_workspace_changes(&root.join(&folder)).unwrap()
    else {
        panic!("Expected a partial Changes list");
    };
    assert!(truncated);
    assert_eq!(files.len(), 200);
    for (i, file) in files.iter().enumerate() {
        assert!(file.path.ends_with(&format!("/file-{i:04}")));
        assert!(!file.path.starts_with(&folder));
        assert_eq!(file.layer, Layer::Untracked);
        assert_eq!(file.additions, 1);
        assert!(file.patch.as_ref().unwrap().ends_with("+added\n"));
    }
}

#[test]
fn uncommitted_changes_name_each_path_once_and_compare_it_with_the_last_commit() {
    let temp = repo();
    let root = canonical(temp.path()).unwrap();
    for path in ["both", "gone", "replaced", "staged", "plain"] {
        fs::write(root.join(path), "one\ntwo\n").unwrap();
    }
    git(&root, &["add", "-A"]);
    git(&root, &["commit", "-qm", "baseline"]);
    for path in ["both", "staged", "plain"] {
        fs::write(root.join(path), "one\nstaged\n").unwrap();
    }
    fs::write(root.join("undone"), "new\n").unwrap();
    git(&root, &["add", "both", "staged", "undone"]);
    git(&root, &["rm", "-q", "replaced", "gone"]);
    // The second edit of this line replaces the staged one.
    fs::write(root.join("both"), "one\nlater\n").unwrap();
    fs::write(root.join("replaced"), "other\n").unwrap();
    fs::remove_file(root.join("undone")).unwrap();

    let read = |path: Option<&str>| {
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(15);
        let read = read_saved_session_uncommitted_until(&root, path, deadline).unwrap();
        let WorkspaceChangesData::Ready { files, .. } = read.data else {
            panic!("no list");
        };
        (files, read.partly_staged)
    };
    let (listed, partly) = read(None);
    let rows: Vec<_> = listed
        .iter()
        .map(|file| {
            (
                file.path.as_str(),
                file.layer.clone(),
                file.additions,
                file.deletions,
            )
        })
        .collect();
    assert_eq!(
        rows,
        [
            ("both", Layer::Unstaged, 1, 1),
            ("gone", Layer::Staged, 0, 2),
            ("plain", Layer::Unstaged, 1, 1),
            ("replaced", Layer::Unstaged, 1, 2),
            ("staged", Layer::Staged, 1, 1),
        ]
    );
    assert!(listed.iter().all(|file| file.patch.is_none()));
    assert_eq!(partly, ["both", "replaced"].map(String::from).into());

    let (one, _) = read(Some("both"));
    assert_eq!(one.len(), 1);
    let patch = one[0].patch.as_ref().unwrap();
    assert!(patch.ends_with(" one\n-two\n+later\n"), "{patch}");
    assert!(read(Some("missing")).0.is_empty());
    let replaced = read(Some("replaced")).0;
    let patch = replaced[0].patch.as_ref().unwrap();
    assert!(patch.ends_with("-one\n-two\n+other\n"), "{patch}");
    // Made again as it was, it is no change.
    fs::write(root.join("replaced"), "one\ntwo\n").unwrap();
    assert!(read(Some("replaced")).0.is_empty());
}

#[test]
fn a_partly_staged_file_reads_before_the_first_commit() {
    for format in ["sha1", "sha256"] {
        let temp = tempfile::tempdir().unwrap();
        let root = canonical(temp.path()).unwrap();
        git(&root, &["init", "-q", "--object-format", format]);
        fs::write(root.join("new"), "one\n").unwrap();
        git(&root, &["add", "new"]);
        fs::write(root.join("new"), "one\ntwo\n").unwrap();
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(15);
        let read = read_saved_session_uncommitted_until(&root, None, deadline).unwrap();
        let WorkspaceChangesData::Ready { files, .. } = read.data else {
            panic!("no list for {format}");
        };
        assert_eq!(files.len(), 1, "{format}");
        assert_eq!((files[0].additions, files[0].deletions), (2, 0), "{format}");
        assert!(read.partly_staged.contains("new"));
    }
}
