//! Real-Git branch list, switch and create (`docs/specs/branch-switching.md`),
//! on every platform; what differs is how a hung checkout ends.
use bytebite_code_checkpoint::{
    BranchCheckout, create_branch, list_local_branches, read_workspace_checkout, switch_branch,
};
use bytebite_code_contracts::{
    BranchEntry, BranchSwitchOutcome, WorkspaceCheckout, path_spelling::canonical,
};
use std::{
    fs,
    path::{Path, PathBuf},
    process::Command,
    time::{Duration, Instant},
};
use tempfile::TempDir;

#[cfg(windows)]
#[path = "junction/mod.rs"]
mod junction;

struct Repo {
    _dir: TempDir,
    /// Saved workspaces are canonical paths; the temporary folder may sit
    /// behind a symlink (`/var` on macOS) or a short name (Windows).
    path: PathBuf,
}

impl Repo {
    fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        let path = canonical(dir.path()).unwrap();
        let repo = Self { _dir: dir, path };
        repo.git(&["init", "--quiet", "--initial-branch=main"]);
        // The checkout runs with the user's system configuration, which on
        // Git for Windows converts line endings; contents are compared as written.
        repo.git(&["config", "core.autocrlf", "false"]);
        repo.write("file.txt", "base\n");
        repo.commit_at("base", 1_000_000_000);
        repo
    }
    fn path(&self) -> &Path {
        &self.path
    }
    fn git(&self, args: &[&str]) -> String {
        git_at(self.path(), args)
    }
    fn write(&self, path: &str, contents: &str) {
        fs::write(self.path().join(path), contents).unwrap();
    }
    fn read(&self, path: &str) -> String {
        fs::read_to_string(self.path().join(path)).unwrap()
    }
    /// Commits everything with a fixed committer date so the list order is deterministic.
    fn commit_at(&self, message: &str, seconds: u64) {
        commit_at(self.path(), message, seconds);
    }
    fn head(&self) -> String {
        self.git(&["symbolic-ref", "--short", "HEAD"])
            .trim()
            .to_string()
    }
}

fn git_at(path: &Path, args: &[&str]) -> String {
    let output = Command::new("git")
        .current_dir(path)
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_TERMINAL_PROMPT", "0")
        .args([
            "-c",
            "core.hooksPath=/dev/null",
            "-c",
            "commit.gpgsign=false",
            "-c",
            "user.name=Test",
            "-c",
            "user.email=test@example.invalid",
        ])
        .args(args)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8(output.stdout).unwrap()
}

/// What `cp -R` does, on every platform.
fn copy_folder(from: &Path, to: &Path) {
    fs::create_dir(to).unwrap();
    for entry in fs::read_dir(from).unwrap() {
        let entry = entry.unwrap();
        let target = to.join(entry.file_name());
        if entry.file_type().unwrap().is_dir() {
            copy_folder(&entry.path(), &target);
        } else {
            fs::copy(entry.path(), &target).unwrap();
        }
    }
}

fn commit_at(path: &Path, message: &str, seconds: u64) {
    {
        git_at(path, &["add", "-A"]);
        let date = format!("{seconds} +0000");
        let output = Command::new("git")
            .current_dir(path)
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .env("GIT_CONFIG_GLOBAL", "/dev/null")
            .env("GIT_COMMITTER_DATE", &date)
            .env("GIT_AUTHOR_DATE", &date)
            .args([
                "-c",
                "core.hooksPath=/dev/null",
                "-c",
                "commit.gpgsign=false",
                "-c",
                "user.name=Test",
                "-c",
                "user.email=test@example.invalid",
                "commit",
                "-qm",
                message,
            ])
            .output()
            .unwrap();
        assert!(output.status.success());
    }
}

fn names(branches: &[BranchEntry]) -> Vec<&str> {
    branches.iter().map(|entry| entry.name.as_str()).collect()
}

fn switched(label: &str) -> BranchSwitchOutcome {
    BranchSwitchOutcome::Switched {
        checkout: WorkspaceCheckout {
            label: label.into(),
            is_worktree: false,
            detached: false,
        },
    }
}

fn refused_message(outcome: BranchSwitchOutcome) -> String {
    match outcome {
        BranchSwitchOutcome::Refused { message } => message,
        other => panic!("expected refused, got {other:?}"),
    }
}

