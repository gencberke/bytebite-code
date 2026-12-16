//! Bind a worktree and its Git metadata folders before any Turn checkpoint
//! operation, on Windows (platform seam 8).
//!
//! Unix keeps a descriptor of each folder for as long as the repository
//! handle lives. A Windows handle that pins a folder also keeps the user from
//! renaming it or any folder above it, and the engine keeps a repository
//! handle for a whole Turn, so here the handle keeps only paths and
//! identities (volume and file id). Each check opens, compares and closes:
//! a path must still be its own canonical spelling, with no link on the way,
//! and name the folder of the same identity. An operation that starts Git
//! or reads the workspace pins the worktree root for its own duration
//! ([`RepositoryIdentity::pin`]); Git starts at that pinned path.
use crate::{
    CheckpointError, Result, git_process,
    pinned_folder::{self, EntryKind, OpenError, PinnedFolder},
    tree_git_directories::{Marker, Node, changed, marker, node},
    turn_budget,
};
use std::{
    cell::RefCell,
    ffi::OsStr,
    fs::{File, OpenOptions},
    path::{Path, PathBuf},
    rc::Rc,
};

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Binding {
    workspace: Node,
    root: Node,
    git_dir: Node,
    common_dir: Node,
    objects_dir: Node,
    refs_dir: Node,
    git_marker: Marker,
    common_marker: Marker,
}

#[derive(Debug)]
pub(crate) struct RepositoryIdentity {
    pub workspace: PathBuf,
    pub root: PathBuf,
    pub git_path: PathBuf,
    pub common_path: PathBuf,
    objects_path: PathBuf,
    refs_path: PathBuf,
    pub binding: Binding,
}

thread_local! {
    /// The worktree roots this thread's operations pin, innermost last.
    static PINNED: RefCell<Vec<(PathBuf, Rc<File>)>> = const { RefCell::new(Vec::new()) };
}

/// The worktree root pinned for one operation; dropping it releases the pin.
pub(crate) struct RootPin {
    root: PathBuf,
}

impl Drop for RootPin {
    fn drop(&mut self) {
        PINNED.with(|pinned| {
            let mut pinned = pinned.borrow_mut();
            if let Some(position) = pinned.iter().rposition(|(root, _)| *root == self.root) {
                pinned.remove(position);
            }
        });
    }
}

fn io(operation: &str, source: std::io::Error) -> CheckpointError {
    CheckpointError::Io {
        operation: operation.into(),
        source,
    }
}

fn identity_changed(path: &Path) -> CheckpointError {
    CheckpointError::WorkspaceChanged(changed(&path.display().to_string()))
}

/// The folder at `path`, which must still be its canonical spelling, reached
/// from its volume root without a link and pinned while the result lives.
fn pin_folder(path: &Path) -> Result<PinnedFolder> {
    let canonical = bytebite_code_contracts::path_spelling::canonical(path)
        .map_err(|_| identity_changed(path))?;
    if canonical != path {
        return Err(identity_changed(path));
    }
    PinnedFolder::open(path).map_err(|source| {
        io(
            &format!("open repository directory {}", path.display()),
            source,
        )
    })
}

fn verify_directory(path: &Path, expected: &Node) -> Result<()> {
    let canonical = bytebite_code_contracts::path_spelling::canonical(path)
        .map_err(|_| identity_changed(path))?;
    let (kind, identity) = pinned_folder::status(path).map_err(|_| identity_changed(path))?;
    if canonical != path || kind != EntryKind::Directory || Node(identity) != *expected {
        return Err(identity_changed(path));
    }
    Ok(())
}

/// The marker `name` inside the folder at `path`, which must be `expected`.
fn folder_marker(path: &Path, expected: &Node, name: &std::ffi::CStr) -> Result<Marker> {
    let folder = pinned_folder::open_folder_at(path, false).map_err(|_| identity_changed(path))?;
    if node(&folder)? != *expected {
        return Err(identity_changed(path));
    }
    marker(&folder, name)
}

fn path_line(line: Option<&str>) -> Result<PathBuf> {
    let line = line.ok_or_else(|| {
        CheckpointError::Invalid("Git returned an invalid repository path".into())
    })?;
    bytebite_code_contracts::path_spelling::canonical(line)
        .map_err(|source| io(&format!("open Git path {line}"), source))
}

/// The worktree root, Git directory, common directory and reference format
/// Git reports from the pinned `workspace`, or `None` outside a repository.
fn locate(workspace: &File) -> Result<Option<(PathBuf, PathBuf, PathBuf, String)>> {
    let args = [
        "rev-parse",
        "--path-format=absolute",
        "--show-toplevel",
        "--absolute-git-dir",
        "--git-common-dir",
        "--show-ref-format",
    ];
    let output = git_process::discovery_output(workspace, &args)?;
    if !output.status.success()
        && String::from_utf8_lossy(&output.stderr)
            .contains("not a git repository (or any of the parent directories): .git")
    {
        return Ok(None);
    }
    let output = git_process::check(args.join(" "), output)?;
    let text = std::str::from_utf8(&output)
        .map_err(|_| CheckpointError::Invalid("Git returned a non-UTF-8 path".into()))?;
    let mut lines = text.lines();
    let root = path_line(lines.next())?;
    let git = path_line(lines.next())?;
    let common = path_line(lines.next())?;
    let format = lines.next().unwrap_or_default().to_owned();
    Ok(Some((root, git, common, format)))
}

