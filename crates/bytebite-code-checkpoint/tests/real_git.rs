// Checkpoint capture needs the Unix file-descriptor APIs; Windows reports it
// unavailable until W4. Some fixtures also use names Windows cannot create.
#![cfg(unix)]
use bytebite_code_checkpoint::{Checkpoint, CheckpointError, GitRepository, IgnoredFiles};
use std::{
    fs,
    path::Path,
    process::{Command, Output},
};
use tempfile::TempDir;

struct Repo {
    dir: TempDir,
}

impl Repo {
    fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        let repo = Self { dir };
        repo.git(&["init", "--quiet"]);
        repo
    }
    fn path(&self) -> &Path {
        self.dir.path()
    }
    fn output(&self, args: &[&str]) -> Output {
        Command::new("git")
            .current_dir(self.path())
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .env("GIT_CONFIG_GLOBAL", "/dev/null")
            .env("GIT_TERMINAL_PROMPT", "0")
            .env("GIT_OPTIONAL_LOCKS", "0")
            .args([
                "-c",
                "core.hooksPath=/dev/null",
                "-c",
                "commit.gpgsign=false",
            ])
            .args(args)
            .output()
            .unwrap()
    }
    fn git(&self, args: &[&str]) -> Vec<u8> {
        let result = self.output(args);
        assert!(
            result.status.success(),
            "git {args:?}: {}",
            String::from_utf8_lossy(&result.stderr)
        );
        result.stdout
    }
    fn write(&self, path: &str, contents: impl AsRef<[u8]>) {
        fs::write(self.path().join(path), contents).unwrap();
    }
    fn commit(&self) {
        self.git(&[
            "-c",
            "user.name=Test",
            "-c",
            "user.email=test@example.invalid",
            "commit",
            "-qm",
            "base",
        ]);
    }
    fn open(&self) -> GitRepository {
        GitRepository::discover(self.path()).unwrap().unwrap()
    }
    fn blob(&self, checkpoint: &Checkpoint, path: &str) -> Vec<u8> {
        self.git(&["cat-file", "blob", &format!("{}:{path}", checkpoint.tree())])
    }
    fn branch_and_index(&self) -> (Vec<u8>, Vec<u8>) {
        (
            self.git(&["rev-parse", "HEAD"]),
            fs::read(self.path().join(".git/index")).unwrap(),
        )
    }
}

#[test]
fn snapshots_and_diffs_preserve_user_branch_index_and_exact_file_bytes() {
    let repo = Repo::new();
    repo.write(".gitignore", "*.ignored\n");
    repo.write(
        ".gitattributes",
        "*.txt text eol=lf\n*.dat filter=checkpoint-test\n",
    );
    repo.write("text.txt", b"original\n");
    repo.write("binary.dat", [0, 1, 2, 255]);
    repo.write("remove.txt", b"gone\n");
    repo.git(&[
        "add",
        ".gitignore",
        ".gitattributes",
        "text.txt",
        "binary.dat",
        "remove.txt",
    ]);
    repo.commit();
    repo.write("text.txt", b"staged\n");
    repo.git(&["add", "text.txt"]);
    repo.write("text.txt", b"pre-existing\r\n");
    repo.write("secret.ignored", b"ignored");
    repo.write("untracked.txt", b"before\r\n");

    // If invoked, either Git filter or the reference-transaction hook leaves
    // a marker. The library must neither transform data nor run those hooks.
    repo.git(&[
        "config",
        "--local",
        "filter.checkpoint-test.clean",
        "touch filter-ran; cat",
    ]);
    let hook = repo.path().join(".git/hooks/reference-transaction");
    fs::write(&hook, "#!/bin/sh\ntouch hook-ran\n").unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&hook, fs::Permissions::from_mode(0o755)).unwrap();
    }

    let repository = repo.open();
    let before_state = repo.branch_and_index();
    let baseline = repository
        .capture(IgnoredFiles::RespectGitExcludes)
        .unwrap();
    assert_eq!(repo.branch_and_index(), before_state);
    assert_eq!(repo.blob(&baseline, "text.txt"), b"pre-existing\r\n");
    assert_eq!(repo.blob(&baseline, "untracked.txt"), b"before\r\n");
    assert!(
        !repo
            .output(&[
                "cat-file",
                "-e",
                &format!("{}:secret.ignored", baseline.tree())
            ])
            .status
            .success()
    );
    assert!(!repo.path().join("filter-ran").exists());
    assert!(!repo.path().join("hook-ran").exists());

    repo.write("text.txt", b"after\r\n");
    repo.write("binary.dat", [0, 9, 8, 255]);
    repo.write("empty.txt", b"");
    fs::remove_file(repo.path().join("remove.txt")).unwrap();
    let after_state = repo.branch_and_index();
    let after = repository
        .capture(IgnoredFiles::RespectGitExcludes)
        .unwrap();
    assert_eq!(repo.branch_and_index(), after_state);
    assert_eq!(repo.blob(&after, "binary.dat"), [0, 9, 8, 255]);
    assert_eq!(repo.blob(&after, "empty.txt"), b"");
    let patch = repository.diff(&baseline, &after).unwrap();
    let patch = String::from_utf8(patch).unwrap();
    assert!(patch.contains("-pre-existing\r\n"), "{patch}");
    assert!(patch.contains("+after\r\n"), "{patch}");
    assert!(patch.contains("GIT binary patch"), "{patch}");
    assert!(
        patch.contains("diff --git a/remove.txt b/remove.txt"),
        "{patch}"
    );
    assert!(patch.contains("-gone"), "{patch}");
    assert!(
        patch.contains("diff --git a/empty.txt b/empty.txt"),
        "{patch}"
    );
    assert!(repository.diff(&after, &after).unwrap().is_empty());
    assert_eq!(repository.load(baseline.reference()).unwrap(), baseline);
    assert_eq!(repository.load(after.reference()).unwrap(), after);
    repo.git(&["pack-refs", "--all"]);
    assert_eq!(repository.load(baseline.reference()).unwrap(), baseline);
    assert_eq!(repository.load(after.reference()).unwrap(), after);
    assert!(!repo.path().join("filter-ran").exists());
    assert!(!repo.path().join("hook-ran").exists());
}

#[test]
fn ignored_files_are_an_explicit_capture_choice() {
    let repo = Repo::new();
    repo.write(".gitignore", "*.ignored\n");
    repo.write("secret.ignored", "secret");
    let repository = repo.open();
    let omitted = repository
        .capture(IgnoredFiles::RespectGitExcludes)
        .unwrap();
    let included = repository.capture(IgnoredFiles::Include).unwrap();
    assert!(
        !repo
            .output(&[
                "cat-file",
                "-e",
                &format!("{}:secret.ignored", omitted.tree())
            ])
            .status
            .success()
    );
    assert_eq!(repo.blob(&included, "secret.ignored"), b"secret");
    let patch = repository.diff(&omitted, &included).unwrap();
    assert!(String::from_utf8_lossy(&patch).contains("+secret"));
}

