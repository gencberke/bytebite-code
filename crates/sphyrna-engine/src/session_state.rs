use sphyrna_contracts::{ApprovalRequest, HistoryItem, Item, Session, SessionSummary, Turn};
use std::collections::{HashMap, HashSet};

/// Live indexing is local to a Session. Provider references are scoped by Turn.
pub(super) struct SessionState {
    pub summary: SessionSummary,
    pub detail: Session,
    pub next_turn: u64,
    pub next_item: u64,
    pub live_headers: HashMap<String, HistoryItem>,
    pub live_revisions: HashMap<String, LiveRevisions>,
    pub turns: HashMap<String, usize>,
    pub items: HashMap<String, usize>,
    pub item_references: HashMap<(String, String), usize>,
    pub requests: HashMap<String, usize>,
    pub pending_requests: HashMap<String, HashSet<usize>>,
    pub request_references: HashMap<(String, String), usize>,
}
#[derive(Clone)]
pub(super) struct LiveRevisions {
    pub text: String,
    pub output: String,
    pub files: String,
}
impl LiveRevisions {
    pub(super) fn new() -> Self {
        Self {
            text: uuid::Uuid::new_v4().to_string(),
            output: uuid::Uuid::new_v4().to_string(),
            files: uuid::Uuid::new_v4().to_string(),
        }
    }
}
impl SessionState {
    pub fn new(summary: SessionSummary) -> Self {
        let detail = Session {
            provider_config_home: summary.provider_config_home.clone(),
            next_model_selection: summary.next_model_selection.clone(),
            next_work_modes: summary.next_work_modes.clone(),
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
            next_turn: 0,
            next_item: 0,
            live_headers: HashMap::new(),
            live_revisions: HashMap::new(),
            turns: HashMap::new(),
            items: HashMap::new(),
            item_references: HashMap::new(),
            requests: HashMap::new(),
            pending_requests: HashMap::new(),
            request_references: HashMap::new(),
        }
    }
    pub fn from_summary(summary: SessionSummary, next_turn: u64, next_item: u64) -> Self {
        let mut state = Self::new(summary);
        state.next_turn = next_turn;
        state.next_item = next_item;
        state
    }
    pub fn turn(&mut self, turn: Turn) {
        self.next_turn = self.next_turn.max(u64::from(turn.position) + 1);
        self.turns.clear();
        self.turns.insert(turn.id.clone(), 0);
        self.detail.turns.clear();
        self.detail.turns.push(turn);
    }
    pub fn item(&mut self, item: Item) {
        self.next_item = self.next_item.max(u64::from(item.position) + 1);
        // TextCompleted can replace the unreferenced assistant while preserving
        // its Work. Keep that provider-owned value only until the Turn settles.
        let preserve_work = item.completed
            && item.kind == sphyrna_contracts::ItemKind::AssistantMessage
            && item.work.is_some()
            && item.provider_reference.as_deref().is_none_or(str::is_empty);
        if item.completed {
            self.live_headers.remove(&item.id);
            self.live_revisions.remove(&item.id);
        } else {
            self.live_revisions
                .insert(item.id.clone(), LiveRevisions::new());
        }
        if let Some(index) = self.items.get(&item.id).copied() {
            if item.completed && !preserve_work {
                self.detail.items.remove(index);
            } else {
                self.detail.items[index] = item;
            }
        } else if !item.completed || preserve_work {
            self.detail.items.push(item);
        }
        self.reindex_items();
    }
    fn reindex_items(&mut self) {
        self.items.clear();
        self.item_references.clear();
        for (index, item) in self.detail.items.iter().enumerate() {
            self.items.insert(item.id.clone(), index);
            if item.provider_reference.is_some()
                || item.kind == sphyrna_contracts::ItemKind::AssistantMessage
            {
                self.item_references.insert(
                    (
                        item.turn_id.clone(),
                        item.provider_reference.clone().unwrap_or_default(),
                    ),
                    index,
                );
            }
        }
    }
    pub fn discard_completed(&mut self) {
        self.detail.items.retain(|item| !item.completed);
        self.reindex_items();
    }
    pub fn request(&mut self, request: ApprovalRequest) {
        if let Some(index) = self.requests.get(&request.id).copied() {
            if request.status != sphyrna_contracts::RequestStatus::Pending {
                self.detail.requests.remove(index);
            } else {
                self.detail.requests[index] = request;
            }
        } else if request.status == sphyrna_contracts::RequestStatus::Pending {
            self.detail.requests.push(request);
        }
        self.requests.clear();
        self.request_references.clear();
        self.pending_requests.clear();
        for (index, request) in self.detail.requests.iter().enumerate() {
            self.requests.insert(request.id.clone(), index);
            self.request_references.insert(
                (request.turn_id.clone(), request.provider_reference.clone()),
                index,
            );
            self.pending_requests
                .entry(request.turn_id.clone())
                .or_default()
                .insert(index);
        }
    }
}