impl RepositoryIdentity {
    pub fn discover(workspace: &Path) -> Result<Option<Self>> {
        let workspace =
            bytebite_code_contracts::path_spelling::canonical(workspace).map_err(|source| {
                CheckpointError::Io {
                    operation: format!("open workspace {}", workspace.display()),
                    source,
                }
            })?;
        let pinned = pin_folder(&workspace)?;
        let workspace_id = node(pinned.handle())?;
        let Some((root, git_path, common_path, format)) = locate(pinned.handle())? else {
            verify_directory(&workspace, &workspace_id)?;
            return Ok(None);
        };
        if format != "files" {
            return Err(CheckpointError::Unsupported(
                "Checkpoint capture requires Git's files reference backend".into(),
            ));
        }
        let objects_path = common_path.join("objects");
        let refs_path = common_path.join("refs");
        let root_pin = pin_folder(&root)?;
        let git = pin_folder(&git_path)?;
        let common = pin_folder(&common_path)?;
        let objects = pin_folder(&objects_path)?;
        let refs = pin_folder(&refs_path)?;
        let binding = Binding {
            workspace: workspace_id,
            root: node(root_pin.handle())?,
            git_dir: node(git.handle())?,
            common_dir: node(common.handle())?,
            objects_dir: node(objects.handle())?,
            refs_dir: node(refs.handle())?,
            git_marker: marker(root_pin.handle(), c".git")?,
            common_marker: marker(git.handle(), c"commondir")?,
        };
        drop((root_pin, git, common, objects, refs));
        let result = Self {
            workspace,
            root,
            git_path,
            common_path,
            objects_path,
            refs_path,
            binding,
        };
        result.verify()?;
        // Ask Git again now that every folder is bound: discovery must not
        // return a handle made from mismatched worktree and Git locations.
        let again = locate(pinned.handle())?;
        result.verify()?;
        if again
            .as_ref()
            .map(|(root, git, common, _)| (root, git, common))
            != Some((&result.root, &result.git_path, &result.common_path))
        {
            return Err(CheckpointError::WorkspaceChanged(changed(
                "Git directory mapping",
            )));
        }
        Ok(Some(result))
    }

    pub fn verify(&self) -> Result<()> {
        verify_directory(&self.workspace, &self.binding.workspace)?;
        verify_directory(&self.root, &self.binding.root)?;
        verify_directory(&self.git_path, &self.binding.git_dir)?;
        verify_directory(&self.common_path, &self.binding.common_dir)?;
        verify_directory(&self.objects_path, &self.binding.objects_dir)?;
        verify_directory(&self.refs_path, &self.binding.refs_dir)?;
        if folder_marker(&self.root, &self.binding.root, c".git")? != self.binding.git_marker
            || folder_marker(&self.git_path, &self.binding.git_dir, c"commondir")?
                != self.binding.common_marker
        {
            return Err(CheckpointError::WorkspaceChanged(changed(
                "Git directory mapping",
            )));
        }
        Ok(())
    }

    /// Pin the worktree root for the operation that holds the result: from
    /// now until it drops, nobody can rename, move or replace the root or a
    /// folder above it, so its path keeps naming the bound folder.
    pub(crate) fn pin(&self) -> Result<RootPin> {
        let pinned = pin_folder(&self.root)?;
        if node(pinned.handle())? != self.binding.root {
            return Err(identity_changed(&self.root));
        }
        PINNED.with(|pins| {
            pins.borrow_mut()
                .push((self.root.clone(), Rc::new(pinned.into_handle())))
        });
        Ok(RootPin {
            root: self.root.clone(),
        })
    }

    /// The handle of the root this thread's operation pinned. Without a pin
    /// nothing may run at the root's path.
    pub(crate) fn pinned_root(&self) -> Result<Rc<File>> {
        PINNED
            .with(|pins| {
                pins.borrow()
                    .iter()
                    .rev()
                    .find(|(root, _)| *root == self.root)
                    .map(|(_, handle)| Rc::clone(handle))
            })
            .ok_or_else(|| {
                CheckpointError::Unsupported(
                    "The workspace is read only while an operation pins it".into(),
                )
            })
    }

    pub fn copy_index(&self, destination: &Path) -> Result<bool> {
        self.verify()?;
        let git = pin_folder(&self.git_path)?;
        if node(git.handle())? != self.binding.git_dir {
            return Err(identity_changed(&self.git_path));
        }
        let (mut source, kind) = match pinned_folder::open_entry(git.handle(), OsStr::new("index"))
        {
            Ok(opened) => opened,
            Err(OpenError::Missing) => return Ok(false),
            Err(OpenError::Io(source)) => return Err(io("open Git index", source)),
            Err(_) => return Err(CheckpointError::WorkspaceChanged(changed("Git index"))),
        };
        if kind != EntryKind::File {
            return Err(CheckpointError::Unsupported(
                "Git index is not a regular file".into(),
            ));
        }
        let inspect = |source| io("inspect Git index", source);
        let before = pinned_folder::stamp(&source).map_err(inspect)?;
        let mut target = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(destination)
            .map_err(|source| io("create private index snapshot", source))?;
        turn_budget::copy(&mut source, &mut target, "copy Git index")?;
        if pinned_folder::stamp(&source).map_err(inspect)? != before {
            return Err(CheckpointError::WorkspaceChanged(changed("Git index")));
        }
        drop((source, git));
        self.verify()?;
        Ok(true)
    }
}
