use std::collections::HashSet;

use bytebite_code_contracts::{SessionSummary, Snapshot};

/// The Sessions the sidebar lists (D-77).
///
/// Archived Sessions and side chats stay out of the sidebar. A delegated child
/// is shown only inside its parent Session while that parent is active; a
/// child whose parent was archived, deleted or hidden is listed like any other.
pub(crate) fn listed_sessions(snapshot: &Snapshot) -> Vec<&SessionSummary> {
    indexed_sessions(snapshot).map(|(_, s)| s).collect()
}

pub(super) fn indexed_sessions(
    snapshot: &Snapshot,
) -> impl Iterator<Item = (usize, &SessionSummary)> {
    let active = snapshot
        .sessions
        .iter()
        .enumerate()
        .filter(|(_, session)| session.archive.is_none() && !is_side_chat(session));
    let candidates = active.clone();
    let mut parents = None;
    active.filter(move |(_, session)| {
        let Some(delegated) = &session.delegated_by else {
            return true;
        };
        // Only delegated children need a lookup. A parent may come later.
        let ids = parents.get_or_insert_with(|| {
            candidates
                .clone()
                .map(|(_, session)| session.id.as_str())
                .collect::<HashSet<_>>()
        });
        !ids.contains(delegated.parent_session_id.as_str())
    })
}

fn is_side_chat(session: &SessionSummary) -> bool {
    session
        .side_chat_parent_id
        .as_deref()
        .is_some_and(|parent| !parent.is_empty())
}
