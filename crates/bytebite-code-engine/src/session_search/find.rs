//! Find visits the open Session in history order. Keep one count per Item,
//! never one result per occurrence or a second copy of the conversation.
use super::{
    DISPLAYED_TEXT, Engine, SearchState, State, displays_text, matching, proceed, readable,
};
use bytebite_code_contracts::{
    HistoryTextRef, ItemKind, SessionFindPosition, SessionFindQuery, SessionFindResults,
    SessionFindTarget,
};
use rusqlite::{OptionalExtension, params};
use std::{
    collections::{HashMap, HashSet},
    sync::Mutex,
};

const READ_ERROR: &str = "Could not search this session";
const MISSING: &str = "The selected message is no longer available. Search again.";

#[derive(Default)]
pub(crate) struct FindCounts(Mutex<Counts>);

#[derive(Default)]
struct Counts {
    session_id: String,
    query: String,
    by_item: HashMap<String, (HistoryTextRef, u32)>,
}

struct Entry {
    id: String,
    turn: String,
    position: u32,
    kind: ItemKind,
    text: HistoryTextRef,
    live: Option<String>,
}

struct Snapshot {
    epoch: String,
    sequence: u32,
    start: Option<u32>,
    entries: Vec<Entry>,
    changed: Option<HashSet<String>>,
}

// Find matches literal displayed spelling, including accents. In particular
// it must not apply the palette's accent folding or token ranking.
fn literal(text: &str) -> String {
    text.chars()
        .map(|c| match c {
            '‘' | '’' => '\'',
            'ς' => 'σ',
            _ => {
                let mut lower = c.to_lowercase();
                let first = lower.next().unwrap_or(c);
                if lower.next().is_some() { c } else { first }
            }
        })
        .collect()
}

impl Engine {
    /// Resolve an occurrence relative to a reading position or previous hit.
    /// The cache mutex is never taken by the writer or the event path.
    pub fn find_in_session(&self, input: SessionFindQuery) -> Result<SessionFindResults, String> {
        self.find_in_session_until_cancelled(input, &|| false)
    }

    /// A cancelled search returns an error. Counts it has already read stay
    /// valid for their text revision.
    pub fn find_in_session_until_cancelled(
        &self,
        input: SessionFindQuery,
        cancelled: &dyn Fn() -> bool,
    ) -> Result<SessionFindResults, String> {
        let result = self.find_once(&input, cancelled);
        if result.is_err() && input.expected_text.is_some() {
            // A row can disappear after the snapshot was captured, including
            // while reading another Item. Report the missing palette hit
            // consistently even when that read failed before the final fence.
            let state = self.0.lock_state()?;
            check_palette_target(&state, &input)?;
        }
        result
    }

