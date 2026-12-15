use super::Engine;
use bytebite_code_contracts::{WorkspaceChangesData, WorkspaceChangesSnapshot};
use std::path::Path;

impl Engine {
    pub fn read_workspace_changes(
        &self,
        session_id: &str,
    ) -> Result<WorkspaceChangesSnapshot, String> {
        self.workspace_changes_snapshot(
            session_id,
            bytebite_code_checkpoint::read_saved_session_workspace_changes,
        )
    }

    pub fn read_workspace_change_counts(
        &self,
        session_id: &str,
    ) -> Result<WorkspaceChangesSnapshot, String> {
        self.workspace_changes_snapshot(
            session_id,
            bytebite_code_checkpoint::read_saved_session_workspace_change_counts,
        )
    }

    /// Both projections resolve the same Session binding and perform Git I/O outside the lock.
    fn workspace_changes_snapshot(
        &self,
        session_id: &str,
        read: fn(&Path) -> bytebite_code_checkpoint::Result<WorkspaceChangesData>,
    ) -> Result<WorkspaceChangesSnapshot, String> {
        let (epoch, workspace) = {
            let state = self.0.lock_state()?;
            let session = state.sessions.get(session_id).ok_or("Session not found")?;
            (state.epoch.clone(), session.summary.workspace.clone())
        };
        let data = if workspace.is_empty() {
            WorkspaceChangesData::Unavailable {
                message: "This Session has no workspace folder.".into(),
            }
        } else {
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
            return Err("Session workspace changed while reading. Refresh to try again.".into());
        }
        Ok(WorkspaceChangesSnapshot {
            epoch,
            session_id: session_id.into(),
            workspace,
            data,
        })
    }
}
