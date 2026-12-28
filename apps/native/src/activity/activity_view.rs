use std::cmp::Ordering;
use std::collections::HashSet;

use bytebite_code_contracts::{SessionSummary, Snapshot};

use crate::activity::Group;
use crate::activity::filters::ActivityFilters;
use crate::activity::listed::indexed_sessions;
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
    merged([("local", snapshot)], grouping, now_ms, filters, None)
        .0
        .into_iter()
        .map(|group| Group {
            id: group.id,
            title: group.title,
            project_id: None,
            sessions: group
                .sessions
                .into_iter()
                .map(|r| r.session.id.clone())
                .collect(),
        })
        .collect()
}

/// The source and row indices are valid only for this projection's inputs.
/// Navigation must capture the actual owner and epoch before crossing an await.
#[derive(Clone, Copy)]
pub struct ActivityRow<'a> {
    pub source: usize,
    pub index: usize,
    pub session: &'a SessionSummary,
    pub background: bool,
}

/// Evaluate parent visibility, background work and filters per computer before
/// sorting all visible rows together. Report hidden attention even for a
/// computer excluded by the filter.
pub fn merged<'a>(
    computers: impl IntoIterator<Item = (&'a str, &'a Snapshot)>,
    grouping: ActivityGrouping,
    now_ms: i64,
    filters: &ActivityFilters,
    opened: Option<(&str, &str)>,
) -> (Vec<Group<ActivityRow<'a>>>, usize) {
    let mut hidden = 0;
    let today_start = time::local_day_start_ms(now_ms);
    let since = filters.period_start_ms(today_start);
    let now = now_ms as f64;

    let mut needs_you: Vec<(ActivityRow, i32)> = Vec::new();
    let mut working: Vec<ActivityRow> = Vec::new();
    let mut done: Vec<ActivityRow> = Vec::new();
    let mut rest: Vec<ActivityRow> = Vec::new();

    for (source, (computer, snapshot)) in computers.into_iter().enumerate() {
        let background: HashSet<_> = snapshot.background_task_sessions.iter().flatten().collect();
        for (index, session) in indexed_sessions(snapshot) {
            let row = ActivityRow {
                source,
                index,
                session,
                background: background.contains(&session.id),
            };
            let state = state::session_state(session, row.background);
            // A failed Turn is news until read; a waiting Request lasts until answered.
            let rank = if state == SessionState::Failed && !session.unread {
                None
            } else {
                state::needs_you_rank(state)
            };
            let attention = rank.is_some();
            if opened != Some((computer, session.id.as_str()))
                && !filters.matches(computer, session, state, attention, now, since)
            {
                hidden += usize::from(attention);
                continue;
            }
            if state::is_working_state(state) {
                working.push(row);
            } else if grouping.attention && rank.is_some() {
                needs_you.push((row, rank.unwrap_or(0)));
            } else if state == SessionState::Done {
                let expiry = if session.unread {
                    None
                } else {
                    Some(state::mark_expires_at(session.last_activity_at_ms, None))
                };
                match expiry {
                    Some(expiry) if expiry <= now => rest.push(row),
                    _ => done.push(row),
                }
            } else {
                rest.push(row);
            }
        }
    }
    working.sort_by(|a, b| by_turn_start(a.session, b.session));
    rest.sort_by(|a, b| by_activity(a.session, b.session));

    let mut groups = Vec::new();
    if !needs_you.is_empty() {
        needs_you.sort_by(|a, b| {
            a.1.cmp(&b.1)
                .then_with(|| by_activity(a.0.session, b.0.session))
        });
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
        done.sort_by(|a, b| by_activity(a.session, b.session));
        groups.push(group("done", "Done", done));
    }
    if !grouping.last_activity {
        if !rest.is_empty() {
            groups.push(group("recent", "Recent", rest));
        }
        return (groups, hidden);
    }

    // Last activity: the rest by local calendar day, newest day first.
    // Activity dated after today (a clock set back) counts as today.
    let mut current: Option<usize> = None;
    let mut start = today_start;
    for row in rest {
        let session = row.session;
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
            groups[index].sessions.push(row);
        }
    }
    (groups, hidden)
}

fn group<'a>(
    id: &str,
    title: &str,
    sessions: impl IntoIterator<Item = ActivityRow<'a>>,
) -> Group<ActivityRow<'a>> {
    Group {
        id: id.to_owned(),
        title: title.to_owned(),
        sessions: sessions.into_iter().collect(),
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