#[test]
fn discovery_unborn_repositories_and_scope_errors_are_explicit() {
    let dir = tempfile::tempdir().unwrap();
    assert!(GitRepository::discover(dir.path()).unwrap().is_none());
    assert!(GitRepository::discover(&dir.path().join("missing")).is_err());
    let output = Command::new("git")
        .current_dir(dir.path())
        .args(["init", "--quiet"])
        .output()
        .unwrap();
    assert!(output.status.success());
    let repository = GitRepository::discover(dir.path()).unwrap().unwrap();
    let empty = repository
        .capture(IgnoredFiles::RespectGitExcludes)
        .unwrap();
    assert!(repository.diff(&empty, &empty).unwrap().is_empty());
    fs::create_dir(dir.path().join("nested")).unwrap();
    let nested = GitRepository::discover(&dir.path().join("nested"))
        .unwrap()
        .unwrap();
    assert_eq!(nested.root(), repository.root());
    assert!(matches!(
        nested.capture(IgnoredFiles::RespectGitExcludes),
        Err(CheckpointError::Unsupported(_))
    ));
    assert!(matches!(
        nested.load(empty.reference()),
        Err(CheckpointError::Unsupported(_))
    ));
    assert!(matches!(
        nested.diff(&empty, &empty),
        Err(CheckpointError::Unsupported(_))
    ));
    assert!(matches!(
        repository.load("refs/heads/main"),
        Err(CheckpointError::Invalid(_))
    ));
    let missing = "refs/bytebite-code/checkpoints/00000000-0000-0000-0000-000000000000";
    assert!(matches!(
        repository.load(missing),
        Err(CheckpointError::Git { .. })
    ));
}

#[test]
fn linked_worktree_capture_preserves_both_worktree_indexes_and_branches() {
    let repo = Repo::new();
    repo.write("file.txt", "base\n");
    repo.git(&["add", "file.txt"]);
    repo.commit();
    let linked = tempfile::tempdir().unwrap();
    repo.git(&[
        "worktree",
        "add",
        "--quiet",
        "-b",
        "linked-test",
        linked.path().to_str().unwrap(),
        "HEAD",
    ]);
    fs::write(linked.path().join("file.txt"), b"linked edit\n").unwrap();
    let main_before = repo.branch_and_index();
    let git_at_linked = |args: &[&str]| {
        let output = Command::new("git")
            .current_dir(linked.path())
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .env("GIT_CONFIG_GLOBAL", "/dev/null")
            .env("GIT_OPTIONAL_LOCKS", "0")
            .args(args)
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        output.stdout
    };
    let index = String::from_utf8(git_at_linked(&["rev-parse", "--git-path", "index"])).unwrap();
    let index = linked.path().join(index.trim());
    let linked_index = fs::read(&index).unwrap();
    let linked_head = git_at_linked(&["rev-parse", "HEAD"]);
    let repository = GitRepository::discover(linked.path()).unwrap().unwrap();
    let checkpoint = repository
        .capture(IgnoredFiles::RespectGitExcludes)
        .unwrap();
    assert_eq!(
        git_at_linked(&[
            "cat-file",
            "blob",
            &format!("{}:file.txt", checkpoint.tree())
        ]),
        b"linked edit\n"
    );
    assert_eq!(git_at_linked(&["rev-parse", "HEAD"]), linked_head);
    assert_eq!(fs::read(index).unwrap(), linked_index);
    assert_eq!(repo.branch_and_index(), main_before);
}