    fn find_once(
        &self,
        input: &SessionFindQuery,
        cancelled: &dyn Fn() -> bool,
    ) -> Result<SessionFindResults, String> {
        let query: String = input.query.trim().chars().take(200).collect();
        let query = query.split_whitespace().collect::<Vec<_>>().join(" ");
        let needle = literal(&query);
        let mut counts = self.0.find_counts.0.lock().map_err(|_| READ_ERROR)?;
        proceed(cancelled)?;
        let session = &input.session_id;
        let snapshot = self.find_snapshot(input, needle.is_empty())?;
        if counts.session_id != *session || counts.query != needle || snapshot.changed.is_none() {
            *counts = Counts {
                session_id: session.clone(),
                query: needle,
                ..Counts::default()
            };
        }
        if let Some(changed) = snapshot.changed {
            for id in changed {
                counts.by_item.remove(&id);
            }
        }
        let mut total = 0u32;
        let mut start = 0u32;
        let mut exact = false;
        let mut matches = Vec::new();
        for mut entry in snapshot.entries {
            let count = match counts.by_item.get(&entry.id) {
                Some((version, count)) if *version == entry.text => *count,
                _ => {
                    proceed(cancelled)?;
                    let visible = if let Some(text) = entry.live.take() {
                        matching::visible(&text)
                    } else {
                        let item = {
                            let state = self.0.lock_state()?;
                            readable(&state)?
                                .stored_item(session, &entry.turn, &entry.id, entry.kind, true)
                                .map_err(|error| error.message)?
                        };
                        if item.text.text_ref != entry.text {
                            return Err(MISSING.into());
                        }
                        if displays_text(&item) {
                            self.saved_search_text(&item)?
                        } else {
                            String::new()
                        }
                    };
                    let count = u32::try_from(literal(&visible).matches(&counts.query).count())
                        .map_err(|_| READ_ERROR)?;
                    counts
                        .by_item
                        .insert(entry.id.clone(), (entry.text.clone(), count));
                    count
                }
            };
            if let Some(position) = snapshot.start {
                if entry.position < position {
                    start = total.checked_add(count).ok_or(READ_ERROR)?;
                } else if entry.position == position
                    && let Some(anchor) = &input.start
                {
                    start = total
                        .checked_add(anchor.occurrence.min(count))
                        .ok_or(READ_ERROR)?;
                    exact = anchor.occurrence < count
                        && input.expected_text.as_ref() == Some(&entry.text);
                }
            }
            if count > 0 {
                entry.live = None;
                matches.push((total, entry));
                total = total.checked_add(count).ok_or(READ_ERROR)?;
            }
        }
        if input.expected_text.is_some() && !exact {
            return Err(MISSING.into());
        }
        let target = if total == 0 {
            None
        } else {
            let index =
                (i64::from(start) + i64::from(input.offset)).rem_euclid(i64::from(total)) as u32;
            let (base, entry) = matches
                .into_iter()
                .rev()
                .find(|(base, _)| *base <= index)
                .ok_or(READ_ERROR)?;
            Some(SessionFindTarget {
                turn_id: entry.turn,
                position: SessionFindPosition {
                    item_id: entry.id,
                    occurrence: index - base,
                },
                text_ref: entry.text,
                index,
            })
        };
        let state = self.0.lock_state()?;
        let store = readable(&state)?;
        if !state.sessions.contains_key(session) {
            return Err(MISSING.into());
        }
        check_palette_target(&state, input)?;
        if let Some(target) = &target
            && !store
                .connection
                .query_row(
                    &format!(
                        "SELECT EXISTS(SELECT 1 FROM paging_items WHERE session_id=?1
                     AND id=?2 AND turn_id=?3 AND child_item_id IS NULL
                     AND kind IN ('\"userMessage\"','\"assistantMessage\"','\"plan\"')
                     AND {DISPLAYED_TEXT})"
                    ),
                    params![session, target.position.item_id, target.turn_id],
                    |r| r.get::<_, bool>(0),
                )
                .map_err(|_| READ_ERROR)?
        {
            return Err(MISSING.into());
        }
        Ok(SessionFindResults {
            epoch: snapshot.epoch,
            sequence: snapshot.sequence,
            session_id: input.session_id.clone(),
            query,
            total_matches: total,
            target,
        })
    }

    /// Capture just ordered identities, text revisions and any unsaved live
    /// reply under one fence. Read saved text by revision after releasing it.
    fn find_snapshot(&self, input: &SessionFindQuery, empty: bool) -> Result<Snapshot, String> {
        let mut state = self.0.lock_state()?;
        let store = readable(&state)?;
        let session = state.sessions.get(&input.session_id).ok_or(MISSING)?;
        check_palette_target(&state, input)?;
        let mut snapshot = Snapshot {
            epoch: state.epoch.clone(),
            sequence: state.sequence,
            start: None,
            entries: Vec::new(),
            changed: None,
        };
        if empty {
            return Ok(snapshot);
        }
        if let Some(anchor) = &input.start {
            snapshot.start = Some(
                store
                    .connection
                    .query_row(
                        "SELECT position FROM paging_items WHERE session_id=?1 AND id=?2",
                        params![input.session_id, anchor.item_id],
                        |row| row.get(0),
                    )
                    .optional()
                    .map_err(|_| READ_ERROR)?
                    .ok_or(MISSING)?,
            );
        }
        let mut stmt = store
            .connection
            .prepare_cached(
                r#"SELECT i.id, i.turn_id, i.position, i.kind, i.completed, t.id, t.revision
               FROM paging_items i LEFT JOIN paging_texts t
                 ON t.session_id=i.session_id AND t.owner_id=i.id AND t.field='text'
               WHERE i.session_id=?1 AND i.child_item_id IS NULL
                 AND i.kind IN ('"userMessage"','"assistantMessage"','"plan"')
               ORDER BY i.position"#,
            )
            .map_err(|_| READ_ERROR)?;
        let mut rows = stmt.query([&input.session_id]).map_err(|_| READ_ERROR)?;
        while let Some(row) = rows.next().map_err(|_| READ_ERROR)? {
            let id: String = row.get(0).map_err(|_| READ_ERROR)?;
            let completed: bool = row.get(4).map_err(|_| READ_ERROR)?;
            let (text, live) = if completed {
                let revision: String = row.get(6).map_err(|_| READ_ERROR)?;
                (
                    HistoryTextRef {
                        id: row.get(5).map_err(|_| READ_ERROR)?,
                        revision: format!("{}:{revision}", state.epoch),
                    },
                    None,
                )
            } else {
                // Unfinished text has no durable body after restart.
                let Some(header) = session.live_headers.get(&id) else {
                    continue;
                };
                if !displays_text(header) {
                    continue;
                }
                let body = session
                    .items
                    .get(&id)
                    .and_then(|i| session.detail.items.get(*i))
                    .ok_or(READ_ERROR)?;
                (header.text.text_ref.clone(), Some(body.text.clone()))
            };
            snapshot.entries.push(Entry {
                id,
                turn: row.get(1).map_err(|_| READ_ERROR)?,
                position: row.get(2).map_err(|_| READ_ERROR)?,
                kind: serde_json::from_str(
                    row.get_ref(3)
                        .map_err(|_| READ_ERROR)?
                        .as_str()
                        .map_err(|_| READ_ERROR)?,
                )
                .map_err(|_| READ_ERROR)?,
                text,
                live,
            });
        }
        drop(rows);
        drop(stmt);
        // Consume invalidations only after a successful read, under the
        // snapshot fence. A writer never needs the Find worker's mutex.
        snapshot.changed = state
            .search
            .find_changes
            .replace((input.session_id.clone(), HashSet::new()))
            .filter(|(id, _)| id == &input.session_id)
            .map(|(_, ids)| ids);
        Ok(snapshot)
    }
}