#[test]
fn lists_current_first_then_most_recently_committed() {
    let repo = Repo::new();
    repo.git(&["checkout", "-qb", "older"]);
    repo.write("file.txt", "older\n");
    repo.commit_at("older", 1_000_000_100);
    repo.git(&["checkout", "-qb", "newest"]);
    repo.write("file.txt", "newest\n");
    repo.commit_at("newest", 1_000_000_300);
    repo.git(&["checkout", "-q", "main"]);

    let list = list_local_branches(repo.path());
    assert_eq!(list.unavailable, None);
    assert_eq!(list.current.as_deref(), Some("main"));
    assert_eq!(names(&list.branches), ["main", "newest", "older"]);
    assert!(list.branches[0].current);
    assert!(list.branches[1..].iter().all(|entry| !entry.current));
    assert!(list.branches.iter().all(|entry| entry.worktree.is_none()));
}

#[test]
fn marks_a_branch_checked_out_in_another_worktree() {
    let repo = Repo::new();
    let linked = tempfile::tempdir().unwrap();
    let linked_path = canonical(linked.path()).unwrap().join("linked");
    repo.git(&[
        "worktree",
        "add",
        "-q",
        "-b",
        "elsewhere",
        linked_path.to_str().unwrap(),
    ]);

    let list = list_local_branches(repo.path());
    let elsewhere = list
        .branches
        .iter()
        .find(|entry| entry.name == "elsewhere")
        .unwrap();
    assert_eq!(
        elsewhere
            .worktree
            .as_deref()
            .map(|path| canonical(path).unwrap()),
        Some(canonical(&linked_path).unwrap())
    );
    assert_eq!(list.branches[0].worktree, None);

    // From the linked worktree, the main checkout's branch is the other worktree.
    let from_linked = list_local_branches(&linked_path);
    assert_eq!(from_linked.current.as_deref(), Some("elsewhere"));
    let main = from_linked
        .branches
        .iter()
        .find(|entry| entry.name == "main")
        .unwrap();
    assert!(main.worktree.is_some());

    let message = refused_message(switch_branch(repo.path(), "elsewhere"));
    assert!(message.contains("elsewhere"), "{message}");
    assert_eq!(repo.head(), "main");
}

#[test]
fn detached_head_lists_branches_without_a_current_one() {
    let repo = Repo::new();
    repo.git(&["checkout", "-q", "--detach"]);
    let list = list_local_branches(repo.path());
    assert_eq!(list.unavailable, None);
    assert_eq!(list.current, None);
    assert_eq!(names(&list.branches), ["main"]);
    assert!(!list.branches[0].current);

    assert_eq!(switch_branch(repo.path(), "main"), switched("main"));
    assert_eq!(repo.head(), "main");
}

#[test]
fn switches_to_an_existing_branch_and_keeps_an_already_current_one() {
    let repo = Repo::new();
    repo.git(&["branch", "feature"]);
    assert_eq!(switch_branch(repo.path(), "main"), switched("main"));
    assert_eq!(switch_branch(repo.path(), "feature"), switched("feature"));
    assert_eq!(repo.head(), "feature");
    assert_eq!(
        list_local_branches(repo.path()).current.as_deref(),
        Some("feature")
    );

    let message = refused_message(switch_branch(repo.path(), "missing"));
    assert!(message.contains("missing"), "{message}");
    assert_eq!(repo.head(), "feature");
}

#[test]
fn creates_a_branch_from_head_and_refuses_an_existing_name() {
    let repo = Repo::new();
    let base = repo.git(&["rev-parse", "HEAD"]);
    assert_eq!(
        create_branch(repo.path(), "feat/new-thing"),
        switched("feat/new-thing")
    );
    assert_eq!(repo.head(), "feat/new-thing");
    assert_eq!(repo.git(&["rev-parse", "HEAD"]), base);

    let message = refused_message(create_branch(repo.path(), "main"));
    assert_eq!(message, "A branch named “main” already exists.");
    let message = refused_message(create_branch(repo.path(), "feat/new-thing"));
    assert!(message.contains("already exists"), "{message}");
    assert_eq!(repo.head(), "feat/new-thing");
}

