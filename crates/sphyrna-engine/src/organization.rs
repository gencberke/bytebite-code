use super::{Engine, State, id};
use sphyrna_contracts::{CommandReceipt, EntityUpdate, Project};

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

impl Engine {
    pub(super) fn add_project(
        &self,
        state: &State,
        receipt: &mut CommandReceipt,
        changes: &mut Vec<EntityUpdate>,
        folder: String,
        promote: bool,
    ) {
        let root = match std::fs::canonicalize(&folder) {
            Ok(path) if path.is_dir() => path,
            _ => {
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
        if session.summary.latest_turn_status.is_active()
            || state.runtimes.contains_key(&session_id)
            || state.finishing_sessions.contains(&session_id)
        {
            receipt.error = Some(
                "Stop the active Turn and wait for cleanup before deleting this Session".into(),
            );
            return;
        }
        changes.push(EntityUpdate::SessionRemoved { session_id });
        receipt.accepted = true;
    }
}
