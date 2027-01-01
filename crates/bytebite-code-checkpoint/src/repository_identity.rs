//! Bind worktree and Git metadata directories before any checkpoint operation.
use crate::{
    CheckpointError, Result, git_process,
    tree_git_directories::{Marker, changed},
};
use std::{
    fs::{File, OpenOptions},
    io::{self, Read},
    os::{
        fd::{AsRawFd, FromRawFd},
        unix::fs::{MetadataExt, OpenOptionsExt},
    },
    path::{Path, PathBuf},
};

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Node {
    device: u64,
    inode: u64,
}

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
    pub root_fd: File,
    pub git_fd: File,
    pub common_fd: File,
    pub objects_fd: File,
    pub refs_fd: File,
    workspace_fd: File,
    pub binding: Binding,
}

fn open_directory(path: &Path) -> Result<File> {
    OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_DIRECTORY | libc::O_NOFOLLOW | libc::O_CLOEXEC)
        .open(path)
        .map_err(|source| CheckpointError::Io {
            operation: format!("open repository directory {}", path.display()),
            source,
        })
}

pub(crate) fn node(file: &File) -> Result<Node> {
    let meta = file.metadata().map_err(|source| CheckpointError::Io {
        operation: "inspect repository directory".into(),
        source,
    })?;
    if !meta.is_dir() {
        return Err(CheckpointError::Invalid(
            "Repository path is not a directory".into(),
        ));
    }
    Ok(Node {
        device: meta.dev(),
        inode: meta.ino(),
    })
}

// `st_dev` is a `u64` on Linux and an `i32` on macOS.
#[allow(clippy::unnecessary_cast)]
fn node_from_stat(stat: &libc::stat) -> Node {
    Node {
        device: stat.st_dev as u64,
        inode: stat.st_ino,
    }
}

fn stat_at(directory: &File, name: &std::ffi::CStr) -> Result<Option<libc::stat>> {
    // SAFETY: the directory fd, C string and output buffer remain valid.
    let mut stat: libc::stat = unsafe { std::mem::zeroed() };
    if unsafe {
        libc::fstatat(
            directory.as_raw_fd(),
            name.as_ptr(),
            &mut stat,
            libc::AT_SYMLINK_NOFOLLOW,
        )
    } == 0
    {
        return Ok(Some(stat));
    }
    let source = io::Error::last_os_error();
    if source.kind() == io::ErrorKind::NotFound {
        Ok(None)
    } else {
        Err(CheckpointError::Io {
            operation: "inspect Git metadata marker".into(),
            source,
        })
    }
}

