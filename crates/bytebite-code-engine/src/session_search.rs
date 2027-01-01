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
pub use find::find_count;
pub(super) use index::MessageIndex;
use matching::{Terms, fold};
use std::collections::{HashMap, HashSet};

#[derive(Default)]
pub(super) struct SearchState {
    /// Ignore unrelated progress while detecting changes to the search corpus.
    revision: u32,
    /// None until the first body query, or when the next query must rebuild.
    pending: Option<IndexChanges>,
    // Only the last Find Session has cached counts. A text revision alone
    // cannot distinguish a rendered message from a generated notice.
    find_changes: Option<(String, HashSet<String>)>,
    visits: HashMap<String, (f64, u32)>,
    written: HashMap<String, f64>,
}

#[derive(Default)]
struct IndexChanges {
    items: HashSet<String>,
    removed_sessions: HashSet<String>,
}

impl SearchState {
    pub(super) fn changed(
        &mut self,
        update: &EntityUpdate,
        sessions: &HashMap<String, SessionState>,
        sequence: u32,
    ) {
        if let EntityUpdate::ItemChanged { session_id, item } = update
            && matches!(
                item.kind,
                ItemKind::UserMessage | ItemKind::AssistantMessage | ItemKind::Plan
            )
            && let Some((session, ids)) = &mut self.find_changes
            && session == session_id
        {
            ids.insert(item.id.clone());
            if ids.len() > 4096 {
                self.find_changes = None;
            }
        }
        match update {
            EntityUpdate::SessionChanged { session } => {
                let Some(current) = sessions.get(&session.id) else {
                    self.revision = sequence;
                    return;
                };
                if current.summary.archive != session.archive
                    || current.summary.delegated_by != session.delegated_by
                    || current.summary.title != session.title
                {
                    self.revision = sequence;
                }
            }
            EntityUpdate::SessionRemoved { session_id } => {
                self.revision = sequence;
                if self
                    .find_changes
                    .as_ref()
                    .is_some_and(|(id, _)| id == session_id)
                {
                    self.find_changes = None;
                }
                self.visits.remove(session_id);
                self.written.remove(session_id);
                if let Some(changes) = &mut self.pending {
                    changes.removed_sessions.insert(session_id.clone());
                    if changes.removed_sessions.len() > 4096 {
                        self.pending = None;
                    }
                }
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
                if let Some(changes) = &mut self.pending {
                    changes.items.insert(item.id.clone());
                    if changes.items.len() > 4096 {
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
        session.side_chat_parent_id.is_none()
            && session.archive.is_none()
            && !session.delegated_by.as_ref().is_some_and(|parent| {
                state
                    .sessions
                    .get(&parent.parent_session_id)
                    .is_some_and(|s| s.summary.archive.is_none())
            })
    }
}

// Sender attribution is rendered alongside ordinary messages. Only the
// delegated Request and generated notices replace the message text.
fn displays_text(item: &bytebite_code_contracts::HistoryItem) -> bool {
    item.compaction.is_none()
        && item.delegated_task_ids.is_none()
        && (item.child_request.is_none() || item.sender_session_id.is_none())
}

// The final target checks use the same predicate without hydrating a body.
const DISPLAYED_TEXT: &str = "json_extract(header,'$.compaction') IS NULL
    AND json_extract(header,'$.delegatedTaskIds') IS NULL
    AND (json_extract(header,'$.childRequest') IS NULL
         OR json_extract(header,'$.senderSessionId') IS NULL)";

fn readable(state: &State) -> Result<&HistoryStore, String> {
    state
        .store
        .as_ref()
        .filter(|_| Engine::history_readable(state) && !state.closing)
        .ok_or_else(|| "History is unavailable".into())
}

/// The caller has already replaced this query, so nobody reads this message.
const CANCELLED: &str = "The search was replaced";

fn proceed(cancelled: &dyn Fn() -> bool) -> Result<(), String> {
    if cancelled() {
        return Err(CANCELLED.into());
    }
    Ok(())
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
        self.search_sessions_until_cancelled(input, &|| false)
    }

    /// A cancelled search returns an error, never partial results. Sessions it
    /// has already indexed stay indexed for the next query.
    pub fn search_sessions_until_cancelled(
        &self,
        input: SessionSearchQuery,
        cancelled: &dyn Fn() -> bool,
    ) -> Result<SessionSearchResults, String> {
        self.search_saved(input, true, cancelled)
    }

    /// Rank the same bounded titles without waiting on a cold message index.
    /// The palette can open these while its full search is still running.
    pub fn search_session_titles(
        &self,
        input: SessionSearchQuery,
    ) -> Result<SessionSearchResults, String> {
        self.search_saved(input, false, &|| false)
    }

    fn search_saved(
        &self,
        input: SessionSearchQuery,
        include_messages: bool,
        cancelled: &dyn Fn() -> bool,
    ) -> Result<SessionSearchResults, String> {
        let query: String = input.query.trim().chars().take(200).collect();
        let terms = Terms::new(&query);
        // One retry if a message settles or a Session changes visibility while
        // searching. Never claim that mixed results belong to a newer sequence.
        for _ in 0..2 {
            proceed(cancelled)?;
            let revision = self.0.lock_state()?.search.revision;
            match self.search_once(&input, &query, &terms, include_messages, cancelled) {
                Ok(Some(results)) => return Ok(results),
                Ok(None) => {}
                Err(error) => {
                    if self.0.lock_state()?.search.revision == revision {
                        return Err(error);
                    }
                }
            }
        }
        Err("Saved messages changed during search. Try again.".into())
    }

    fn search_once(
        &self,
        input: &SessionSearchQuery,
        query: &str,
        terms: &Terms,
        include_messages: bool,
        cancelled: &dyn Fn() -> bool,
    ) -> Result<Option<SessionSearchResults>, String> {
        let (indexed, candidates) = if include_messages && terms.searches_messages() {
            let (rev, rows) = self.0.search_index.candidates(self, terms, cancelled)?;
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
        let messages = self.message_matches(candidates, &sessions, &matched, terms, cancelled)?;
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
        candidates: Vec<index::IndexedMessage>,
        sessions: &HashMap<String, SearchSession>,
        matched: &HashSet<&String>,
        terms: &Terms,
        cancelled: &dyn Fn() -> bool,
    ) -> Result<Vec<SessionMessageMatch>, String> {
        let mut best: HashMap<String, Ranked> = HashMap::new();
        let mut hits = 0;
        let eligible: Vec<index::IndexedMessage> = candidates
            .into_iter()
            .filter(|candidate| {
                sessions.contains_key(&candidate.session_id)
                    && !matched.contains(&candidate.session_id)
            })
            .collect();
        'outer: for chunk in eligible.chunks(32) {
            let keys: Vec<(i64, &str)> = chunk
                .iter()
                .map(|candidate| (candidate.row, candidate.id.as_str()))
                .collect();
            let (revision, headers) = self.search_message_headers_batch(&keys)?;
            // Resolve and score one body at a time so peak memory stays bounded.
            for header in headers.into_iter().flatten() {
                proceed(cancelled)?;
                let Some((item, text)) = self.resolve_search_item(header, revision)? else {
                    continue;
                };
                let Some(hit) = terms.score(&fold(&text), false) else {
                    continue;
                };
                hits += 1;
                if hits > 2000 {
                    break 'outer;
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
    let eligible = |s: &SessionSummary| {
        SearchState::visible(state, s)
            && !(recent && input.active_session_id.as_ref() == Some(&s.id))
    };
    let missing: Vec<_> = state
        .sessions
        .values()
        .map(|row| &row.summary)
        .filter(|s| eligible(s) && !state.search.written.contains_key(&s.id))
        .map(|s| &s.id)
        .collect();
    let mut written = HashMap::new();
    if !missing.is_empty() {
        // One statement for all cache misses. The inner lookup can use the
        // partial message index and stop at the latest human message.
        const ERROR: &str = "Could not read recent Sessions";
        let ids = serde_json::to_string(&missing).map_err(|_| ERROR)?;
        let mut latest = readable(state)?
            .connection
            .prepare_cached(&format!(
                "SELECT j.value, (
                     SELECT json_extract(header,'$.createdAtMs') FROM paging_items
                     WHERE session_id=j.value AND {MESSAGE_ITEMS} AND kind='\"userMessage\"'
                       AND json_extract(header,'$.senderSessionId') IS NULL
                     ORDER BY position DESC LIMIT 1
                 ) FROM json_each(?1) j"
            ))
            .map_err(|_| ERROR)?;
        for row in latest
            .query_map([ids], |row| {
                Ok((row.get::<_, String>(0)?, row.get::<_, Option<f64>>(1)?))
            })
            .map_err(|_| ERROR)?
        {
            let (id, at) = row.map_err(|_| ERROR)?;
            let at = at.unwrap_or_else(|| state.sessions[&id].summary.created_at_ms);
            written.insert(id, at);
        }
    }
    let mut sessions = HashMap::new();
    for row in state.sessions.values() {
        let s = &row.summary;
        if !eligible(s) {
            continue;
        }
        let written = state
            .search
            .written
            .get(&s.id)
            .or_else(|| written.get(&s.id))
            .copied()
            .unwrap_or(s.created_at_ms);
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
    state.search.written.extend(written);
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
