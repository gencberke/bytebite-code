//! Fast read-only Git checkout inspection (branch, detached HEAD, linked worktree).
//! Reads `.git` metadata directly without spawning a subprocess.
use bytebite_code_contracts::WorkspaceCheckout;
use std::{
    fs::{self, File},
    io::Read,
    path::{Path, PathBuf},
};

const MAX_META_BYTES: u64 = 4096;

/// Reads a small regular metadata file. Opening never waits (a FIFO with no
/// writer would otherwise block the caller, which may hold the engine lock),
/// and anything but a regular file is refused before it is read.
fn read_bounded(path: &Path) -> Option<String> {
    let file = open_without_waiting(path)?;
    if !file.metadata().ok()?.is_file() {
        return None;
    }
    let mut bytes = Vec::new();
    file.take(MAX_META_BYTES + 1).read_to_end(&mut bytes).ok()?;
    if bytes.len() as u64 > MAX_META_BYTES {
        return None;
    }
    String::from_utf8(bytes).ok()
}

#[cfg(unix)]
fn open_without_waiting(path: &Path) -> Option<File> {
    use std::os::unix::fs::OpenOptionsExt;
    fs::OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NONBLOCK | libc::O_CLOEXEC)
        .open(path)
        .ok()
}

#[cfg(not(unix))]
fn open_without_waiting(path: &Path) -> Option<File> {
    fs::metadata(path)
        .ok()?
        .is_file()
        .then(|| File::open(path).ok())?
}

fn locate_git_dir(workspace: &Path) -> Option<(PathBuf, bool)> {
    if workspace.as_os_str().is_empty() {
        return None;
    }
    let start = bytebite_code_contracts::path_spelling::canonical(workspace).ok()?;
    if !start.is_dir() {
        return None;
    }
    for ancestor in start.ancestors() {
        let dot_git = ancestor.join(".git");
        let meta = match fs::symlink_metadata(&dot_git) {
            Ok(meta) => meta,
            Err(_) => continue,
        };
        if !meta.is_dir() && !meta.is_file() {
            continue;
        }
        #[cfg(unix)]
        return validated_git_dir(ancestor);
        #[cfg(not(unix))]
        return unvalidated_git_dir(ancestor, &dot_git, meta.is_dir());
    }
    None
}

/// The Git directory under the same rule as branch switching and the Files
/// reader: a `.git` file must point at metadata that names this folder back,
/// so a copied worktree or submodule shows no label.
#[cfg(unix)]
fn validated_git_dir(folder: &Path) -> Option<(PathBuf, bool)> {
    let directory = crate::workspace_tree::OpenWorkspace::open(folder)
        .and_then(|folder| folder.entry(Path::new(""), true))
        .ok()?
        .file;
    let dirs = crate::tree_git_directories::TreeGitDirectories::open(folder, &directory).ok()??;
    let is_worktree = dirs.git_path != dirs.common_path;
    Some((dirs.git_path, is_worktree))
}

#[cfg(not(unix))]
fn unvalidated_git_dir(folder: &Path, dot_git: &Path, directory: bool) -> Option<(PathBuf, bool)> {
    if directory {
        return Some((dot_git.to_owned(), false));
    }
    let content = read_bounded(dot_git)?;
    let raw = content
        .lines()
        .next()?
        .trim()
        .strip_prefix("gitdir:")?
        .trim();
    if raw.is_empty() {
        return None;
    }
    let git_dir = PathBuf::from(raw);
    let resolved = if git_dir.is_absolute() {
        git_dir
    } else {
        folder.join(git_dir)
    };
    if !resolved.is_dir() {
        return None;
    }
    let is_worktree = resolved.join("commondir").is_file();
    Some((resolved, is_worktree))
}

