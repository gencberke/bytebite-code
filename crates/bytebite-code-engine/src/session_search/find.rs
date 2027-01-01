//! Find visits the open Session in history order. Keep one count per message,
//! never one result per occurrence or a second copy of the conversation. While
//! a reply streams, read only the messages that changed since the last Find.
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
    ops::Range,
    sync::Mutex,
};

const READ_ERROR: &str = "Could not search this session";
const MISSING: &str = "The selected message is no longer available. Search again.";

#[derive(Default)]
pub(crate) struct FindCounts(Mutex<Counts>);

#[derive(Default)]
struct Counts {
    /// Empty when the next Find must read every message again.
    session_id: String,
    query: String,
    /// The messages of the Session in history order, as of the last snapshot.
    entries: Vec<Entry>,
    #[cfg(test)]
    rows_read: usize,
}

impl Counts {
    /// The saved rows are not what the list says, so it cannot be trusted.
    fn distrust(&mut self) {
        self.session_id.clear();
    }
}

struct Entry {
    id: String,
    turn: String,
    position: u32,
    kind: ItemKind,
    text: HistoryTextRef,
    /// Its text still grows, without an event that names it as changed.
    live: bool,
    /// None until this text was searched for the query.
    count: Option<u32>,
}

struct Snapshot {
    epoch: String,
    sequence: u32,
    start: Option<u32>,
    /// Unsaved text that has no count yet, by position.
    bodies: HashMap<u32, String>,
}

/// What Find shows of a Session: its messages, but none of a child's.
const MESSAGES: &str = r#"SELECT i.id, i.turn_id, i.position, i.kind, i.completed, t.id, t.revision
   FROM paging_items i LEFT JOIN paging_texts t
     ON t.session_id=i.session_id AND t.owner_id=i.id AND t.field='text'
   WHERE i.session_id=?1 AND i.child_item_id IS NULL
     AND i.kind IN ('"userMessage"','"assistantMessage"','"plan"')"#;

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

/// How often Find counts `query` in this Markdown.
pub fn find_count(markdown: &str, query: &str) -> usize {
    let needle = literal(query);
    if needle.is_empty() {
        return 0;
    }
    literal(&matching::visible(markdown))
        .matches(&needle)
        .count()
}

/// Where the source spells one visible occurrence.
fn source_range(markdown: &str, query: &str, occurrence: u32) -> Option<Range<usize>> {
    let needle = literal(query);
    if needle.is_empty() {
        return None;
    }
    let mut marks = Vec::new();
    let raw = matching::raw(markdown, |at, text, span| {
        // Inline code has its backticks in the span.
        let inside = markdown[span.clone()].find(text).unwrap_or(0);
        marks.push((at, span.start + inside, span.end));
    });
    let mut folded = String::with_capacity(raw.len());
    matching::collapsed(&raw, |_, piece| folded.push_str(&literal(piece)));
    let (at, _) = folded.match_indices(&needle).nth(occurrence as usize)?;
    // Folding keeps one character for each, so characters can be counted back.
    let first = folded[..at].chars().count();
    let last = first + needle.chars().count() - 1;
    let (mut seen, mut start, mut end) = (0, None, None);
    matching::collapsed(&raw, |at, piece| {
        let count = piece.chars().count();
        let place = |wanted: usize| {
            let (index, c) = piece.char_indices().nth(wanted.checked_sub(seen)?)?;
            Some((at + index, c.len_utf8()))
        };
        start = start.or_else(|| place(first));
        end = end.or_else(|| place(last));
        seen += count;
    });
    let source = |raw: usize| {
        let index = marks
            .partition_point(|(at, ..)| *at <= raw)
            .checked_sub(1)?;
        let (at, start, end) = marks[index];
        Some((start + raw - at).min(end))
    };
    let (end, width) = end?;
    let start = markdown.floor_char_boundary(source(start?.0)?);
    let end = markdown.ceil_char_boundary(source(end)?.saturating_add(width).min(markdown.len()));
    (start < end).then_some(start..end)
}