#[test]
fn refuses_option_like_and_invalid_names_without_running_them() {
    let repo = Repo::new();
    for name in ["-x", "--orphan", "-b"] {
        let message = refused_message(create_branch(repo.path(), name));
        assert!(message.contains("not a valid branch name"), "{message}");
        let message = refused_message(switch_branch(repo.path(), name));
        assert!(message.contains("not a valid branch name"), "{message}");
    }
    for name in ["bad..name", "with space", "@{-1}", "ends.lock"] {
        let message = refused_message(create_branch(repo.path(), name));
        assert!(
            message.contains("not a valid branch name"),
            "{name}: {message}"
        );
    }
    assert_eq!(repo.head(), "main");
    assert_eq!(names(&list_local_branches(repo.path()).branches), ["main"]);
}

#[test]
fn returns_gits_message_when_uncommitted_changes_would_be_overwritten() {
    let repo = Repo::new();
    repo.git(&["checkout", "-qb", "other"]);
    repo.write("file.txt", "other\n");
    repo.commit_at("other", 1_000_000_100);
    repo.git(&["checkout", "-q", "main"]);
    repo.write("file.txt", "my unsaved work\n");

    let message = refused_message(switch_branch(repo.path(), "other"));
    assert!(message.contains("would be overwritten"), "{message}");
    assert_eq!(repo.head(), "main");
    assert_eq!(repo.read("file.txt"), "my unsaved work\n");
    assert_eq!(repo.git(&["stash", "list"]), "");
}

#[test]
fn a_folder_outside_git_is_unavailable() {
    let dir = tempfile::tempdir().unwrap();
    let dir = canonical(dir.path()).unwrap();
    let list = list_local_branches(&dir);
    assert_eq!(list.unavailable.as_deref(), Some("Not a Git repository."));
    assert!(list.branches.is_empty());
    assert_eq!(list.current, None);
    assert_eq!(
        refused_message(switch_branch(&dir, "main")),
        "Not a Git repository."
    );

    let missing = dir.join("missing");
    assert_eq!(
        list_local_branches(&missing).unavailable.as_deref(),
        Some("Workspace folder is unavailable.")
    );
}

#[cfg(unix)]
#[test]
fn a_workspace_replaced_by_a_symlink_is_not_followed() {
    let saved = Repo::new();
    saved.git(&["branch", "feature"]);
    let other = Repo::new();
    other.git(&["branch", "feature"]);
    let workspace = saved.path().to_path_buf();
    fs::rename(&workspace, workspace.with_extension("moved")).unwrap();
    std::os::unix::fs::symlink(other.path(), &workspace).unwrap();

    assert_eq!(
        refused_message(switch_branch(&workspace, "feature")),
        "Workspace folder is unavailable."
    );
    assert_eq!(
        refused_message(create_branch(&workspace, "feat/elsewhere")),
        "Workspace folder is unavailable."
    );
    assert_eq!(
        list_local_branches(&workspace).unavailable.as_deref(),
        Some("Workspace folder is unavailable.")
    );
    assert_eq!(other.head(), "main");
    assert_eq!(
        names(&list_local_branches(other.path()).branches),
        ["main", "feature"]
    );
}

/// A junction needs no privilege on Windows, so it is the link a user or
/// tool would put in a saved workspace's place.
#[cfg(windows)]
#[test]
fn a_workspace_replaced_by_a_junction_is_not_followed() {
    let saved = Repo::new();
    saved.git(&["branch", "feature"]);
    let other = Repo::new();
    other.git(&["branch", "feature"]);
    let workspace = saved.path().to_path_buf();
    let moved = workspace.with_extension("moved");
    fs::rename(&workspace, &moved).unwrap();
    junction::create(other.path(), &workspace);

    let outcomes = (
        switch_branch(&workspace, "feature"),
        create_branch(&workspace, "feat/elsewhere"),
        list_local_branches(&workspace).unavailable,
        BranchCheckout::open(&workspace).is_err(),
    );
    fs::remove_dir(&workspace).unwrap();
    let _ = fs::remove_dir_all(&moved);
    assert_eq!(
        refused_message(outcomes.0),
        "Workspace folder is unavailable."
    );
    assert_eq!(
        refused_message(outcomes.1),
        "Workspace folder is unavailable."
    );
    assert_eq!(
        outcomes.2.as_deref(),
        Some("Workspace folder is unavailable.")
    );
    assert!(outcomes.3);
    assert_eq!(other.head(), "main");
    assert_eq!(
        names(&list_local_branches(other.path()).branches),
        ["main", "feature"]
    );
}

