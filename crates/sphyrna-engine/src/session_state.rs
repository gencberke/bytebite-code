use sphyrna_contracts::{ApprovalRequest, Item, Session, SessionSummary, Turn};
use std::collections::{HashMap, HashSet};

/// Live indexing is local to a Session. Provider references are scoped by Turn.
pub(super) struct SessionState {
    pub summary: SessionSummary,
    pub detail: Session,
    pub turns: HashMap<String, usize>,
    pub items: HashMap<String, usize>,
    pub item_references: HashMap<(String, String), usize>,
    pub requests: HashMap<String, usize>,
    pub pending_requests: HashMap<String, HashSet<usize>>,
    pub request_references: HashMap<(String, String), usize>,
}
impl SessionState {
    pub fn new(summary: SessionSummary) -> Self {
        let detail = Session {
            queue: summary.queue.clone(),
            project_id: summary.project_id.clone(),
            pinned: summary.pinned,
            unread: summary.unread,
            id: summary.id.clone(),
            title: summary.title.clone(),
            workspace: summary.workspace.clone(),
            provider: summary.provider.clone(),
            provider_instance: summary.provider_instance.clone(),
            provider_conversation_reference: summary.provider_conversation_reference.clone(),
            created_at_ms: summary.created_at_ms,
            last_activity_at_ms: summary.last_activity_at_ms,
            turns: vec![],
            items: vec![],
            requests: vec![],
        };
        Self {
            summary,
            detail,
            turns: HashMap::new(),
            items: HashMap::new(),
            item_references: HashMap::new(),
            requests: HashMap::new(),
            pending_requests: HashMap::new(),
            request_references: HashMap::new(),
        }
    }
    pub fn loaded(session: Session) -> Self {
        let mut state = Self::new(session.summary());
        for turn in session.turns {
            state.turn(turn);
        }
        for item in session.items {
            state.item(item);
        }
        for request in session.requests {
            state.request(request);
        }
        state
    }
    pub fn turn(&mut self, turn: Turn) {
        let index = *self
            .turns
            .entry(turn.id.clone())
            .or_insert(self.detail.turns.len());
        if index == self.detail.turns.len() {
            self.detail.turns.push(turn);
        } else {
            self.detail.turns[index] = turn;
        }
    }
    pub fn item(&mut self, item: Item) {
        let index = *self
            .items
            .entry(item.id.clone())
            .or_insert(self.detail.items.len());
        let reference = item.provider_reference.clone().unwrap_or_default();
        if item.provider_reference.is_some()
            || item.kind == sphyrna_contracts::ItemKind::AssistantMessage
        {
            self.item_references
                .insert((item.turn_id.clone(), reference), index);
        }
        if index == self.detail.items.len() {
            self.detail.items.push(item);
        } else {
            self.detail.items[index] = item;
        }
    }
    pub fn request(&mut self, request: ApprovalRequest) {
        let index = *self
            .requests
            .entry(request.id.clone())
            .or_insert(self.detail.requests.len());
        self.request_references.insert(
            (request.turn_id.clone(), request.provider_reference.clone()),
            index,
        );
        let pending = self
            .pending_requests
            .entry(request.turn_id.clone())
            .or_default();
        if request.status == sphyrna_contracts::RequestStatus::Pending {
            pending.insert(index);
        } else {
            pending.remove(&index);
        }
        if index == self.detail.requests.len() {
            self.detail.requests.push(request);
        } else {
            self.detail.requests[index] = request;
        }
    }
}
