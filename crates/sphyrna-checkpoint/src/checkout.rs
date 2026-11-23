//! Fast read-only Git checkout inspection (branch, detached HEAD, linked worktree).
//! Reads `.git` metadata directly without spawning a subprocess.
use sphyrna_contracts::WorkspaceCheckout;
use std::{
    fs::{self, File},
    io::Read,
    path::{Path, PathBuf},
};

const MAX_META_BYTES: u64 = 4096;

fn read_bounded(path: &Path) -> Option<String> {
    let file = File::open(path).ok()?;
    let mut bytes = Vec::new();
    file.take(MAX_META_BYTES + 1).read_to_end(&mut bytes).ok()?;
    if bytes.len() as u64 > MAX_META_BYTES {
        return None;
    }
    String::from_utf8(bytes).ok()
}

fn locate_git_dir(workspace: &Path) -> Option<(PathBuf, bool)> {
    if workspace.as_os_str().is_empty() {
        return None;
    }
    let start = fs::canonicalize(workspace).ok()?;
    if !start.is_dir() {
        return None;
    }
    for ancestor in start.ancestors() {
        let dot_git = ancestor.join(".git");
        let meta = match fs::symlink_metadata(&dot_git) {
            Ok(meta) => meta,
            Err(_) => continue,
        };
        if meta.is_dir() {
            return Some((dot_git, false));
        }
        if meta.is_file() {
            let content = read_bounded(&dot_git)?;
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
                ancestor.join(git_dir)
            };
            if !resolved.is_dir() {
                return None;
            }
            let is_worktree = resolved.join("commondir").is_file();
            return Some((resolved, is_worktree));
        }
    }
    None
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
        let wt_git = git_dir.join("worktrees/feat");
        fs::create_dir_all(&wt_git).unwrap();
        fs::write(wt_git.join("commondir"), "../..\n").unwrap();
        fs::write(wt_git.join("HEAD"), "ref: refs/heads/wt-branch\n").unwrap();
        fs::write(
            wt.path().join(".git"),
            format!("gitdir: {}\n", wt_git.display()),
        )
        .unwrap();
        assert_eq!(
            read_workspace_checkout(wt.path()),
            Some(WorkspaceCheckout {
                label: "wt-branch".into(),
                is_worktree: true,
                detached: false,
            })
        );
    }
}