/// Reads the workspace's current Git checkout label (branch or detached short SHA)
/// and whether it is a linked worktree. Returns `None` outside a Git repository.
pub fn read_workspace_checkout(workspace: &Path) -> Option<WorkspaceCheckout> {
    let (git_dir, is_worktree) = locate_git_dir(workspace)?;
    let head = read_bounded(&git_dir.join("HEAD"))?;
    let line = head.lines().next()?.trim();
    if line.is_empty() {
        return None;
    }
    if let Some(target) = line.strip_prefix("ref:") {
        let target = target.trim();
        if target.is_empty() {
            return None;
        }
        let label = target
            .strip_prefix("refs/heads/")
            .or_else(|| target.strip_prefix("refs/"))
            .unwrap_or(target);
        return Some(WorkspaceCheckout {
            label: label.to_owned(),
            is_worktree,
            detached: false,
        });
    }
    if line.len() >= 7 && line.chars().all(|c| c.is_ascii_hexdigit()) {
        return Some(WorkspaceCheckout {
            label: line[..7].to_owned(),
            is_worktree,
            detached: true,
        });
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::TempDir;

    #[test]
    fn reads_branch_detached_worktree_and_non_git() {
        let dir = TempDir::new().unwrap();
        assert_eq!(read_workspace_checkout(dir.path()), None);

        let git_dir = dir.path().join(".git");
        fs::create_dir(&git_dir).unwrap();
        fs::write(
            git_dir.join("HEAD"),
            "ref: refs/heads/feat/clean-composer\n",
        )
        .unwrap();
        let nested = dir.path().join("apps/desktop");
        fs::create_dir_all(&nested).unwrap();
        assert_eq!(
            read_workspace_checkout(&nested),
            Some(WorkspaceCheckout {
                label: "feat/clean-composer".into(),
                is_worktree: false,
                detached: false,
            })
        );

        fs::write(
            git_dir.join("HEAD"),
            "0123456789abcdef0123456789abcdef01234567\n",
        )
        .unwrap();
        assert_eq!(
            read_workspace_checkout(dir.path()),
            Some(WorkspaceCheckout {
                label: "0123456".into(),
                is_worktree: false,
                detached: true,
            })
        );

        let wt = TempDir::new().unwrap();
        let wt_path = wt.path().canonicalize().unwrap();
        let wt_git = git_dir.canonicalize().unwrap().join("worktrees/feat");
        fs::create_dir_all(&wt_git).unwrap();
        fs::write(wt_git.join("commondir"), "../..\n").unwrap();
        fs::write(wt_git.join("HEAD"), "ref: refs/heads/wt-branch\n").unwrap();
        fs::write(
            wt_git.join("gitdir"),
            format!("{}\n", wt_path.join(".git").display()),
        )
        .unwrap();
        fs::write(
            wt_path.join(".git"),
            format!("gitdir: {}\n", wt_git.display()),
        )
        .unwrap();
        assert_eq!(
            read_workspace_checkout(&wt_path),
            Some(WorkspaceCheckout {
                label: "wt-branch".into(),
                is_worktree: true,
                detached: false,
            })
        );
    }

    #[cfg(unix)]
    #[test]
    fn a_head_that_is_not_a_regular_file_is_refused_without_waiting() {
        use std::os::unix::ffi::OsStrExt;
        let dir = TempDir::new().unwrap();
        let git_dir = dir.path().join(".git");
        fs::create_dir(&git_dir).unwrap();
        let head = std::ffi::CString::new(git_dir.join("HEAD").as_os_str().as_bytes()).unwrap();
        // SAFETY: the path is a live, NUL-terminated C string.
        assert_eq!(unsafe { libc::mkfifo(head.as_ptr(), 0o600) }, 0);
        let workspace = dir.path().to_path_buf();
        let (sender, receiver) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let _ = sender.send(read_workspace_checkout(&workspace));
        });
        assert_eq!(
            receiver.recv_timeout(std::time::Duration::from_secs(5)),
            Ok(None),
            "reading a FIFO HEAD with no writer must not block"
        );

        fs::remove_file(git_dir.join("HEAD")).unwrap();
        fs::create_dir(git_dir.join("HEAD")).unwrap();
        assert_eq!(read_workspace_checkout(dir.path()), None);
    }
}
