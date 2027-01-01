//! The workspace tree on handles: the workspace folder is pinned for the life
//! of an [`OpenWorkspace`], and each entry inside is opened by one name
//! relative to its parent's handle, never following a reparse point. The
//! engine opens one per read, so the pin lasts one operation.
use super::{EntryRevision, WorkspaceEntryError, WorkspaceIdentity};
use crate::pinned_folder::{self, EntryKind, OpenError, PinnedFolder, Stamp};
use std::{
    ffi::OsStr,
    fs::File,
    path::{Component, Path, PathBuf},
    time::Instant,
};

mod replacement;
pub use replacement::{Replacement, ReplacementError};

use WorkspaceEntryError as Error;
type Result<T> = std::result::Result<T, Error>;

impl EntryRevision {
    /// The file's volume and id, size, last write and change times, and
    /// attributes. A write, a rename over it or a replacement changes it.
    fn new(stamp: &Stamp) -> Self {
        let [volume, file] = stamp.identity.numbers();
        Self([
            volume,
            file,
            stamp.size.into(),
            stamp.last_write.into(),
            stamp.change.into(),
            stamp.attributes.into(),
            0,
            0,
        ])
    }
}

pub struct OpenWorkspace {
    path: PathBuf,
    root: PinnedFolder,
}

pub struct OpenWorkspaceEntry {
    pub file: File,
    pub revision: EntryRevision,
    pub size: u64,
}

impl OpenWorkspaceEntry {
    pub fn has_child(&self, name: &str) -> Result<bool> {
        let mut parts = Path::new(name).components();
        if parts.next() != Some(Component::Normal(OsStr::new(name))) || parts.next().is_some() {
            return Err(Error::Io);
        }
        match pinned_folder::has_entry(&self.file, OsStr::new(name)) {
            Ok(present) => Ok(present),
            // A name no Windows entry can have, such as one with a colon.
            Err(OpenError::Refused) => Ok(false),
            Err(error) => Err(open_error(error)),
        }
    }
}

fn open_error(error: OpenError) -> Error {
    match error {
        // No entry can have a name that is refused.
        OpenError::Missing | OpenError::Refused => Error::Missing,
        OpenError::Reparse(EntryKind::Link) => Error::Symlink,
        OpenError::Reparse(_) => Error::Special,
        OpenError::IsDirectory => Error::IsDirectory,
        OpenError::Changed => Error::Changed,
        OpenError::Io(_) => Error::Io,
    }
}

fn open_child(parent: &File, name: &OsStr, directory: bool) -> Result<File> {
    let (file, kind) = pinned_folder::open_entry(parent, name).map_err(open_error)?;
    match (kind, directory) {
        (EntryKind::Link, _) => Err(Error::Symlink),
        (EntryKind::Directory, false) => Err(Error::IsDirectory),
        (EntryKind::Directory, true) => Ok(file),
        (_, true) => Err(Error::NotDirectory),
        (EntryKind::File, false) => Ok(file),
        (EntryKind::Other, false) => Err(Error::Special),
    }
}

/// Whether `child`, opened in `parent` by `name`, is the parent's `.git`
/// reached by another name. The system resolves a short name such as
/// `GIT~1`, which only a name with `~` can be, so the decision is by the
/// identity of what was opened, not by the name asked for.
fn is_git_metadata_alias(parent: &File, name: &OsStr, child: &File) -> Result<bool> {
    if !name.to_str().is_some_and(|name| name.contains('~')) {
        return Ok(false);
    }
    match pinned_folder::open_entry(parent, OsStr::new(".git")) {
        Ok((git, _)) => Ok(pinned_folder::identity(&git).map_err(|_| Error::Io)?
            == pinned_folder::identity(child).map_err(|_| Error::Io)?),
        Err(OpenError::Missing) => Ok(false),
        Err(error) => Err(open_error(error)),
    }
}

fn stamp(file: &File) -> Result<Stamp> {
    pinned_folder::stamp(file).map_err(|_| Error::Io)
}

impl OpenWorkspace {
    pub fn open(path: &Path) -> Result<Self> {
        Ok(Self {
            path: path.to_owned(),
            root: PinnedFolder::open(path).map_err(|_| Error::Unavailable)?,
        })
    }

