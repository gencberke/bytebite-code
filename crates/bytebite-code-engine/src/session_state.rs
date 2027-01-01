use super::{live_output::LiveOutputTail, session_preview};
use bytebite_code_contracts::{ApprovalRequest, HistoryItem, Item, ItemKind, SessionSummary, Turn};
use std::collections::{HashMap, hash_map::RandomState};
use std::hash::BuildHasher;

/// Only the live rows needed by the engine. Session metadata, including
/// the durable queue, belongs to SessionState::summary.
#[derive(Default)]
pub(super) struct LiveHistory {
    pub turns: Vec<Turn>,
    pub items: Vec<Item>,
    pub requests: Vec<ApprovalRequest>,
}

/// Live indexing is local to a Session. Provider references are scoped by Turn.
pub(super) struct SessionState {
    pub summary: SessionSummary,
    pub detail: LiveHistory,
    /// Session-local frontier for unread live output, independent of desktop selection.
    pub content_sequence: u32,
    /// Last change of archive membership in this engine epoch. An Undo
    /// must not restore a later archive, even at the same wall-clock time.
    pub archive_sequence: u32,
    /// The live wait can be cancelled and requested again on the same Turn.
    pub archive_wait_sequence: u32,
    /// Fence in-flight reads when the owner deliberately marks a Session unread.
    pub unread_generation: u32,
    /// Only remote file and terminal owners keep strong references. Their
    /// last drop releases the workspace without taking the engine lock.
    remote_workspace: std::sync::Weak<()>,
    pub next_turn: u64,
    pub next_item: u64,
    /// Last parent Item in arrival order, including rows retired from live memory.
    pub question_anchor: Option<String>,
    /// Stop can race a successful terminal. Late background events on the same
    /// runtime must still wait for Resume, until a new Turn replaces this one.
    pub latest_stop_requested: bool,
    /// Successful id-less agent mutations, keyed by the normalized call digest.
    pub implicit_receipts: HashMap<String, String>,
    /// Direct agent starts survive idle provider eviction until this Session
    /// is removed. Ordinary Sessions pay only for an empty pointer.
    pub agent_message_starts: Option<Box<[Option<super::agent_messages::AgentMessageStart>; 2]>>,
    /// First input from this Session in the Turn, including a pending steer.
    pub self_input_item: Option<Box<str>>,
    /// First Turn in a continuous chain of late steers on one control channel.
    /// Only advance_steer carries this across a Turn boundary.
    pub steer_chain_start: Option<u32>,
    completed_assistant_position: Option<u32>,
    pub live_headers: HashMap<String, HistoryItem>,
    pub live_revisions: HashMap<String, LiveRevisions>,
    /// Owns unfinished Work output. Its in-memory Item keeps only the metadata
    /// until a detail read or completion materializes the retained bytes.
    pub live_outputs: HashMap<String, LiveOutputTail>,
    pub turns: HashMap<String, usize>,
    pub items: HashMap<String, usize>,
    pub item_references: HashMap<(String, String), usize>,
    pub requests: HashMap<String, usize>,
    pub request_references: HashMap<(String, String), usize>,
}
#[derive(Clone)]
pub(super) struct LiveRevisions {
    pub text: LiveFieldRevision,
    pub output: LiveFieldRevision,
    pub files: String,
}

impl LiveRevisions {
    pub(super) fn new(item: &Item) -> Self {
        Self {
            text: LiveFieldRevision::new(
                matches!(item.kind, ItemKind::AssistantMessage | ItemKind::Plan)
                    .then_some(item.text.len()),
            ),
            output: LiveFieldRevision::new(item.work.as_ref().map(|work| work.output.len())),
            files: uuid::Uuid::new_v4().to_string(),
        }
    }
}

/// Append `fragment`, then drop `trim_start_bytes` from the front. Trimming all
/// that was there replaces the text in one step, which clients follow too.
pub(super) fn append_text(text: &mut String, fragment: &str, trim_start_bytes: u32) -> bool {
    let trim = trim_start_bytes as usize;
    text.push_str(fragment);
    if !text.is_char_boundary(trim) {
        return false;
    }
    text.drain(..trim);
    true
}

/// A field's token identifies the immutable prefix preceding any later appends.
/// The key belongs to a single field of a single unfinished Item.
#[derive(Clone)]
pub(super) struct LiveFieldRevision {
    pub token: String,
    prefix_key: Option<RandomState>,
}

impl LiveFieldRevision {
    fn new(prefix_length: Option<usize>) -> Self {
        let prefix_key = prefix_length.map(|_| RandomState::new());
        Self {
            token: Self::revision(prefix_key.as_ref(), prefix_length.unwrap_or_default()),
            prefix_key,
        }
    }

