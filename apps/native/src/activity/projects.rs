use std::cmp::Ordering;

use bytebite_code_contracts::{Project, Snapshot};

use crate::activity::Group;
use crate::activity::listed::listed_sessions;

/// The Projects view's groups: Pinned when it has Sessions, every Project in
/// its saved order, and Recents.
pub(crate) fn groups(snapshot: &Snapshot) -> Vec<Group> {
    let mut ordered = listed_sessions(snapshot);
    ordered.sort_by(|a, b| {
        b.created_at_ms
            .partial_cmp(&a.created_at_ms)
            .unwrap_or(Ordering::Equal)
            .then_with(|| a.id.cmp(&b.id))
    });

    let mut groups = Vec::new();
    let pinned: Vec<String> = ordered
        .iter()
        .filter(|session| session.pinned)
        .map(|session| session.id.clone())
        .collect();
    if !pinned.is_empty() {
        groups.push(Group {
            id: "pinned".into(),
            title: "Pinned".into(),
            sessions: pinned,
            project_id: None,
        });
    }

    let mut projects: Vec<&Project> = snapshot.projects.iter().collect();
    projects.sort_by(|a, b| {
        b.pinned
            .cmp(&a.pinned)
            .then_with(|| a.position.cmp(&b.position))
            .then_with(|| a.id.cmp(&b.id))
    });
    for project in projects {
        let sessions = ordered
            .iter()
            .filter(|session| {
                !session.pinned && session.project_id.as_deref() == Some(project.id.as_str())
            })
            .map(|session| session.id.clone())
            .collect();
        groups.push(Group {
            id: project.id.clone(),
            title: project.name.clone(),
            sessions,
            project_id: Some(project.id.clone()),
        });
    }

    let recents = ordered
        .iter()
        .filter(|session| {
            !session.pinned && session.project_id.as_deref().is_none_or(str::is_empty)
        })
        .map(|session| session.id.clone())
        .collect();
    groups.push(Group {
        id: "recents".into(),
        title: "Recents".into(),
        sessions: recents,
        project_id: None,
    });
    groups
}
