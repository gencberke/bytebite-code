use super::{BYTE_LIMIT, ENTRY_LIMIT, Fences, Growing, History, encoded, place, text};
use bytebite_code_contracts::{
    ContentField, EngineEvent, EngineUpdate, HistoryItem, ItemKind, RequestStatus, SessionControl,
    TurnOverview,
};
use std::sync::atomic::{AtomicU64, Ordering};

/// A forward read can return the Turn that is still being written. Keep
/// its in-flight updates until the read's per-collection fences are known.
/// This buffer belongs to one request and is dropped on cancellation.
pub struct Forward {
    since: u32,
    overflow: bool,
    events: Vec<EngineEvent>,
    bytes: usize,
}

impl Forward {
    pub(super) fn covers(&self, sequence: u32, last: u32) -> bool {
        !self.overflow
            && self.since <= sequence
            && self
                .events
                .binary_search_by_key(&last, |e| e.sequence)
                .is_ok()
    }

    pub fn record(&mut self, event: &EngineEvent) {
        if !matches!(
            event.update,
            EngineUpdate::TurnChanged { .. }
                | EngineUpdate::ItemChanged { .. }
                | EngineUpdate::RequestChanged { .. }
                | EngineUpdate::ContentAppended { .. }
        ) || self.overflow
        {
            return;
        }
        self.bytes += encoded(event);
        if self.events.len() == 256 || self.bytes > 2 * 1024 * 1024 {
            self.events.clear();
            self.overflow = true;
        } else {
            self.events.push(event.clone());
        }
    }
}

/// Never repeated, also not by another History of the same Session.
static RUNS: AtomicU64 = AtomicU64::new(0);

pub fn control_event(control: &mut SessionControl, event: &EngineEvent) {
    if event.sequence <= control.sequence {
        return;
    }
    let id = &control.session_id;
    match &event.update {
        EngineUpdate::SessionChanged { session } if session.id == *id => {
            control.summary.clone_from(session)
        }
        EngineUpdate::TurnChanged { session_id, turn }
            if session_id == id && turn.session_id == *id =>
        {
            if control.latest_turn.as_ref().is_some_and(|last| {
                last.position > turn.position
                    || (last.position == turn.position && last.id != turn.id)
            }) {
                return;
            }
            control.latest_turn = Some((**turn).clone());
        }
        EngineUpdate::RequestChanged {
            session_id,
            history,
            request,
        } if session_id == id => {
            let active = &mut control.pending_requests;
            let index = active.iter().position(|r| r.id == history.id);
            if let Some(request) = request
                && request.id == history.id
                && request.turn_id == history.turn_id
                && history.status == RequestStatus::Pending
                && request.status == RequestStatus::Pending
            {
                if let Some(i) = index {
                    active[i].clone_from(request)
                } else {
                    active.push((**request).clone())
                }
            } else if let Some(i) = index {
                active.remove(i);
            }
        }
        EngineUpdate::SessionControlChanged {
            session_id,
            runtime_present,
            has_background_tasks,
            waiting_for_background_tasks,
            ..
        } if session_id == id => {
            control.runtime_present = *runtime_present;
            if has_background_tasks.is_some() {
                control.has_background_tasks = *has_background_tasks
            }
            if waiting_for_background_tasks.is_some() {
                control.waiting_for_background_tasks = *waiting_for_background_tasks
            }
        }
        EngineUpdate::RestartContinuationChanged {
            session_id,
            continuation,
        } if session_id == id => {
            control.restart_continuation.clone_from(continuation);
        }
        EngineUpdate::ExtensionProposalChanged {
            session_id,
            proposal,
        } if session_id == id => {
            control.extension_proposal = proposal.as_deref().cloned();
        }
        EngineUpdate::SessionRemoved { session_id } if session_id == id => {
            control.pending_requests.clear()
        }
        _ => return,
    }
    control.sequence = event.sequence;
}