#[test]
fn a_copied_linked_worktree_cannot_switch_the_original() {
    let repo = Repo::new();
    repo.git(&["branch", "feature"]);
    let linked = tempfile::tempdir().unwrap();
    let linked_path = canonical(linked.path()).unwrap().join("linked");
    repo.git(&[
        "worktree",
        "add",
        "-q",
        "-b",
        "elsewhere",
        linked_path.to_str().unwrap(),
    ]);
    // A copy keeps the `.git` file, which still names the original's
    // administrative directory.
    let copy = canonical(linked.path()).unwrap().join("copy");
    copy_folder(&linked_path, &copy);
    let admin = PathBuf::from(
        fs::read_to_string(linked_path.join(".git"))
            .unwrap()
            .trim()
            .strip_prefix("gitdir: ")
            .unwrap(),
    );
    let head = fs::read(admin.join("HEAD")).unwrap();
    let index = fs::read(admin.join("index")).unwrap();

    let message = refused_message(switch_branch(&copy, "feature"));
    assert!(message.contains("Git metadata"), "{message}");
    assert!(bytebite_code_checkpoint::BranchCheckout::open(&copy).is_err());
    assert_eq!(fs::read(admin.join("HEAD")).unwrap(), head);
    assert_eq!(fs::read(admin.join("index")).unwrap(), index);

    // The original linked worktree still switches normally.
    assert_eq!(
        switch_branch(&linked_path, "feature"),
        BranchSwitchOutcome::Switched {
            checkout: WorkspaceCheckout {
                label: "feature".into(),
                is_worktree: true,
                detached: false,
            },
        }
    );
}

#[test]
fn a_branch_sharing_a_tag_name_is_listed_and_switchable() {
    let repo = Repo::new();
    repo.git(&["tag", "release"]);
    repo.git(&["checkout", "-qb", "release"]);
    repo.write("file.txt", "release branch\n");
    repo.commit_at("release", 1_000_000_100);
    repo.git(&["checkout", "-q", "main"]);

    let list = list_local_branches(repo.path());
    assert_eq!(list.unavailable, None);
    assert_eq!(names(&list.branches), ["main", "release"]);

    assert_eq!(switch_branch(repo.path(), "release"), switched("release"));
    // `--short` would itself answer `heads/release` here.
    assert_eq!(repo.git(&["symbolic-ref", "HEAD"]), "refs/heads/release\n");
    assert_eq!(repo.read("file.txt"), "release branch\n");
}

#[test]
fn a_checkout_with_more_output_than_the_read_cap_runs_to_completion() {
    let repo = Repo::new();
    // A smudge filter that writes far past the subprocess error cap while
    // Git is replacing files. The checkout must not be killed for it.
    repo.git(&[
        "config",
        "filter.noisy.smudge",
        "head -c 200000 /dev/zero | tr '\\0' x >&2; cat",
    ]);
    repo.git(&["config", "filter.noisy.clean", "cat"]);
    repo.git(&["checkout", "-qb", "feature"]);
    repo.write(".gitattributes", "big.txt filter=noisy\n");
    repo.write("big.txt", "feature contents\n");
    repo.commit_at("feature", 1_000_000_100);
    repo.git(&["checkout", "-q", "main"]);
    assert!(!repo.path().join("big.txt").exists());

    assert_eq!(switch_branch(repo.path(), "feature"), switched("feature"));
    assert_eq!(repo.head(), "feature");
    assert_eq!(repo.read("big.txt"), "feature contents\n");
    assert!(!repo.path().join(".git/index.lock").exists());
}

/// A repository whose `feature` branch adds `big.txt` through the smudge filter `smudge`.
fn filtered(smudge: &str) -> Repo {
    let repo = Repo::new();
    repo.git(&["config", "filter.slow.smudge", smudge]);
    repo.git(&["config", "filter.slow.clean", "cat"]);
    repo.git(&["checkout", "-qb", "feature"]);
    repo.write(".gitattributes", "big.txt filter=slow\n");
    repo.write("big.txt", "feature contents\n");
    repo.commit_at("feature", 1_000_000_100);
    repo.git(&["checkout", "-q", "main"]);
    repo
}

