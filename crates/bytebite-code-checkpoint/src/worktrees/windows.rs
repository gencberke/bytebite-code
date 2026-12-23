//! Windows Git jobs and the filesystem checks needed before a write.
use super::*;
use crate::{
    git_read::{
        self,
        windows::{self, CheckoutExit},
    },
    pinned_folder::{self, EntryKind, PinnedFolder},
    tree_git_directories::TreeGitDirectories,
};
use std::{fs, os::windows::process::ExitStatusExt};

pub(super) fn pin(path: &Path) -> Result<PinnedFolder, String> {
    PinnedFolder::open(path).map_err(|e| format!("Cannot open {} safely: {e}", path.display()))
}

pub(super) fn verify(path: &Path, common: &Path, linked: bool) -> Result<(), String> {
    let root = pin(path)?;
    let dirs = TreeGitDirectories::open(path, root.handle()).map_err(|e| e.to_string())?;
    if dirs.is_some_and(|dirs| dirs.common_path == common && (!linked || dirs.git_path != common)) {
        return Ok(());
    }
    Err(format!(
        "{} no longer names the expected checkout.",
        path.display()
    ))
}

// Create missing parents one at a time, pinning each before continuing.
// Git creates the final directory itself.
pub(super) fn prepare_parent(folder: &Path) -> Result<PinnedFolder, String> {
    let parent = folder.parent().ok_or("Missing worktree parent.")?;
    let mut missing = Vec::new();
    let mut existing = parent;
    while matches!(fs::symlink_metadata(existing), Err(e) if e.kind() == std::io::ErrorKind::NotFound)
    {
        missing.push(existing);
        existing = existing.parent().ok_or("Missing worktree parent.")?;
    }
    let mut guard = pin(existing)?;
    for path in missing.into_iter().rev() {
        if let Err(e) = fs::create_dir(path)
            && e.kind() != std::io::ErrorKind::AlreadyExists
        {
            return Err(format!("Could not create {}: {e}", path.display()));
        }
        guard = pin(path)?;
    }
    Ok(guard)
}

// A filter or scanner can briefly hold a checkout open after Git stops.
// Keep the parent pinned and never retry a changed entry kind.
fn can_delete(
    parent: &PinnedFolder,
    name: &std::ffi::OsStr,
    expected: EntryKind,
    until: Instant,
) -> bool {
    let deadline = until.min(Instant::now() + Duration::from_secs(1));
    loop {
        if let Ok(kind) = pinned_folder::check_delete_access(parent.handle(), name) {
            return kind == expected;
        }
        let remaining = deadline.saturating_duration_since(Instant::now());
        if remaining.is_zero() {
            return false;
        }
        std::thread::sleep(remaining.min(Duration::from_millis(25)));
    }
}

// Git for Windows can descend through a junction. Refuse a preview or
// recursive deletion unless we saw only ordinary folders and files.
pub(super) fn check_contents(path: &Path, removing: bool) -> Result<(), String> {
    let until = Instant::now() + if removing { REMOVE_LIMIT } else { PROBE_LIMIT };
    let mut pending = vec![path.to_owned()];
    while let Some(folder) = pending.pop() {
        let parent = pin(&folder)?;
        for entry in pinned_folder::entries(parent.handle()) {
            if Instant::now() >= until {
                return Err("Checking worktree contents timed out.".into());
            }
            let entry = entry.map_err(|e| e.to_string())?;
            if removing && !can_delete(&parent, &entry.name, entry.kind, until) {
                return Err(format!(
                    "Cannot remove {}. Close any programs using it and check its permissions.",
                    folder.join(entry.name).display()
                ));
            }
            match entry.kind {
                EntryKind::Directory => pending.push(folder.join(entry.name)),
                EntryKind::File => {}
                _ => {
                    return Err(format!(
                        "Cannot remove a worktree containing a link or special file at {}.",
                        folder.join(entry.name).display()
                    ));
                }
            }
        }
    }
    Ok(())
}

pub(super) fn before_removal(
    common: &Path,
    path: &Path,
    gone: bool,
) -> Result<PinnedFolder, String> {
    // Git recursively deletes its private registration too, including
    // when the checkout was already gone. Never let it follow a junction.
    check_contents(&common.join("worktrees"), false)?;
    let mut ancestor = path.parent().ok_or("Missing worktree parent.")?;
    if gone {
        while matches!(fs::symlink_metadata(ancestor), Err(e) if e.kind() == std::io::ErrorKind::NotFound)
        {
            ancestor = ancestor.parent().ok_or("Missing worktree parent.")?;
        }
    }
    let parent = pin(ancestor)?;
    if !gone {
        verify(path, common, true)?;
        let name = path.file_name().ok_or("Missing worktree name.")?;
        if !can_delete(
            &parent,
            name,
            EntryKind::Directory,
            Instant::now() + REMOVE_LIMIT,
        ) {
            return Err(format!(
                "Cannot remove {}. Close any programs using it and check its permissions.",
                path.display()
            ));
        }
        check_contents(path, true)?;
    }
    Ok(parent)
}

fn completed(output: git_read::ReadOutput, stopped: bool) -> Supervised {
    Supervised {
        status: output.status,
        stdout: output.stdout,
        stderr: output.stderr,
        stopped,
        timed_out: false,
        incomplete: output.limited,
    }
}

fn cwd(command: &Command) -> Result<PinnedFolder, String> {
    pin(command
        .get_current_dir()
        .ok_or("Git has no working folder.")?)
}

pub(super) fn probe_command(command: Command) -> Result<Supervised, String> {
    let _cwd = cwd(&command)?;
    let output = git_read::execute(
        command,
        &[],
        None,
        OUTPUT_BYTES,
        Instant::now() + PROBE_LIMIT,
    )
    .map_err(|e| e.to_string())?;
    Ok(completed(output, false))
}

pub(super) fn write(
    command: Command,
    stop: Option<&AtomicBool>,
    limit: Duration,
) -> Result<Supervised, Unfinished> {
    let _cwd = cwd(&command).map_err(Unfinished::Failed)?;
    let asked = || stop.is_some_and(|flag| flag.load(Ordering::Acquire));
    if asked() {
        return Ok(Supervised {
            status: ExitStatus::from_raw(0),
            stdout: Vec::new(),
            stderr: Vec::new(),
            stopped: true,
            timed_out: false,
            incomplete: false,
        });
    }
    match windows::run_writer(command, limit, stop).map_err(Unfinished::Failed)? {
        CheckoutExit::Exited(output) => Ok(completed(output, asked())),
        CheckoutExit::StillRunning(done) if stop.is_none() => {
            // Removal and ref cleanup run off the UI thread. Keep their
            // removal claim until Git has stopped changing files.
            let _ = done.recv();
            Err(Unfinished::Failed(
                "Git exceeded the cleanup time limit. Check the worktree and its branch.".into(),
            ))
        }
        CheckoutExit::StillRunning(_) => Err(Unfinished::Running(if asked() {
            "Git is still creating the worktree. Check its state before using it.".into()
        } else {
            format!(
                "Git did not finish creating the worktree in {} minutes. Check its state before using it.",
                limit.as_secs() / 60
            )
        })),
    }
}
