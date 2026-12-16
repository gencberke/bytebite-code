//! Workspace Changes against what Git for Windows does differently: line
//! endings converted at checkout, the LFS filter a stock install defines for
//! the whole system, junctions that Git enters as folders, and paths over 260
//! characters. The cases every platform shares are in `working_changes.rs`.
#![cfg(windows)]
use bytebite_code_checkpoint::{read_saved_session_workspace_changes, read_workspace_changes};
use bytebite_code_contracts::{
    WorkspaceChangeKind as Kind, WorkspaceChangeLayer as Layer, WorkspaceChangesData,
    WorkspaceFileChange, WorkspacePatchAvailability as Availability, path_spelling::canonical,
};
use std::{
    fs,
    path::{Path, PathBuf},
    process::Command,
};

#[path = "junction/mod.rs"]
mod junction;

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
        "git {args:?}: {}",
        String::from_utf8_lossy(&result.stderr)
    );
    result.stdout
}

/// A repository in a temporary folder, with the junctions made in it removed
/// before the folder is.
struct Repository {
    root: PathBuf,
    links: Vec<PathBuf>,
    _temp: tempfile::TempDir,
}

impl Repository {
    fn new(settings: &[(&str, &str)]) -> Self {
        let temp = tempfile::tempdir().unwrap();
        let root = canonical(temp.path()).unwrap().join("repository");
        fs::create_dir(&root).unwrap();
        git(&root, &["init", "-q"]);
        git(&root, &["config", "user.name", "Sphyrna test"]);
        git(&root, &["config", "user.email", "test@example.invalid"]);
        for (key, value) in settings {
            git(&root, &["config", key, value]);
        }
        Self {
            root,
            links: Vec::new(),
            _temp: temp,
        }
    }

    fn outside(&self, name: &str) -> PathBuf {
        let folder = self.root.with_file_name(name);
        fs::create_dir(&folder).unwrap();
        folder
    }

    fn junction(&mut self, link: &str, target: &Path) {
        let link = self.root.join(link);
        junction::create(target, &link);
        self.links.push(link);
    }

    fn commit(&self, message: &str) {
        git(&self.root, &["add", "-A"]);
        git(&self.root, &["commit", "-qm", message]);
    }

    fn files(&self) -> Vec<WorkspaceFileChange> {
        match read_workspace_changes(&self.root).unwrap() {
            WorkspaceChangesData::Ready {
                files,
                truncated: false,
            } => files,
            state => panic!("Unexpected read: {state:?}"),
        }
    }
}

impl Drop for Repository {
    fn drop(&mut self) {
        for link in self.links.iter().rev() {
            let _ = fs::remove_dir(link);
        }
    }
}

fn rows(changes: &[WorkspaceFileChange]) -> Vec<(&str, Layer, Kind, u32, u32)> {
    changes
        .iter()
        .map(|file| {
            (
                file.path.as_str(),
                file.layer.clone(),
                file.change.clone(),
                file.additions,
                file.deletions,
            )
        })
        .collect()
}

/// Stock Git for Windows defines the LFS filter for the whole system; the
/// filter cases below are about that definition.
fn assert_system_lfs_filter() {
    let system = Command::new("git")
        .args(["config", "--system", "--get", "filter.lfs.process"])
        .output()
        .unwrap();
    assert!(
        !system.stdout.is_empty(),
        "this case needs the LFS filter that a stock Git for Windows defines \
         in its system configuration"
    );
}

/// A checkout that writes CRLF lists no file whose only difference from the
/// index is its line endings, and an agent's LF edit reads as its real
/// change, not as a warning that fails the read.
#[test]
fn a_crlf_checkout_holding_lf_content_shows_only_real_changes() {
    let repository = Repository::new(&[("core.autocrlf", "true")]);
    let root = &repository.root;
    for name in ["edited", "rewritten", "untouched"] {
        fs::write(root.join(name), "one\ntwo\n").unwrap();
    }
    repository.commit("baseline");
    for name in ["edited", "rewritten", "untouched"] {
        fs::remove_file(root.join(name)).unwrap();
    }
    git(root, &["checkout", "--", "."]);
    assert_eq!(fs::read(root.join("untouched")).unwrap(), b"one\r\ntwo\r\n");
    // Written again with the same bytes, so Git compares contents.
    fs::write(root.join("untouched"), "one\r\ntwo\r\n").unwrap();
    // An agent writes LF lines into the CRLF checkout.
    fs::write(root.join("rewritten"), "one\ntwo\n").unwrap();
    fs::write(root.join("edited"), "one\nTWO\n").unwrap();
    let changes = repository.files();
    assert_eq!(
        rows(&changes),
        [("edited", Layer::Unstaged, Kind::Modified, 1, 1)]
    );
    let patch = changes[0].patch.as_deref().unwrap();
    assert!(patch.contains("-two\n+TWO\n"), "{patch}");
}