#[test]
fn unmerged_index_and_submodules_fail_without_creating_a_checkpoint() {
    let repo = Repo::new();
    repo.write("file.txt", "base\n");
    repo.git(&["add", "file.txt"]);
    repo.commit();
    let head = String::from_utf8(repo.git(&["rev-parse", "HEAD"]))
        .unwrap()
        .trim()
        .to_owned();
    repo.git(&[
        "update-index",
        "--add",
        "--cacheinfo",
        &format!("160000,{head},nested"),
    ]);
    let repository = repo.open();
    let index = fs::read(repo.path().join(".git/index")).unwrap();
    assert!(
        matches!(repository.capture(IgnoredFiles::RespectGitExcludes), Err(CheckpointError::Unsupported(message)) if message.contains("submodule"))
    );
    assert_eq!(fs::read(repo.path().join(".git/index")).unwrap(), index);
    assert!(
        repo.git(&["for-each-ref", "refs/bytebite-code/checkpoints/"])
            .is_empty()
    );
    repo.git(&["update-index", "--force-remove", "nested"]);
    let blob = String::from_utf8(repo.git(&["rev-parse", "HEAD:file.txt"]))
        .unwrap()
        .trim()
        .to_owned();
    let mut child = Command::new("git")
        .current_dir(repo.path())
        .args(["update-index", "--index-info"])
        .stdin(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    use std::io::Write;
    write!(child.stdin.take().unwrap(), "0 0000000000000000000000000000000000000000\tfile.txt\n100644 {blob} 1\tfile.txt\n100644 {blob} 2\tfile.txt\n").unwrap();
    assert!(child.wait().unwrap().success());
    let index = fs::read(repo.path().join(".git/index")).unwrap();
    assert!(
        matches!(repository.capture(IgnoredFiles::RespectGitExcludes), Err(CheckpointError::Unsupported(message)) if message.contains("unmerged"))
    );
    assert_eq!(fs::read(repo.path().join(".git/index")).unwrap(), index);
    assert!(
        repo.git(&["for-each-ref", "refs/bytebite-code/checkpoints/"])
            .is_empty()
    );
}

#[test]
fn reference_write_failure_is_reported_and_preserves_branch_and_index() {
    let repo = Repo::new();
    repo.write("file.txt", "base\n");
    repo.git(&["add", "file.txt"]);
    repo.commit();
    let state = repo.branch_and_index();
    fs::create_dir_all(repo.path().join(".git/refs/bytebite-code")).unwrap();
    fs::write(
        repo.path().join(".git/refs/bytebite-code/checkpoints"),
        "blocker",
    )
    .unwrap();
    let error = repo
        .open()
        .capture(IgnoredFiles::RespectGitExcludes)
        .unwrap_err();
    assert!(
        matches!(&error, CheckpointError::Io { operation, source }
        if operation == "open checkpoint ref namespace" && source.raw_os_error().is_some()),
        "{error}"
    );
    assert_eq!(repo.branch_and_index(), state);
    assert_eq!(fs::read(repo.path().join("file.txt")).unwrap(), b"base\n");
}

#[test]
fn sha256_repositories_support_capture_and_diff() {
    let dir = tempfile::tempdir().unwrap();
    let result = Command::new("git")
        .current_dir(dir.path())
        .args(["init", "--quiet", "--object-format=sha256"])
        .output()
        .unwrap();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    let repo = GitRepository::discover(dir.path()).unwrap().unwrap();
    let before = repo.capture(IgnoredFiles::RespectGitExcludes).unwrap();
    fs::write(dir.path().join("new.txt"), b"new\n").unwrap();
    let after = repo.capture(IgnoredFiles::RespectGitExcludes).unwrap();
    assert_eq!(before.tree().len(), 64);
    assert_eq!(after.tree().len(), 64);
    assert!(String::from_utf8_lossy(&repo.diff(&before, &after).unwrap()).contains("+new"));
    assert_eq!(repo.load(after.reference()).unwrap(), after);
}

#[test]
fn replacement_refs_cannot_change_the_contents_compared_by_checkpoints() {
    let repo = Repo::new();
    let repository = repo.open();
    repo.write("file.txt", "before\n");
    let before = repository
        .capture(IgnoredFiles::RespectGitExcludes)
        .unwrap();
    repo.write("file.txt", "after\n");
    let after = repository
        .capture(IgnoredFiles::RespectGitExcludes)
        .unwrap();
    repo.git(&["replace", before.tree(), after.tree()]);
    let patch = repository.diff(&before, &after).unwrap();
    let patch = String::from_utf8(patch).unwrap();
    assert!(patch.contains("-before"), "{patch}");
    assert!(patch.contains("+after"), "{patch}");
}

#[test]
fn inherited_git_environment_cannot_redirect_capture() {
    if let Some(root) = std::env::var_os("BYTEBITE_CODE_CHECKPOINT_TEST_ROOT") {
        let root = Path::new(&root);
        let repo = GitRepository::discover(root).unwrap().unwrap();
        assert_eq!(repo.root(), root.canonicalize().unwrap());
        let checkpoint = repo.capture(IgnoredFiles::RespectGitExcludes).unwrap();
        let output = Command::new("git")
            .current_dir(root)
            .env_remove("GIT_DIR")
            .env_remove("GIT_WORK_TREE")
            .env_remove("GIT_INDEX_FILE")
            .env_remove("GIT_OBJECT_DIRECTORY")
            .env_remove("GIT_CONFIG_COUNT")
            .env_remove("GIT_CONFIG_KEY_0")
            .env_remove("GIT_CONFIG_VALUE_0")
            .args([
                "cat-file",
                "blob",
                &format!("{}:target.txt", checkpoint.tree()),
            ])
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        assert_eq!(output.stdout, b"target\n");
        // Proves to the parent that this child ran the fixture to its end.
        let completed = std::env::var_os("BYTEBITE_CODE_CHECKPOINT_TEST_COMPLETED").unwrap();
        fs::write(completed, "yes").unwrap();
        return;
    }
    let target = Repo::new();
    let other = Repo::new();
    let proof = tempfile::tempdir().unwrap();
    let completed = proof.path().join("fixture-completed");
    target.write("target.txt", "target\n");
    other.write("other.txt", "other\n");
    let output = Command::new(std::env::current_exe().unwrap())
        .args([
            "--exact",
            "inherited_git_environment_cannot_redirect_capture",
            "--nocapture",
        ])
        .env("BYTEBITE_CODE_CHECKPOINT_TEST_ROOT", target.path())
        .env("BYTEBITE_CODE_CHECKPOINT_TEST_COMPLETED", &completed)
        .env("GIT_DIR", other.path().join(".git"))
        .env("GIT_WORK_TREE", other.path())
        .env("GIT_INDEX_FILE", other.path().join(".git/index"))
        .env("GIT_OBJECT_DIRECTORY", other.path().join(".git/objects"))
        .env("GIT_CONFIG_COUNT", "1")
        .env("GIT_CONFIG_KEY_0", "core.bare")
        .env("GIT_CONFIG_VALUE_0", "true")
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(
        completed.exists(),
        "the child process did not run the inherited-environment fixture"
    );
    assert!(!other.path().join(".git/refs/bytebite-code").exists());
}

#[cfg(unix)]
#[test]
fn filenames_symlinks_and_executable_modes_remain_exact() {
    use std::os::unix::fs::{PermissionsExt, symlink};
    let repo = Repo::new();
    repo.write("script", "echo hello\n");
    fs::set_permissions(
        repo.path().join("script"),
        fs::Permissions::from_mode(0o755),
    )
    .unwrap();
    symlink("../outside\nname", repo.path().join("link")).unwrap();
    let strange = "odd-\t\nname";
    fs::write(repo.path().join(strange), b"literal").unwrap();
    let checkpoint = repo
        .open()
        .capture(IgnoredFiles::RespectGitExcludes)
        .unwrap();
    assert_eq!(repo.blob(&checkpoint, "link"), b"../outside\nname");
    let tree = repo.git(&["ls-tree", "-r", "-z", checkpoint.tree()]);
    assert!(
        tree.windows(b"100755 blob ".len())
            .any(|window| window == b"100755 blob ")
    );
    assert!(
        tree.windows(b"120000 blob ".len())
            .any(|window| window == b"120000 blob ")
    );
    assert!(
        tree.windows(b"odd-\t\nname\0".len())
            .any(|window| window == b"odd-\t\nname\0")
    );
}

#[cfg(unix)]
#[test]
fn nested_repositories_and_symlinked_tracked_parents_do_not_expose_other_files() {
    use std::os::unix::fs::symlink;
    let repo = Repo::new();
    fs::create_dir(repo.path().join("folder")).unwrap();
    fs::write(repo.path().join("folder/tracked"), b"tracked").unwrap();
    repo.git(&["add", "folder/tracked"]);
    repo.commit();
    let outside = tempfile::tempdir().unwrap();
    fs::write(outside.path().join("tracked"), b"outside-secret").unwrap();
    fs::remove_dir_all(repo.path().join("folder")).unwrap();
    symlink(outside.path(), repo.path().join("folder")).unwrap();
    let repository = repo.open();
    let checkpoint = repository
        .capture(IgnoredFiles::RespectGitExcludes)
        .unwrap();
    assert_eq!(
        repo.blob(&checkpoint, "folder"),
        outside.path().as_os_str().as_encoded_bytes()
    );
    assert!(
        !repo
            .output(&[
                "cat-file",
                "-e",
                &format!("{}:folder/tracked", checkpoint.tree())
            ])
            .status
            .success()
    );
    fs::remove_file(repo.path().join("folder")).unwrap();
    fs::create_dir(repo.path().join("inner")).unwrap();
    let result = Command::new("git")
        .current_dir(repo.path().join("inner"))
        .args(["init", "--quiet"])
        .output()
        .unwrap();
    assert!(result.status.success());
    fs::write(repo.path().join("inner/file"), b"nested").unwrap();
    assert!(
        matches!(repository.capture(IgnoredFiles::RespectGitExcludes), Err(CheckpointError::Unsupported(message)) if message.contains("nested Git repository"))
    );
}

#[cfg(unix)]
#[test]
fn unreadable_untracked_directory_is_reported_as_incomplete() {
    use std::os::unix::fs::PermissionsExt;
    // Root can still read mode-000 directories, so it cannot exercise this
    // case. Fail visibly instead of reporting a pass that checked nothing.
    assert_ne!(
        unsafe { libc::geteuid() },
        0,
        "run this test as a non-root user: root reads mode-000 directories"
    );
    let repo = Repo::new();
    let restricted = repo.path().join("restricted");
    fs::create_dir(&restricted).unwrap();
    fs::write(restricted.join("file"), b"hidden").unwrap();
    fs::set_permissions(&restricted, fs::Permissions::from_mode(0o000)).unwrap();
    let result = repo.open().capture(IgnoredFiles::RespectGitExcludes);
    fs::set_permissions(&restricted, fs::Permissions::from_mode(0o700)).unwrap();
    assert!(
        matches!(
            result,
            Err(CheckpointError::Incomplete(_)) | Err(CheckpointError::Io { .. })
        ),
        "{result:?}"
    );
    assert!(
        repo.git(&["for-each-ref", "refs/bytebite-code/checkpoints/"])
            .is_empty()
    );
}

#[cfg(unix)]
#[test]
fn untracked_special_file_fails_instead_of_disappearing_from_the_snapshot() {
    use std::{ffi::CString, os::unix::ffi::OsStrExt};
    let repo = Repo::new();
    let fifo = repo.path().join("pipe");
    let name = CString::new(fifo.as_os_str().as_bytes()).unwrap();
    // SAFETY: `name` is a valid NUL-terminated path in this disposable repository.
    assert_eq!(unsafe { libc::mkfifo(name.as_ptr(), 0o600) }, 0);
    let result = repo.open().capture(IgnoredFiles::RespectGitExcludes);
    assert!(
        matches!(result, Err(CheckpointError::Unsupported(_))),
        "{result:?}"
    );
    assert!(
        repo.git(&["for-each-ref", "refs/bytebite-code/checkpoints/"])
            .is_empty()
    );
}

#[cfg(unix)]
#[test]
fn ignored_special_entries_are_skipped_only_when_the_policy_excludes_them() {
    use std::{
        ffi::CString,
        os::unix::{ffi::OsStrExt, fs::PermissionsExt},
    };
    let repo = Repo::new();
    repo.write(".gitignore", "ignored/\n*.ignored\n");
    fs::create_dir(repo.path().join("ignored")).unwrap();
    repo.write("ignored/tracked.txt", "tracked despite ignore");
    repo.git(&["add", "-f", "ignored/tracked.txt"]);
    let fifo = repo.path().join("file.ignored");
    let name = CString::new(fifo.as_os_str().as_bytes()).unwrap();
    // SAFETY: `name` refers only to this disposable repository.
    assert_eq!(unsafe { libc::mkfifo(name.as_ptr(), 0o600) }, 0);
    fs::create_dir(repo.path().join("blocked.ignored")).unwrap();
    fs::set_permissions(
        repo.path().join("blocked.ignored"),
        fs::Permissions::from_mode(0o000),
    )
    .unwrap();
    let repository = repo.open();
    let captured = repository.capture(IgnoredFiles::RespectGitExcludes);
    fs::set_permissions(
        repo.path().join("blocked.ignored"),
        fs::Permissions::from_mode(0o700),
    )
    .unwrap();
    let captured = captured.unwrap();
    assert_eq!(
        repo.blob(&captured, "ignored/tracked.txt"),
        b"tracked despite ignore"
    );
    assert!(matches!(
        repository.capture(IgnoredFiles::Include),
        Err(CheckpointError::Unsupported(_))
    ));
}

#[cfg(target_os = "linux")]
#[test]
fn non_utf8_git_paths_are_captured_without_loss() {
    use std::{ffi::OsString, os::unix::ffi::OsStringExt};
    let repo = Repo::new();
    let strange = OsString::from_vec(b"odd-\xff\nname".to_vec());
    fs::write(repo.path().join(strange), b"literal").unwrap();
    let checkpoint = repo
        .open()
        .capture(IgnoredFiles::RespectGitExcludes)
        .unwrap();
    let tree = repo.git(&["ls-tree", "-r", "-z", checkpoint.tree()]);
    assert!(
        tree.windows(b"odd-\xff\nname\0".len())
            .any(|window| window == b"odd-\xff\nname\0")
    );
}

#[cfg(unix)]
fn git_in(path: &Path, args: &[&str]) -> Output {
    Command::new("git")
        .current_dir(path)
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_TERMINAL_PROMPT", "0")
        .env("GIT_OPTIONAL_LOCKS", "0")
        .args([
            "-c",
            "core.hooksPath=/dev/null",
            "-c",
            "commit.gpgsign=false",
        ])
        .args(args)
        .output()
        .unwrap()
}

#[cfg(unix)]
fn git_ok(path: &Path, args: &[&str]) -> Vec<u8> {
    let output = git_in(path, args);
    assert!(
        output.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    output.stdout
}

#[cfg(unix)]
fn initialize(path: &Path, name: &str, content: &[u8]) {
    fs::create_dir(path).unwrap();
    git_ok(path, &["init", "--quiet"]);
    fs::write(path.join(name), content).unwrap();
}

#[cfg(unix)]
fn assert_no_checkpoint_in(path: &Path, untracked: &str) {
    assert!(git_ok(path, &["for-each-ref", "refs/bytebite-code/checkpoints/"]).is_empty());
    let hash =
        String::from_utf8(git_ok(path, &["hash-object", "--no-filters", untracked])).unwrap();
    assert!(
        !git_in(path, &["cat-file", "-e", hash.trim()])
            .status
            .success()
    );
}

#[cfg(unix)]
#[test]
fn replaced_workspace_root_cannot_redirect_capture_or_write_to_another_repository() {
    use std::os::unix::fs::symlink;
    let dir = tempfile::tempdir().unwrap();
    let a = dir.path().join("a");
    let b = dir.path().join("b");
    initialize(&a, "selected.txt", b"selected");
    initialize(&b, "private.txt", b"private");
    let handle = GitRepository::discover(&a).unwrap().unwrap();
    fs::rename(&a, dir.path().join("a-moved")).unwrap();
    symlink(&b, &a).unwrap();
    assert!(handle.capture(IgnoredFiles::RespectGitExcludes).is_err());
    assert_no_checkpoint_in(&b, "private.txt");
}

#[cfg(unix)]
#[test]
fn replaced_git_directory_cannot_redirect_capture_load_or_diff() {
    use std::os::unix::fs::symlink;
    let dir = tempfile::tempdir().unwrap();
    let a = dir.path().join("a");
    let b = dir.path().join("b");
    initialize(&a, "selected.txt", b"selected");
    initialize(&b, "private.txt", b"private");
    let handle = GitRepository::discover(&a).unwrap().unwrap();
    let checkpoint = handle.capture(IgnoredFiles::RespectGitExcludes).unwrap();
    fs::rename(a.join(".git"), dir.path().join("a-git-moved")).unwrap();
    symlink(b.join(".git"), a.join(".git")).unwrap();
    assert!(handle.capture(IgnoredFiles::RespectGitExcludes).is_err());
    assert!(handle.load(checkpoint.reference()).is_err());
    assert!(handle.diff(&checkpoint, &checkpoint).is_err());
    assert_no_checkpoint_in(&b, "private.txt");
}

#[cfg(unix)]
fn linked_repositories(
    dir: &Path,
) -> (
    std::path::PathBuf,
    std::path::PathBuf,
    std::path::PathBuf,
    std::path::PathBuf,
) {
    let a = dir.join("a");
    let b = dir.join("b");
    let linked_a = dir.join("linked-a");
    let linked_b = dir.join("linked-b");
    initialize(&a, "a.txt", b"a");
    initialize(&b, "b.txt", b"b");
    for (root, file) in [(&a, "a.txt"), (&b, "b.txt")] {
        git_ok(root, &["add", file]);
        git_ok(
            root,
            &[
                "-c",
                "user.name=Test",
                "-c",
                "user.email=test@example.invalid",
                "commit",
                "-qm",
                "base",
            ],
        );
    }
    git_ok(
        &a,
        &[
            "worktree",
            "add",
            "--quiet",
            "-b",
            "linked-a",
            linked_a.to_str().unwrap(),
            "HEAD",
        ],
    );
    git_ok(
        &b,
        &[
            "worktree",
            "add",
            "--quiet",
            "-b",
            "linked-b",
            linked_b.to_str().unwrap(),
            "HEAD",
        ],
    );
    fs::write(linked_b.join("private.txt"), b"private").unwrap();
    (a, b, linked_a, linked_b)
}

#[cfg(unix)]
#[test]
fn changed_linked_worktree_gitfile_is_refused_before_writing_another_repository() {
    let dir = tempfile::tempdir().unwrap();
    let (_a, b, linked_a, linked_b) = linked_repositories(dir.path());
    let handle = GitRepository::discover(&linked_a).unwrap().unwrap();
    let b_gitfile = fs::read(linked_b.join(".git")).unwrap();
    // Overwrite the same inode to exercise content binding, not only inode checks.
    fs::write(linked_a.join(".git"), b_gitfile).unwrap();
    assert!(handle.capture(IgnoredFiles::RespectGitExcludes).is_err());
    assert_no_checkpoint_in(&b, "../linked-a/a.txt");
}

#[cfg(unix)]
#[test]
fn changed_linked_worktree_common_directory_is_refused_without_ref_writes() {
    let dir = tempfile::tempdir().unwrap();
    let (_a, b, linked_a, _linked_b) = linked_repositories(dir.path());
    let handle = GitRepository::discover(&linked_a).unwrap().unwrap();
    let gitdir =
        String::from_utf8(git_ok(&linked_a, &["rev-parse", "--absolute-git-dir"])).unwrap();
    fs::write(
        Path::new(gitdir.trim()).join("commondir"),
        format!("{}\n", b.join(".git").display()),
    )
    .unwrap();
    assert!(handle.capture(IgnoredFiles::RespectGitExcludes).is_err());
    assert_no_checkpoint_in(&b, "../linked-a/a.txt");
}

#[cfg(unix)]
#[test]
fn ignored_directory_with_tracked_descendant_does_not_hide_nested_repository() {
    let repo = Repo::new();
    repo.write(".gitignore", "ignored/\n");
    fs::create_dir(repo.path().join("ignored")).unwrap();
    repo.write("ignored/tracked.txt", b"tracked");
    repo.git(&["add", "-f", "ignored/tracked.txt"]);
    git_ok(&repo.path().join("ignored"), &["init", "--quiet"]);
    let result = repo.open().capture(IgnoredFiles::RespectGitExcludes);
    assert!(
        matches!(result, Err(CheckpointError::Unsupported(message)) if message.contains("nested Git repository"))
    );
    assert!(
        repo.git(&["for-each-ref", "refs/bytebite-code/checkpoints/"])
            .is_empty()
    );
}

#[cfg(unix)]
#[test]
fn replaced_object_directory_cannot_write_objects_in_another_repository() {
    use std::os::unix::fs::symlink;
    let dir = tempfile::tempdir().unwrap();
    let a = dir.path().join("a");
    let b = dir.path().join("b");
    initialize(&a, "selected.txt", b"uniquely-selected");
    initialize(&b, "private.txt", b"private");
    let handle = GitRepository::discover(&a).unwrap().unwrap();
    fs::rename(a.join(".git/objects"), dir.path().join("objects-moved")).unwrap();
    symlink(b.join(".git/objects"), a.join(".git/objects")).unwrap();
    let hash = String::from_utf8(git_ok(
        &b,
        &["hash-object", "--no-filters", "../a/selected.txt"],
    ))
    .unwrap();
    let result = handle.capture(IgnoredFiles::RespectGitExcludes);
    assert!(
        !git_in(&b, &["cat-file", "-e", hash.trim()])
            .status
            .success(),
        "foreign object database was modified"
    );
    assert!(result.is_err());
}

#[cfg(unix)]
#[test]
fn symlinked_object_bucket_cannot_write_blobs_in_another_repository() {
    use std::os::unix::fs::symlink;
    let dir = tempfile::tempdir().unwrap();
    let a = dir.path().join("a");
    let b = dir.path().join("b");
    initialize(&a, "selected.txt", b"uniquely-selected");
    initialize(&b, "private.txt", b"private");
    let handle = GitRepository::discover(&a).unwrap().unwrap();
    let hash = String::from_utf8(git_ok(
        &b,
        &["hash-object", "--no-filters", "../a/selected.txt"],
    ))
    .unwrap();
    let hash = hash.trim();
    fs::create_dir(b.join(".git/objects").join(&hash[..2])).unwrap();
    symlink(
        b.join(".git/objects").join(&hash[..2]),
        a.join(".git/objects").join(&hash[..2]),
    )
    .unwrap();
    let result = handle.capture(IgnoredFiles::RespectGitExcludes);
    assert!(
        !git_in(&b, &["cat-file", "-e", hash]).status.success(),
        "foreign object bucket was modified"
    );
    assert!(result.is_err());
}

#[cfg(unix)]
#[test]
fn symlinked_checkpoint_namespace_cannot_create_refs_in_another_repository() {
    use std::os::unix::fs::symlink;
    let dir = tempfile::tempdir().unwrap();
    let a = dir.path().join("a");
    let b = dir.path().join("b");
    initialize(&a, "selected.txt", b"selected");
    initialize(&b, "private.txt", b"private");
    let handle = GitRepository::discover(&a).unwrap().unwrap();
    fs::create_dir(b.join(".git/refs/bytebite-code")).unwrap();
    symlink(
        b.join(".git/refs/bytebite-code"),
        a.join(".git/refs/bytebite-code"),
    )
    .unwrap();
    let result = handle.capture(IgnoredFiles::RespectGitExcludes);
    assert!(
        git_ok(&b, &["for-each-ref", "refs/bytebite-code/checkpoints/"]).is_empty(),
        "foreign ref namespace was modified"
    );
    assert!(result.is_err());
}

#[cfg(unix)]
#[test]
fn replaced_refs_directory_cannot_create_refs_in_another_repository() {
    use std::os::unix::fs::symlink;
    let dir = tempfile::tempdir().unwrap();
    let a = dir.path().join("a");
    let b = dir.path().join("b");
    initialize(&a, "selected.txt", b"selected");
    initialize(&b, "private.txt", b"private");
    let handle = GitRepository::discover(&a).unwrap().unwrap();
    fs::rename(a.join(".git/refs"), dir.path().join("refs-moved")).unwrap();
    symlink(b.join(".git/refs"), a.join(".git/refs")).unwrap();
    let result = handle.capture(IgnoredFiles::RespectGitExcludes);
    assert!(
        git_ok(&b, &["for-each-ref", "refs/bytebite-code/checkpoints/"]).is_empty(),
        "foreign ref directory was modified"
    );
    assert!(result.is_err());
}

// Run a Git wrapper in a separate test process so changing PATH does not affect
// parallel tests. The wrapper mutates a directory after Git has been spawned.
#[cfg(unix)]
fn capture_with_git_directory_swap(test_name: &str, swap_stage: &str, namespace: bool) {
    use std::{os::unix::fs::PermissionsExt, path::PathBuf};
    if std::env::var_os("BYTEBITE_CODE_SWAP_CHILD").is_some() {
        let a = PathBuf::from(std::env::var_os("BYTEBITE_CODE_SWAP_REPO").unwrap());
        let marker = PathBuf::from(std::env::var_os("BYTEBITE_CODE_SWAP_DONE").unwrap());
        let repository = GitRepository::discover(&a).unwrap().unwrap();
        let result = repository.capture(IgnoredFiles::RespectGitExcludes);
        assert!(marker.exists(), "Git wrapper did not run the substitution");
        assert!(
            result.is_err(),
            "capture unexpectedly succeeded: {result:?}"
        );
        // Proves to the parent that this child ran the fixture to its end.
        fs::write(
            std::env::var_os("BYTEBITE_CODE_SWAP_COMPLETED").unwrap(),
            "yes",
        )
        .unwrap();
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let a = dir.path().join("a");
    let b = dir.path().join("b");
    initialize(&a, "selected.txt", b"uniquely-selected");
    initialize(&b, "private.txt", b"private");
    let wrapper_dir = dir.path().join("bin");
    fs::create_dir(&wrapper_dir).unwrap();
    let wrapper = wrapper_dir.join("git");
    fs::write(
        &wrapper,
        b"#!/bin/sh\nfor argument do\n  if [ \"$argument\" = \"$BYTEBITE_CODE_SWAP_STAGE\" ] && [ ! -e \"$BYTEBITE_CODE_SWAP_DONE\" ]; then\n    /bin/mv \"$BYTEBITE_CODE_SWAP_OLD\" \"$BYTEBITE_CODE_SWAP_SAVED\" || exit 92\n    /bin/ln -s \"$BYTEBITE_CODE_SWAP_NEW\" \"$BYTEBITE_CODE_SWAP_OLD\" || exit 93\n    : > \"$BYTEBITE_CODE_SWAP_DONE\"\n    break\n  fi\ndone\nexec \"$BYTEBITE_CODE_REAL_GIT\" \"$@\"\n",
    )
    .unwrap();
    fs::set_permissions(&wrapper, fs::Permissions::from_mode(0o755)).unwrap();
    let real_git = std::env::split_paths(&std::env::var_os("PATH").unwrap())
        .map(|dir| dir.join("git"))
        .find(|path| path.is_file())
        .expect("Git must be on PATH");
    let (old, new) = if namespace {
        fs::create_dir(b.join(".git/refs/bytebite-code")).unwrap();
        (
            a.join(".git/refs/bytebite-code"),
            b.join(".git/refs/bytebite-code"),
        )
    } else {
        (a.clone(), b.clone())
    };
    let output = Command::new(std::env::current_exe().unwrap())
        .args(["--exact", test_name, "--nocapture"])
        .env("PATH", &wrapper_dir)
        .env("BYTEBITE_CODE_SWAP_CHILD", "1")
        .env("BYTEBITE_CODE_SWAP_REPO", &a)
        .env("BYTEBITE_CODE_SWAP_STAGE", swap_stage)
        .env("BYTEBITE_CODE_SWAP_OLD", old)
        .env("BYTEBITE_CODE_SWAP_SAVED", dir.path().join("saved"))
        .env("BYTEBITE_CODE_SWAP_NEW", new)
        .env("BYTEBITE_CODE_SWAP_DONE", dir.path().join("swap-done"))
        .env("BYTEBITE_CODE_REAL_GIT", real_git)
        .env(
            "BYTEBITE_CODE_SWAP_COMPLETED",
            dir.path().join("fixture-completed"),
        )
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "child failed: {}\n{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(
        dir.path().join("fixture-completed").exists(),
        "the child process did not run the {test_name} fixture"
    );
    assert_no_checkpoint_in(&b, "private.txt");
    // Check the selected blob explicitly: the foreign object database must not
    // receive bytes read from A, even when A's path changed during a Git child.
    let hash_output = Command::new("git")
        .current_dir(&b)
        .args(["hash-object", "--no-filters", "--stdin"])
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .spawn()
        .and_then(|mut child| {
            use std::io::Write;
            child
                .stdin
                .take()
                .unwrap()
                .write_all(b"uniquely-selected")?;
            child.wait_with_output()
        })
        .unwrap();
    assert!(hash_output.status.success());
    let hash = String::from_utf8(hash_output.stdout).unwrap();
    assert!(
        !git_in(&b, &["cat-file", "-e", hash.trim()])
            .status
            .success()
    );
}

#[cfg(unix)]
#[test]
fn workspace_substitution_during_git_process_cannot_write_foreign_repository() {
    capture_with_git_directory_swap(
        "workspace_substitution_during_git_process_cannot_write_foreign_repository",
        "hash-object",
        false,
    );
}

#[cfg(unix)]
#[test]
fn reference_namespace_substitution_during_git_process_cannot_publish_foreign_ref() {
    capture_with_git_directory_swap(
        "reference_namespace_substitution_during_git_process_cannot_publish_foreign_ref",
        "show-ref",
        true,
    );
}

#[test]
fn shared_repository_permissions_are_not_silently_bypassed() {
    let repo = Repo::new();
    repo.write("selected.txt", b"selected");
    repo.git(&["config", "--local", "core.sharedRepository", "group"]);
    let before = repo.git(&["count-objects", "-v"]);
    let result = repo.open().capture(IgnoredFiles::RespectGitExcludes);
    assert!(
        matches!(result, Err(CheckpointError::Unsupported(message)) if message.contains("shared"))
    );
    assert_eq!(repo.git(&["count-objects", "-v"]), before);
    assert!(
        repo.git(&["for-each-ref", "refs/bytebite-code/checkpoints/"])
            .is_empty()
    );
    repo.git(&["config", "--local", "core.sharedRepository", "false"]);
    repo.open()
        .capture(IgnoredFiles::RespectGitExcludes)
        .unwrap();
}

#[cfg(unix)]
#[test]
fn symlinked_checkpoint_namespace_cannot_load_another_repository_reference() {
    use std::os::unix::fs::symlink;
    let dir = tempfile::tempdir().unwrap();
    let a = dir.path().join("a");
    let b = dir.path().join("b");
    initialize(&a, "selected.txt", b"same tree");
    initialize(&b, "selected.txt", b"same tree");
    let a_handle = GitRepository::discover(&a).unwrap().unwrap();
    let b_handle = GitRepository::discover(&b).unwrap().unwrap();
    a_handle.capture(IgnoredFiles::RespectGitExcludes).unwrap();
    let foreign = b_handle.capture(IgnoredFiles::RespectGitExcludes).unwrap();
    fs::rename(
        a.join(".git/refs/bytebite-code"),
        dir.path().join("saved-refs"),
    )
    .unwrap();
    symlink(
        b.join(".git/refs/bytebite-code"),
        a.join(".git/refs/bytebite-code"),
    )
    .unwrap();
    assert!(a_handle.load(foreign.reference()).is_err());
}

#[cfg(unix)]
#[test]
#[cfg_attr(
    not(target_os = "macos"),
    ignore = "needs a case-insensitive filesystem, such as default APFS"
)]
fn case_only_rename_uses_physical_spelling_without_changing_index() {
    use std::os::unix::fs::MetadataExt;
    let repo = Repo::new();
    repo.write("Name.txt", "content\n");
    let lower = repo.path().join("name.txt");
    let lower_metadata = fs::symlink_metadata(&lower)
        .expect("case-only rename test requires a case-insensitive filesystem");
    assert_eq!(
        lower_metadata.ino(),
        fs::symlink_metadata(repo.path().join("Name.txt"))
            .unwrap()
            .ino()
    );
    repo.git(&["config", "--local", "core.ignoreCase", "true"]);
    repo.git(&["add", "Name.txt"]);
    repo.commit();
    let state = repo.branch_and_index();
    let repository = repo.open();
    let before = repository
        .capture(IgnoredFiles::RespectGitExcludes)
        .unwrap();
    fs::rename(repo.path().join("Name.txt"), &lower).unwrap();
    assert!(
        fs::read_dir(repo.path())
            .unwrap()
            .any(|entry| entry.unwrap().file_name() == "name.txt")
    );
    let after = repository
        .capture(IgnoredFiles::RespectGitExcludes)
        .unwrap();
    assert_eq!(
        repo.git(&["ls-tree", "-r", "--name-only", before.tree()]),
        b"Name.txt\n"
    );
    assert_eq!(
        repo.git(&["ls-tree", "-r", "--name-only", after.tree()]),
        b"name.txt\n"
    );
    let patch = repository.diff(&before, &after).unwrap();
    let patch = String::from_utf8(patch).unwrap();
    assert!(
        patch.contains("diff --git a/Name.txt b/Name.txt"),
        "{patch}"
    );
    assert!(
        patch.contains("diff --git a/name.txt b/name.txt"),
        "{patch}"
    );
    assert_eq!(repo.branch_and_index(), state);
}