    pub fn identity(&self) -> Result<WorkspaceIdentity> {
        pinned_folder::identity(self.root.handle())
            .map(WorkspaceIdentity)
            .map_err(|_| Error::Unavailable)
    }

    pub fn verify(&self) -> Result<()> {
        let current = Self::open(&self.path)?;
        if current.identity()? != self.identity()? {
            return Err(Error::Unavailable);
        }
        Ok(())
    }

    pub fn entry(&self, path: &Path, directory: bool) -> Result<OpenWorkspaceEntry> {
        let mut file = self.root.handle().try_clone().map_err(|_| Error::Io)?;
        let mut parts = path.components().peekable();
        if !directory && parts.peek().is_none() {
            return Err(Error::IsDirectory);
        }
        while let Some(part) = parts.next() {
            let Component::Normal(name) = part else {
                return Err(Error::Io);
            };
            if name
                .to_str()
                .is_none_or(|name| name.eq_ignore_ascii_case(".git"))
            {
                return Err(Error::Io);
            }
            let child = open_child(&file, name, directory || parts.peek().is_some())?;
            if is_git_metadata_alias(&file, name, &child)? {
                return Err(Error::Restricted);
            }
            file = child;
        }
        let stamp = stamp(&file)?;
        Ok(OpenWorkspaceEntry {
            file,
            revision: EntryRevision::new(&stamp),
            size: stamp.size,
        })
    }

    pub fn verify_entry(
        &self,
        path: &Path,
        directory: bool,
        entry: &OpenWorkspaceEntry,
    ) -> Result<()> {
        self.verify()?;
        let reopened = self.entry(path, directory).map_err(|_| Error::Changed)?;
        if reopened.revision != entry.revision
            || EntryRevision::new(&stamp(&entry.file)?) != entry.revision
        {
            return Err(Error::Changed);
        }
        self.verify()
    }

    pub(super) fn git_root(&self) -> (&Path, &File) {
        (&self.path, self.root.handle())
    }
}

pub fn walk_directory(
    entry: &OpenWorkspaceEntry,
    deadline: Instant,
    mut push: impl FnMut(&str, bytebite_code_contracts::WorkspaceDirectoryEntryKind) -> Result<()>,
) -> Result<()> {
    entry.walk_directory_entries(deadline, |item| {
        let (name, kind) = item.ok_or(Error::Io)?;
        push(name, kind)
    })
}

