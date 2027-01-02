use super::state::BackgroundWork;
use std::cmp::Ordering;
use std::collections::HashMap;

use bytebite_code_contracts::{Project, SessionSummary, Snapshot};

use crate::activity::listed::indexed_sessions;
use crate::activity::{ActivityRow, Group};

/// Borrow the actual rows so the desktop never needs to resolve IDs back
/// into their source snapshot or allocate IDs for collapsed groups.
pub fn project_rows(snapshot: &Snapshot) -> Vec<Group<ActivityRow<'_>>> {
    let background = BackgroundWork::indexed(snapshot);
    groups(snapshot, |index, session| ActivityRow {
        source: 0,
        index,
        session,
        background: background
            .get(session.id.as_str())
            .copied()
            .unwrap_or_default(),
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

pub fn project_sort_key<'a>(project: &'a str, computer: Option<&str>) -> std::borrow::Cow<'a, str> {
    match computer {
        Some(id) => format!("{id}/{project}").into(),
        None => project.into(),
    }
}

/// The creation order is the tie breaker for both stable sorts. Never change
/// the original index: a row still points into its own computer's snapshot.
pub fn sorted_project_rows<'a>(
    snapshot: &'a Snapshot,
    sidebar: Option<&serde_json::Value>,
    computer: Option<&str>,
) -> Vec<Group<ActivityRow<'a>>> {
    use super::ProjectSort;
    let mut rows = project_rows(snapshot);
    let Some(sidebar) = sidebar.filter(|s| {
        s.get("projectSort")
            .is_some_and(serde_json::Value::is_object)
    }) else {
        return rows;
    };
    for group in &mut rows {
        let Some(project) = &group.project_id else {
            continue;
        };
        if group.sessions.len() < 2 {
            continue;
        }
        match ProjectSort::read(Some(sidebar), &project_sort_key(project, computer)) {
            ProjectSort::Created => {}
            ProjectSort::Activity => group.sessions.sort_by(|a, b| {
                settled_activity(b.session).total_cmp(&settled_activity(a.session))
            }),
            ProjectSort::Name => group
                .sessions
                .sort_by_cached_key(|row| Name::new(&row.session.title)),
        }
    }
    rows
}

fn settled_activity(session: &SessionSummary) -> f64 {
    if session.latest_turn_status.is_active() {
        session
            .latest_turn_started_at_ms
            .unwrap_or(session.last_activity_at_ms)
    } else {
        session.last_activity_at_ms
    }
}

/// Fold once per title, never per comparison. Compare runs of digits by
/// magnitude without parsing them into a bounded integer.
#[derive(Eq)]
struct Name(String);

impl Name {
    fn new(text: &str) -> Self {
        use unicode_normalization::{UnicodeNormalization, char::is_combining_mark};
        Self(if text.is_ascii() {
            text.to_ascii_lowercase()
        } else {
            text.nfd()
                .filter(|&c| !is_combining_mark(c))
                .flat_map(char::to_lowercase)
                .collect()
        })
    }
}

impl PartialEq for Name {
    fn eq(&self, other: &Self) -> bool {
        self.cmp(other).is_eq()
    }
}

impl PartialOrd for Name {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for Name {
    fn cmp(&self, other: &Self) -> Ordering {
        let (mut a, mut b) = (self.0.as_bytes(), other.0.as_bytes());
        while let (Some(x), Some(y)) = (a.first(), b.first()) {
            if x.is_ascii_digit() && y.is_ascii_digit() {
                let digits = |s: &[u8]| s.iter().take_while(|c| c.is_ascii_digit()).count();
                let (x, rest_a) = a.split_at(digits(a));
                let (y, rest_b) = b.split_at(digits(b));
                let zeros = |s: &[u8]| s.iter().take_while(|&&c| c == b'0').count();
                let (x, y) = (&x[zeros(x)..], &y[zeros(y)..]);
                let order = x.len().cmp(&y.len()).then_with(|| x.cmp(y));
                if order != Ordering::Equal {
                    return order;
                }
                (a, b) = (rest_a, rest_b);
            } else {
                if x != y {
                    return x.cmp(y);
                }
                a = &a[1..];
                b = &b[1..];
            }
        }
        a.len().cmp(&b.len())
    }
}