#[cfg(unix)]
#[test]
fn linked_worktree_shared_permissions_are_not_silently_bypassed() {
    let repo = Repo::new();
    repo.write("selected.txt", "base\n");
    repo.git(&["add", "selected.txt"]);
    repo.commit();
    let linked = tempfile::tempdir().unwrap();
    repo.git(&[
        "worktree",
        "add",
        "--quiet",
        "-b",
        "shared-worktree",
        linked.path().to_str().unwrap(),
        "HEAD",
    ]);
    repo.git(&["config", "--local", "extensions.worktreeConfig", "true"]);
    git_ok(
        linked.path(),
        &["config", "--worktree", "core.sharedRepository", "group"],
    );
    fs::write(linked.path().join("selected.txt"), b"unique linked edit\n").unwrap();
    let before_objects = repo.git(&["count-objects", "-v"]);
    let repository = GitRepository::discover(linked.path()).unwrap().unwrap();
    let result = repository.capture(IgnoredFiles::RespectGitExcludes);
    assert!(
        matches!(result, Err(CheckpointError::Unsupported(message)) if message.contains("shared"))
    );
    assert_eq!(repo.git(&["count-objects", "-v"]), before_objects);
    assert!(
        repo.git(&["for-each-ref", "refs/bytebite-code/checkpoints/"])
            .is_empty()
    );
}

