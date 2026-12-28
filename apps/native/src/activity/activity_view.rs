use std::cmp::Ordering;
use std::collections::HashSet;

use bytebite_code_contracts::{SessionSummary, Snapshot};

use crate::activity::Group;
use crate::activity::filters::ActivityFilters;
use crate::activity::listed::listed_sessions;
use crate::activity::settings::ActivityGrouping;
use crate::activity::state::{self, SessionState};
use crate::activity::time;

/// The Activity view's sections (GEN-77, GEN-400). Every listed Session
/// appears exactly once; empty sections are left out.
pub(crate) fn groups(
    snapshot: &Snapshot,
    grouping: ActivityGrouping,
    now_ms: i64,
    filters: &ActivityFilters,
) -> Vec<Group> {
    let listed = listed_sessions(snapshot);
    let background: HashSet<&str> = snapshot
        .background_task_sessions
        .as_deref()
        .map(|ids| ids.iter().map(String::as_str).collect())
        .unwrap_or_default();
    let today_start = time::local_day_start_ms(now_ms);
    let since = filters.period_start_ms(today_start);
    let now = now_ms as f64;

    let mut needs_you: Vec<(&SessionSummary, i32)> = Vec::new();
    let mut working: Vec<&SessionSummary> = Vec::new();
    let mut done: Vec<&SessionSummary> = Vec::new();
    let mut rest: Vec<&SessionSummary> = Vec::new();

    for session in listed {
        let state = state::session_state(session, background.contains(session.id.as_str()));
        // A failed Turn is news until read; a waiting Request lasts until answered.
        let rank = if state == SessionState::Failed && !session.unread {
            None
        } else {
            state::needs_you_rank(state)
        };
        let attention = rank.is_some();
        if !filters.matches(session, state, attention, now, since) {
            continue;
        }
        if state::is_working_state(state) {
            working.push(session);
        } else if grouping.attention && rank.is_some() {
            needs_you.push((session, rank.unwrap_or(0)));
        } else if state == SessionState::Done {
            let expiry = if session.unread {
                None
            } else {
                Some(state::mark_expires_at(session.last_activity_at_ms, None))
            };
            match expiry {
                Some(expiry) if expiry <= now => rest.push(session),
                _ => done.push(session),
            }
        } else {
            rest.push(session);
        }
    }

    working.sort_by(|a, b| by_turn_start(a, b));
    rest.sort_by(|a, b| by_activity(a, b));

    let mut groups = Vec::new();
    if !needs_you.is_empty() {
        needs_you.sort_by(|a, b| a.1.cmp(&b.1).then_with(|| by_activity(a.0, b.0)));
        groups.push(group(
            "needs-you",
            "Needs you",
            needs_you.into_iter().map(|(session, _)| session),
        ));
    }
    if !working.is_empty() {
        groups.push(group("working", "Working", working));
    }
    if !done.is_empty() {
        done.sort_by(|a, b| by_activity(a, b));
        groups.push(group("done", "Done", done));
    }
    if !grouping.last_activity {
        if !rest.is_empty() {
            groups.push(group("recent", "Recent", rest));
        }
        return groups;
    }

    // Last activity: the rest by local calendar day, newest day first.
    // Activity dated after today (a clock set back) counts as today.
    let mut current: Option<usize> = None;
    let mut start = today_start;
    for session in rest {
        // Already newest first, so only crossing midnight needs another
        // calendar conversion.
        if current.is_none() || session.last_activity_at_ms < start as f64 {
            let day_start =
                time::local_day_start_ms(session.last_activity_at_ms as i64).min(today_start);
            let id = format!("day-{day_start}");
            let title = time::date_label(day_start, today_start);
            groups.push(Group {
                id,
                title,
                sessions: Vec::new(),
                project_id: None,
            });
            current = Some(groups.len() - 1);
            start = day_start;
        }
        if let Some(index) = current {
            groups[index].sessions.push(session.id.clone());
        }
    }
    groups
}

fn group<'a>(
    id: &str,
    title: &str,
    sessions: impl IntoIterator<Item = &'a SessionSummary>,
) -> Group {
    Group {
        id: id.to_owned(),
        title: title.to_owned(),
        sessions: sessions
            .into_iter()
            .map(|session| session.id.clone())
            .collect(),
        project_id: None,
    }
}

/// Newest activity first; equal times keep a stable order by Session ID.
fn by_activity(a: &SessionSummary, b: &SessionSummary) -> Ordering {
    b.last_activity_at_ms
        .partial_cmp(&a.last_activity_at_ms)
        .unwrap_or(Ordering::Equal)
        .then_with(|| a.id.cmp(&b.id))
}

/// Newest Turn first. Running work is ordered by when its Turn started so a
/// card moves when a Turn starts or ends, not while it runs.
fn by_turn_start(a: &SessionSummary, b: &SessionSummary) -> Ordering {
    let start = |session: &SessionSummary| {
        session
            .latest_turn_started_at_ms
            .unwrap_or(session.last_activity_at_ms)
    };
    start(b)
        .partial_cmp(&start(a))
        .unwrap_or(Ordering::Equal)
        .then_with(|| a.id.cmp(&b.id))
}