impl History {
    pub fn forward(&self) -> Forward {
        Forward {
            since: self.through,
            overflow: false,
            events: Vec::new(),
            bytes: 0,
        }
    }

    /// Existing rows and control saw the events as they happened. Only the
    /// newly mounted rows need to catch up, each from its own read sequence.
    pub(super) fn replay_forward(&mut self, replay: Forward, from: u32, reading: Option<u32>) {
        for event in replay.events {
            let here = |id: &str| {
                self.turns
                    .iter()
                    .rev()
                    .take_while(|t| t.position >= from)
                    .any(|t| t.id == id)
            };
            let applies = match &event.update {
                EngineUpdate::TurnChanged { turn, .. } => here(&turn.id),
                EngineUpdate::RequestChanged { history, .. } => here(&history.turn_id),
                EngineUpdate::ItemChanged { item, .. } => here(&item.turn_id),
                EngineUpdate::ContentAppended { item_id, .. } => self
                    .turns
                    .iter()
                    .rev()
                    .take_while(|t| t.position >= from)
                    .any(|t| self.items[&t.id].iter().any(|i| i.id == *item_id)),
                _ => false,
            };
            if applies {
                self.apply_row(&event, reading);
            }
        }
    }

    #[cfg(test)]
    pub(super) fn apply(&mut self, event: &EngineEvent) {
        self.apply_visible(event, None);
    }

    /// The host buffers events during opening and discards this view on a
    /// connection gap. Do not skip an Item based on a newer control read.
    /// `reading` is the position of the first visible Turn, or None at the live tail.
    pub fn apply_visible(&mut self, event: &EngineEvent, reading: Option<u32>) {
        let seq = event.sequence;
        if seq <= self.through {
            return;
        }
        self.through = seq;
        control_event(&mut self.control, event);
        let id = &self.control.session_id;
        match &event.update {
            EngineUpdate::BackgroundTaskChanged { session_id, task } if session_id == id => {
                self.tasks.change(task, seq);
            }
            EngineUpdate::ItemChanged { session_id, item }
                if session_id == id
                    && item.session_id == *id
                    && item.kind == ItemKind::Subagent =>
            {
                self.children
                    .change(item, seq, |turn| self.fences.contains_key(turn));
            }
            _ => {}
        }
        self.apply_row(event, reading);
    }