#[cfg(unix)]
#[test]
#[cfg_attr(
    not(target_os = "macos"),
    ignore = "needs a case-insensitive filesystem, such as default APFS"
)]
fn case_renamed_ignored_tracked_directory_remains_selected_and_checks_nested_repo() {
    let repo = Repo::new();
    repo.write(".gitignore", "folder/\n");
    fs::create_dir(repo.path().join("Folder")).unwrap();
    repo.write("Folder/Name.txt", "tracked\n");
    assert!(
        repo.path().join("folder").exists(),
        "case-only rename test requires a case-insensitive filesystem"
    );
    repo.git(&["config", "--local", "core.ignoreCase", "true"]);
    repo.git(&["add", ".gitignore"]);
    repo.git(&["add", "-f", "Folder/Name.txt"]);
    repo.commit();
    let before_index = repo.branch_and_index();
    let repository = repo.open();
    let before = repository
        .capture(IgnoredFiles::RespectGitExcludes)
        .unwrap();
    fs::rename(repo.path().join("Folder"), repo.path().join("folder")).unwrap();
    fs::rename(
        repo.path().join("folder/Name.txt"),
        repo.path().join("folder/name.txt"),
    )
    .unwrap();
    let after = repository
        .capture(IgnoredFiles::RespectGitExcludes)
        .unwrap();
    assert_eq!(
        repo.git(&["ls-tree", "-r", "--name-only", before.tree()]),
        b".gitignore\nFolder/Name.txt\n"
    );
    assert_eq!(
        repo.git(&["ls-tree", "-r", "--name-only", after.tree()]),
        b".gitignore\nfolder/name.txt\n"
    );
    assert!(!repository.diff(&before, &after).unwrap().is_empty());
    assert_eq!(repo.branch_and_index(), before_index);
    git_ok(&repo.path().join("folder"), &["init", "--quiet"]);
    assert!(
        matches!(repository.capture(IgnoredFiles::RespectGitExcludes), Err(CheckpointError::Unsupported(message)) if message.contains("nested Git repository"))
    );
}

