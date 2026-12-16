//! Real-Git Session worktrees (`docs/specs/session-worktrees.md`).
use bytebite_code_contracts::path_spelling::canonical;
#[cfg(windows)]
#[path = "junction/mod.rs"]
mod junction;
fn link(target: &Path, path: &Path) {
    #[cfg(windows)]
    junction::create(target, path);
    #[cfg(unix)]
    std::os::unix::fs::symlink(target, path).unwrap();
}
use bytebite_code_checkpoint::worktrees::{
    Discard, NewWorktree, Removal, create_worktree, discard_created_worktree,
    discard_leftover_worktree, list_worktrees, locate, remove_worktree, resolve_base,
    verify_worktree, worktree_branch_name, worktree_branch_names, worktree_dirt, worktree_folder,
};
use std::{
    fs,
    path::{Path, PathBuf},
    process::Command,
    sync::atomic::AtomicBool,
};
use tempfile::TempDir;

struct Repo {
    _dir: TempDir,
    root: PathBuf,
    path: PathBuf,
}

impl Repo {
    fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        let root = canonical(dir.path()).unwrap();
        let path = root.join("ledger");
        fs::create_dir(&path).unwrap();
        let repo = Self {
            _dir: dir,
            root,
            path,
        };
        repo.git(&["init", "--quiet", "--initial-branch=main"]);
        repo.git(&["config", "core.autocrlf", "false"]);
        fs::create_dir(repo.path.join("apps")).unwrap();
        repo.write("apps/file.txt", "base\n");
        repo.git(&["add", "-A"]);
        repo.git(&["commit", "--quiet", "-m", "base"]);
        repo
    }
    fn git(&self, args: &[&str]) -> String {
        git_at(&self.path, args)
    }
    fn write(&self, path: &str, contents: &str) {
        fs::write(self.path.join(path), contents).unwrap();
    }
    fn worktrees_root(&self) -> PathBuf {
        self.root.join("app-data/worktrees")
    }
    fn head(&self) -> String {
        self.git(&["rev-parse", "HEAD"]).trim().to_string()
    }
    fn plan(&self, token: &str) -> NewWorktree {
        let repository = locate(&self.path).unwrap();
        let branch = worktree_branch_name(token, false);
        NewWorktree {
            folder: worktree_folder(&self.worktrees_root(), &repository, &branch),
            branch,
            base_commit: resolve_base(&repository, "main").unwrap(),
        }
    }
    fn create(&self, token: &str) -> NewWorktree {
        let plan = self.plan(token);
        create_worktree(&locate(&self.path).unwrap(), &plan, &AtomicBool::new(false)).unwrap();
        plan
    }
}

fn branch_exists(common_dir: &Path, name: &str) -> Result<bool, ()> {
    Ok(Command::new("git")
        .arg("--git-dir")
        .arg(common_dir)
        .args([
            "show-ref",
            "--verify",
            "--quiet",
            &format!("refs/heads/{name}"),
        ])
        .status()
        .unwrap()
        .success())
}