/// The reverse: a checkout that keeps LF and stores LF lists no file an
/// editor saved with CRLF unless its text changed.
#[test]
fn an_lf_checkout_holding_crlf_content_shows_only_real_changes() {
    let repository = Repository::new(&[("core.autocrlf", "input")]);
    let root = &repository.root;
    for name in ["edited", "rewritten"] {
        fs::write(root.join(name), "one\ntwo\n").unwrap();
    }
    repository.commit("baseline");
    fs::write(root.join("rewritten"), "one\r\ntwo\r\n").unwrap();
    fs::write(root.join("edited"), "one\r\nTWO\r\n").unwrap();
    let changes = repository.files();
    assert_eq!(
        rows(&changes),
        [("edited", Layer::Unstaged, Kind::Modified, 1, 1)]
    );
}

/// Stock Git for Windows defines the LFS filter in its system configuration.
/// A definition no listed path requests leaves the read available.
#[test]
fn a_system_wide_filter_definition_does_not_refuse_the_read() {
    assert_system_lfs_filter();
    let repository = Repository::new(&[("core.autocrlf", "false")]);
    fs::write(repository.root.join("tracked"), "before\n").unwrap();
    repository.commit("baseline");
    fs::write(repository.root.join("tracked"), "after\n").unwrap();
    assert_eq!(
        rows(&repository.files()),
        [("tracked", Layer::Unstaged, Kind::Modified, 1, 1)]
    );
}

/// A listed path whose attributes request the system's LFS filter makes the
/// read unavailable: without the filter its contents would compare wrongly.
#[test]
fn a_listed_path_requesting_a_system_wide_filter_is_unavailable() {
    assert_system_lfs_filter();
    let repository = Repository::new(&[("core.autocrlf", "false")]);
    let root = &repository.root;
    fs::write(root.join(".gitattributes"), "*.bin filter=lfs\n").unwrap();
    fs::write(root.join("plain"), "plain\n").unwrap();
    repository.commit("baseline");
    fs::write(root.join("plain"), "changed\n").unwrap();
    assert_eq!(repository.files().len(), 1);
    fs::write(root.join("asset.bin"), "asset\n").unwrap();
    assert!(matches!(
        read_workspace_changes(root).unwrap(),
        WorkspaceChangesData::Unavailable { .. }
    ));
}

/// Git for Windows enters a junction as if it were a folder; the read never
/// lets it. A tracked file replaced by one reads as deleted. A tracked folder
/// replaced by one is one untracked row, and its tracked files read as
/// deleted without content, as Unix reads a folder replaced by a symbolic
/// link. Nothing behind either junction is named or read.
#[test]
fn a_file_or_folder_swapped_for_a_junction_is_not_followed() {
    let mut repository = Repository::new(&[("core.autocrlf", "false")]);
    let outside = repository.outside("outside");
    fs::write(outside.join("secret.txt"), "outside-secret\n").unwrap();
    fs::write(outside.join("inner"), "outside-secret\n").unwrap();
    let root = repository.root.clone();
    fs::write(root.join("tracked"), "body\n").unwrap();
    fs::create_dir(root.join("folder")).unwrap();
    fs::write(root.join("folder/inner"), "inside\n").unwrap();
    repository.commit("baseline");
    fs::remove_file(root.join("tracked")).unwrap();
    repository.junction("tracked", &outside);
    fs::remove_dir_all(root.join("folder")).unwrap();
    repository.junction("folder", &outside);
    let changes = repository.files();
    let summary: Vec<_> = changes
        .iter()
        .map(|file| {
            (
                file.path.as_str(),
                file.layer.clone(),
                file.change.clone(),
                file.availability.clone(),
            )
        })
        .collect();
    assert_eq!(
        summary,
        [
            (
                "folder",
                Layer::Untracked,
                Kind::Added,
                Availability::Unsupported
            ),
            (
                "folder/inner",
                Layer::Unstaged,
                Kind::Deleted,
                Availability::Unsupported
            ),
            (
                "tracked",
                Layer::Unstaged,
                Kind::Deleted,
                Availability::Ready
            ),
        ]
    );
    assert!(changes[2].patch.as_deref().unwrap().contains("-body\n"));
    for file in &changes {
        assert!(
            !file
                .patch
                .as_deref()
                .unwrap_or_default()
                .contains("outside-secret"),
            "{file:?}"
        );
    }
}

