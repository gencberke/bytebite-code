//! Saved Session palette. Resolving a hit is read-only and starts no provider.
mod find;
mod index;
mod matching;

use super::{Engine, HistoryStore, SessionState, State, history_store::MESSAGE_ITEMS};
use bytebite_code_contracts::{
    EntityUpdate, ItemKind, MessageAuthor, SessionMessageMatch, SessionSearchQuery,
    SessionSearchResults, SessionSummary, SessionTitleMatch,
};
pub(super) use find::FindCounts;
pub(super) use index::MessageIndex;
use matching::{Terms, fold};
use rusqlite::OptionalExtension;
use std::collections::{HashMap, HashSet};

#[derive(Default)]
pub(super) struct SearchState {
    /// Ignore unrelated progress while detecting changes to the search corpus.
    revision: u32,
    /// None until the first body query, or when the next query must rebuild.
    pending: Option<HashSet<String>>,
    visits: HashMap<String, (f64, u32)>,
    written: HashMap<String, f64>,
}

impl SearchState {
    pub(super) fn changed(
        &mut self,
        update: &EntityUpdate,
        sessions: &HashMap<String, SessionState>,
        sequence: u32,
    ) {
        match update {
            EntityUpdate::SessionChanged { session } => {
                let Some(current) = sessions.get(&session.id) else {
                    self.revision = sequence;
                    return;
                };
                if current.summary.archive != session.archive
                    || current.summary.delegated_by != session.delegated_by
                {
                    self.pending = None;
                    self.revision = sequence;
                } else if current.summary.title != session.title {
                    self.revision = sequence;
                }
            }
            EntityUpdate::SessionRemoved { session_id } => {
                self.revision = sequence;
                self.visits.remove(session_id);
                self.written.remove(session_id);
                // SQLite may reuse the row ids of a deleted Session.
                self.pending = None;
            }
            EntityUpdate::ItemChanged { item, .. }
                if item.completed
                    && item.child_item_id.is_none()
                    && matches!(
                        item.kind,
                        ItemKind::UserMessage | ItemKind::AssistantMessage
                    ) =>
            {
                self.revision = sequence;
                if item.kind == ItemKind::UserMessage {
                    self.written.remove(&item.session_id);
                }
                if let Some(ids) = &mut self.pending {
                    ids.insert(item.id.clone());
                    if ids.len() > 4096 {
                        self.pending = None;
                    }
                }
            }
            _ => {}
        }
    }

    pub(super) fn opened(&mut self, id: &str) {
        let visit = self.visits.entry(id.into()).or_default();
        visit.0 = super::now();
        visit.1 = visit.1.saturating_add(1);
    }

    fn visible(state: &State, session: &SessionSummary) -> bool {
        session.archive.is_none()
            && !session.delegated_by.as_ref().is_some_and(|parent| {
                state
                    .sessions
                    .get(&parent.parent_session_id)
                    .is_some_and(|s| s.summary.archive.is_none())
            })
    }
}

fn readable(state: &State) -> Result<&HistoryStore, String> {
    state
        .store
        .as_ref()
        .filter(|_| Engine::history_readable(state) && !state.closing)
        .ok_or_else(|| "History is unavailable".into())
}

struct SearchSession {
    title: String,
    recent: f64,
    opens: u32,
    picked: bool,
}

struct Ranked {
    quality: u8,
    count: u32,
    message: SessionMessageMatch,
}

impl Engine {
    /// Blocking. Indexing, Markdown rendering and scoring run outside the
    /// history lock. Only committed history is searched, even for a live Turn.
    pub fn search_sessions(
        &self,
        input: SessionSearchQuery,
    ) -> Result<SessionSearchResults, String> {
        let query: String = input.query.trim().chars().take(200).collect();
        let terms = Terms::new(&query);
        // One retry if a message settles or a Session changes visibility while
        // searching. Never claim that mixed results belong to a newer sequence.
        for _ in 0..2 {
            if let Some(results) = self.search_once(&input, &query, &terms)? {
                return Ok(results);
            }
        }
        Err("Saved messages changed during search. Try again.".into())
    }

    fn search_once(
        &self,
        input: &SessionSearchQuery,
        query: &str,
        terms: &Terms,
    ) -> Result<Option<SessionSearchResults>, String> {
        let (indexed, candidates) = if terms.searches_messages() {
            let (rev, rows) = self.0.search_index.candidates(self, terms)?;
            (Some(rev), rows)
        } else {
            (None, Vec::new())
        };
        let (epoch, sequence, revision, sessions) = {
            let mut guard = self.0.lock_state()?;
            let state = &mut *guard;
            if indexed.is_some_and(|rev| rev != state.search.revision) {
                return Ok(None);
            }
            readable(state)?;
            let sessions = session_catalog(state, input, query.is_empty())?;
            (
                state.epoch.clone(),
                state.sequence,
                state.search.revision,
                sessions,
            )
        };
        let (titles, matched) = title_matches(&sessions, terms, query.is_empty());
        let messages = self.message_matches(candidates, &sessions, &matched, terms)?;
        if self.0.lock_state()?.search.revision != revision {
            return Ok(None);
        }
        Ok(Some(SessionSearchResults {
            epoch,
            sequence,
            query: query.into(),
            sessions: titles,
            messages,
        }))
    }