fn git_at(path: &Path, args: &[&str]) -> String {
    let output = Command::new("git")
        .current_dir(path)
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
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

#[test]
fn locate_names_the_checkout_root_and_the_subfolder() {
    let repo = Repo::new();
    let location = locate(&repo.path.join("apps")).unwrap();
    assert_eq!(location.root, repo.path);
    assert_eq!(location.subfolder, PathBuf::from("apps"));
    assert_eq!(location.main.as_deref(), Some(repo.path.as_path()));
    assert_eq!(location.name(), "ledger");
    let plain = tempfile::tempdir().unwrap();
    assert_eq!(
        locate(&canonical(plain.path()).unwrap()).unwrap_err(),
        "Not a Git repository."
    );
}

#[test]
fn a_new_worktree_starts_at_the_base_and_leaves_the_checkout_alone() {
    let repo = Repo::new();
    let base = repo.head();
    repo.write("apps/file.txt", "uncommitted\n");
    repo.write("apps/new.txt", "untracked\n");
    let plan = repo.create("1a2b3c4d");
    assert_eq!(plan.branch, "bytebite/1a2b3c4d");
    assert!(
        plan.folder
            .starts_with(repo.worktrees_root().join("ledger"))
    );
    let name = plan
        .folder
        .file_name()
        .unwrap()
        .to_string_lossy()
        .into_owned();
    assert!(name.starts_with("bytebite-1a2b3c4d-"), "{name}");
    assert_eq!(name.len(), "bytebite-1a2b3c4d-".len() + 16);
    // The new worktree has the committed file only.
    assert_eq!(
        fs::read_to_string(plan.folder.join("apps/file.txt")).unwrap(),
        "base\n"
    );
    assert!(!plan.folder.join("apps/new.txt").exists());
    // The current checkout keeps its branch and uncommitted files.
    assert_eq!(
        repo.git(&["symbolic-ref", "--short", "HEAD"]).trim(),
        "main"
    );
    assert_eq!(
        fs::read_to_string(repo.path.join("apps/file.txt")).unwrap(),
        "uncommitted\n"
    );
    let listed = list_worktrees(&repo.path).unwrap();
    assert_eq!(listed.worktrees.len(), 1, "the main checkout is not listed");
    let worktree = &listed.worktrees[0];
    assert_eq!(worktree.path, canonical(&plan.folder).unwrap());
    assert_eq!(worktree.branch.as_deref(), Some("bytebite/1a2b3c4d"));
    assert_eq!(worktree.head, base);
    let repository = locate(&repo.path).unwrap();
    assert_eq!(
        verify_worktree(&repository.common_dir, &plan.folder)
            .unwrap()
            .head,
        base
    );
    // A Session in a subfolder finds the same repository from inside the worktree.
    let inside = locate(&plan.folder.join("apps")).unwrap();
    assert_eq!(inside.common_dir, repository.common_dir);
    assert_eq!(inside.root, plan.folder);
}

#[test]
fn an_occupied_branch_or_folder_is_never_overwritten() {
    let repo = Repo::new();
    let first = repo.create("aaaaaaaa");
    let repository = locate(&repo.path).unwrap();
    // The same branch again: Git refuses and the first worktree is untouched.
    let error = create_worktree(&repository, &first, &AtomicBool::new(false)).unwrap_err();
    assert!(error.message.contains("already exists"), "{error:?}");
    assert!(!error.branch_created);
    assert!(first.folder.join("apps/file.txt").exists());
    // A folder holding files under a fresh branch name: refused, files kept.
    let mut occupied = repo.plan("bbbbbbbb");
    fs::create_dir_all(&occupied.folder).unwrap();
    fs::write(occupied.folder.join("keep.txt"), "mine").unwrap();
    let error = create_worktree(&repository, &occupied, &AtomicBool::new(false)).unwrap_err();
    assert!(!error.branch_created);
    assert_eq!(
        fs::read_to_string(occupied.folder.join("keep.txt")).unwrap(),
        "mine"
    );
    // Cleaning up after that failed launch leaves the folder it did not create.
    occupied.base_commit = repo.head();
    assert_eq!(
        discard_created_worktree(&repository.common_dir, &occupied, error.branch_created),
        Discard::Cleaned
    );
    assert!(occupied.folder.join("keep.txt").exists());
    assert!(!branch_exists(&repository.common_dir, &occupied.branch).unwrap());
}

#[test]
fn a_branch_named_like_the_prefix_moves_new_names_beside_it() {
    let repo = Repo::new();
    repo.git(&["branch", "bytebite"]);
    let repository = locate(&repo.path).unwrap();
    assert!(branch_exists(&repository.common_dir, "bytebite").unwrap());
    let branch = worktree_branch_name("cccccccc", true);
    assert_eq!(branch, "bytebite-cccccccc");
    let plan = NewWorktree {
        folder: worktree_folder(&repo.worktrees_root(), &repository, &branch),
        branch,
        base_commit: repo.head(),
    };
    create_worktree(&repository, &plan, &AtomicBool::new(false)).unwrap();
}

#[test]
fn the_names_a_new_branch_could_take_are_read_in_one_listing() {
    let repo = Repo::new();
    for branch in ["bytebite-aaaaaaaa", "bytebitex", "feature"] {
        repo.git(&["branch", branch]);
    }
    let repository = locate(&repo.path).unwrap();
    let names = worktree_branch_names(&repository.common_dir).unwrap();
    assert_eq!(names, ["bytebite-aaaaaaaa".to_string()].into());
    repo.git(&["branch", "-D", "bytebite-aaaaaaaa"]);
    repo.git(&["branch", "bytebite/bbbbbbbb"]);
    let names = worktree_branch_names(&repository.common_dir).unwrap();
    assert_eq!(names, ["bytebite/bbbbbbbb".to_string()].into());
    // A branch named the prefix itself is listed, so new names move beside it.
    repo.git(&["branch", "-D", "bytebite/bbbbbbbb"]);
    repo.git(&["branch", "bytebite"]);
    let names = worktree_branch_names(&repository.common_dir).unwrap();
    assert_eq!(names, ["bytebite".to_string()].into());
}

#[test]
fn a_missing_base_is_named() {
    let repo = Repo::new();
    let repository = locate(&repo.path).unwrap();
    assert_eq!(
        resolve_base(&repository, "gone").unwrap_err(),
        "Branch gone no longer exists. Pick another base."
    );
    assert_eq!(resolve_base(&repository, "HEAD").unwrap(), repo.head());
}

#[test]
fn discarding_a_launch_removes_only_what_it_created() {
    let repo = Repo::new();
    let repository = locate(&repo.path).unwrap();
    let plan = repo.create("dddddddd");
    assert_eq!(
        discard_created_worktree(&repository.common_dir, &plan, true),
        Discard::Cleaned
    );
    assert!(!plan.folder.exists());
    assert!(!branch_exists(&repository.common_dir, &plan.branch).unwrap());
    // A branch with new commits on it is not what the launch created.
    let plan = repo.create("eeeeeeee");
    fs::write(plan.folder.join("apps/work.txt"), "work").unwrap();
    git_at(&plan.folder, &["add", "-A"]);
    git_at(&plan.folder, &["commit", "--quiet", "-m", "work"]);
    assert!(matches!(
        discard_created_worktree(&repository.common_dir, &plan, true),
        Discard::Left(_)
    ));
    assert!(plan.folder.join("apps/work.txt").exists());
    // Nothing created at all is already clean.
    let never = repo.plan("ffffffff");
    assert_eq!(
        discard_created_worktree(&repository.common_dir, &never, true),
        Discard::Cleaned
    );
}

#[test]
fn a_branch_that_existed_before_the_launch_is_never_deleted() {
    let repo = Repo::new();
    let repository = locate(&repo.path).unwrap();
    let plan = repo.plan("cdcdcdcd");
    // Kept from an earlier Session: same name, at the base, checked out nowhere.
    repo.git(&["branch", &plan.branch, &plan.base_commit]);
    let error = create_worktree(&repository, &plan, &AtomicBool::new(false)).unwrap_err();
    assert!(!error.branch_created, "{error:?}");
    assert_eq!(
        discard_created_worktree(&repository.common_dir, &plan, error.branch_created),
        Discard::Cleaned
    );
    assert!(branch_exists(&repository.common_dir, &plan.branch).unwrap());
}

#[test]
fn a_worktree_at_the_reserved_folder_without_the_launch_branch_is_named_not_cleaned() {
    let repo = Repo::new();
    let repository = locate(&repo.path).unwrap();
    let plan = repo.plan("efefefef");
    // Registered at the reserved folder, but on a branch the launch never made.
    let folder = plan.folder.to_string_lossy().into_owned();
    repo.git(&["worktree", "add", "--quiet", "-b", "other", &folder, "main"]);
    let Discard::Left(reason) = discard_created_worktree(&repository.common_dir, &plan, false)
    else {
        panic!("a worktree the launch cannot prove its own is reported");
    };
    assert!(reason.contains(&folder), "{reason}");
    assert!(plan.folder.join("apps/file.txt").exists());
    assert_eq!(list_worktrees(&repo.path).unwrap().worktrees.len(), 1);
    assert!(branch_exists(&repository.common_dir, "other").unwrap());
}

#[test]
fn removing_a_gone_worktree_keeps_the_records_of_other_gone_ones() {
    let repo = Repo::new();
    let repository = locate(&repo.path).unwrap();
    let gone = repo.create("13131313");
    // Another worktree whose folder is away too, as on an unmounted volume.
    let away = repo.create("14141414");
    fs::remove_dir_all(&gone.folder).unwrap();
    fs::remove_dir_all(&away.folder).unwrap();
    assert_eq!(
        remove_worktree(&repository.common_dir, &gone.folder).unwrap(),
        Removal::Pruned
    );
    let kept: Vec<_> = list_worktrees(&repo.path)
        .unwrap()
        .worktrees
        .into_iter()
        .map(|worktree| worktree.path)
        .collect();
    assert_eq!(kept, [away.folder]);
}

#[test]
fn a_leftover_worktree_with_new_files_is_kept_and_named() {
    let repo = Repo::new();
    let repository = locate(&repo.path).unwrap();
    let plan = repo.create("15151515");
    // Written there between Quit and the next launch.
    fs::write(plan.folder.join("notes.txt"), "mine").unwrap();
    let Discard::Left(reason) = discard_leftover_worktree(&repository.common_dir, &plan) else {
        panic!("a leftover with the user's files is kept");
    };
    assert!(reason.contains(&*plan.folder.to_string_lossy()), "{reason}");
    assert!(plan.folder.join("notes.txt").exists());
    assert!(branch_exists(&repository.common_dir, &plan.branch).unwrap());
    // A leftover as Git made it goes, with its branch.
    let clean = repo.create("16161616");
    assert_eq!(
        discard_leftover_worktree(&repository.common_dir, &clean),
        Discard::Cleaned
    );
    assert!(!clean.folder.exists());
    assert!(!branch_exists(&repository.common_dir, &clean.branch).unwrap());
}

#[test]
fn a_stop_before_creation_creates_nothing() {
    let repo = Repo::new();
    let repository = locate(&repo.path).unwrap();
    let plan = repo.plan("abababab");
    let stop = AtomicBool::new(true);
    // An already stopped launch never starts Git, so there is nothing to clean.
    let error = create_worktree(&repository, &plan, &stop).unwrap_err();
    assert!(!error.branch_created, "{error:?}");
    assert!(!plan.folder.exists());
    assert!(!branch_exists(&repository.common_dir, &plan.branch).unwrap());
}

#[test]
fn removal_deletes_a_dirty_worktree_after_counting_and_keeps_the_branch() {
    let repo = Repo::new();
    let repository = locate(&repo.path).unwrap();
    let plan = repo.create("12121212");
    // Untracked files are counted even when the user's Git hides them.
    git_at(&plan.folder, &["config", "status.showUntrackedFiles", "no"]);
    fs::write(plan.folder.join("apps/file.txt"), "changed\n").unwrap();
    fs::create_dir(plan.folder.join("notes")).unwrap();
    fs::write(plan.folder.join("notes/a.txt"), "a").unwrap();
    fs::write(plan.folder.join("notes/b.txt"), "b").unwrap();
    let dirt = worktree_dirt(&plan.folder).unwrap();
    assert_eq!((dirt.changed, dirt.untracked), (1, 2));
    assert_eq!(
        remove_worktree(&repository.common_dir, &plan.folder).unwrap(),
        Removal::Removed
    );
    assert!(!plan.folder.exists());
    assert!(branch_exists(&repository.common_dir, &plan.branch).unwrap());
    assert!(list_worktrees(&repo.path).unwrap().worktrees.is_empty());
}

#[test]
fn removal_refuses_the_main_checkout_and_other_folders() {
    let repo = Repo::new();
    let repository = locate(&repo.path).unwrap();
    assert!(remove_worktree(&repository.common_dir, &repo.path).is_err());
    assert!(repo.path.join("apps/file.txt").exists());
    let stranger = repo.root.join("stranger");
    fs::create_dir(&stranger).unwrap();
    fs::write(stranger.join("keep.txt"), "keep").unwrap();
    let error = remove_worktree(&repository.common_dir, &stranger).unwrap_err();
    assert!(
        error.contains("is not a worktree of this repository"),
        "{error}"
    );
    assert!(stranger.join("keep.txt").exists());
}

#[test]
fn removal_refuses_a_worktree_replaced_by_a_link() {
    let repo = Repo::new();
    let repository = locate(&repo.path).unwrap();
    let plan = repo.create("34343434");
    let moved = repo.root.join("moved");
    fs::rename(&plan.folder, &moved).unwrap();
    link(&repo.path, &plan.folder);
    assert!(remove_worktree(&repository.common_dir, &plan.folder).is_err());
    assert!(repo.path.join("apps/file.txt").exists());
    assert!(moved.join("apps/file.txt").exists());
}

#[test]
fn a_locked_worktree_is_kept_with_gits_reason() {
    let repo = Repo::new();
    let repository = locate(&repo.path).unwrap();
    let plan = repo.create("56565656");
    repo.git(&[
        "worktree",
        "lock",
        "--reason",
        "on a USB disk",
        plan.folder.to_str().unwrap(),
    ]);
    assert!(list_worktrees(&repo.path).unwrap().worktrees[0].locked);
    let error = remove_worktree(&repository.common_dir, &plan.folder).unwrap_err();
    assert!(error.contains("locked"), "{error}");
    assert!(plan.folder.join("apps/file.txt").exists());
}

#[test]
fn a_worktree_already_gone_is_pruned_and_unavailable() {
    let repo = Repo::new();
    let repository = locate(&repo.path).unwrap();
    let plan = repo.create("78787878");
    fs::remove_dir_all(&plan.folder).unwrap();
    let listed = list_worktrees(&repo.path).unwrap();
    assert!(listed.worktrees[0].missing);
    let error = verify_worktree(&repository.common_dir, &plan.folder).unwrap_err();
    assert!(
        error.starts_with("Worktree folder is unavailable"),
        "{error}"
    );
    assert_eq!(
        remove_worktree(&repository.common_dir, &plan.folder).unwrap(),
        Removal::Pruned
    );
    assert!(list_worktrees(&repo.path).unwrap().worktrees.is_empty());
}

#[test]
fn a_locked_worktree_already_gone_is_kept_not_reported_pruned() {
    let repo = Repo::new();
    let repository = locate(&repo.path).unwrap();
    let plan = repo.create("89898989");
    repo.git(&[
        "worktree",
        "lock",
        "--reason",
        "on a volume",
        &plan.folder.to_string_lossy(),
    ]);
    fs::remove_dir_all(&plan.folder).unwrap();
    let error = remove_worktree(&repository.common_dir, &plan.folder).unwrap_err();
    assert!(error.contains("locked"), "{error}");
    assert_eq!(list_worktrees(&repo.path).unwrap().worktrees.len(), 1);
}

#[test]
fn a_registered_worktree_replaced_by_a_link_is_not_its_target() {
    let repo = Repo::new();
    let repository = locate(&repo.path).unwrap();
    let plan = repo.create("9a9a9a9a");
    let elsewhere = repo.path.parent().unwrap().join("elsewhere");
    fs::create_dir(&elsewhere).unwrap();
    fs::rename(&plan.folder, repo.path.parent().unwrap().join("moved")).unwrap();
    link(&elsewhere, &plan.folder);
    let listed = list_worktrees(&repo.path).unwrap();
    assert_eq!(
        listed.worktrees[0].path, plan.folder,
        "the link, not its target"
    );
    assert!(verify_worktree(&repository.common_dir, &plan.folder).is_err());
    assert!(verify_worktree(&repository.common_dir, &elsewhere).is_err());
}

#[test]
fn verify_refuses_the_main_checkout_and_another_repository() {
    let repo = Repo::new();
    let other = Repo::new();
    let repository = locate(&repo.path).unwrap();
    let other_plan = other.create("90909090");
    assert!(verify_worktree(&repository.common_dir, &repo.path).is_err());
    assert!(verify_worktree(&repository.common_dir, &other_plan.folder).is_err());
}

#[cfg(windows)]
#[test]
fn creation_refuses_a_junction_in_the_app_worktrees_folder() {
    let repo = Repo::new();
    let repository = locate(&repo.path).unwrap();
    let plan = repo.plan("a11ceabc");
    let outside = repo.root.join("other");
    fs::create_dir(&outside).unwrap();
    fs::create_dir_all(repo.worktrees_root().parent().unwrap()).unwrap();
    link(&outside, &repo.worktrees_root());

    assert!(create_worktree(&repository, &plan, &AtomicBool::new(false)).is_err());
    assert!(!branch_exists(&repository.common_dir, &plan.branch).unwrap());
    assert_eq!(fs::read_dir(outside).unwrap().count(), 0);
}

#[cfg(windows)]
#[test]
fn removal_refuses_a_nested_junction_even_after_a_clean_preview() {
    let repo = Repo::new();
    let repository = locate(&repo.path).unwrap();
    let plan = repo.create("b11ceabc");
    assert_eq!(worktree_dirt(&plan.folder).unwrap().untracked, 0);
    link(&repo.path, &plan.folder.join("apps/redirect"));
    assert!(worktree_dirt(&plan.folder).is_err());
    assert!(remove_worktree(&repository.common_dir, &plan.folder).is_err());
    assert!(repo.path.join("apps/file.txt").exists());
    assert!(plan.folder.join("apps/file.txt").exists());
}

#[cfg(windows)]
#[test]
fn removal_keeps_a_plain_folder_replacing_the_registered_worktree() {
    let repo = Repo::new();
    let repository = locate(&repo.path).unwrap();
    let plan = repo.create("c11ceabc");
    fs::rename(&plan.folder, repo.root.join("original")).unwrap();
    fs::create_dir(&plan.folder).unwrap();
    fs::write(plan.folder.join("keep.txt"), "unrelated").unwrap();
    assert!(remove_worktree(&repository.common_dir, &plan.folder).is_err());
    assert_eq!(
        fs::read_to_string(plan.folder.join("keep.txt")).unwrap(),
        "unrelated"
    );
}

#[cfg(windows)]
#[test]
fn an_open_file_prevents_removal_before_other_files_are_lost() {
    use std::os::windows::fs::OpenOptionsExt;
    let repo = Repo::new();
    let repository = locate(&repo.path).unwrap();
    let plan = repo.create("d11ceabc");
    fs::write(plan.folder.join("other.txt"), "keep").unwrap();
    let file = fs::OpenOptions::new()
        .read(true)
        .share_mode(0)
        .open(plan.folder.join("apps/file.txt"))
        .unwrap();
    let removed = remove_worktree(&repository.common_dir, &plan.folder);
    drop(file);
    assert!(removed.is_err());
    assert_eq!(
        fs::read_to_string(plan.folder.join("other.txt")).unwrap(),
        "keep"
    );
    verify_worktree(&repository.common_dir, &plan.folder).unwrap();
}

#[cfg(windows)]
#[test]
fn removal_checks_the_private_git_folder_too() {
    let repo = Repo::new();
    let repository = locate(&repo.path).unwrap();
    let plan = repo.create("e11ceabc");
    let admin = repository
        .common_dir
        .join("worktrees")
        .join(plan.folder.file_name().unwrap());
    let outside = repo.root.join("outside");
    fs::create_dir(&outside).unwrap();
    fs::write(outside.join("keep.txt"), "keep").unwrap();
    link(&outside, &admin.join("redirect"));
    assert!(remove_worktree(&repository.common_dir, &plan.folder).is_err());
    assert_eq!(
        fs::read_to_string(outside.join("keep.txt")).unwrap(),
        "keep"
    );
    assert!(plan.folder.join("apps/file.txt").exists());
}