/// Git never lists or walks what a junction names: one row per junction,
/// wherever it is, and none for what lies behind it. Behind them lie many
/// files and a folder that no longer exists, which Git warns about, and so
/// fails the read, as soon as it tries to open it.
#[test]
fn git_never_lists_or_walks_what_a_junction_names() {
    let mut repository = Repository::new(&[("core.autocrlf", "false")]);
    let root = repository.root.clone();
    let many = repository.outside("many");
    fs::create_dir(many.join("deeper")).unwrap();
    for index in 0..300 {
        fs::write(many.join(format!("outside-name-{index}.txt")), "x\n").unwrap();
        fs::write(
            many.join("deeper").join(format!("outside-name-{index}")),
            "x\n",
        )
        .unwrap();
    }
    fs::write(many.join("a.txt"), "outside-secret\n").unwrap();
    let gone = root.with_file_name("gone");
    fs::write(root.join(".gitignore"), "*.log\n").unwrap();
    fs::create_dir(root.join("kept")).unwrap();
    fs::write(root.join("kept/a.txt"), "inside\n").unwrap();
    repository.commit("baseline");
    // Untracked, at the top and inside a new folder, and a tracked folder.
    repository.junction("linked", &many);
    repository.junction("dangling", &gone);
    fs::create_dir_all(root.join("fresh/inner")).unwrap();
    fs::write(root.join("fresh/inner/new.txt"), "new\n").unwrap();
    fs::write(root.join("fresh/inner/skip.log"), "ignored\n").unwrap();
    repository.junction("fresh/inner/linked", &many);
    fs::remove_dir_all(root.join("kept")).unwrap();
    repository.junction("kept", &many);
    let changes = repository.files();
    let summary: Vec<_> = changes
        .iter()
        .map(|file| {
            (
                file.path.as_str(),
                file.layer.clone(),
                file.availability.clone(),
            )
        })
        .collect();
    assert_eq!(
        summary,
        [
            ("dangling", Layer::Untracked, Availability::Unsupported),
            (
                "fresh/inner/linked",
                Layer::Untracked,
                Availability::Unsupported
            ),
            ("fresh/inner/new.txt", Layer::Untracked, Availability::Ready),
            ("kept", Layer::Untracked, Availability::Unsupported),
            ("kept/a.txt", Layer::Unstaged, Availability::Unsupported),
            ("linked", Layer::Untracked, Availability::Unsupported),
        ]
    );
    assert_eq!(changes[4].change, Kind::Deleted);
    assert!(
        changes
            .iter()
            .all(|file| file.patch.as_deref().is_none_or(|patch| {
                !patch.contains("outside-secret") && !patch.contains("outside-name")
            }))
    );
}

/// A saved workspace whose path now runs through a junction is not read.
#[test]
fn a_saved_workspace_inside_a_junction_is_unavailable() {
    let mut repository = Repository::new(&[("core.autocrlf", "false")]);
    let target = repository.outside("target");
    fs::write(target.join("other.txt"), "other\n").unwrap();
    repository.junction("linked", &target);
    let saved = repository.root.join("linked");
    assert!(matches!(
        read_saved_session_workspace_changes(&saved),
        Ok(WorkspaceChangesData::Unavailable { .. }) | Err(_)
    ));
}

/// A file whose path is longer than 260 characters is listed and read: the
/// reads force `core.longpaths`.
#[test]
fn a_file_beyond_the_classic_path_limit_is_read() {
    let repository = Repository::new(&[("core.autocrlf", "false"), ("core.longpaths", "true")]);
    let root = &repository.root;
    let mut deep = root.clone();
    while deep.as_os_str().len() < 280 {
        deep.push("a-rather-long-folder-name-for-the-limit");
    }
    fs::create_dir_all(&deep).unwrap();
    fs::write(deep.join("tracked.txt"), "before\n").unwrap();
    repository.commit("baseline");
    fs::write(deep.join("tracked.txt"), "after\n").unwrap();
    fs::write(deep.join("untracked.txt"), "new\n").unwrap();
    assert!(deep.join("tracked.txt").as_os_str().len() > 260);
    let relative = deep
        .strip_prefix(root)
        .unwrap()
        .to_str()
        .unwrap()
        .replace('\\', "/");
    let changes = repository.files();
    let tracked = format!("{relative}/tracked.txt");
    let untracked = format!("{relative}/untracked.txt");
    assert_eq!(
        rows(&changes),
        [
            (tracked.as_str(), Layer::Unstaged, Kind::Modified, 1, 1),
            (untracked.as_str(), Layer::Untracked, Kind::Added, 1, 0),
        ]
    );
    assert!(changes.iter().all(|file| file.patch.is_some()));
}

/// Rows of a workspace below the repository root are relative to the
/// workspace and joined with `/`.
#[test]
fn nested_workspace_rows_are_relative_and_joined_with_slashes() {
    let repository = Repository::new(&[("core.autocrlf", "false")]);
    let root = &repository.root;
    let workspace = root.join("packages").join("app");
    fs::create_dir_all(workspace.join("src")).unwrap();
    fs::write(workspace.join("src").join("main.rs"), "fn main() {}\n").unwrap();
    fs::write(root.join("outside.txt"), "outside\n").unwrap();
    match read_saved_session_workspace_changes(&workspace).unwrap() {
        WorkspaceChangesData::Ready { files, .. } => assert_eq!(
            rows(&files),
            [("src/main.rs", Layer::Untracked, Kind::Added, 1, 0)]
        ),
        state => panic!("Unexpected read: {state:?}"),
    }
}