impl OpenWorkspaceEntry {
    /// Report a non-Unicode name as None so discovery can count and skip it.
    pub fn walk_directory_entries(
        &self,
        deadline: Instant,
        mut push: impl FnMut(
            Option<(&str, bytebite_code_contracts::WorkspaceDirectoryEntryKind)>,
        ) -> Result<()>,
    ) -> Result<()> {
        use bytebite_code_contracts::WorkspaceDirectoryEntryKind as Kind;
        let mut count = 0;
        for item in pinned_folder::entries(&self.file) {
            if Instant::now() >= deadline {
                return Err(Error::TimedOut);
            }
            let item = item.map_err(|_| Error::Io)?;
            count += 1;
            if count > 100_000 {
                return Err(Error::Limit);
            }
            if item.name.eq_ignore_ascii_case(".git") {
                continue;
            }
            // A lossy spelling would identify a different path.
            let Some(name) = item.name.to_str() else {
                push(None)?;
                continue;
            };
            let kind = match item.kind {
                EntryKind::Directory => Kind::Directory,
                EntryKind::File => Kind::File,
                EntryKind::Link => Kind::Symlink,
                EntryKind::Other => Kind::Other,
            };
            push(Some((name, kind)))?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{fs, time::Duration};

    fn git(root: &Path, args: &[&str]) -> String {
        let output = std::process::Command::new("git")
            .args(["-c", "core.longpaths=true", "-C"])
            .arg(root)
            .args([
                "-c",
                "user.name=Tree test",
                "-c",
                "user.email=tree@example.invalid",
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

    fn listing(workspace: &OpenWorkspace, path: &str) -> Vec<(String, bool)> {
        let entry = workspace.entry(Path::new(path), true).unwrap();
        let mut names = Vec::new();
        walk_directory(
            &entry,
            Instant::now() + Duration::from_secs(5),
            |name, kind| {
                let path = if path.is_empty() {
                    name.to_owned()
                } else {
                    format!("{path}/{name}")
                };
                names.push((
                    path,
                    kind == bytebite_code_contracts::WorkspaceDirectoryEntryKind::Directory,
                ));
                Ok(())
            },
        )
        .unwrap();
        names
    }

    fn marks(workspace: &OpenWorkspace, path: &str) -> crate::WorkspaceGitMarks {
        let names = listing(workspace, path);
        workspace
            .git_marks(
                path,
                names.into_iter().map(|(name, _)| name),
                Instant::now() + Duration::from_secs(10),
            )
            .unwrap()
    }

    /// A repository whose attributes ask for CRLF in the working tree, as a
    /// Windows checkout has, with an agent's LF line written into it.
    #[test]
    fn git_marks_of_a_crlf_checkout_name_deletions_and_ignores_without_warnings() {
        let temp = tempfile::tempdir().unwrap();
        let root = bytebite_code_contracts::path_spelling::canonical(temp.path()).unwrap();
        git(&root, &["init", "-q", "-b", "main"]);
        fs::write(root.join(".gitattributes"), "* text eol=crlf\n").unwrap();
        fs::write(root.join(".gitignore"), "*.log\n").unwrap();
        fs::create_dir(root.join("nested")).unwrap();
        for path in ["edited", "deleted", "nested/lost"] {
            fs::write(root.join(path), "one\r\ntwo\r\n").unwrap();
        }
        git(&root, &["add", "."]);
        git(&root, &["commit", "-qm", "baseline"]);
        // LF lines in a CRLF file, the same size, so Git reads the content.
        fs::write(root.join("edited"), "one\ntwo\nxy").unwrap();
        fs::remove_file(root.join("deleted")).unwrap();
        fs::remove_file(root.join("nested/lost")).unwrap();
        fs::write(root.join("trace.log"), "ignored").unwrap();
        let refs = git(&root, &["for-each-ref"]);

        let workspace = OpenWorkspace::open(&root).unwrap();
        let top = marks(&workspace, "");
        assert_eq!(top.deleted, ["deleted"]);
        let ignored = top.ignored.expect("ignore rules were read");
        assert!(ignored.contains("trace.log") && !ignored.contains("edited"));
        assert_eq!(marks(&workspace, "nested").deleted, ["nested/lost"]);
        drop(workspace);

        // The private Git directory linked the repository's refs; its removal
        // left them, and the repository, as they were.
        assert_eq!(git(&root, &["for-each-ref"]), refs);
        assert!(
            root.join(".git")
                .join("refs")
                .join("heads")
                .join("main")
                .is_file()
        );
        git(&root, &["fsck", "--no-progress"]);
    }

    /// Deletion marks are not cut at the Changes panel's row limit: here
    /// the deleted file sorts after more than that many other changes.
    #[test]
    fn a_deletion_mark_does_not_depend_on_how_many_changes_sort_before_it() {
        let temp = tempfile::tempdir().unwrap();
        let root = bytebite_code_contracts::path_spelling::canonical(temp.path()).unwrap();
        git(&root, &["init", "-q", "-b", "main"]);
        git(&root, &["config", "core.autocrlf", "false"]);
        for index in 0..210 {
            fs::write(root.join(format!("a{index:03}")), "before").unwrap();
        }
        fs::write(root.join("zz"), "tracked").unwrap();
        git(&root, &["add", "."]);
        git(&root, &["commit", "-qm", "baseline"]);
        for index in 0..210 {
            fs::write(root.join(format!("a{index:03}")), "after!").unwrap();
        }
        fs::remove_file(root.join("zz")).unwrap();
        let workspace = OpenWorkspace::open(&root).unwrap();
        assert_eq!(marks(&workspace, "").deleted, ["zz"]);
    }

    #[test]
    fn git_marks_reach_paths_longer_than_the_classic_limit() {
        let temp = tempfile::tempdir().unwrap();
        let root = bytebite_code_contracts::path_spelling::canonical(temp.path()).unwrap();
        git(&root, &["init", "-q", "-b", "main"]);
        let mut folder = String::new();
        while root.join(&folder).as_os_str().len() < 280 {
            if !folder.is_empty() {
                folder.push('/');
            }
            folder.push_str("a-folder-name-long-enough-to-matter");
        }
        fs::create_dir_all(root.join(&folder)).unwrap();
        for name in ["kept", "gone"] {
            fs::write(root.join(&folder).join(name), name).unwrap();
        }
        git(&root, &["add", "."]);
        git(&root, &["commit", "-qm", "deep"]);
        fs::remove_file(root.join(&folder).join("gone")).unwrap();
        let workspace = OpenWorkspace::open(&root).unwrap();
        let found = marks(&workspace, &folder);
        assert_eq!(found.deleted, [format!("{folder}/gone")]);
        assert!(found.ignored.is_some_and(|ignored| ignored.is_empty()));
    }

    /// Windows cannot start a process in a folder whose path is over 260
    /// characters, so Git gives no marks there; the listing still works.
    #[test]
    fn a_workspace_deeper_than_the_classic_limit_is_listed_without_git_marks() {
        let temp = tempfile::tempdir().unwrap();
        let base = bytebite_code_contracts::path_spelling::canonical(temp.path()).unwrap();
        let mut root = base.clone();
        while root.as_os_str().len() < 280 {
            root.push("a-folder-name-long-enough-to-matter");
        }
        fs::create_dir_all(root.parent().unwrap()).unwrap();
        // Git cannot create a repository there either; move one in.
        let short = base.join("repository");
        fs::create_dir(&short).unwrap();
        git(&short, &["init", "-q", "-b", "main"]);
        fs::write(short.join("kept"), "x").unwrap();
        fs::rename(&short, &root).unwrap();
        let workspace = OpenWorkspace::open(&root).unwrap();
        let names = listing(&workspace, "");
        assert_eq!(names, [("kept".to_owned(), false)]);
        assert!(
            workspace
                .git_marks(
                    "",
                    names.into_iter().map(|(name, _)| name),
                    Instant::now() + Duration::from_secs(10)
                )
                .is_err()
        );
    }

    #[test]
    fn a_linked_worktree_is_found_through_the_paths_git_writes_with_forward_slashes() {
        let temp = tempfile::tempdir().unwrap();
        let base = bytebite_code_contracts::path_spelling::canonical(temp.path()).unwrap();
        let repository = base.join("repository");
        fs::create_dir(&repository).unwrap();
        git(&repository, &["init", "-q", "-b", "main"]);
        fs::write(repository.join("gone"), "tracked").unwrap();
        git(&repository, &["add", "."]);
        git(&repository, &["commit", "-qm", "baseline"]);
        let linked = base.join("linked worktree");
        git(
            &repository,
            &[
                "worktree",
                "add",
                "-q",
                "--detach",
                linked.to_str().unwrap(),
            ],
        );
        assert!(
            fs::read_to_string(linked.join(".git"))
                .unwrap()
                .contains('/')
        );
        fs::remove_file(linked.join("gone")).unwrap();
        let workspace = OpenWorkspace::open(&linked).unwrap();
        let found = marks(&workspace, "");
        assert_eq!(found.deleted, ["gone"]);
        assert!(found.ignored.is_some());
    }

    #[test]
    fn the_workspace_folder_is_pinned_only_while_it_is_open() {
        let temp = tempfile::tempdir().unwrap();
        let base = bytebite_code_contracts::path_spelling::canonical(temp.path()).unwrap();
        let root = base.join("workspace");
        fs::create_dir_all(root.join("inner")).unwrap();
        fs::write(root.join("inner").join("file"), "body").unwrap();
        let workspace = OpenWorkspace::open(&root).unwrap();
        let first = workspace.identity().unwrap();
        let entry = workspace.entry(Path::new("inner/file"), false).unwrap();
        assert!(fs::rename(&root, base.join("moved")).is_err());
        workspace
            .verify_entry(Path::new("inner/file"), false, &entry)
            .unwrap();
        drop((entry, workspace));
        fs::rename(&root, base.join("moved")).unwrap();
        fs::create_dir(&root).unwrap();
        let rebuilt = OpenWorkspace::open(&root).unwrap();
        assert_ne!(rebuilt.identity().unwrap(), first);
    }
}
