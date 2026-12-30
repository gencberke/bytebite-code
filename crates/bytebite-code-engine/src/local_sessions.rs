//! Local clients may consume a receipt long after the corresponding event.
//! Publish only Session identity and availability, before waking subscribers.
use super::{Engine, EngineUpdate, Inner, SessionState, State};
use std::{
    collections::BTreeMap,
    sync::{Arc, RwLock, Weak},
};

#[derive(Clone, Copy)]
pub struct LocalSession {
    pub side: bool,
    pub archived: bool,
    pub active: bool,
}

impl From<&SessionState> for LocalSession {
    fn from(row: &SessionState) -> Self {
        let s = &row.summary;
        Self {
            side: s.side_chat_parent_id.is_some(),
            archived: s.archive.is_some(),
            active: s.latest_turn_status.is_active() && s.side_chat_expires_at_ms.is_none(),
        }
    }
}

#[derive(Default)]
struct Index {
    rows: BTreeMap<String, LocalSession>,
    readable: bool,
    epoch: String,
    // The native draft store commits separately. Keep only unacknowledged
    // deletions, including those hidden by a local subscription gap.
    removed: BTreeMap<String, u32>,
}

#[derive(Clone)]
pub struct LocalSessions {
    engine: Weak<Inner>,
    index: Arc<RwLock<Index>>,
}

impl Engine {
    /// Called once by the owner of the local composer, before serving
    /// external commands. An unreadable history grants no deletion rights.
    pub fn begin_local_drafts(
        &self,
        previous: Option<&str>,
    ) -> Result<Option<(String, Vec<String>)>, String> {
        let mut state = self.0.lock_state()?;
        if !Self::history_readable(&state) {
            return Ok(None);
        }
        let Some(store) = state.store.as_mut() else {
            return Ok(None);
        };
        let removed = store.begin_local_drafts(previous)?;
        Ok(Some((store.epoch.clone(), removed)))
    }

    /// Initialize once on the profile-opening worker under the publication lock.
    pub fn local_sessions(&self) -> LocalSessions {
        let mut local = LocalSessions {
            engine: Arc::downgrade(&self.0),
            index: Arc::default(),
        };
        let Ok(mut state) = self.0.lock_state() else {
            return local;
        };
        if let Some(existing) = &state.local_sessions {
            return existing.clone();
        }
        local.index = Arc::new(RwLock::new(Index {
            rows: state
                .sessions
                .iter()
                .map(|(id, row)| (id.clone(), row.into()))
                .collect(),
            epoch: state.epoch.clone(),
            removed: BTreeMap::new(),
            readable: state.store.is_some() && Self::history_readable(&state),
        }));
        state.local_sessions = Some(local.clone());
        local
    }
}

impl LocalSessions {
    /// Existing editors can still save locally and expose Stop while the
    /// history store is unavailable. A missing row here proves no deletion.
    pub fn known(&self, id: &str) -> Option<LocalSession> {
        self.index.read().ok()?.rows.get(id).copied()
    }

    /// A settlement or deletion requires a healthy projection. Never wait
    /// for the engine's history work from a window callback.
    pub fn confirmed(&self, id: &str) -> Result<Option<LocalSession>, String> {
        const FAILED: &str = "Could not confirm the session. Its draft was kept.";
        let engine = self.engine.upgrade().ok_or(FAILED)?;
        let index = self.index.read().map_err(|_| FAILED)?;
        if !index.readable || engine.state.is_poisoned() {
            return Err(FAILED.into());
        }
        Ok(index.rows.get(id).copied())
    }

    /// Never replay a later deletion into an earlier subscription.
    pub fn removals_through(&self, epoch: &str, sequence: u32) -> Vec<String> {
        let Ok(index) = self.index.read() else {
            return Vec::new();
        };
        if !index.readable || index.epoch != epoch {
            return Vec::new();
        }
        index
            .removed
            .iter()
            .filter(|(_, at)| **at <= sequence)
            .map(|(id, _)| id.clone())
            .collect()
    }

    pub fn acknowledge_removal(&self, id: &str) {
        if let Ok(mut index) = self.index.write() {
            index.removed.remove(id);
        }
    }

    pub(super) fn invalidate(&self) {
        if let Ok(mut index) = self.index.write() {
            index.readable = false;
        }
    }

    pub(super) fn observe(&self, state: &State, update: &EngineUpdate) {
        let id = match update {
            EngineUpdate::SessionChanged { session } => &session.id,
            EngineUpdate::SessionRemoved { session_id }
            | EngineUpdate::SessionArchived { session_id } => session_id,
            EngineUpdate::StorageChanged { .. } if !Engine::history_readable(state) => {
                return self.invalidate();
            }
            _ => return,
        };
        let current = state.sessions.get(id).map(LocalSession::from);
        let Ok(mut index) = self.index.write() else {
            return;
        };
        if let Some(row) = current {
            if let Some(existing) = index.rows.get_mut(id) {
                *existing = row;
            } else {
                index.rows.insert(id.clone(), row);
            }
        } else {
            index.rows.remove(id);
            if matches!(update, EngineUpdate::SessionRemoved { .. }) {
                index.removed.insert(id.clone(), state.sequence);
            }
        }
    }
}