pub(crate) fn marker(directory: &File, name: &std::ffi::CStr) -> Result<Marker> {
    let Some(before) = stat_at(directory, name)? else {
        return Ok(Marker::Missing);
    };
    let id = node_from_stat(&before);
    let result = match before.st_mode & libc::S_IFMT {
        libc::S_IFDIR => Marker::Directory(id),
        libc::S_IFREG => {
            // SAFETY: openat uses a live directory fd and NUL-terminated name;
            // O_NOFOLLOW prevents an entry swap from redirecting this read.
            let fd = unsafe {
                libc::openat(
                    directory.as_raw_fd(),
                    name.as_ptr(),
                    libc::O_RDONLY | libc::O_NOFOLLOW | libc::O_CLOEXEC | libc::O_NONBLOCK,
                )
            };
            if fd < 0 {
                return Err(CheckpointError::WorkspaceChanged(changed(
                    "Git metadata marker",
                )));
            }
            let mut file = unsafe { File::from_raw_fd(fd) };
            let initial = file.metadata().map_err(|source| CheckpointError::Io {
                operation: "inspect Git metadata marker".into(),
                source,
            })?;
            if !initial.is_file() || initial.dev() != id.device || initial.ino() != id.inode {
                return Err(CheckpointError::WorkspaceChanged(changed(
                    "Git metadata marker",
                )));
            }
            let mut contents = Vec::new();
            (&mut file)
                .take(65_537)
                .read_to_end(&mut contents)
                .map_err(|source| CheckpointError::Io {
                    operation: "read Git metadata marker".into(),
                    source,
                })?;
            if contents.len() > 65_536 {
                return Err(CheckpointError::Unsupported(
                    "Git metadata marker exceeds 64 KiB".into(),
                ));
            }
            let end = file.metadata().map_err(|source| CheckpointError::Io {
                operation: "inspect Git metadata marker".into(),
                source,
            })?;
            if (
                initial.dev(),
                initial.ino(),
                initial.len(),
                initial.mtime(),
                initial.mtime_nsec(),
                initial.ctime(),
                initial.ctime_nsec(),
            ) != (
                end.dev(),
                end.ino(),
                end.len(),
                end.mtime(),
                end.mtime_nsec(),
                end.ctime(),
                end.ctime_nsec(),
            ) {
                return Err(CheckpointError::WorkspaceChanged(changed(
                    "Git metadata marker",
                )));
            }
            Marker::File(id, contents)
        }
        libc::S_IFLNK => {
            let mut contents = vec![0u8; 256];
            loop {
                // SAFETY: readlinkat writes at most the allocated buffer length.
                let length = unsafe {
                    libc::readlinkat(
                        directory.as_raw_fd(),
                        name.as_ptr(),
                        contents.as_mut_ptr().cast(),
                        contents.len(),
                    )
                };
                if length < 0 {
                    return Err(CheckpointError::WorkspaceChanged(changed(
                        "Git metadata symlink",
                    )));
                }
                if (length as usize) < contents.len() {
                    contents.truncate(length as usize);
                    break;
                }
                if contents.len() >= 65_536 {
                    return Err(CheckpointError::Unsupported(
                        "Git metadata symlink exceeds 64 KiB".into(),
                    ));
                }
                contents.resize(contents.len() * 2, 0);
            }
            Marker::Symlink(id, contents)
        }
        _ => {
            return Err(CheckpointError::Unsupported(
                "Git metadata marker is not a file, directory or symlink".into(),
            ));
        }
    };
    let after = stat_at(directory, name)?
        .ok_or_else(|| CheckpointError::WorkspaceChanged(changed("Git metadata marker")))?;
    if node_from_stat(&before) != node_from_stat(&after) || before.st_mode != after.st_mode {
        return Err(CheckpointError::WorkspaceChanged(changed(
            "Git metadata marker",
        )));
    }
    Ok(result)
}

fn verify_directory(path: &Path, expected: &Node) -> Result<()> {
    let canonical = bytebite_code_contracts::path_spelling::canonical(path)
        .map_err(|_| CheckpointError::WorkspaceChanged(changed(&path.display().to_string())))?;
    let meta = std::fs::symlink_metadata(path)
        .map_err(|_| CheckpointError::WorkspaceChanged(changed(&path.display().to_string())))?;
    if canonical != path
        || !meta.is_dir()
        || meta.dev() != expected.device
        || meta.ino() != expected.inode
    {
        return Err(CheckpointError::WorkspaceChanged(changed(
            &path.display().to_string(),
        )));
    }
    Ok(())
}

fn absolute(base: &Path, path: PathBuf) -> Result<PathBuf> {
    let path = if path.is_absolute() {
        path
    } else {
        base.join(path)
    };
    bytebite_code_contracts::path_spelling::canonical(&path).map_err(|source| CheckpointError::Io {
        operation: format!("open Git path {}", path.display()),
        source,
    })
}