    fn apply_row(&mut self, event: &EngineEvent, reading: Option<u32>) {
        let seq = event.sequence;
        let id = &self.control.session_id;
        match &event.update {
            EngineUpdate::TurnChanged { session_id, turn }
                if session_id == id && turn.session_id == *id =>
            {
                self.turn_changed(turn, seq);
            }
            EngineUpdate::RequestChanged {
                session_id,
                history,
                request,
            } if session_id == id
                && request
                    .as_ref()
                    .is_none_or(|r| r.id == history.id && r.turn_id == history.turn_id) =>
            {
                let Some(fence) = self.fences.get_mut(&history.turn_id) else {
                    self.mark_unseen(&history.turn_id, seq);
                    return;
                };
                if seq <= fence.requests {
                    return;
                }
                let rows = self.requests.entry(history.turn_id.clone()).or_default();
                let index = rows.partition_point(|r| r.position < history.position);
                if let Some(row) = rows.get_mut(index)
                    && row.position == history.position
                {
                    if row.id != history.id {
                        return;
                    }
                    self.bytes = self.bytes.saturating_sub(encoded(row));
                    row.clone_from(history);
                } else {
                    if rows.iter().any(|r| r.id == history.id) {
                        return;
                    }
                    rows.insert(index, (**history).clone());
                    self.bytes += 1;
                }
                self.bytes += encoded(history);
                fence.request_floor = fence.request_floor.max(history.position as usize + 1);
                // Pending requests live in the controls. They cannot change
                // visible receipts. Keep their cached pages until settlement.
                if history.status != RequestStatus::Pending {
                    fence.requests = seq;
                }
            }
            EngineUpdate::ItemChanged { session_id, item }
                if session_id == id && item.session_id == *id =>
            {
                if item.child_item_id.is_none() {
                    self.item_changed(item, seq);
                }
            }
            EngineUpdate::ContentAppended {
                session_id,
                item_id,
                field,
                previous_revision,
                value,
                fragment,
                trim_start_bytes,
                output_dropped_bytes,
            } if session_id == id => {
                let found = if self.absent.contains(item_id) {
                    None
                } else {
                    place(&self.turns, &self.items, item_id)
                };
                let item = found.and_then(|(turn, index)| self.items.get_mut(turn)?.get_mut(index));
                let Some(item) = item else {
                    if self.absent.len() == 128 {
                        self.absent.clear();
                    }
                    self.absent.insert(item_id.clone());
                    self.mark_unseen(item_id, seq);
                    return;
                };
                if seq <= self.fences[&item.turn_id].items
                    || self.item_reads.get(item_id).is_some_and(|s| seq <= *s)
                {
                    return;
                }
                let old = match field {
                    ContentField::Text => {
                        if fragment.is_empty()
                            && *trim_start_bytes == 0
                            && item.text.text_ref.revision == *previous_revision
                            && item.text == *value
                        {
                            return;
                        }
                        &mut item.text
                    }
                    ContentField::Output => {
                        let Some(work) = &mut item.work else { return };
                        if work.output_deleted_at_ms.is_some()
                            || work.output.text_ref.id != value.text_ref.id
                        {
                            return;
                        }
                        if let Some(dropped) = output_dropped_bytes {
                            self.bytes = self
                                .bytes
                                .saturating_sub(encoded(&work.output_dropped_bytes))
                                .saturating_add(encoded(dropped));
                            work.output_dropped_bytes = *dropped
                        }
                        &mut work.output
                    }
                };
                // A mounted reply page can outlive a delta only while the
                // engine's append chain is intact. Fence gaps like replacements,
                // even when the field id and page count have not changed.
                if *field == ContentField::Text
                    && matches!(item.kind, ItemKind::AssistantMessage | ItemKind::Plan)
                    && !item.completed
                    && !old.complete
                    && (*trim_start_bytes != 0
                        || old.text_ref.id != value.text_ref.id
                        || old.text_ref.revision != *previous_revision
                        || old.text_ref.revision == value.text_ref.revision
                        || !value.preview.starts_with(&old.preview)
                        || fragment.is_empty()
                        || old
                            .byte_length
                            .parse::<usize>()
                            .ok()
                            .and_then(|n| n.checked_add(fragment.len()))
                            .is_none_or(|n| value.byte_length != n.to_string()))
                {
                    self.item_reads.insert(item_id.clone(), seq);
                }
                let length = old.preview.len();
                let (removed, added, grew) = text::append(
                    old,
                    previous_revision,
                    value,
                    fragment,
                    *trim_start_bytes as usize,
                    *field,
                );
                if *field == ContentField::Text {
                    self.growing = grew.then(|| Growing {
                        run: self
                            .growing
                            .as_ref()
                            .filter(|last| {
                                last.text.id == old.text_ref.id
                                    && last.text.revision == *previous_revision
                                    && last.length == length
                            })
                            .map_or_else(|| RUNS.fetch_add(1, Ordering::Relaxed), |last| last.run),
                        text: old.text_ref.clone(),
                        length: old.preview.len(),
                    });
                }
                self.bytes = self.bytes.saturating_add(added).saturating_sub(removed);
                if self.bytes > BYTE_LIMIT {
                    self.trim(reading)
                }
                return;
            }
            _ => return,
        }
        if self.entries() > ENTRY_LIMIT || self.bytes > BYTE_LIMIT {
            self.trim(reading)
        }
    }