    fn revision(key: Option<&RandomState>, byte_length: usize) -> String {
        match key {
            Some(key) => format!("{byte_length}:{:016x}", key.hash_one(byte_length)),
            None => uuid::Uuid::new_v4().to_string(),
        }
    }

    pub(super) fn advance(&mut self, byte_length: usize, append_only: bool) {
        if !append_only && self.prefix_key.is_some() {
            self.prefix_key = Some(RandomState::new());
        }
        self.token = Self::revision(self.prefix_key.as_ref(), byte_length);
    }

    /// A replacement or head trim retires the key. No older body needs to be retained.
    pub(super) fn prefix_length(&self, revision: &str) -> Option<usize> {
        let key = self.prefix_key.as_ref()?;
        let (length, _) = revision.split_once(':')?;
        let bytes = length.parse().ok()?;
        (Self::revision(Some(key), bytes) == revision).then_some(bytes)
    }
}

impl SessionState {
    pub(super) fn remote_workspace_busy(&self) -> bool {
        self.remote_workspace.strong_count() != 0
    }

    pub(super) fn reserve_remote_workspace(&mut self) -> std::sync::Arc<()> {
        self.remote_workspace.upgrade().unwrap_or_else(|| {
            let guard = std::sync::Arc::new(());
            self.remote_workspace = std::sync::Arc::downgrade(&guard);
            guard
        })
    }