#[cfg(unix)]
#[test]
fn a_filter_child_that_outlives_git_does_not_hold_the_switch() {
    let scratch = tempfile::tempdir().unwrap();
    let pid_file = scratch.path().join("lingering.pid");
    // The background child keeps Git's stderr open for 30 seconds after Git exits.
    let repo = filtered(&format!(
        "sleep 30 >/dev/null & echo $! > '{}'; cat",
        pid_file.display()
    ));

    let started = Instant::now();
    let outcome = switch_branch(repo.path(), "feature");
    let elapsed = started.elapsed();
    if let Ok(pid) = fs::read_to_string(&pid_file) {
        let _ = Command::new("kill").arg(pid.trim()).status();
    }
    assert_eq!(outcome, switched("feature"));
    assert!(elapsed < Duration::from_secs(10), "waited {elapsed:?}");
    assert_eq!(repo.read("big.txt"), "feature contents\n");
}

#[cfg(unix)]
#[test]
fn a_hung_checkout_is_stopped_with_sigterm_and_reported() {
    let repo = filtered("sleep 30; cat");
    let checkout = BranchCheckout::open(repo.path())
        .unwrap()
        .with_checkout_limit(Duration::from_secs(1));

    let started = Instant::now();
    let BranchSwitchOutcome::Interrupted { message } = checkout.switch("feature", false) else {
        panic!("a stopped checkout must report that it was interrupted");
    };
    let elapsed = started.elapsed();
    assert_eq!(
        message,
        "Git did not finish switching branch in 1 second and was stopped. \
         The working tree may be partly switched; check `git status`."
    );
    assert!(elapsed < Duration::from_secs(10), "waited {elapsed:?}");
    // Git's own SIGTERM cleanup removed its lock; nothing was killed mid-write.
    assert!(!repo.path().join(".git/index.lock").exists());
}

/// Windows has no signal on which Git removes its own lock files, and ending
/// it mid-write would leave them, so a hung checkout is never ended: the
/// switch reports at once and hands back the running Git, which finishes
/// the checkout on its own.
#[cfg(windows)]
#[test]
fn a_hung_checkout_is_never_ended_and_stays_fenced_until_git_exits() {
    let repo = filtered("sleep 4; cat");
    let checkout = BranchCheckout::open(repo.path())
        .unwrap()
        .with_checkout_limit(Duration::from_secs(1))
        .with_stop_grace(Duration::from_millis(500));
    let bytebite_code_checkpoint::SwitchPreparation::Ready(prepared) =
        checkout.prepare("feature", false)
    else {
        panic!("feature is not ready to switch");
    };

    let started = Instant::now();
    let run = checkout.run(prepared);
    let elapsed = started.elapsed();
    assert_eq!(
        run.outcome,
        BranchSwitchOutcome::Interrupted {
            message: "Git did not finish switching branch in 1 second and is still running. \
                      The checkout's state is unknown; no new work starts in it until Git exits."
                .into(),
        }
    );
    assert!(elapsed < Duration::from_secs(4), "waited {elapsed:?}");
    let running = run
        .still_running
        .expect("a Git still running is handed back to hold the fence");
    let (sender, waited) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        running.wait();
        let _ = sender.send(());
    });
    waited
        .recv_timeout(Duration::from_secs(30))
        .expect("the wait returns once Git exits on its own");
    drop(checkout);
    // Git was never ended: it finished the checkout and removed its own lock.
    assert_eq!(repo.head(), "feature");
    assert_eq!(repo.read("big.txt"), "feature contents\n");
    assert!(!repo.path().join(".git").join("index.lock").exists());
}

