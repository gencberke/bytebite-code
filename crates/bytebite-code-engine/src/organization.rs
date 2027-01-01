use super::command_decision::{AfterCommit, Decision, Refused};
use super::{Effect, Engine, State, id};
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
    /// Task rows survive deletion, so an old missing intermediate Session
    /// must not hide a surviving descendant. UNION bounds even a cycle.
    pub(super) fn deletion_tree(&self, root: &str) -> Result<Vec<String>, String> {
        if !self.sessions.contains_key(root) {
            return Err("Session not found".into());
        }
        if let Some(error) = &self.runtime_recovery_error {
            return Err(format!(
                "Cannot delete while provider cleanup is incomplete: {error}"
            ));
        }
        let connection = &self
            .store
            .as_ref()
            .ok_or("History is unavailable")?
            .connection;
        let mut statement = connection
            .prepare(
                "WITH RECURSIVE tree(id) AS (
                SELECT ?1 UNION
                SELECT child_session_id FROM delegated_tasks JOIN tree ON parent_session_id=tree.id
             ) SELECT id FROM tree",
            )
            .map_err(|error| error.to_string())?;
        let mut ids = Vec::new();
        let mut tree = statement
            .query_map([root], |row| row.get::<_, String>(0))
            .and_then(|rows| rows.collect::<rusqlite::Result<Vec<_>>>())
            .map_err(|e| e.to_string())?;
        // Side chats are leaves. Expiring one must not decode every Session on disk.
        if !self.is_side_chat(root) {
            let sides: Vec<_> = self
                .sessions
                .values()
                .filter_map(|row| {
                    let parent = row.summary.side_chat_parent_id.as_ref()?;
                    tree.contains(parent).then(|| row.summary.id.clone())
                })
                .collect();
            tree.extend(sides);
        }
        for id in tree {
            let Some(session) = self.sessions.get(&id) else {
                continue;
            };
            if session.remote_workspace_busy() {
                return Err(format!(
                    "Close remote terminals and finish file transfers in “{}” before deleting this session.",
                    session.summary.title
                ));
            }
            if session.summary.latest_turn_status.is_active()
                || self.runtime_turn(&id).is_some()
                || self.subagent_working(&id)
                || self.task_pinned(&id)
                || self.running_tasks.of_child(&id)
            {
                return Err(if id == root {
                    "Stop the active turn and wait for cleanup before deleting this session".into()
                } else {
                    format!(
                        "Stop work in subagent session “{}” before deleting this session",
                        session.summary.title
                    )
                });
            }
            if self.recovering_worktrees.contains(&id) {
                return Err(super::session_worktrees::CLEANING_UP_WORKTREE.into());
            }
            ids.push(id);
        }
        Ok(ids)
    }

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
            self.engine
                .sync_compaction_wakes(&mut state, [self.id.as_str()]);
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
        folder: String,
        promote: bool,
        reads: &super::folder_reads::FolderReads,
    ) -> Result<Decision, Refused> {
        let root = reads
            .directory(&folder)
            .ok_or_else(|| format!("Choose an existing folder: {folder}"))?;
        let mut changes = vec![];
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
        Ok(Decision {
            project_id: Some(project.id),
            changes,
            ..Default::default()
        })
    }

    pub(super) fn change_project(
        &self,
        state: &State,
        project_id: String,
        change: ProjectChange,
    ) -> Result<Decision, Refused> {
        let mut project = state
            .projects
            .get(&project_id)
            .ok_or("Project not found")?
            .clone();
        let mut changes = vec![];
        match change {
            ProjectChange::Rename(name) => {
                if name.trim().is_empty() {
                    return Err("Enter a Project name".into());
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
                    return Err("Project position is out of range".into());
                }
                let Some(old) = all.iter().position(|p| p.id == project_id) else {
                    return Err("Project not found".into());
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
        Ok(Decision {
            project_id: Some(project_id),
            changes,
            ..Default::default()
        })
    }

    pub(super) fn remove_project(
        &self,
        state: &State,
        project_id: String,
    ) -> Result<Decision, Refused> {
        let removed = state.projects.get(&project_id).ok_or("Project not found")?;
        let mut changes = vec![];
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
        let mut effect = None;
        if let Some(mut draft) = state.draft.clone()
            && draft.project_id.as_ref() == Some(&project_id)
        {
            draft.project_id = None;
            if self.0.managed_workspace_root.is_some() {
                draft.workspace.clear();
            }
            // The removed Project's checkout and worktree choice go with it.
            draft.workspace_choice = None;
            draft.launch_workspace = None;
            draft.checkout = None;
            draft.work_mode_revision = id();
            draft.checking = false;
            draft.selection = None;
            draft.availability = None;
            draft.error = Some("Project removed; choose a new target".into());
            changes.push(EntityUpdate::DraftChanged { draft: Some(draft) });
            effect = Some(Effect::InvalidateTarget);
        }
        Ok(Decision {
            project_id: Some(project_id),
            changes,
            effect,
            ..Default::default()
        })
    }

    pub(super) fn change_session(
        &self,
        state: &State,
        session_id: String,
        change: SessionChange,
    ) -> Result<Decision, Refused> {
        let session = state.sessions.get(&session_id).ok_or("Session not found")?;
        let mut summary = session.summary.clone();
        let mut after = AfterCommit::default();
        match change {
            SessionChange::Rename(title) => {
                if title.trim().is_empty() {
                    return Err("Enter a session title".into());
                }
                summary.title = title;
                after.cancel_title = Some(session_id);
            }
            SessionChange::Pin(pinned) => summary.pinned = pinned,
            SessionChange::Unread(unread) => {
                summary.unread = unread;
                after.marked_unread = unread.then_some(session_id);
            }
        }
        let mut changes = vec![];
        if summary != session.summary {
            changes.push(EntityUpdate::SessionChanged { session: summary });
        }
        Ok(Decision {
            changes,
            after,
            ..Default::default()
        })
    }

    pub(super) fn select_session(
        &self,
        state: &State,
        session_id: Option<String>,
    ) -> Result<Decision, Refused> {
        let mut decision = match &session_id {
            Some(id) => self.change_session(state, id.clone(), SessionChange::Unread(false))?,
            None => Decision::default(),
        };
        // The selection itself lives in memory. Only clearing the unread mark
        // is saved, with a receipt.
        decision.unsaved = decision.changes.is_empty();
        decision.after.selection = Some(session_id);
        Ok(decision)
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
            {
                None
            } else if let Ok(ids) = state.deletion_tree(&session_id) {
                if ids.iter().any(|id| state.deleting_sessions.contains(id)) {
                    return Self::refused(command_id, "This session is already being deleted");
                }
                let finished: Vec<_> = ids
                    .iter()
                    .filter_map(|id| Some(state.runtime(id)?.attachment.as_ref()?.finished.clone()))
                    .collect();
                let mut reservations = Vec::new();
                if !finished.is_empty() {
                    for id in ids {
                        state.deleting_sessions.insert(id.clone());
                        state.turn_changes.abandon_session_captures(&id);
                        self.close_attachment(&mut state, &id);
                        reservations.push(DeletingSession {
                            engine: self.clone(),
                            id,
                        });
                    }
                }
                Some((reservations, finished))
            } else {
                None
            }
        };
        let _reservations = if let Some((reservations, waits)) = wait {
            for mut finished in waits {
                while !*finished.borrow_and_update() && finished.changed().await.is_ok() {}
            }
            reservations
        } else {
            Vec::new()
        };
        self.dispatch(command)
    }

    pub(super) fn delete_session(
        &self,
        state: &State,
        session_id: String,
        remove_worktree: bool,
    ) -> Result<Decision, Refused> {
        let ids = state.deletion_tree(&session_id)?;
        if ids.iter().any(|id| state.has_runtime(id)) {
            return Err(
                "Stop the active turn and wait for cleanup before deleting this session".into(),
            );
        }
        let worktree = state.sessions[&session_id]
            .summary
            .worktree
            .as_deref()
            .cloned()
            .filter(|_| remove_worktree);
        Ok(Decision {
            changes: ids
                .into_iter()
                .map(|session_id| EntityUpdate::SessionRemoved { session_id })
                .collect(),
            after: AfterCommit {
                remove_worktree: worktree.map(|worktree| (session_id, worktree)),
                ..Default::default()
            },
            ..Default::default()
        })
    }
}