/// The page of `text` that starts this range, and the part of it there. Pages
/// start at multiples of `size`, rounded down to a character.
fn page_range(text: &str, range: Range<usize>, size: usize) -> Option<(usize, Range<usize>)> {
    let first = text.get(range.start..)?.chars().next()?;
    let page = (range.start + first.len_utf8() - 1) / size;
    let start = text.floor_char_boundary(page * size);
    let end = text.floor_char_boundary((page + 1) * size);
    Some((page, range.start - start..range.end.min(end) - start))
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
        let empty = needle.is_empty();
        if !empty && counts.query != needle {
            counts.query = needle;
            for entry in &mut counts.entries {
                entry.count = None;
            }
        }
        let mut snapshot = self.find_snapshot(input, &mut counts, empty, cancelled)?;
        let counts = &mut *counts;
        let mut total = 0u32;
        let mut start = 0u32;
        let mut exact = false;
        let searched = if empty { 0 } else { counts.entries.len() };
        for index in 0..searched {
            let entry = &counts.entries[index];
            let count = if let Some(count) = entry.count {
                count
            } else {
                proceed(cancelled)?;
                let live = snapshot.bodies.remove(&entry.position);
                match self.count_entry(session, entry, live, &counts.query) {
                    Ok(count) => {
                        counts.entries[index].count = Some(count);
                        count
                    }
                    Err(error) => {
                        counts.distrust();
                        return Err(error);
                    }
                }
            };
            let entry = &counts.entries[index];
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
            total = total.checked_add(count).ok_or(READ_ERROR)?;
        }
        if input.expected_text.is_some() && !exact {
            return Err(MISSING.into());
        }
        let target = if total == 0 {
            None
        } else {
            let index =
                (i64::from(start) + i64::from(input.offset)).rem_euclid(i64::from(total)) as u32;
            let mut occurrence = index;
            let entry = counts
                .entries
                .iter()
                .find(|entry| {
                    let count = entry.count.unwrap_or(0);
                    let here = occurrence < count;
                    if !here {
                        occurrence -= count;
                    }
                    here
                })
                .ok_or(READ_ERROR)?;
            Some(SessionFindTarget {
                turn_id: entry.turn.clone(),
                position: SessionFindPosition {
                    item_id: entry.id.clone(),
                    occurrence,
                },
                text_ref: entry.text.clone(),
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
            counts.distrust();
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

    /// How often this message says the query. `live` is its unsaved text.
    fn count_entry(
        &self,
        session: &str,
        entry: &Entry,
        live: Option<String>,
        query: &str,
    ) -> Result<u32, String> {
        let visible = if entry.live {
            matching::visible(&live.ok_or(READ_ERROR)?)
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
        u32::try_from(literal(&visible).matches(query).count()).map_err(|_| READ_ERROR.into())
    }

    /// A long message opens by page. Name the page of one occurrence, and its
    /// place in the source that page shows.
    pub fn find_page(
        &self,
        session: &str,
        item: &str,
        text: &HistoryTextRef,
        query: &str,
        occurrence: u32,
        size: usize,
    ) -> Result<Option<(usize, Range<usize>)>, String> {
        let live = {
            let state = self.0.lock_state()?;
            let current = state.sessions.get(session).ok_or(MISSING)?;
            current
                .items
                .get(item)
                .and_then(|index| current.detail.items.get(*index))
                .filter(|item| !item.completed)
                .map(|item| item.text.clone())
        };
        let body = match live {
            Some(body) => body,
            None => self.saved_text(session, text)?,
        };
        Ok(source_range(&body, query, occurrence).and_then(|range| page_range(&body, range, size)))
    }

    /// Bring the ordered identities, text revisions and any unsaved live reply
    /// up to date under one fence. Read saved text by revision after releasing
    /// it. A Session's messages keep their position and leave only with it, so
    /// the changed and the unfinished ones are all that can differ.
    fn find_snapshot(
        &self,
        input: &SessionFindQuery,
        counts: &mut Counts,
        empty: bool,
        cancelled: &dyn Fn() -> bool,
    ) -> Result<Snapshot, String> {
        // What was counted of an unfinished message holds until its text grows.
        let live: HashMap<String, (HistoryTextRef, Option<u32>)> = counts
            .entries
            .iter()
            .filter(|entry| entry.live)
            .map(|entry| (entry.id.clone(), (entry.text.clone(), entry.count)))
            .collect();
        let mut state = self.0.lock_state()?;
        let store = readable(&state)?;
        let session = state.sessions.get(&input.session_id).ok_or(MISSING)?;
        check_palette_target(&state, input)?;
        let mut snapshot = Snapshot {
            epoch: state.epoch.clone(),
            sequence: state.sequence,
            start: None,
            bodies: HashMap::new(),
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
        // No list of changes, or one of another Session, proves nothing.
        let changed = state
            .search
            .find_changes
            .as_ref()
            .filter(|(id, _)| *id == input.session_id && *id == counts.session_id)
            .map(|(_, ids)| ids);
        let mut entries = Vec::new();
        let mut add = |row: &rusqlite::Row<'_>| -> Result<(), String> {
            proceed(cancelled)?;
            let id: String = row.get(0).map_err(|_| READ_ERROR)?;
            let position: u32 = row.get(2).map_err(|_| READ_ERROR)?;
            let completed: bool = row.get(4).map_err(|_| READ_ERROR)?;
            let mut count = None;
            let text = if completed {
                let revision: String = row.get(6).map_err(|_| READ_ERROR)?;
                HistoryTextRef {
                    id: row.get(5).map_err(|_| READ_ERROR)?,
                    revision: format!("{}:{revision}", state.epoch),
                }
            } else {
                // Unfinished text has no durable body after restart.
                let Some(header) = session.live_headers.get(&id) else {
                    return Ok(());
                };
                if !displays_text(header) {
                    return Ok(());
                }
                let text = header.text.text_ref.clone();
                // A text revision alone cannot distinguish a rendered message
                // from a generated notice, so a change drops the count.
                count = live
                    .get(&id)
                    .filter(|(counted, _)| {
                        *counted == text && changed.is_some_and(|ids| !ids.contains(&id))
                    })
                    .and_then(|(_, count)| *count);
                if count.is_none() {
                    let body = session
                        .items
                        .get(&id)
                        .and_then(|i| session.detail.items.get(*i))
                        .ok_or(READ_ERROR)?;
                    snapshot.bodies.insert(position, body.text.clone());
                }
                text
            };
            entries.push(Entry {
                id,
                turn: row.get(1).map_err(|_| READ_ERROR)?,
                position,
                kind: serde_json::from_str(
                    row.get_ref(3)
                        .map_err(|_| READ_ERROR)?
                        .as_str()
                        .map_err(|_| READ_ERROR)?,
                )
                .map_err(|_| READ_ERROR)?,
                text,
                live: !completed,
                count,
            });
            Ok(())
        };
        let touched: Option<HashSet<&String>> =
            changed.map(|ids| ids.iter().chain(live.keys()).collect());
        if let Some(touched) = &touched {
            let mut stmt = store
                .connection
                .prepare_cached(&format!("{MESSAGES} AND i.id=?2"))
                .map_err(|_| READ_ERROR)?;
            for id in touched {
                proceed(cancelled)?;
                let mut rows = stmt
                    .query(params![input.session_id, id])
                    .map_err(|_| READ_ERROR)?;
                if let Some(row) = rows.next().map_err(|_| READ_ERROR)? {
                    add(row)?;
                }
            }
        } else {
            let mut stmt = store
                .connection
                .prepare_cached(&format!("{MESSAGES} ORDER BY i.position"))
                .map_err(|_| READ_ERROR)?;
            let mut rows = stmt.query([&input.session_id]).map_err(|_| READ_ERROR)?;
            while let Some(row) = rows.next().map_err(|_| READ_ERROR)? {
                add(row)?;
            }
        }
        #[cfg(test)]
        {
            counts.rows_read += entries.len();
        }
        match touched {
            Some(touched) if touched.is_empty() => {}
            Some(touched) => {
                counts.entries.retain(|entry| !touched.contains(&entry.id));
                counts.entries.append(&mut entries);
                counts.entries.sort_by_key(|entry| entry.position);
            }
            None => {
                counts.entries = entries;
                counts.session_id.clone_from(&input.session_id);
            }
        }
        // Consume invalidations only after a successful read, under the
        // snapshot fence. A writer never needs the Find worker's mutex.
        state.search.find_changes = Some((input.session_id.clone(), HashSet::new()));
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

#[cfg(test)]
mod tests {
    use super::{Counts, find_count, page_range, source_range};
    use crate::history_paging_tests::{item, live_engine_fixture};
    use bytebite_code_contracts::{
        EntityUpdate, Item, ItemKind, SessionFindPosition, SessionFindQuery, SessionFindResults,
    };
    use bytebite_code_provider::protocol::ProviderEvent;

    #[test]
    fn a_refresh_reads_what_changed_and_finds_what_a_fresh_search_finds() {
        let (_dir, engine, session, turn) = live_engine_fixture();
        let change = |items: Vec<Item>| {
            let updates = items
                .into_iter()
                .map(|item| EntityUpdate::ItemChanged {
                    session_id: session.clone(),
                    item,
                })
                .collect();
            let mut state = engine.0.lock_state().unwrap();
            assert!(engine.transition(&mut state, updates, None, true));
        };
        let message = |position: u32, text: &str| {
            item(
                &session,
                &turn,
                position,
                ItemKind::UserMessage,
                text.into(),
            )
        };
        change(
            (1000..1300)
                .map(|n| message(n * 2, "A needle in the hay"))
                .collect(),
        );
        let find = |query: &str, start: Option<&SessionFindPosition>| {
            engine.find_in_session(SessionFindQuery {
                session_id: session.clone(),
                query: query.into(),
                start: start.cloned(),
                expected_text: None,
                offset: 0,
            })
        };
        let rows = || std::mem::take(&mut engine.0.find_counts.0.lock().unwrap().rows_read);
        // A refresh, and how many rows it read. A search without what earlier
        // ones left behind must answer the same.
        let refresh = |query: &str| -> (SessionFindResults, usize) {
            let start = SessionFindPosition {
                item_id: "item-2100".into(),
                occurrence: 0,
            };
            rows();
            let shown = find(query, Some(&start)).unwrap();
            let read = rows();
            let kept = std::mem::take(&mut *engine.0.find_counts.0.lock().unwrap());
            let changes = engine.0.lock_state().unwrap().search.find_changes.take();
            assert_eq!(find(query, Some(&start)).unwrap(), shown);
            assert!(rows() > 300);
            *engine.0.find_counts.0.lock().unwrap() = kept;
            engine.0.lock_state().unwrap().search.find_changes = changes;
            (shown, read)
        };
        let (first, read) = refresh("needle");
        assert_eq!((first.total_matches, read > 300), (300, true));
        let stream = |text: &str| {
            engine.ingest(&session, &turn, ProviderEvent::Text { text: text.into() });
        };
        stream("One needle");
        let (found, read) = refresh("needle");
        assert_eq!((found.total_matches, read), (301, 1));
        // Nothing but text says that the reply grows.
        stream(" and another needle");
        let (found, read) = refresh("needle");
        assert_eq!((found.total_matches, read), (302, 1));
        assert_eq!(found.target.as_ref().unwrap().index, 50);
        // Another query counts again, over the same messages.
        let (found, read) = refresh("another");
        assert_eq!((found.total_matches, read), (1, 1));
        engine.ingest(
            &session,
            &turn,
            ProviderEvent::TextCompleted {
                text: "No match at all".into(),
            },
        );
        let (found, read) = refresh("needle");
        assert_eq!((found.total_matches, read), (300, 1));
        assert_eq!(refresh("needle").1, 0);

        // One is rewritten, one arrives between two others, one becomes the
        // work of a child, one a notice and one another kind of Item.
        let mut child = message(2020, "A needle in the hay");
        child.child_item_id = Some("task".into());
        let mut notice = message(2022, "A needle in the hay");
        notice.delegated_task_ids = Some(Default::default());
        let mut other = message(2024, "A needle in the hay");
        other.kind = ItemKind::Notice;
        change(vec![
            message(2010, "Needle, needle and needle"),
            message(2031, "A new needle"),
            child,
            notice,
            other,
        ]);
        let (found, read) = refresh("needle");
        assert_eq!((found.total_matches, read), (300, 3));

        // A replaced search stops between rows, and the next one is complete.
        *engine.0.find_counts.0.lock().unwrap() = Counts::default();
        let checks = std::cell::Cell::new(0);
        let query = SessionFindQuery {
            session_id: session.clone(),
            query: "needle".into(),
            start: None,
            expected_text: None,
            offset: 0,
        };
        let stopped = engine.find_in_session_until_cancelled(query, &|| {
            checks.set(checks.get() + 1);
            checks.get() > 20
        });
        assert!(stopped.is_err());
        assert_eq!((checks.get(), rows()), (21, 0));
        assert_eq!(refresh("needle").0, found);
    }

    #[test]
    fn an_occurrence_maps_back_to_the_source_that_spells_it() {
        let source = "Ünder 🎉 the **big\nred**  `barn`.\n\n- The BIG red one\n";
        let at = |query, nth| source_range(source, query, nth).map(|range| &source[range]);
        assert_eq!(find_count(source, "big red"), 2);
        assert_eq!(at("big red", 0), Some("big\nred"));
        assert_eq!(at("big red", 1), Some("BIG red"));
        assert_eq!(at("barn", 0), Some("barn"));
        assert_eq!(at("the big", 0), Some("the **big"));
        assert_eq!(at("ünder", 0), Some("Ünder"));
        assert_eq!(at("big red", 2), None);
    }

    #[test]
    fn a_page_starts_with_the_character_its_boundary_cuts() {
        // The page boundary at 4 falls inside the emoji.
        let text = "abc🎉needle";
        assert_eq!(page_range(text, 3..7, 4), Some((1, 0..4)));
        assert_eq!(page_range(text, 7..13, 4), Some((1, 4..5)));
        assert_eq!(page_range(text, 0..1, 4), Some((0, 0..1)));
    }
}
