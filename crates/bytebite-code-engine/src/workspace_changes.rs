use super::Engine;
use bytebite_code_contracts::{WorkspaceChangesData, WorkspaceChangesSnapshot};
use std::{
    collections::HashSet,
    path::Path,
    time::{Duration, Instant},
};

impl Engine {
    /// How long one Workspace Changes read may take from its admission.
    pub const WORKSPACE_CHANGES_LIMIT: Duration = bytebite_code_checkpoint::WORKSPACE_CHANGES_LIMIT;
    /// What a Workspace Changes read that ran out of time reports.
    pub const WORKSPACE_CHANGES_TIMED_OUT: &str =
        "Workspace Changes timed out. Refresh to try again.";

    pub fn read_workspace_changes(
        &self,
        session_id: &str,
    ) -> Result<WorkspaceChangesSnapshot, String> {
        self.read_workspace_changes_until(
            session_id,
            Instant::now() + Self::WORKSPACE_CHANGES_LIMIT,
            false,
        )
    }

    pub fn read_workspace_change_counts(
        &self,
        session_id: &str,
    ) -> Result<WorkspaceChangesSnapshot, String> {
        self.read_workspace_changes_until(
            session_id,
            Instant::now() + Self::WORKSPACE_CHANGES_LIMIT,
            true,
        )
    }

    /// Reads Workspace Changes, or only their counts, under a deadline the
    /// caller fixed when it admitted the request, so queueing counts against it.
    pub fn read_workspace_changes_until(
        &self,
        session_id: &str,
        deadline: Instant,
        counts_only: bool,
    ) -> Result<WorkspaceChangesSnapshot, String> {
        let read = if counts_only {
            bytebite_code_checkpoint::read_saved_session_workspace_change_counts_until
        } else {
            bytebite_code_checkpoint::read_saved_session_workspace_changes_until
        };
        let read = |workspace: &Path| Ok((read(workspace, deadline)?, ()));
        let (snapshot, ()) = self.workspace_changes_snapshot(session_id, deadline, read)?;
        Ok(snapshot)
    }

    /// What is not committed, with each path once: every path with its counts,
    /// or only `path` and then its patch. The second value names the files of
    /// which only a part is staged.
    pub fn read_uncommitted_changes_until(
        &self,
        session_id: &str,
        path: Option<&str>,
        deadline: Instant,
    ) -> Result<(WorkspaceChangesSnapshot, HashSet<String>), String> {
        self.workspace_changes_snapshot(session_id, deadline, |workspace| {
            let read = bytebite_code_checkpoint::read_saved_session_uncommitted_until;
            let changes = read(workspace, path, deadline)?;
            Ok((changes.data, changes.partly_staged))
        })
    }

    /// Every projection resolves the same Session binding and performs Git I/O outside the lock.
    fn workspace_changes_snapshot<T: Default>(
        &self,
        session_id: &str,
        deadline: Instant,
        read: impl FnOnce(&Path) -> bytebite_code_checkpoint::Result<(WorkspaceChangesData, T)>,
    ) -> Result<(WorkspaceChangesSnapshot, T), String> {
        let (epoch, workspace) = {
            let state = self.0.lock_state()?;
            let session = state.sessions.get(session_id).ok_or("Session not found")?;
            (state.epoch.clone(), session.summary.workspace.clone())
        };
        let (data, more) = if workspace.is_empty() {
            let data = WorkspaceChangesData::Unavailable {
                message: "This session has no workspace folder.".into(),
            };
            (data, T::default())
        } else {
            if Instant::now() >= deadline {
                return Err(Self::WORKSPACE_CHANGES_TIMED_OUT.into());
            }
            // Held for the whole read on this thread, which is the worker's
            // lifetime even after a caller stops waiting.
            let _read = self
                .begin_workspace_read(&workspace)
                .map_err(|_| WORKSPACE_CHANGED)?;
            read(Path::new(&workspace)).map_err(|error| error.to_string())?
        };
        let state = self.0.lock_state()?;
        if state.epoch != epoch
            || state
                .sessions
                .get(session_id)
                .map(|session| &session.summary.workspace)
                != Some(&workspace)
        {
            return Err(WORKSPACE_CHANGED.into());
        }
        let snapshot = WorkspaceChangesSnapshot {
            epoch,
            session_id: session_id.into(),
            workspace,
            data,
        };
        Ok((snapshot, more))
    }
}

const WORKSPACE_CHANGED: &str = "Session workspace changed while reading. Refresh to try again.";
