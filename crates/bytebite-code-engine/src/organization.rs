use super::{Engine, State, id};
use bytebite_code_contracts::{Command, CommandReceipt, EntityUpdate, Project};

pub(super) enum ProjectChange {
    Rename(String),
    Pin(bool),
    Move(u32),
}
pub(super) enum SessionChange {
    Rename(String),
    Pin(bool),
    Unread(bool),
}

impl State {
    pub(super) fn ordered_projects(&self) -> Vec<Project> {
        let mut projects: Vec<_> = self.projects.values().cloned().collect();
        projects
            .sort_by(|a, b| (!a.pinned, a.position, &a.id).cmp(&(!b.pinned, b.position, &b.id)));
        projects
    }
}

struct DeletingSession {
    engine: Engine,
    id: String,
}

impl Drop for DeletingSession {
    fn drop(&mut self) {
        if let Ok(mut state) = self.engine.0.lock_state() {
            state.deleting_sessions.remove(&self.id);
            // A deletion that failed keeps the Session's arm.
            self.engine.sync_limit_wakes(&mut state, [self.id.as_str()]);
            if state.sessions.contains_key(&self.id) && !state.runtime_blocks(&self.id) {
                self.engine.schedule_queue(&mut state, self.id.clone());
            }
        }
    }
}

impl Engine {
    pub(super) fn add_project(
        &self,
        state: &State,
        receipt: &mut CommandReceipt,
        changes: &mut Vec<EntityUpdate>,
        folder: String,
        promote: bool,
        reads: &super::folder_reads::FolderReads,
    ) {
        let root = match reads.directory(&folder) {
            Some(path) => path,
            None => {
                receipt.error = Some(format!("Choose an existing folder: {folder}"));
                return;
            }
        };
        let root = root.to_string_lossy().into_owned();
        let existing = state.projects.values().find(|p| p.root == root);
        let project = existing.cloned().unwrap_or_else(|| Project {
            id: id(),
            name: std::path::Path::new(&root)
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_else(|| root.clone()),
            root: root.clone(),
            pinned: false,
            position: state
                .projects
                .values()
                .map(|p| p.position)
                .max()
                .map_or(0, |p| p.saturating_add(1)),
        });
        if existing.is_none() {
            changes.push(EntityUpdate::ProjectChanged {
                project: project.clone(),
            });
        }
        if promote {
            for session in state.order.iter().filter_map(|id| state.sessions.get(id)) {
                if session.summary.project_id.is_none() && session.summary.workspace == root {
                    let mut summary = session.summary.clone();
                    summary.project_id = Some(project.id.clone());
                    changes.push(EntityUpdate::SessionChanged { session: summary });
                }
            }
        }
        receipt.accepted = true;
        receipt.project_id = Some(project.id);
    }

    pub(super) fn change_project(
        &self,
        state: &State,
        receipt: &mut CommandReceipt,
        changes: &mut Vec<EntityUpdate>,
        project_id: String,
        change: ProjectChange,
    ) {
        let Some(project) = state.projects.get(&project_id) else {
            receipt.error = Some("Project not found".into());
            return;
        };
        let mut project = project.clone();
        match change {
            ProjectChange::Rename(name) => {
                if name.trim().is_empty() {
                    receipt.error = Some("Enter a Project name".into());
                    return;
                }
                project.name = name;
                changes.push(EntityUpdate::ProjectChanged { project });
            }
            ProjectChange::Pin(pinned) => {
                project.pinned = pinned;
                changes.push(EntityUpdate::ProjectChanged { project });
            }
            ProjectChange::Move(position) => {
                let mut all: Vec<_> = state.projects.values().cloned().collect();
                all.sort_by(|a, b| (a.position, &a.id).cmp(&(b.position, &b.id)));
                if position as usize >= all.len() {
                    receipt.error = Some("Project position is out of range".into());
                    return;
                }
                let Some(old) = all.iter().position(|p| p.id == project_id) else {
                    receipt.error = Some("Project not found".into());
                    return;
                };
                let moved = all.remove(old);
                all.insert(position as usize, moved);
                for (position, mut item) in all.into_iter().enumerate() {
                    if item.position != position as u32 {
                        item.position = position as u32;
                        changes.push(EntityUpdate::ProjectChanged { project: item });
                    }
                }
            }
        }
        receipt.accepted = true;
        receipt.project_id = Some(project_id);
    }