fn check_palette_target(state: &State, input: &SessionFindQuery) -> Result<(), String> {
    let Some(expected) = &input.expected_text else {
        return Ok(());
    };
    let anchor = input.start.as_ref().ok_or(MISSING)?;
    let current = state.sessions.get(&input.session_id).ok_or(MISSING)?;
    if !SearchState::visible(state, &current.summary)
        || !readable(state)?
            .connection
            .prepare_cached(&format!(
                "SELECT EXISTS(SELECT 1 FROM paging_items i JOIN paging_texts t
                  ON t.session_id=i.session_id AND t.owner_id=i.id AND t.field='text'
             WHERE i.session_id=?1 AND i.id=?2 AND t.id=?3 AND ?4 || ':' || t.revision=?5
               AND i.child_item_id IS NULL AND i.completed=1
               AND i.kind IN ('\"userMessage\"','\"assistantMessage\"') AND {DISPLAYED_TEXT})"
            ))
            .and_then(|mut stmt| {
                stmt.query_row(
                    params![
                        input.session_id,
                        anchor.item_id,
                        expected.id,
                        state.epoch,
                        expected.revision
                    ],
                    |r| r.get::<_, bool>(0),
                )
            })
            .map_err(|_| READ_ERROR)?
    {
        return Err(MISSING.into());
    }
    Ok(())
}