/// The worktree root, Git directory, common directory and reference format Git
/// reports from the pinned `folder`, or `None` outside a repository.
fn locate(workspace: &Path, folder: &File) -> Result<Option<([PathBuf; 3], Vec<u8>)>> {
    const PATHS: [&str; 3] = ["--show-toplevel", "--absolute-git-dir", "--git-common-dir"];
    const FORMAT: &str = "--show-ref-format";
    let args = [
        "rev-parse",
        "--path-format=absolute",
        PATHS[0],
        PATHS[1],
        PATHS[2],
        FORMAT,
    ];
    let output = git_process::discovery_output(folder, &args)?;
    if git_process::outside_repository(&output) {
        return Ok(None);
    }
    let output = git_process::check(args.join(" "), output)?;
    let lines: Vec<&[u8]> = output.split(|byte| *byte == b'\n').collect();
    let path = |line: &[u8]| {
        let line = git_process::os_string(line.to_vec())?;
        absolute(workspace, PathBuf::from(line))
    };
    if let [root, git, common, format, []] = lines.as_slice() {
        return Ok(Some((
            [path(root)?, path(git)?, path(common)?],
            format.to_vec(),
        )));
    }
    // A newline in one of the folders makes the combined output ambiguous.
    let one = |arg| {
        let mut output = git_process::discovery_checked(folder, &["rev-parse", arg])?;
        if output.pop() != Some(b'\n') {
            return Err(CheckpointError::Invalid(
                "Git returned an invalid repository path".into(),
            ));
        }
        Ok(output)
    };
    Ok(Some((
        [
            path(&one(PATHS[0])?)?,
            path(&one(PATHS[1])?)?,
            path(&one(PATHS[2])?)?,
        ],
        one(FORMAT)?,
    )))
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
        let workspace_fd = open_directory(&workspace)?;
        let workspace_id = node(&workspace_fd)?;
        let Some(([root, git_path, common_path], format)) = locate(&workspace, &workspace_fd)?
        else {
            verify_directory(&workspace, &workspace_id)?;
            return Ok(None);
        };
        if format != b"files" {
            return Err(CheckpointError::Unsupported(
                "Checkpoint capture requires Git's files reference backend".into(),
            ));
        }
        let objects_path = common_path.join("objects");
        let refs_path = common_path.join("refs");
        let root_fd = open_directory(&root)?;
        let git_fd = open_directory(&git_path)?;
        let common_fd = open_directory(&common_path)?;
        let objects_fd = open_directory(&objects_path)?;
        let refs_fd = open_directory(&refs_path)?;
        let binding = Binding {
            workspace: workspace_id,
            root: node(&root_fd)?,
            git_dir: node(&git_fd)?,
            common_dir: node(&common_fd)?,
            objects_dir: node(&objects_fd)?,
            refs_dir: node(&refs_fd)?,
            git_marker: marker(&root_fd, c".git")?,
            common_marker: marker(&git_fd, c"commondir")?,
        };
        let result = Self {
            workspace,
            root,
            git_path,
            common_path,
            objects_path,
            refs_path,
            root_fd,
            git_fd,
            common_fd,
            objects_fd,
            refs_fd,
            workspace_fd,
            binding,
        };
        result.verify()?;
        // Re-read Git's mapping after pinning the descriptors; discovery itself
        // must not return a handle made from mismatched worktree/Git locations.
        let again = locate(&result.workspace, &result.workspace_fd)?;
        result.verify()?;
        if again.is_none_or(|([root, git, common], _)| {
            root != result.root || git != result.git_path || common != result.common_path
        }) {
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
        if marker(&self.root_fd, c".git")? != self.binding.git_marker
            || marker(&self.git_fd, c"commondir")? != self.binding.common_marker
        {
            return Err(CheckpointError::WorkspaceChanged(changed(
                "Git directory mapping",
            )));
        }
        Ok(())
    }

    pub fn copy_index(&self, destination: &Path) -> Result<bool> {
        self.verify()?;
        // SAFETY: index is opened relative to the pinned Git directory and is
        // never followed through a symlink or modified.
        let fd = unsafe {
            libc::openat(
                self.git_fd.as_raw_fd(),
                c"index".as_ptr(),
                libc::O_RDONLY | libc::O_NOFOLLOW | libc::O_CLOEXEC | libc::O_NONBLOCK,
            )
        };
        if fd < 0 {
            let source = io::Error::last_os_error();
            if source.kind() == io::ErrorKind::NotFound {
                return Ok(false);
            }
            return Err(CheckpointError::Io {
                operation: "open Git index".into(),
                source,
            });
        }
        let mut source = unsafe { File::from_raw_fd(fd) };
        if !source
            .metadata()
            .map_err(|source| CheckpointError::Io {
                operation: "inspect Git index".into(),
                source,
            })?
            .is_file()
        {
            return Err(CheckpointError::Unsupported(
                "Git index is not a regular file".into(),
            ));
        }
        let mut target = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(destination)
            .map_err(|source| CheckpointError::Io {
                operation: "create private index snapshot".into(),
                source,
            })?;
        crate::turn_budget::copy(&mut source, &mut target, "copy Git index")?;
        self.verify()?;
        Ok(true)
    }
}
