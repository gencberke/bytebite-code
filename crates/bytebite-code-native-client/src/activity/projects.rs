use std::cmp::Ordering;
use std::collections::{HashMap, HashSet};

use bytebite_code_contracts::{Project, SessionSummary, Snapshot};

use crate::activity::listed::indexed_sessions;
use crate::activity::{ActivityRow, Group};

/// Borrow the actual rows so the desktop never needs to resolve IDs back
/// into their source snapshot or allocate IDs for collapsed groups.
pub fn project_rows(snapshot: &Snapshot) -> Vec<Group<ActivityRow<'_>>> {
    let background: HashSet<_> = snapshot.background_task_sessions.iter().flatten().collect();
    groups(snapshot, |index, session| ActivityRow {
        source: 0,
        index,
        session,
        background: background.contains(&session.id),
    })
}

/// The Projects view's groups: Pinned when it has Sessions, every Project in
/// its saved order, and Recents. Keep the original Snapshot index for the UI.
pub(crate) fn groups<'a, T>(
    snapshot: &'a Snapshot,
    row: impl Fn(usize, &'a SessionSummary) -> T,
) -> Vec<Group<T>> {
    let mut projects: Vec<&Project> = snapshot.projects.iter().collect();
    projects.sort_by(|a, b| {
        b.pinned
            .cmp(&a.pinned)
            .then_with(|| a.position.cmp(&b.position))
            .then_with(|| a.id.cmp(&b.id))
    });
    let mut groups = Vec::with_capacity(projects.len() + 2);
    let mut positions: HashMap<&str, Vec<usize>> = HashMap::new();
    for project in projects {
        // A single Project needs only a direct comparison. Preserve every
        // matching group even when a Snapshot repeats a Project ID.
        if snapshot.projects.len() > 1 {
            positions.entry(&project.id).or_default().push(groups.len());
        }
        groups.push(Group {
            id: project.id.clone(),
            title: project.name.clone(),
            sessions: Vec::new(),
            project_id: Some(project.id.clone()),
        });
    }

    let mut ordered: Vec<_> = indexed_sessions(snapshot).collect();
    ordered.sort_by(|(_, a), (_, b)| {
        b.created_at_ms
            .partial_cmp(&a.created_at_ms)
            .unwrap_or(Ordering::Equal)
            .then_with(|| a.id.cmp(&b.id))
    });
    let mut pinned = Vec::new();
    let mut recents = Vec::new();
    for (index, session) in ordered {
        if session.pinned {
            pinned.push(row(index, session));
            continue;
        }
        if session.project_id.as_deref().is_none_or(str::is_empty) {
            recents.push(row(index, session));
        }
        let Some(id) = session.project_id.as_deref() else {
            continue;
        };
        if let [group] = groups.as_mut_slice() {
            if group.id == id {
                group.sessions.push(row(index, session));
            }
        } else if let Some(matches) = positions.get(id) {
            for &i in matches {
                groups[i].sessions.push(row(index, session));
            }
        }
    }

    if !pinned.is_empty() {
        groups.insert(
            0,
            Group {
                id: "pinned".into(),
                title: "Pinned".into(),
                sessions: pinned,
                project_id: None,
            },
        );
    }
    groups.push(Group {
        id: "recents".into(),
        title: "Recents".into(),
        sessions: recents,
        project_id: None,
    });
    groups
}