    pub fn new(summary: SessionSummary) -> Self {
        Self {
            summary,
            detail: LiveHistory::default(),
            content_sequence: 0,
            archive_sequence: 0,
            archive_wait_sequence: 0,
            unread_generation: 0,
            remote_workspace: std::sync::Weak::new(),
            next_turn: 0,
            next_item: 0,
            question_anchor: None,
            latest_stop_requested: false,
            agent_message_starts: None,
            implicit_receipts: HashMap::new(),
            self_input_item: None,
            steer_chain_start: None,
            completed_assistant_position: None,
            live_headers: HashMap::new(),
            live_revisions: HashMap::new(),
            live_outputs: HashMap::new(),
            turns: HashMap::new(),
            items: HashMap::new(),
            item_references: HashMap::new(),
            requests: HashMap::new(),
            request_references: HashMap::new(),
        }
    }
    pub fn from_summary(summary: SessionSummary, next_turn: u64, next_item: u64) -> Self {
        let mut state = Self::new(summary);
        state.next_turn = next_turn;
        state.next_item = next_item;
        state
    }
    /// Only a delayed Stop needs history. Verify its exact Turn id in this
    /// Session's uninterrupted range before following the shared channel.
    pub fn resolve_interrupt(
        &self,
        requested: &mut String,
        store: Option<&super::HistoryStore>,
    ) -> Result<(), String> {
        let (Some(first), Some(latest)) = (self.steer_chain_start, self.detail.turns.last()) else {
            return Ok(());
        };
        if *requested == latest.id {
            return Ok(());
        }
        let store = store.ok_or("History is unavailable")?;
        let follows = store
            .connection
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM paging_turns
                WHERE id=?1 AND session_id=?2 AND position>=?3 AND position<?4)",
                rusqlite::params![requested.as_str(), self.summary.id, first, latest.position],
                |row| row.get::<_, bool>(0),
            )
            .map_err(|error| error.to_string())?;
        if follows {
            requested.clone_from(&latest.id);
        }
        Ok(())
    }

    pub fn turn(&mut self, turn: Turn) {
        if self
            .detail
            .turns
            .last()
            .is_none_or(|latest| latest.id != turn.id)
        {
            self.question_anchor = None;
            self.completed_assistant_position = None;
            self.latest_stop_requested = false;
            self.self_input_item = None;
            self.implicit_receipts.clear();
            self.steer_chain_start = None;
        }
        if !turn.status.is_active() {
            self.implicit_receipts = HashMap::new();
        }
        self.latest_stop_requested |= turn.status == bytebite_code_contracts::TurnStatus::Stopping;
        self.next_turn = self.next_turn.max(u64::from(turn.position) + 1);
        self.turns.clear();
        self.turns.insert(turn.id.clone(), 0);
        self.detail.turns.clear();
        self.detail.turns.push(turn);
    }
    pub fn item(&mut self, item: Item) {
        if u64::from(item.position) >= self.next_item
            && item.child_item_id.is_none()
            && self.turns.contains_key(&item.turn_id)
        {
            // Both an opening message and a steer can feed the agent its
            // own output. A mirrored child Item is never input to this Turn.
            if self.self_input_item.is_none()
                && matches!(item.kind, ItemKind::UserMessage | ItemKind::Notice)
                && item.sender_session_id.as_deref() == Some(self.summary.id.as_str())
            {
                self.self_input_item = Some(item.id.as_str().into());
            }
            self.question_anchor = Some(item.id.clone());
        }
        self.next_item = self.next_item.max(u64::from(item.position) + 1);
        // A child's own reply is not the parent's: it never hides the parent's streaming one.
        if item.completed && item.kind == ItemKind::AssistantMessage && item.child_item_id.is_none()
        {
            self.completed_assistant_position =
                self.completed_assistant_position.max(Some(item.position));
        }
        // TextCompleted can replace the unreferenced assistant while preserving
        // its Work. Keep that provider-owned value only until the Turn settles.
        let preserve_work = item.completed
            && item.kind == ItemKind::AssistantMessage
            && item.work.is_some()
            && item.provider_reference.as_deref().is_none_or(str::is_empty);
        let existing = self
            .items
            .get(&item.id)
            .copied()
            .filter(|index| *index < self.detail.items.len());
        let live_copy = if item.completed {
            self.live_headers.remove(&item.id);
            self.live_revisions.remove(&item.id);
            self.live_outputs.remove(&item.id);
            preserve_work.then_some(item)
        } else {
            let mut revisions = LiveRevisions::new(&item);
            // A file list keeps its revision, and so stays loaded, until its
            // own changes move.
            if let Some(current) = self.live_revisions.get(&item.id)
                && let Some(previous) = existing.and_then(|index| self.detail.items.get(index))
                && previous.work.as_ref().map(|work| &work.changes)
                    == item.work.as_ref().map(|work| &work.changes)
            {
                revisions.files = current.files.clone();
            }
            self.live_revisions.insert(item.id.clone(), revisions);
            let (copy, output) = LiveOutputTail::split_item_owned(item);
            if let Some(output) = output {
                self.live_outputs.insert(copy.id.clone(), output);
            } else {
                self.live_outputs.remove(&copy.id);
            }
            Some(copy)
        };
        if let Some(index) = existing {
            if let Some(copy) = live_copy {
                let previous = &self.detail.items[index];
                // The indexes key an Item by its id, Turn, reference and
                // kind; an Item replaced in place with the same ones keeps them.
                let same_keys = previous.turn_id == copy.turn_id
                    && previous.provider_reference == copy.provider_reference
                    && previous.kind == copy.kind;
                self.detail.items[index] = copy;
                if same_keys {
                    return;
                }
            } else {
                self.detail.items.remove(index);
            }
        } else if let Some(copy) = live_copy {
            self.detail.items.push(copy);
        }
        self.reindex_items();
    }
    pub fn live_preview(&self) -> Option<String> {
        let turn = self
            .detail
            .turns
            .last()
            .filter(|turn| turn.status.is_active())?;
        self.detail
            .items
            .iter()
            .filter(|item| {
                item.turn_id == turn.id
                    && !item.completed
                    && item.kind == ItemKind::AssistantMessage
                    && item.child_item_id.is_none()
                    && Some(item.position) > self.completed_assistant_position
            })
            .filter_map(|item| session_preview::line(&item.text).map(|line| (item.position, line)))
            .max_by_key(|(position, _)| *position)
            .map(|(_, line)| line)
    }
    pub fn visible_summary(&self) -> SessionSummary {
        let mut summary = self.summary.clone();
        summary.latest_turn_preview = self.visible_preview();
        summary
    }
    pub fn visible_preview(&self) -> Option<String> {
        let summary = &self.summary;
        let request = if summary.pending_requests > summary.pending_questions {
            self.detail
                .requests
                .iter()
                .find(|request| request.question.is_none())
        } else {
            self.detail
                .requests
                .iter()
                .find(|request| request.question.is_some())
        };
        request
            .map(session_preview::request)
            .or_else(|| self.live_preview())
            .or_else(|| summary.latest_turn_preview.clone())
    }
    fn reindex_items(&mut self) {
        self.items.clear();
        self.item_references.clear();
        for (index, item) in self.detail.items.iter().enumerate() {
            self.items.insert(item.id.clone(), index);
            if item.provider_reference.is_some()
                || item.kind == bytebite_code_contracts::ItemKind::AssistantMessage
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
        self.live_outputs
            .retain(|id, _| self.items.contains_key(id));
    }
    pub fn request(&mut self, request: ApprovalRequest) {
        if let Some(index) = self
            .requests
            .get(&request.id)
            .copied()
            .filter(|index| *index < self.detail.requests.len())
        {
            if request.status != bytebite_code_contracts::RequestStatus::Pending {
                self.detail.requests.remove(index);
            } else {
                self.detail.requests[index] = request;
            }
        } else if request.status == bytebite_code_contracts::RequestStatus::Pending {
            self.detail.requests.push(request);
        }
        self.requests.clear();
        self.request_references.clear();
        for (index, request) in self.detail.requests.iter().enumerate() {
            self.requests.insert(request.id.clone(), index);
            self.request_references.insert(
                (request.turn_id.clone(), request.provider_reference.clone()),
                index,
            );
        }
    }
}