#[test]
fn a_submodule_switches_and_a_copy_of_it_is_refused() {
    let source = Repo::new();
    let superproject = Repo::new();
    superproject.git(&[
        "-c",
        "protocol.file.allow=always",
        "submodule",
        "add",
        "-q",
        source.path().to_str().unwrap(),
        "sub",
    ]);
    let sub = superproject.path().join("sub");
    git_at(&sub, &["branch", "feature"]);
    assert!(
        fs::read_to_string(sub.join(".git"))
            .unwrap()
            .contains("modules")
    );

    let list = list_local_branches(&sub);
    assert_eq!(list.unavailable, None);
    assert_eq!(names(&list.branches), ["main", "feature"]);
    assert_eq!(
        read_workspace_checkout(&sub).map(|checkout| checkout.label),
        Some("main".into())
    );
    assert_eq!(switch_branch(&sub, "feature"), switched("feature"));
    assert_eq!(
        git_at(&sub, &["symbolic-ref", "--short", "HEAD"]).trim(),
        "feature"
    );

    // A copy beside it keeps the `.git` file, which still reaches the module,
    // but the module's worktree is the original folder.
    let copy = superproject.path().join("copy");
    copy_folder(&sub, &copy);
    let message = refused_message(switch_branch(&copy, "main"));
    assert!(message.contains("Git metadata"), "{message}");
    assert!(list_local_branches(&copy).unavailable.is_some());
    // The label agrees: the copy shows none.
    assert_eq!(read_workspace_checkout(&copy), None);
    assert_eq!(
        git_at(&sub, &["symbolic-ref", "--short", "HEAD"]).trim(),
        "feature"
    );
}

#[test]
fn a_submodule_under_a_folder_named_worktrees_keeps_its_label_and_picker() {
    let source = Repo::new();
    let superproject = Repo::new();
    superproject.git(&[
        "-c",
        "protocol.file.allow=always",
        "submodule",
        "add",
        "-q",
        source.path().to_str().unwrap(),
        "vendor/worktrees/lib",
    ]);
    let sub = superproject
        .path()
        .join("vendor")
        .join("worktrees")
        .join("lib");
    git_at(&sub, &["branch", "feature"]);
    // The module's metadata sits in `.git/modules/vendor/worktrees/lib`, so its
    // parent folder is named `worktrees`; it is still a submodule, not a linked worktree.
    let module = superproject
        .path()
        .join(".git")
        .join("modules")
        .join("vendor")
        .join("worktrees")
        .join("lib");
    assert!(module.join("config").is_file());
    assert!(!module.join("commondir").exists());
    // Git's config syntax allows quoting and an inline comment after the value.
    let config = fs::read_to_string(module.join("config")).unwrap();
    let line = config
        .lines()
        .find(|line| line.trim_start().starts_with("worktree"))
        .unwrap()
        .to_owned();
    let value = line.split_once('=').unwrap().1.trim().to_owned();
    fs::write(
        module.join("config"),
        config.replace(&line, &format!("\tworktree = \"{value}\" # kept by Git")),
    )
    .unwrap();
    assert_eq!(
        canonical(git_at(&sub, &["rev-parse", "--show-toplevel"]).trim()).unwrap(),
        sub,
        "Git accepts the rewritten config"
    );

    assert_eq!(
        read_workspace_checkout(&sub).map(|checkout| checkout.label),
        Some("main".into())
    );
    let list = list_local_branches(&sub);
    assert_eq!(list.unavailable, None);
    assert_eq!(names(&list.branches), ["main", "feature"]);
    assert_eq!(switch_branch(&sub, "feature"), switched("feature"));
    assert_eq!(
        git_at(&sub, &["symbolic-ref", "--short", "HEAD"]).trim(),
        "feature"
    );
}

#[cfg(windows)]
#[test]
fn a_checkout_cannot_write_a_new_file_through_a_junction() {
    let repo = Repo::new();
    repo.git(&["checkout", "-qb", "feature"]);
    let folder = repo.path().join("nested");
    fs::create_dir(&folder).unwrap();
    repo.write("nested/marker.txt", "feature\n");
    repo.commit_at("feature", 1_000_000_100);
    repo.git(&["checkout", "-q", "main"]);
    let outside = tempfile::tempdir().unwrap();
    junction::create(&canonical(outside.path()).unwrap(), &folder);

    let outcome = switch_branch(repo.path(), "feature");
    assert!(!outside.path().join("marker.txt").exists(), "{outcome:?}");
    assert!(
        matches!(outcome, BranchSwitchOutcome::Refused { .. }),
        "{outcome:?}"
    );
    assert_eq!(repo.head(), "main");
}
