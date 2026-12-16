//! Only a blocking worker knows when its handles and Git processes are gone.
//! Its caller may have stopped waiting much earlier.
use super::Engine;
use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    sync::{Arc, Condvar, Mutex},
};

const BUSY: &str = "The workspace is still being read. Try switching branches again.";

#[derive(Default)]
pub(super) struct WorkspaceReaders {
    active: Mutex<HashMap<PathBuf, usize>>,
    changed: Condvar,
}

pub(super) struct WorkspaceReadGuard {
    readers: Arc<WorkspaceReaders>,
    path: PathBuf,
}

impl Engine {
    pub(super) fn begin_workspace_read(
        &self,
        workspace: &str,
    ) -> Result<WorkspaceReadGuard, String> {
        // Register under the claim lock. Either the reader sees a switch's or
        // a worktree removal's claim, or the claimant sees the reader when it
        // starts waiting.
        let state = self.0.lock_state()?;
        state.admit_during_branch_switch(workspace)?;
        let path = PathBuf::from(workspace);
        if state
            .branch_switches
            .iter()
            .any(|root| root.starts_with(&path))
        {
            return Err(super::branches::SWITCHING.into());
        }
        // Likewise a removal waits for reads in and above its worktree, and
        // none starts there until it reports.
        if state
            .removing_worktrees
            .iter()
            .any(|worktree| worktree.starts_with(&path))
        {
            return Err(super::branches::REMOVING_WORKTREE.into());
        }
        let readers = &self.0.workspace_readers;
        *readers
            .active
            .lock()
            .map_err(|_| BUSY)?
            .entry(path.clone())
            .or_default() += 1;
        Ok(WorkspaceReadGuard {
            readers: readers.clone(),
            path,
        })
    }
}

impl WorkspaceReaders {
    /// Called with the checkout claimed and the state lock released.
    pub(super) fn drain(&self, root: &Path) -> Result<(), &'static str> {
        let active = self.active.lock().map_err(|_| BUSY)?;
        let (_active, wait) = self
            .changed
            .wait_timeout_while(
                active,
                bytebite_code_checkpoint::WORKSPACE_CHANGES_LIMIT,
                |active| {
                    active
                        .keys()
                        .any(|path| path.starts_with(root) || root.starts_with(path))
                },
            )
            .map_err(|_| BUSY)?;
        if wait.timed_out() { Err(BUSY) } else { Ok(()) }
    }
}

impl Drop for WorkspaceReadGuard {
    fn drop(&mut self) {
        let Ok(mut active) = self.readers.active.lock() else {
            return;
        };
        let count = active
            .get_mut(&self.path)
            .expect("registered workspace read");
        *count -= 1;
        if *count == 0 {
            active.remove(&self.path);
            self.readers.changed.notify_all();
        }
    }
}
