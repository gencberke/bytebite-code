use super::Engine;
use sphyrna_contracts::{WorkspaceChangesData, WorkspaceChangesSnapshot};
use std::path::Path;

impl Engine {
    /// Resolve authority briefly, then keep Git/process I/O outside the writer lock.
    pub fn read_workspace_changes(
        &self,
        session_id: &str,
    ) -> Result<WorkspaceChangesSnapshot, String> {
        let (epoch, workspace) = {
            let state = self.0.state.lock().unwrap();
            let session = state.sessions.get(session_id).ok_or("Session not found")?;
            (state.epoch.clone(), session.summary.workspace.clone())
        };
        let data = if workspace.is_empty() {
            WorkspaceChangesData::Unavailable {
                message: "This Session has no workspace folder.".into(),
            }
        } else {
            sphyrna_checkpoint::read_saved_session_workspace_changes(Path::new(&workspace))
                .map_err(|error| error.to_string())?
        };
        let state = self.0.state.lock().unwrap();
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
