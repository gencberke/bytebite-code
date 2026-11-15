use sphyrna_checkpoint::read_workspace_changes;
use sphyrna_contracts::{
    WorkspaceChangeLayer as Layer, WorkspaceChangesData, WorkspacePatchAvailability as Availability,
};
use std::{fs, path::Path, process::Command};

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
    git(temp.path(), &["config", "user.name", "Sphyrna test"]);
    git(
        temp.path(),
        &["config", "user.email", "test@example.invalid"],
    );
    temp
}
fn files(root: &Path) -> Vec<sphyrna_contracts::WorkspaceFileChange> {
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
    fs::write(root.join("new\tfile.txt"), "new Ω\n").unwrap();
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
    assert!(changes.iter().any(
        |file| file.path == "new\tfile.txt" && file.patch.as_ref().unwrap().contains("+new Ω")
    ));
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
    let link = changes.iter().find(|file| file.path == "link").unwrap();
    assert!(!link.patch.as_ref().unwrap().contains("outside-secret"));
    assert!(link.patch.as_ref().unwrap().contains("/secret"));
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
