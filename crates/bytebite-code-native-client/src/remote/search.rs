//! Query the active Sessions of a single verified computer. Recheck a
//! result before the window hands its editor over to the peer reader.
use super::{
    Peer, Remote,
    reader::{CHANGED, INVALID},
};
use bytebite_code_contracts::{
    RemoteAgentCall as Call, RemoteAgentReply as Reply, SessionFindPosition, SessionFindQuery,
    SessionMessageMatch, SessionSearchQuery, SessionSearchResults, SessionSummary,
};
use std::collections::{BTreeSet, HashSet};

/// A palette selection carries its checked text reference into history.
/// The reader still checks the Item and each text page. The in-reader
/// search has no palette step, so it performs the same Find on demand.
#[derive(Clone, PartialEq)]
pub struct SearchHit {
    hit: SessionMessageMatch,
    checked: Option<Box<(Peer, String, String)>>,
}

impl SearchHit {
    pub fn new(hit: SessionMessageMatch) -> Self {
        Self { hit, checked: None }
    }

    pub fn hit(&self) -> &SessionMessageMatch {
        &self.hit
    }

    pub async fn confirm(
        &mut self,
        remote: &Remote,
        peer: &Peer,
        epoch: &str,
    ) -> Result<String, String> {
        if !remote.readable(peer) {
            return Err(CHANGED.into());
        }
        if let Some(checked) = self.checked.as_deref() {
            let (owner, store, query) = checked;
            if owner != peer || store != epoch {
                return Err(CHANGED.into());
            }
            return Ok(query.clone());
        }
        let hit = &self.hit;
        let id = &hit.session_id;
        let query = hit
            .find_query
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ");
        if query.is_empty() || query.chars().count() > 200 {
            return Err(INVALID.into());
        }
        let start = SessionFindPosition {
            item_id: hit.message_id.clone(),
            occurrence: 0,
        };
        let Reply::Find { results } = remote
            .agent(
                peer,
                Call::Find {
                    query: SessionFindQuery {
                        session_id: id.clone(),
                        query: query.clone(),
                        start: Some(start.clone()),
                        expected_text: Some(hit.text_ref.clone()),
                        offset: 0,
                    },
                },
            )
            .await?
        else {
            return Err(INVALID.into());
        };
        if results.epoch != epoch
            || results.query != query
            || results.session_id != *id
            || results.target.is_none_or(|target| {
                target.turn_id != hit.turn_id
                    || target.text_ref != hit.text_ref
                    || target.position != start
            })
        {
            return Err(INVALID.into());
        }
        if !remote.readable(peer) {
            return Err(CHANGED.into());
        }
        self.checked = Some(Box::new((peer.clone(), epoch.to_owned(), query.clone())));
        Ok(query)
    }
}

impl Remote {
    /// Palette results are scoped to one live Peer. Resolve only matched active
    /// rows, never a full overview per keystroke (20 titles + 10 messages).
    pub async fn search_palette(
        &self,
        peer: &Peer,
        query: SessionSearchQuery,
    ) -> Result<(SessionSearchResults, Vec<SessionSummary>), String> {
        if !self.readable(peer) {
            return Err(CHANGED.into());
        }
        let expected = query.query.trim().to_owned();
        let Reply::Search { mut results } = self
            .agent(
                peer,
                Call::Search {
                    query,
                    titles_only: false,
                },
            )
            .await?
        else {
            return Err(INVALID.into());
        };
        if !self.readable(peer)
            || results.epoch.is_empty()
            || results.query != expected
            || results.sessions.len() > 20
            || results.messages.len() > 10
        {
            return Err(INVALID.into());
        }
        let ids: BTreeSet<_> = results
            .sessions
            .iter()
            .map(|s| s.session_id.clone())
            .chain(results.messages.iter().map(|m| m.session_id.clone()))
            .collect();
        if ids.is_empty() {
            return Ok((results, vec![]));
        }
        if ids.iter().any(|id| id.is_empty() || id.len() > 256) {
            return Err(INVALID.into());
        }
        let sessions = self
            .search_rows(peer, &results.epoch, results.sequence, &ids)
            .await?;
        let listed: HashSet<_> = sessions.iter().map(|s| &s.id).collect();
        results.sessions.retain(|s| {
            sessions
                .iter()
                .any(|r| r.id == s.session_id && r.title == s.title)
        });
        results.messages.retain(|m| {
            listed.contains(&m.session_id)
                && !m.turn_id.is_empty()
                && !m.message_id.is_empty()
                && !m.text_ref.id.is_empty()
                && !m.find_query.trim().is_empty()
        });
        Ok((results, sessions))
    }

    /// A title click must still point to a listed Session in this store.
    pub async fn confirm_title(
        &self,
        peer: &Peer,
        epoch: &str,
        sequence: u32,
        session: &str,
        title: &str,
    ) -> Result<(), String> {
        let ids = BTreeSet::from([session.to_owned()]);
        let rows = self.search_rows(peer, epoch, sequence, &ids).await?;
        if !rows.first().is_some_and(|row| row.title == title) {
            return Err(CHANGED.into());
        }
        Ok(())
    }

    async fn search_rows(
        &self,
        peer: &Peer,
        expected_epoch: &str,
        floor: u32,
        ids: &BTreeSet<String>,
    ) -> Result<Vec<SessionSummary>, String> {
        let Reply::SessionRows {
            epoch,
            sequence,
            sessions,
        } = self
            .agent(
                peer,
                Call::SessionRows {
                    session_ids: ids.iter().cloned().collect(),
                },
            )
            .await?
        else {
            return Err(INVALID.into());
        };
        let mut listed = HashSet::new();
        if !self.readable(peer)
            || epoch != expected_epoch
            || sequence < floor
            || sessions.iter().any(|s| {
                !ids.contains(&s.id)
                    || !listed.insert(s.id.clone())
                    || s.archive.is_some()
                    || s.side_chat_parent_id.is_some()
            })
        {
            return Err(CHANGED.into());
        }
        Ok(sessions)
    }
}
