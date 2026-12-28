use super::{BYTE_LIMIT, ENTRY_LIMIT, Fences, History, encoded, text};
use bytebite_code_contracts::{
    ContentField, EngineEvent, EngineUpdate, HistoryItem, RequestStatus, SessionControl,
    TurnOverview,
};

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
    /// The host buffers events during opening and discards this view on a
    /// connection gap. Do not skip an Item based on a newer control read.
    pub fn apply(&mut self, event: &EngineEvent) {
        let seq = event.sequence;
        if seq <= self.through {
            return;
        }
        self.through = seq;
        control_event(&mut self.control, event);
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
                ..
            } if session_id == id => {
                let Some(fence) = self.fences.get(&history.turn_id) else {
                    self.unseen = seq;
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
                    row.clone_from(history);
                } else {
                    rows.insert(index, (**history).clone());
                }
                self.bytes += encoded(history) + 1;
            }
            EngineUpdate::ItemChanged { session_id, item }
                if session_id == id && item.session_id == *id && item.child_item_id.is_none() =>
            {
                self.item_changed(item, seq);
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
                let Some(item) = self
                    .items
                    .values_mut()
                    .find_map(|items| items.iter_mut().rev().find(|i| i.id == *item_id))
                else {
                    self.unseen = seq;
                    return;
                };
                if seq <= self.fences[&item.turn_id].items
                    || self.item_reads.get(item_id).is_some_and(|s| seq <= *s)
                {
                    return;
                }
                let old = match field {
                    ContentField::Text => &mut item.text,
                    ContentField::Output => {
                        let Some(work) = &mut item.work else { return };
                        if work.output_deleted_at_ms.is_some()
                            || work.output.text_ref.id != value.text_ref.id
                        {
                            return;
                        }
                        if let Some(dropped) = output_dropped_bytes {
                            work.output_dropped_bytes = *dropped
                        }
                        &mut work.output
                    }
                };
                // The complete retained body grows in place. Charge just the
                // fragment and descriptor, then reconcile at the budget edge.
                text::append(
                    old,
                    previous_revision,
                    value,
                    fragment,
                    *trim_start_bytes as usize,
                );
                self.bytes += encoded(value) + fragment.len() * 6 + 16;
                if self.bytes > BYTE_LIMIT {
                    self.trim()
                }
                return;
            }
            _ => return,
        }
        if self.entries() > ENTRY_LIMIT || self.bytes > BYTE_LIMIT {
            self.trim()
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
                self.unseen = seq;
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
            self.bytes += encoded(&next);
            self.turns[index] = next;
        } else if !self.has_newer {
            self.fences.insert(
                turn.id.clone(),
                Fences {
                    items: seq,
                    requests: seq,
                    turns: seq,
                },
            );
            self.items.insert(turn.id.clone(), Vec::new());
            self.requests.insert(turn.id.clone(), Vec::new());
            self.bytes += encoded(&next) + encoded(&turn.id) * 2 + 16;
            self.turns.push(next);
        }
    }

    fn item_changed(&mut self, item: &HistoryItem, seq: u32) {
        let Some(fence) = self.fences.get(&item.turn_id) else {
            self.unseen = seq;
            return;
        };
        if seq <= fence.items || self.item_reads.get(&item.id).is_some_and(|s| seq <= *s) {
            return;
        }
        let rows = self.items.entry(item.turn_id.clone()).or_default();
        let index = rows.partition_point(|r| r.position < item.position);
        if index == 0
            && rows.first().is_some_and(|r| r.position > item.position)
            && self.item_before.contains_key(&item.turn_id)
        {
            self.unseen = seq;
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
            self.bytes += encoded(&next);
            *row = next;
        } else {
            self.bytes += encoded(&next) + 1;
            rows.insert(index, next);
        }
        // File descriptors have their own collection revision. Even an
        // otherwise identical Item update can replace a saved patch.
        self.item_reads.insert(item.id.clone(), seq);
        if self.files.remove(&item.id).is_some() {
            self.recount();
        }
    }

    fn trim(&mut self) {
        self.recount();
        if self.bytes <= BYTE_LIMIT && self.entries() <= ENTRY_LIMIT {
            return;
        }
        // Keep live controls and the newest end independent of retention.
        // Never reuse a cursor after its original boundary has left the view.
        self.limited = true;
        while self.turns.len() > 1 && (self.bytes > BYTE_LIMIT || self.entries() > ENTRY_LIMIT) {
            let id = self.turns.remove(0).id;
            self.before = None;
            self.fences.remove(&id);
            self.item_before.remove(&id);
            self.requests.remove(&id);
            if let Some(rows) = self.items.remove(&id) {
                for item in rows {
                    self.item_reads.remove(&item.id);
                    self.files.remove(&item.id);
                }
            }
            self.recount();
        }
        if let Some(last) = self.turns.last() {
            let id = last.id.clone();
            while self.bytes > BYTE_LIMIT || self.entries() > ENTRY_LIMIT {
                if let Some(rows) = self.items.get_mut(&id)
                    && !rows.is_empty()
                {
                    self.item_before.remove(&id);
                    for item in rows.drain(..rows.len().min(32)) {
                        self.item_reads.remove(&item.id);
                        self.files.remove(&item.id);
                    }
                } else if let Some(rows) = self.requests.get_mut(&id)
                    && !rows.is_empty()
                {
                    rows.drain(..rows.len().min(32));
                } else {
                    break;
                }
                self.recount();
            }
        }
    }
}