    fn turn_changed(&mut self, turn: &TurnOverview, seq: u32) {
        if seq <= self.turn_sequence {
            return;
        }
        let index = self.turns.partition_point(|t| t.position < turn.position);
        let mut next = turn.clone();
        if let Some(old) = self.turns.get(index) {
            if old.id != turn.id || old.position != turn.position {
                self.mark_unseen(&turn.id, seq);
                return;
            }
            if seq <= self.fences[&turn.id].turns {
                return;
            }
            // A settlement moves the last completed reply into its answer
            // slot. Reuse materialized content only under the saved revision.
            for header in [&mut next.user_message, &mut next.final_assistant_message]
                .into_iter()
                .flatten()
            {
                if let Some(previous) = old
                    .user_message
                    .iter()
                    .chain(&old.final_assistant_message)
                    .chain(self.items[&turn.id].iter())
                    .find(|i| {
                        i.id == header.id
                            && i.text.complete
                            && i.text.text_ref == header.text.text_ref
                    })
                {
                    text::preserve(&mut header.text, &previous.text);
                }
            }
            self.bytes = self
                .bytes
                .saturating_sub(encoded(old))
                .saturating_add(encoded(&next));
            self.turns[index] = next;
        } else if !self.has_newer {
            self.fences.insert(
                turn.id.clone(),
                Fences {
                    items: seq,
                    requests: seq,
                    request_floor: turn.request_count as usize,
                    turns: seq,
                },
            );
            self.items.insert(turn.id.clone(), Vec::new());
            self.requests.insert(turn.id.clone(), Vec::new());
            self.bytes += encoded(&next) + encoded(&turn.id) * 2 + 16;
            self.turns.push(next);
        } else {
            self.mark_unseen(&turn.id, seq);
        }
    }

    fn item_changed(&mut self, item: &HistoryItem, seq: u32) {
        let Some(fence) = self.fences.get(&item.turn_id) else {
            self.mark_unseen(&item.turn_id, seq);
            return;
        };
        if seq <= fence.items || self.item_reads.get(&item.id).is_some_and(|s| seq <= *s) {
            return;
        }
        let rows = self.items.entry(item.turn_id.clone()).or_default();
        let index = rows.partition_point(|r| r.position < item.position);
        if self.truncated_items.as_ref() == Some(&item.turn_id) && index == rows.len() {
            self.mark_unseen(&item.id, seq);
            return;
        }
        if index == 0
            && rows.first().is_some_and(|r| r.position > item.position)
            && self.item_before.contains_key(&item.turn_id)
        {
            self.mark_unseen(&item.id, seq);
            return;
        }
        let mut next = item.clone();
        if let Some(row) = rows.get_mut(index)
            && row.position == item.position
        {
            if row.id != item.id {
                return;
            }
            text::preserve(&mut next.text, &row.text);
            if let (Some(work), Some(previous)) = (&mut next.work, &row.work) {
                text::preserve(&mut work.title, &previous.title);
                if work.output_deleted_at_ms.is_none() && previous.output_deleted_at_ms.is_none() {
                    text::preserve(&mut work.output, &previous.output);
                }
            }
            self.bytes = self
                .bytes
                .saturating_sub(encoded(row))
                .saturating_add(encoded(&next));
            *row = next;
        } else {
            self.bytes += encoded(&next) + 1;
            if rows.is_empty()
                && matches!(
                    self.item_before.get(&item.turn_id),
                    Some(super::Boundary::Latest)
                )
            {
                self.item_before.insert(
                    item.turn_id.clone(),
                    super::Boundary::Anchor {
                        id: item.id.clone(),
                        position: item.position,
                    },
                );
            }
            self.absent.remove(&next.id);
            rows.insert(index, next);
        }
        // File descriptors have their own collection revision. Even an
        // otherwise identical Item update can replace a saved patch.
        self.item_reads.insert(item.id.clone(), seq);
        if let Some(page) = self.files.remove(&item.id) {
            // Its key and separators stay counted until the next recount.
            self.bytes = self.bytes.saturating_sub(encoded(&page));
        }
    }
}