    fn message_matches(
        &self,
        candidates: Vec<i64>,
        sessions: &HashMap<String, SearchSession>,
        matched: &HashSet<&String>,
        terms: &Terms,
    ) -> Result<Vec<SessionMessageMatch>, String> {
        let mut best: HashMap<String, Ranked> = HashMap::new();
        let mut hits = 0;
        for row in candidates {
            let Some((item, text)) = self.search_message(row)? else {
                continue;
            };
            if !sessions.contains_key(&item.session_id) || matched.contains(&item.session_id) {
                continue;
            }
            let Some(hit) = terms.score(&fold(&text), false) else {
                continue;
            };
            hits += 1;
            if hits > 2000 {
                break;
            }
            let author = if item.kind == ItemKind::UserMessage {
                MessageAuthor::User
            } else {
                MessageAuthor::Assistant
            };
            let mut count = 1;
            if let Some(saved) = best.get_mut(&item.session_id) {
                if hit.quality < saved.quality {
                    continue;
                }
                if hit.quality == saved.quality {
                    saved.count += 1;
                    count = saved.count;
                    if (author == MessageAuthor::User, item.created_at_ms)
                        <= (
                            saved.message.author == MessageAuthor::User,
                            saved.message.created_at_ms,
                        )
                    {
                        continue;
                    }
                }
            }
            let (snippet, find_query) = hit.excerpt(&text);
            best.insert(
                item.session_id.clone(),
                Ranked {
                    quality: hit.quality,
                    count,
                    message: SessionMessageMatch {
                        session_id: item.session_id,
                        turn_id: item.turn_id,
                        message_id: item.id,
                        text_ref: item.text.text_ref,
                        author,
                        created_at_ms: item.created_at_ms,
                        snippet_matches: terms.highlights(&snippet, false),
                        snippet,
                        find_query,
                    },
                },
            );
        }
        let mut best: Vec<_> = best.into_values().collect();
        best.sort_by(|a, b| {
            let left = &sessions[&a.message.session_id];
            let right = &sessions[&b.message.session_id];
            (b.quality >= 80)
                .cmp(&(a.quality >= 80))
                .then(right.picked.cmp(&left.picked))
                .then(b.quality.cmp(&a.quality))
                .then(b.count.cmp(&a.count))
                .then(right.opens.cmp(&left.opens))
                .then_with(|| right.recent.total_cmp(&left.recent))
                .then_with(|| b.message.created_at_ms.total_cmp(&a.message.created_at_ms))
                .then(a.message.session_id.cmp(&b.message.session_id))
        });
        Ok(best.into_iter().take(10).map(|r| r.message).collect())
    }
}

fn session_catalog(
    state: &mut State,
    input: &SessionSearchQuery,
    recent: bool,
) -> Result<HashMap<String, SearchSession>, String> {
    let store = state.store.as_ref().ok_or("History is unavailable")?;
    let mut latest = store
        .connection
        .prepare_cached(&format!(
            "SELECT json_extract(header,'$.createdAtMs') FROM paging_items
                 WHERE session_id=?1 AND {MESSAGE_ITEMS} AND kind='\"userMessage\"'
                   AND json_extract(header,'$.senderSessionId') IS NULL
                 ORDER BY position DESC LIMIT 1"
        ))
        .map_err(|_| "Could not read recent Sessions")?;
    let mut sessions = HashMap::new();
    for row in state.sessions.values() {
        let s = &row.summary;
        if !SearchState::visible(state, s)
            || (recent && input.active_session_id.as_ref() == Some(&s.id))
        {
            continue;
        }
        let written = match state.search.written.get(&s.id) {
            Some(at) => *at,
            None => {
                let at = latest
                    .query_row([&s.id], |row| row.get(0))
                    .optional()
                    .map_err(|_| "Could not read recent Sessions")?
                    .unwrap_or(s.created_at_ms);
                state.search.written.insert(s.id.clone(), at);
                at
            }
        };
        let (opened, opens) = state.search.visits.get(&s.id).copied().unwrap_or_default();
        sessions.insert(
            s.id.clone(),
            SearchSession {
                title: s.title.clone(),
                recent: written.max(opened),
                opens,
                picked: input.picked_session_id.as_ref() == Some(&s.id),
            },
        );
    }
    Ok(sessions)
}

fn title_matches<'a>(
    sessions: &'a HashMap<String, SearchSession>,
    terms: &Terms,
    recent: bool,
) -> (Vec<SessionTitleMatch>, HashSet<&'a String>) {
    let mut titles = Vec::new();
    for (id, session) in sessions {
        let quality = if recent {
            0
        } else {
            let Some(hit) = terms.score(&fold(&session.title), true) else {
                continue;
            };
            hit.quality
        };
        titles.push((quality, id, session));
    }
    titles.sort_by(|(qa, ia, a), (qb, ib, b)| {
        qb.cmp(qa)
            .then_with(|| {
                if recent {
                    std::cmp::Ordering::Equal
                } else {
                    b.picked.cmp(&a.picked).then(b.opens.cmp(&a.opens))
                }
            })
            .then_with(|| b.recent.total_cmp(&a.recent))
            .then(ia.cmp(ib))
    });
    titles.truncate(if recent { 12 } else { 20 });
    let matched = titles.iter().map(|(_, id, _)| *id).collect();
    let titles = titles
        .into_iter()
        .map(|(_, id, s)| SessionTitleMatch {
            session_id: id.clone(),
            title: s.title.clone(),
            recent_at_ms: s.recent,
            title_matches: terms.highlights(&s.title, true),
        })
        .collect();

    (titles, matched)
}