#[cfg(unix)]
#[test]
#[cfg_attr(
    not(target_os = "macos"),
    ignore = "needs a case-insensitive filesystem, such as default APFS"
)]
fn case_only_symlink_rename_records_link_without_following_it() {
    use std::os::unix::fs::symlink;
    let repo = Repo::new();
    let outside = tempfile::tempdir().unwrap();
    fs::write(outside.path().join("secret"), b"outside").unwrap();
    symlink(outside.path().join("secret"), repo.path().join("Link")).unwrap();
    assert!(
        fs::symlink_metadata(repo.path().join("link")).is_ok(),
        "case-only rename test requires a case-insensitive filesystem"
    );
    repo.git(&["config", "--local", "core.ignoreCase", "true"]);
    repo.git(&["add", "Link"]);
    repo.commit();
    let repository = repo.open();
    let before = repository
        .capture(IgnoredFiles::RespectGitExcludes)
        .unwrap();
    fs::rename(repo.path().join("Link"), repo.path().join("link")).unwrap();
    let after = repository
        .capture(IgnoredFiles::RespectGitExcludes)
        .unwrap();
    let tree = repo.git(&["ls-tree", "-r", after.tree()]);
    assert!(tree.starts_with(b"120000 blob "));
    assert!(tree.ends_with(b"\tlink\n"));
    assert_eq!(
        repo.blob(&after, "link"),
        outside.path().join("secret").as_os_str().as_encoded_bytes()
    );
    assert!(!repository.diff(&before, &after).unwrap().is_empty());
}

