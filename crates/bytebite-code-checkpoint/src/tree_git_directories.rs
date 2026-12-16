//! The Git administrative directories of a workspace tree, found from the
//! tree's own `.git` entry without letting Git read any configuration first.
//!
//! The classification is the same on every platform. What differs is how a
//! marker is read without following a link and what identifies a folder
//! (platform seam 8): descriptors in `repository_identity.rs` on Unix,
//! handles of a pinned folder in `tree_git_directories/windows.rs`.
#[cfg(unix)]
use crate::repository_identity::{Node, marker, node};
use crate::{CheckpointError, Result};
use std::{
    fs::File,
    path::{Component, Path, PathBuf},
};
#[cfg(windows)]
mod windows;
#[cfg(windows)]
pub(crate) use windows::{Node, marker, node};

pub(crate) fn changed(what: &str) -> String {
    format!("Repository identity changed: {what}")
}

/// A Git metadata entry as found, without following it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Marker {
    Missing,
    Directory(Node),
    File(Node, Vec<u8>),
    Symlink(Node, Vec<u8>),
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
    let bytes = bytes.strip_suffix(b"\n").unwrap_or(bytes);
    let bytes = bytes.strip_suffix(b"\r").unwrap_or(bytes);
    if bytes.is_empty() || bytes.contains(&0) {
        return Err(CheckpointError::Invalid("Invalid Git metadata path".into()));
    }
    #[cfg(unix)]
    let path = {
        use std::os::unix::ffi::OsStrExt;
        Path::new(std::ffi::OsStr::from_bytes(bytes))
    };
    // Git for Windows writes these paths in UTF-8, with forward slashes.
    #[cfg(windows)]
    let path = Path::new(
        std::str::from_utf8(bytes)
            .map_err(|_| CheckpointError::Invalid("Invalid Git metadata path".into()))?,
    );
    let mut resolved = if path.is_absolute() {
        PathBuf::new()
    } else {
        base.to_owned()
    };
    let mut descending = false;
    for part in path.components() {
        match part {
            // The drive of an absolute path; a share or device path is refused below.
            #[cfg(windows)]
            Component::Prefix(prefix)
                if matches!(
                    prefix.kind(),
                    std::path::Prefix::Disk(_) | std::path::Prefix::VerbatimDisk(_)
                ) =>
            {
                resolved.push(prefix.as_os_str())
            }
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

#[cfg(test)]
mod tests {
    use super::*;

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
