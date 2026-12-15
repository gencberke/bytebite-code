//! Bind worktree and Git metadata directories before any checkpoint operation.
use crate::{CheckpointError, Result, git_process};
use std::{
    fs::{File, OpenOptions},
    io::{self, Read},
    os::{
        fd::{AsRawFd, FromRawFd},
        unix::fs::{MetadataExt, OpenOptionsExt},
    },
    path::{Component, Path, PathBuf},
};

#[derive(Clone, Debug, PartialEq, Eq)]
struct Node {
    device: u64,
    inode: u64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum Marker {
    Missing,
    Directory(Node),
    File(Node, Vec<u8>),
    Symlink(Node, Vec<u8>),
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

fn changed(what: &str) -> String {
    format!("Repository identity changed: {what}")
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

fn node(file: &File) -> Result<Node> {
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

fn marker(directory: &File, name: &std::ffi::CStr) -> Result<Marker> {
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

/// Administrative directories for the workspace tree, resolved before Git can
/// read any configuration. An external Git directory is classified by what it
/// holds, never by the names of the folders it lies in: with a `commondir`
/// file it is a linked worktree, whose `gitdir` backlink must name this
/// tree's `.git` and whose common directory must hold it under `worktrees/`;
/// without one it is its own repository (a submodule's), whose configured
/// worktree (or, without one, the `.git/modules/` layout) must be this tree.
pub(crate) struct TreeGitDirectories {
    pub git_path: PathBuf,
    pub common_path: PathBuf,
    pub common: File,
    identity: (Node, Node),
    /// The `.git` entry, the common-directory marker, and what names the tree
    /// back (a linked worktree's `gitdir`, a submodule's `config`).
    markers: (Marker, Marker, Marker),
}

impl TreeGitDirectories {
    pub(crate) fn open(workspace: &Path, root: &File) -> Result<Option<Self>> {
        let git_marker = marker(root, c".git")?;
        let local = workspace.join(".git");
        let git_path = match &git_marker {
            Marker::Directory(_) => local.clone(),
            Marker::File(_, bytes) => {
                let Some(path) = bytes.strip_prefix(b"gitdir: ") else {
                    return Ok(None);
                };
                metadata_path(workspace, path)?
            }
            _ => return Ok(None),
        };
        let git = open_tree_directory(&git_path)?;
        let git_id = node(&git)?;
        let common_marker = marker(&git, c"commondir")?;
        let (common_path, backlink) = if git_path == local {
            if git_marker != Marker::Directory(git_id.clone()) || common_marker != Marker::Missing {
                return Ok(None);
            }
            (git_path.clone(), Marker::Missing)
        } else if let Marker::File(_, common) = &common_marker {
            // A linked worktree must name this exact marker before we read
            // any common-directory metadata.
            let backlink = marker(&git, c"gitdir")?;
            let Marker::File(_, link) = &backlink else {
                return Ok(None);
            };
            if metadata_path(&git_path, link)? != local {
                return Ok(None);
            }
            let common = metadata_path(&git_path, common)?;
            if git_path.parent() != Some(common.join("worktrees").as_path()) {
                return Ok(None);
            }
            (common, backlink)
        } else if common_marker == Marker::Missing {
            // A submodule's Git directory is its own common directory. A copied
            // submodule folder still points here, but its worktree names the
            // original folder.
            let config = marker(&git, c"config")?;
            let Marker::File(_, contents) = &config else {
                return Ok(None);
            };
            if submodule_worktree(&git_path, contents).as_deref() != Some(workspace) {
                return Ok(None);
            }
            (git_path.clone(), config)
        } else {
            return Ok(None);
        };
        let common = open_tree_directory(&common_path)?;
        let common_id = node(&common)?;
        Ok(Some(Self {
            git_path,
            common_path,
            common,
            identity: (git_id, common_id),
            markers: (git_marker, common_marker, backlink),
        }))
    }

    /// An ordinary repository: its `.git` directory sits in the tree itself.
    pub(crate) fn embedded(&self) -> bool {
        matches!(self.markers.0, Marker::Directory(_)) && self.git_path == self.common_path
    }

    pub(crate) fn verify(&self, workspace: &Path, root: &File) -> Result<()> {
        if Self::open(workspace, root)?.is_some_and(|current| {
            current.git_path == self.git_path
                && current.common_path == self.common_path
                && current.identity == self.identity
                && current.markers == self.markers
        }) {
            Ok(())
        } else {
            Err(CheckpointError::WorkspaceChanged(changed(
                "Git directory mapping",
            )))
        }
    }
}

fn open_tree_directory(path: &Path) -> Result<File> {
    crate::workspace_tree::OpenWorkspace::open(path)
        .and_then(|directory| directory.entry(Path::new(""), true))
        .map(|entry| entry.file)
        .map_err(|_| CheckpointError::WorkspaceChanged(changed("Git metadata directory")))
}

fn metadata_path(base: &Path, bytes: &[u8]) -> Result<PathBuf> {
    use std::os::unix::ffi::OsStrExt;
    let bytes = bytes.strip_suffix(b"\n").unwrap_or(bytes);
    let bytes = bytes.strip_suffix(b"\r").unwrap_or(bytes);
    if bytes.is_empty() || bytes.contains(&0) {
        return Err(CheckpointError::Invalid("Invalid Git metadata path".into()));
    }
    let path = Path::new(std::ffi::OsStr::from_bytes(bytes));
    let mut resolved = if path.is_absolute() {
        PathBuf::new()
    } else {
        base.to_owned()
    };
    let mut descending = false;
    for part in path.components() {
        match part {
            Component::RootDir => resolved.push("/"),
            Component::Normal(name) => {
                descending = true;
                resolved.push(name);
            }
            Component::CurDir => {}
            // Do not normalize away an unchecked component such as link/..
            // before the no-follow directory walk.
            Component::ParentDir if !descending && resolved.pop() => {}
            _ => return Err(CheckpointError::Invalid("Invalid Git metadata path".into())),
        }
    }
    Ok(resolved)
}

/// The worktree a submodule's Git directory serves: its `core.worktree`,
/// relative to the Git directory, or without one the folder that the
/// `<superproject>/.git/modules/<path>` layout names.
fn submodule_worktree(git_path: &Path, config: &[u8]) -> Option<PathBuf> {
    if let Some(worktree) = configured_worktree(config) {
        return metadata_path(git_path, worktree.as_bytes()).ok();
    }
    let parts: Vec<_> = git_path.components().collect();
    let start = parts
        .windows(2)
        .position(|pair| pair[0].as_os_str() == ".git" && pair[1].as_os_str() == "modules")?;
    let inside = &parts[start + 2..];
    // A nested submodule's layout does not spell its path; it needs core.worktree.
    if inside.is_empty() || inside.iter().any(|part| part.as_os_str() == "modules") {
        return None;
    }
    let mut worktree: PathBuf = parts[..start].iter().collect();
    worktree.extend(inside);
    Some(worktree)
}

/// The last `worktree` value of the `[core]` section, read with Git's own
/// config syntax: a key may follow its section header on the same line,
/// values may be quoted, escaped or continued, and `#` or `;` outside quotes
/// starts a comment. Includes are not followed. A file Git would reject
/// names no worktree.
fn configured_worktree(config: &[u8]) -> Option<String> {
    let text = std::str::from_utf8(config).ok()?;
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let mut chars = text.chars().peekable();
    let mut core = false;
    let mut worktree = None;
    while let Some(&next) = chars.peek() {
        match next {
            c if c.is_whitespace() => {
                chars.next();
            }
            '#' | ';' => {
                for c in chars.by_ref() {
                    if c == '\n' {
                        break;
                    }
                }
            }
            '[' => {
                chars.next();
                let mut header = String::new();
                loop {
                    match chars.next()? {
                        ']' => break,
                        '\n' => return None,
                        c => header.push(c),
                    }
                }
                // `[core "x"]` and `[core.x]` are other sections.
                core = header.trim().eq_ignore_ascii_case("core");
            }
            c if c.is_ascii_alphabetic() => {
                let mut key = String::new();
                while let Some(&c) = chars.peek() {
                    if !(c.is_ascii_alphanumeric() || c == '-') {
                        break;
                    }
                    key.push(c);
                    chars.next();
                }
                while chars.next_if(|c| *c == ' ' || *c == '\t').is_some() {}
                let value = match chars.peek() {
                    Some('=') => {
                        chars.next();
                        Some(config_value(&mut chars)?)
                    }
                    // A key with no value is boolean true.
                    None | Some('\n' | '\r') => None,
                    Some(_) => return None,
                };
                if core && key.eq_ignore_ascii_case("worktree") {
                    worktree = value;
                }
            }
            _ => return None,
        }
    }
    worktree.filter(|value| !value.is_empty())
}

/// One config value up to its unquoted end of line, as Git's `parse_value`
/// reads it: unquoted whitespace is trimmed at either end and kept as single
/// spaces within, quotes group, and `\` escapes or continues the line.
fn config_value(chars: &mut std::iter::Peekable<std::str::Chars>) -> Option<String> {
    let (mut value, mut quoted, mut comment, mut spaces) = (String::new(), false, false, 0);
    loop {
        let Some(c) = chars.next() else {
            return (!quoted).then_some(value);
        };
        if c == '\n' {
            return (!quoted).then_some(value);
        }
        if comment {
            continue;
        }
        if c.is_whitespace() && !quoted {
            if !value.is_empty() {
                spaces += 1;
            }
            continue;
        }
        if !quoted && (c == '#' || c == ';') {
            comment = true;
            continue;
        }
        value.extend(std::iter::repeat_n(' ', spaces));
        spaces = 0;
        match c {
            '\\' => match chars.next()? {
                '\n' => {}
                't' => value.push('\t'),
                'b' => value.push('\u{8}'),
                'n' => value.push('\n'),
                c @ ('\\' | '"') => value.push(c),
                _ => return None,
            },
            '"' => quoted = !quoted,
            c => value.push(c),
        }
    }
}

fn verify_directory(path: &Path, expected: &Node) -> Result<()> {
    let canonical = sphyrna_contracts::path_spelling::canonical(path)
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

fn path_output(directory: &File, args: &[&str]) -> Result<PathBuf> {
    let mut output = git_process::discovery_checked(directory, args)?;
    if output.pop() != Some(b'\n') {
        return Err(CheckpointError::Invalid(
            "Git returned an invalid repository path".into(),
        ));
    }
    Ok(PathBuf::from(git_process::os_string(output)?))
}

fn absolute(base: &Path, path: PathBuf) -> Result<PathBuf> {
    let path = if path.is_absolute() {
        path
    } else {
        base.join(path)
    };
    sphyrna_contracts::path_spelling::canonical(&path).map_err(|source| CheckpointError::Io {
        operation: format!("open Git path {}", path.display()),
        source,
    })
}

impl RepositoryIdentity {
    pub fn discover(workspace: &Path) -> Result<Option<Self>> {
        let workspace =
            sphyrna_contracts::path_spelling::canonical(workspace).map_err(|source| {
                CheckpointError::Io {
                    operation: format!("open workspace {}", workspace.display()),
                    source,
                }
            })?;
        let workspace_fd = open_directory(&workspace)?;
        let workspace_id = node(&workspace_fd)?;
        let output =
            git_process::discovery_output(&workspace_fd, &["rev-parse", "--show-toplevel"])?;
        if !output.status.success()
            && String::from_utf8_lossy(&output.stderr)
                .contains("not a git repository (or any of the parent directories): .git")
        {
            verify_directory(&workspace, &workspace_id)?;
            return Ok(None);
        }
        let mut root = git_process::check("rev-parse --show-toplevel".into(), output)?;
        if root.pop() != Some(b'\n') {
            return Err(CheckpointError::Invalid(
                "Git returned an invalid repository root".into(),
            ));
        }
        let root = absolute(&workspace, PathBuf::from(git_process::os_string(root)?))?;
        let git_path = absolute(
            &workspace,
            path_output(&workspace_fd, &["rev-parse", "--absolute-git-dir"])?,
        )?;
        let common_path = absolute(
            &workspace,
            path_output(&workspace_fd, &["rev-parse", "--git-common-dir"])?,
        )?;
        let format =
            git_process::discovery_checked(&workspace_fd, &["rev-parse", "--show-ref-format"])?;
        if format != b"files\n" {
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
        let root = absolute(
            &result.workspace,
            path_output(&result.workspace_fd, &["rev-parse", "--show-toplevel"])?,
        )?;
        let git = absolute(
            &result.workspace,
            path_output(&result.workspace_fd, &["rev-parse", "--absolute-git-dir"])?,
        )?;
        let common = absolute(
            &result.workspace,
            path_output(&result.workspace_fd, &["rev-parse", "--git-common-dir"])?,
        )?;
        result.verify()?;
        if root != result.root || git != result.git_path || common != result.common_path {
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

#[cfg(test)]
mod tests {
    use super::configured_worktree;

    #[test]
    fn core_worktree_is_read_as_git_reads_it() {
        let read = |text: &str| configured_worktree(text.as_bytes());
        assert_eq!(
            read("[core]\n\tworktree = ../../lib\n").as_deref(),
            Some("../../lib")
        );
        assert_eq!(
            read("[core]\n\tworktree = ../../lib # a comment\n").as_deref(),
            Some("../../lib")
        );
        assert_eq!(
            read("[CORE]\nWorkTree=\"../a b\" ; quoted\n").as_deref(),
            Some("../a b")
        );
        assert_eq!(
            read("[core] worktree = ../with\\\"quote\n").as_deref(),
            Some("../with\"quote")
        );
        assert_eq!(
            read("[core]\n\tworktree = ../first\n[core]\n\tworktree = ../last\n").as_deref(),
            Some("../last")
        );
        assert_eq!(
            read("[core]\n\tworktree = ../con\\\ntinued\n").as_deref(),
            Some("../continued")
        );
        assert_eq!(read("[core \"sub\"]\n\tworktree = ../other\n"), None);
        assert_eq!(read("[remote]\n\tworktree = ../other\n"), None);
        assert_eq!(read("[core]\n\tworktree = \"unterminated\n"), None);
        assert_eq!(read("[core]\n\tworktree = bad\\q\n"), None);
    }
}