#[cfg(unix)]
#[test]
#[cfg_attr(
    target_os = "macos",
    ignore = "default APFS is case-insensitive; run with --ignored on a case-sensitive volume"
)]
fn case_distinct_files_remain_distinct_on_case_sensitive_filesystem() {
    let repo = Repo::new();
    repo.write("Name.txt", "upper\n");
    let lower = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(repo.path().join("name.txt"));
    match lower {
        Ok(_) => repo.write("name.txt", "lower\n"),
        Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {
            panic!("case-collision test requires a case-sensitive filesystem")
        }
        Err(error) => panic!("could not test filesystem case sensitivity: {error}"),
    }
    repo.git(&["config", "--local", "core.ignoreCase", "false"]);
    repo.git(&["add", "Name.txt", "name.txt"]);
    repo.commit();
    let state = repo.branch_and_index();
    let checkpoint = repo
        .open()
        .capture(IgnoredFiles::RespectGitExcludes)
        .unwrap();
    assert_eq!(repo.blob(&checkpoint, "Name.txt"), b"upper\n");
    assert_eq!(repo.blob(&checkpoint, "name.txt"), b"lower\n");
    assert_eq!(
        repo.git(&["ls-tree", "-r", "--name-only", checkpoint.tree()]),
        b"Name.txt\nname.txt\n"
    );
    assert_eq!(repo.branch_and_index(), state);
}

