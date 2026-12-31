//! Replay only the active reader's history rows. The controller snapshot and
//! the replay watermark come from one engine lock. No reader means no log.
//! Misses take the ordinary anchored history read rather than applying a suffix.
use super::*;
use std::collections::{HashMap, VecDeque};
use std::time::{Duration, Instant};

const MAX_READERS: usize = 32;
const MAX_EVENTS: usize = 512;
const MAX_BYTES: usize = 2 * 1024 * 1024;
const MAX_BATCH: usize = 384 * 1024;
const IDLE: Duration = Duration::from_secs(120);

struct Reader {
    floor: u32,
    touched: Instant,
}

#[derive(Default)]
pub(crate) struct RemoteUpdates {
    readers: HashMap<String, Reader>,
    events: VecDeque<(EngineEvent, usize)>,
    bytes: usize,
}

fn owner(update: &EngineUpdate) -> Option<&str> {
    match update {
        EngineUpdate::TurnChanged { session_id, .. }
        | EngineUpdate::ItemChanged { session_id, .. }
        | EngineUpdate::ContentAppended { session_id, .. }
        | EngineUpdate::RequestChanged { session_id, .. } => Some(session_id),
        _ => None,
    }
}

// The active source owns actionable Requests. Historical rows never grant
// actions or carry the raw provider request, even inside the replay cache.
fn historical(update: &EngineUpdate) -> EngineUpdate {
    match update {
        EngineUpdate::RequestChanged {
            session_id,
            history,
            ..
        } => EngineUpdate::RequestChanged {
            session_id: session_id.clone(),
            request: None,
            history: history.clone(),
        },
        _ => update.clone(),
    }
}

impl RemoteUpdates {
    fn drop_session(&mut self, id: &str) {
        self.readers.remove(id);
        self.events.retain(|(event, size)| {
            if owner(&event.update) == Some(id) {
                self.bytes -= size;
                return false;
            }
            true
        });
    }

    pub(crate) fn observe(
        &mut self,
        sequence: u32,
        update: &EngineUpdate,
        sessions: &HashMap<String, SessionState>,
    ) {
        if self.readers.is_empty() {
            return;
        }
        if let EngineUpdate::SessionRemoved { session_id } = update {
            if self.readers.contains_key(session_id) {
                self.drop_session(session_id);
            }
            return;
        }
        let Some(id) = owner(update) else {
            return;
        };
        let Some(reader) = self.readers.get(id) else {
            return;
        };
        if reader.touched.elapsed() > IDLE {
            self.drop_session(id);
            return;
        }
        // Delegate output can span many fragments. Publish only the final
        // indexed ItemChanged, which carries the sanitized task correlation.
        if let EngineUpdate::ContentAppended {
            item_id,
            field: ContentField::Output,
            ..
        } = update
            && let Some(item) = sessions.get(id).and_then(|s| s.live_headers.get(item_id))
            && item.work.as_ref().is_some_and(|work| {
                crate::history_index::is_delegation(item.kind, &work.title.preview)
            })
        {
            return;
        }
        let event = EngineEvent {
            sequence,
            update: historical(update),
        };
        // Counted without building the bytes: this runs for each fragment.
        let size = crate::history_read::encoded_json_size(&event).unwrap_or(MAX_BYTES + 1);
        if size > MAX_BATCH {
            self.drop_session(id);
            return;
        }
        self.bytes += size;
        self.events.push_back((event, size));
        while self.bytes > MAX_BYTES || self.events.len() > MAX_EVENTS {
            let Some((removed, size)) = self.events.pop_front() else {
                break;
            };
            self.bytes -= size;
            if let Some(reader) = owner(&removed.update).and_then(|id| self.readers.get_mut(id)) {
                reader.floor = removed.sequence;
            }
        }
    }

    pub(super) fn read(
        &mut self,
        id: &str,
        after: Option<u32>,
        through: u32,
        files: bool,
    ) -> Option<Vec<EngineEvent>> {
        let now = Instant::now();
        if !self.readers.contains_key(id) && self.readers.len() >= MAX_READERS {
            let oldest = self
                .readers
                .iter()
                .min_by_key(|(_, r)| r.touched)
                .map(|(key, _)| key.clone())?;
            self.drop_session(&oldest);
        }
        let reader = self.readers.entry(id.into()).or_insert(Reader {
            floor: through,
            touched: now,
        });
        reader.touched = now;
        let after = after?;
        if after < reader.floor || after > through {
            return None;
        }
        let mut result = Vec::new();
        let mut bytes = 0;
        for (event, size) in &self.events {
            if event.sequence <= after || owner(&event.update) != Some(id) {
                continue;
            }
            bytes += size;
            if bytes > MAX_BATCH {
                return None;
            }
            let mut event = event.clone();
            match &mut event.update {
                EngineUpdate::TurnChanged { turn, .. } => projection::sanitize_turn(turn, files),
                EngineUpdate::ItemChanged { item, .. } => projection::sanitize_item(item),
                EngineUpdate::RequestChanged { request: None, .. }
                | EngineUpdate::ContentAppended { .. } => {}
                _ => return None,
            }
            result.push(event);
        }
        Some(result)
    }
}