    pub(super) fn remove_project(
        &self,
        state: &State,
        receipt: &mut CommandReceipt,
        changes: &mut Vec<EntityUpdate>,
        project_id: String,
    ) {
        let Some(removed) = state.projects.get(&project_id) else {
            receipt.error = Some("Project not found".into());
            return;
        };
        for session in state.order.iter().filter_map(|id| state.sessions.get(id)) {
            let mut session = session.summary.clone();
            if session.project_id.as_ref() == Some(&project_id) {
                session.project_id = None;
                changes.push(EntityUpdate::SessionChanged { session });
            }
        }
        for project in state
            .projects
            .values()
            .filter(|p| p.position > removed.position)
        {
            let mut project = project.clone();
            project.position -= 1;
            changes.push(EntityUpdate::ProjectChanged { project });
        }
        changes.push(EntityUpdate::ProjectRemoved {
            project_id: project_id.clone(),
        });
        receipt.accepted = true;
        receipt.project_id = Some(project_id);
    }

    pub(super) fn change_session(
        &self,
        state: &State,
        receipt: &mut CommandReceipt,
        changes: &mut Vec<EntityUpdate>,
        session_id: String,
        change: SessionChange,
    ) {
        receipt.session_id = Some(session_id.clone());
        let Some(session) = state.sessions.get(&session_id) else {
            receipt.error = Some("Session not found".into());
            return;
        };
        let mut summary = session.summary.clone();
        match change {
            SessionChange::Rename(title) => {
                if title.trim().is_empty() {
                    receipt.error = Some("Enter a Session title".into());
                    return;
                }
                summary.title = title;
            }
            SessionChange::Pin(pinned) => summary.pinned = pinned,
            SessionChange::Unread(unread) => summary.unread = unread,
        }
        if summary != session.summary {
            changes.push(EntityUpdate::SessionChanged { session: summary });
        }
        receipt.accepted = true;
    }

    /// Close an idle attachment before committing the deletion and its receipt.
    /// The host uses this async route so cleanup can finish on the engine executor.
    pub async fn dispatch_delete(
        &self,
        command_id: String,
        session_id: String,
        remove_worktree: bool,
    ) -> CommandReceipt {
        let command = Command::DeleteSession {
            command_id: command_id.clone(),
            session_id: session_id.clone(),
            remove_worktree,
        };
        let wait = {
            let Ok(mut state) = self.0.lock_state() else {
                return Self::refused(command_id, super::ENGINE_FAILED);
            };
            if state.closing
                || Self::storage_failed(&state)
                || state.runtime_recovery_error.is_some()
                || state
                    .store
                    .as_ref()
                    .is_some_and(|store| matches!(store.receipt(&command_id), Ok(Some(_))))
                || state
                    .sessions
                    .get(&session_id)
                    .is_none_or(|session| session.summary.latest_turn_status.is_active())
            {
                None
            } else if state.deleting_sessions.contains(&session_id) {
                return Self::refused(command_id, "This Session is already being deleted");
            } else if let Some(finished) = state
                .runtime(&session_id)
                .and_then(|runtime| runtime.attachment.as_ref())
                .map(|attachment| attachment.finished.clone())
            {
                state.deleting_sessions.insert(session_id.clone());
                state.turn_changes.abandon_session_captures(&session_id);
                self.close_attachment(&mut state, &session_id);
                Some((
                    DeletingSession {
                        engine: self.clone(),
                        id: session_id,
                    },
                    finished,
                ))
            } else {
                None
            }
        };
        let _reservation = if let Some((reservation, mut finished)) = wait {
            while !*finished.borrow_and_update() && finished.changed().await.is_ok() {}
            Some(reservation)
        } else {
            None
        };
        self.dispatch(command)
    }

    pub(super) fn delete_session(
        &self,
        state: &State,
        receipt: &mut CommandReceipt,
        changes: &mut Vec<EntityUpdate>,
        session_id: String,
    ) {
        receipt.session_id = Some(session_id.clone());
        let Some(session) = state.sessions.get(&session_id) else {
            receipt.error = Some("Session not found".into());
            return;
        };
        if let Some(error) = &state.runtime_recovery_error {
            receipt.error = Some(format!(
                "Cannot delete while provider cleanup is incomplete: {error}"
            ));
            return;
        }
        if session.summary.latest_turn_status.is_active() || state.has_runtime(&session_id) {
            receipt.error = Some(
                "Stop the active Turn and wait for cleanup before deleting this Session".into(),
            );
            return;
        }
        if state.recovering_worktrees.contains(&session_id) {
            receipt.error = Some(super::session_worktrees::CLEANING_UP_WORKTREE.into());
            return;
        }
        changes.push(EntityUpdate::SessionRemoved { session_id });
        receipt.accepted = true;
    }
}