#[cfg(unix)]
#[test]
#[cfg_attr(
    not(target_os = "macos"),
    ignore = "needs a case-insensitive filesystem, such as default APFS"
)]
fn case_aliased_git_marker_cannot_hide_selected_nested_repository() {
    let repo = Repo::new();
    repo.write(".gitignore", "ignored/\n");
    fs::create_dir(repo.path().join("ignored")).unwrap();
    repo.write("ignored/tracked.txt", b"tracked");
    repo.git(&["add", "-f", "ignored/tracked.txt"]);
    git_ok(&repo.path().join("ignored"), &["init", "--quiet"]);
    let nested = repo.path().join("ignored");
    assert!(
        fs::symlink_metadata(nested.join(".GIT")).is_ok(),
        "case-aliased Git marker test requires a case-insensitive filesystem"
    );
    fs::rename(nested.join(".git"), nested.join(".GIT")).unwrap();
    let output = git_ok(&nested, &["rev-parse", "--show-toplevel"]);
    assert_eq!(
        Path::new(std::str::from_utf8(&output).unwrap().trim()),
        fs::canonicalize(&nested).unwrap()
    );
    let result = repo.open().capture(IgnoredFiles::RespectGitExcludes);
    assert!(
        matches!(result, Err(CheckpointError::Unsupported(message)) if message.contains("nested Git repository"))
    );
    assert!(
        repo.git(&["for-each-ref", "refs/bytebite-code/checkpoints/"])
            .is_empty()
    );
}

#[cfg(unix)]
#[test]
fn deleted_tracked_descendant_does_not_hide_nested_repository_in_ignored_dir() {
    let repo = Repo::new();
    repo.write(".gitignore", "ignored/\n");
    fs::create_dir(repo.path().join("ignored")).unwrap();
    repo.write("ignored/tracked.txt", b"tracked");
    repo.git(&["add", "-f", "ignored/tracked.txt"]);
    fs::remove_file(repo.path().join("ignored/tracked.txt")).unwrap();
    git_ok(&repo.path().join("ignored"), &["init", "--quiet"]);
    let result = repo.open().capture(IgnoredFiles::RespectGitExcludes);
    assert!(
        matches!(result, Err(CheckpointError::Unsupported(message)) if message.contains("nested Git repository"))
    );
}
