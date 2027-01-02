//! Whether a working Turn's agent only waits for its subagents (GEN-69; the
//! owner, 2027-01-02). The parent's chat then folds the work so far and shows
//! the subagents in place of the wait call. The Turn stays open: this is a
//! live presentation fact on the Session's summary, never saved, and it
//! changes neither the queue nor a delivery.
use super::{Engine, State, now};
use bytebite_code_contracts::{
    EntityUpdate, Item, ItemKind, RequestStatus, SubagentWait, WorkStatus,
};
use bytebite_code_provider::protocol::SUBAGENT_WAIT_TITLE;

/// The app's own calls that can hold for a task, under each provider's name
/// for them (session delegation spec, "Endpoint").
fn is_app_wait(title: &str) -> bool {
    [
        "bytebite-code.",
        "mcp__bytebite-code__",
        "mcp_bytebite-code_",
        "bytebite-code_",
    ]
    .iter()
    .find_map(|prefix| title.strip_prefix(prefix))
    .is_some_and(|tool| matches!(tool, "task_wait" | "delegate"))
}

fn work_title(item: &Item) -> Option<&str> {
    matches!(item.kind, ItemKind::Tool | ItemKind::McpToolCall)
        .then(|| item.work.as_ref().map(|work| work.title.as_str()))
        .flatten()
}

fn is_wait_call(item: &Item) -> bool {
    work_title(item).is_some_and(|title| title == SUBAGENT_WAIT_TITLE || is_app_wait(title))
}

/// The Sessions whose own work a committed change may have started or ended.
pub(super) struct WaitChanges(Vec<String>);

impl WaitChanges {
    pub(super) fn of(changes: &[EntityUpdate]) -> Self {
        let mut sessions: Vec<String> = vec![];
        for change in changes {
            let session = match change {
                EntityUpdate::ItemChanged { session_id, item }
                    if item.child_item_id.is_none()
                        && !matches!(item.kind, ItemKind::Subagent | ItemKind::Reasoning) =>
                {
                    session_id
                }
                EntityUpdate::TurnChanged { session_id, .. }
                | EntityUpdate::RequestChanged { session_id, .. } => session_id,
                _ => continue,
            };
            if !sessions.contains(session) {
                sessions.push(session.clone());
            }
        }
        Self(sessions)
    }
}

/// What the live Items of the working Turn say: whether the provider's own
/// wait is open, and whether the agent does anything besides waiting.
fn own_work(state: &State, session_id: &str, turn_id: &str) -> (bool, bool) {
    let Some(session) = state.sessions.get(session_id) else {
        return (false, false);
    };
    let open = || {
        session.detail.items.iter().filter(|item| {
            !item.completed && item.turn_id == turn_id && item.child_item_id.is_none()
        })
    };
    let native = open().any(|item| {
        work_title(item) == Some(SUBAGENT_WAIT_TITLE)
            && item
                .work
                .as_ref()
                .is_some_and(|work| work.status == WorkStatus::Running)
    });
    // A message before the call may close only with the Turn on some providers.
    let called = session
        .detail
        .items
        .iter()
        .filter(|item| item.turn_id == turn_id && is_wait_call(item))
        .map(|item| item.position)
        .max();
    // A provider's own child asks through its parent's Session, and the parent still waits.
    let asks = session.detail.requests.iter().any(|request| {
        request.turn_id == turn_id
            && request.child_item_id.is_none()
            && request.status == RequestStatus::Pending
    });
    let busy = asks
        || open().any(|item| match item.kind {
            ItemKind::AssistantMessage => called.is_none_or(|called| item.position > called),
            ItemKind::CommandExecution | ItemKind::FileChange | ItemKind::WebSearch => true,
            ItemKind::Tool | ItemKind::McpToolCall => !is_wait_call(item),
            _ => false,
        });
    (native, busy)
}

impl Engine {
    pub(super) fn show_subagent_waits(&self, state: &mut State, changes: WaitChanges) {
        for session_id in changes.0 {
            self.show_subagent_wait(state, &session_id);
        }
    }

    /// Bring the Session's summary up to date with what its agent waits for.
    /// Cheap for a Session that never waited: it reads only its live Items.
    pub(super) fn show_subagent_wait(&self, state: &mut State, session_id: &str) {
        let Some(session) = state.sessions.get(session_id) else {
            return;
        };
        let turn = session
            .detail
            .turns
            .iter()
            .rev()
            .find(|turn| turn.status.is_active())
            .map(|turn| turn.id.clone());
        let shown = session.summary.subagent_wait.clone();
        let next = match &turn {
            None => {
                state.open_task_waits.worked(session_id);
                None
            }
            Some(turn_id) => {
                let (native, busy) = own_work(state, session_id, turn_id);
                if busy {
                    state.open_task_waits.worked(session_id);
                }
                let waiting = !busy && (native || state.open_task_waits.holds(session_id));
                match shown.as_ref().filter(|shown| shown.turn_id == *turn_id) {
                    Some(shown) if waiting && shown.resumed_at_ms.is_none() => Some(shown.clone()),
                    _ if waiting => Some(Box::new(SubagentWait {
                        turn_id: turn_id.clone(),
                        started_at_ms: now(),
                        position: u32::try_from(state.sessions[session_id].next_item)
                            .unwrap_or(u32::MAX),
                        resumed_at_ms: None,
                    })),
                    Some(shown) if shown.resumed_at_ms.is_none() => Some(Box::new(SubagentWait {
                        resumed_at_ms: Some(now()),
                        ..(**shown).clone()
                    })),
                    shown => shown.cloned(),
                }
            }
        };
        if next == shown {
            return;
        }
        let mut summary = state.sessions[session_id].summary.clone();
        summary.subagent_wait = next;
        self.transition(
            state,
            vec![EntityUpdate::SessionChanged { session: summary }],
            None,
            false,
        );
    }
}
