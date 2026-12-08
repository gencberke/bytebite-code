//! Compaction of a Session's provider context ([compaction](../../../docs/specs/idle-compaction.md),
//! GEN-73): a compaction Turn whose one Item, a notice, the provider's reports settle,
//! and When you return, which places one before the user's message to a stale Session.
//! Every rule here reads state the engine already holds; nothing reads history.
use super::session_state::SessionState;
use super::{Effect, Engine, State, id};
use sphyrna_contracts::{
    COMPACTION_FLOOR_TOKENS, CommandReceipt, Compaction, CompactionState, CompactionTrigger,
    EntityUpdate, IDLE_COMPACTION_SETTING_KEY, IdleCompaction, Item, ItemKind, QueuedMessage,
    SkillSelection, Turn, TurnStatus,
};

/// The message an automatic compaction sends.
pub(super) const COMMAND: &str = "/compact";
/// How long a Session stays idle before it is stale: T3 Code's fallback for
/// an unknown cache lifetime, used on every provider until Claude's lifetime is
/// read (Probe C2, build outline slice 5).
pub(super) const STALE_AFTER_MS: f64 = 70.0 * 60_000.0;
/// Why a message refused to steer a compaction (T3 Code).
pub(super) const STEER_REFUSAL: &str = "Wait for context compaction to finish before steering.";
/// The queue's reason after a compaction failed or never confirmed.
pub(super) const HOLD_REASON: &str = "Compaction failed";
const UNCONFIRMED: &str = "The provider did not confirm the compaction.";

impl State {
    /// The provider instance runs this message as a compaction Turn.
    pub(super) fn is_compaction(&self, instance: &str, text: &str, only_text: bool) -> bool {
        self.providers
            .adapter(instance)
            .is_some_and(|provider| provider.is_compaction(text, only_text))
    }

    /// When you return (spec, "When a compaction is eligible"): the next
    /// message to this Session compacts its provider context first. Decided
    /// from the Session's live state, the latest Turn and the clock.
    pub(super) fn compacts_before_message(
        &self,
        session_id: &str,
        session: &SessionState,
        text: &str,
        only_text: bool,
        now_ms: f64,
    ) -> bool {
        let summary = &session.summary;
        let instance = summary.provider_instance.as_str();
        let Some(latest) = session.detail.turns.last() else {
            return false;
        };
        IdleCompaction::from_setting(
            self.settings
                .get(IDLE_COMPACTION_SETTING_KEY)
                .map(|setting| &setting.value),
        ) != IdleCompaction::Off
            && latest.status == TurnStatus::Completed
            && latest.compaction.is_none()
            && latest
                .settled_at_ms
                .is_some_and(|settled| now_ms - settled >= STALE_AFTER_MS)
            && latest
                .progress
                .as_ref()
                .and_then(|progress| progress.context)
                .is_some_and(|context| context.used_tokens >= COMPACTION_FLOOR_TOKENS)
            // Children are never compacted automatically: only listed Sessions are.
            && summary.delegated_by.is_none()
            && summary.archive.is_none()
            && summary.queue.entries.is_empty()
            && summary.pending_requests == 0
            && summary.child_requests.is_none()
            && summary.running_delegated_tasks.unwrap_or(0) == 0
            && summary.provider_conversation_reference.is_some()
            && !self.has_background_tasks(session_id)
            && !self.subagent_working(session_id)
            && !self.is_compaction(instance, text, only_text)
            && self.offers_compaction(instance, &summary.workspace)
    }

    /// The provider compacts, and its folder's command list, once read,
    /// still lists `compact`. Claude Code and Antigravity read theirs; Codex
    /// lists it from its own operation table.
    fn offers_compaction(&self, instance: &str, workspace: &str) -> bool {
        self.is_compaction(instance, COMMAND, true)
            && self
                .command_catalogs
                .get(instance, workspace)
                .filter(|catalog| !catalog.entries.is_empty())
                .is_none_or(|catalog| catalog.entries.iter().any(|entry| entry.name == "compact"))
    }
}

/// The compaction notice of a Turn in live state.
pub(super) fn notice<'a>(session: &'a SessionState, turn_id: &str) -> Option<&'a Item> {
    session
        .detail
        .items
        .iter()
        .rev()
        .find(|item| item.turn_id == turn_id && item.compaction.is_some())
}

/// A new compaction notice; the context before is the latest Turn's.
pub(super) fn new_notice(
    session_id: &str,
    turn_id: &str,
    position: u32,
    trigger: CompactionTrigger,
    tokens_before: Option<u32>,
    timestamp: f64,
) -> Item {
    Item {
        child_request: None,
        attachments: None,
        skills: None,
        position,
        // Unfinished until its Turn ends, so live state holds it meanwhile.
        completed: false,
        id: id(),
        session_id: session_id.into(),
        turn_id: turn_id.into(),
        kind: ItemKind::Notice,
        text: "Compacting context".into(),
        created_at_ms: timestamp,
        provider_reference: None,
        work: None,
        subagent: None,
        child_item_id: None,
        sender_session_id: None,
        compaction: Some(Compaction {
            tokens_before,
            ..Compaction::running(trigger)
        }),
    }
}

/// The notice once the provider confirmed the compaction, or `None` when
/// it no longer runs.
pub(super) fn confirmed(item: &Item, before: Option<u32>, after: Option<u32>) -> Option<Item> {
    let mut item = item.clone();
    let compaction = item.compaction.as_mut()?;
    if compaction.state != CompactionState::Running {
        return None;
    }
    compaction.state = CompactionState::Completed;
    compaction.tokens_before = before.or(compaction.tokens_before);
    compaction.tokens_after = after.or(compaction.tokens_after);
    Some(item)
}

/// How a compaction Turn's end settles its Turn and notice.
pub(super) struct Settled {
    /// The notice, when it changed.
    pub item: Option<Item>,
    pub hold: Hold,
}

/// What a compaction Turn's end does to the messages waiting behind it.
pub(super) enum Hold {
    /// The rule for any Turn.
    Ordinary,
    /// Held with this reason.
    Reason(&'static str),
    /// Left to run: the user sent a queued message now.
    Run,
}

/// Settle a compaction Turn as it ends: a completion the provider never
/// confirmed fails, a limit is a failure that sets no Session limit, and the
/// notice takes the Turn's outcome unless it already completed.
pub(super) fn settle(turn: &mut Turn, item: Option<&Item>, reason: Option<&str>) -> Settled {
    let limited = turn.limit.take().is_some();
    let mut notice = item.cloned();
    let compaction = notice.as_mut().and_then(|item| item.compaction.as_mut());
    let confirmed = compaction
        .as_ref()
        .is_some_and(|compaction| compaction.state == CompactionState::Completed);
    if turn.status == TurnStatus::Completed && !confirmed {
        turn.status = TurnStatus::Failed;
        turn.error = Some(UNCONFIRMED.into());
    }
    let skipped = compaction
        .as_ref()
        .is_some_and(|compaction| compaction.skipped_for_queued);
    if let Some(compaction) = compaction {
        if compaction.state == CompactionState::Running {
            compaction.state = match turn.status {
                TurnStatus::Failed => {
                    compaction.failure = Some(
                        reason
                            .or(turn.error.as_deref())
                            .unwrap_or(UNCONFIRMED)
                            .into(),
                    );
                    compaction.failure_detail = turn.failure_detail.clone();
                    CompactionState::Failed
                }
                _ => CompactionState::Stopped,
            };
        }
        if compaction.tokens_after.is_none() && compaction.state == CompactionState::Completed {
            compaction.tokens_after = turn
                .progress
                .as_ref()
                .and_then(|progress| progress.context)
                .map(|context| context.used_tokens);
        }
    }
    if let Some(notice) = &mut notice {
        notice.completed = true;
    }
    let hold = match turn.status {
        TurnStatus::Completed => Hold::Ordinary,
        _ if limited => Hold::Reason(super::limit_recovery::HOLD_REASON),
        TurnStatus::Failed => Hold::Reason(HOLD_REASON),
        _ if skipped => Hold::Run,
        _ => Hold::Ordinary,
    };
    Settled {
        item: notice.filter(|notice| Some(notice) != item),
        hold,
    }
}

/// An automatic compaction that has not failed changes nothing outside its
/// conversation: no unread mark, last activity or preview.
pub(super) fn quiet(turn: &Turn) -> bool {
    turn.compaction.is_some_and(CompactionTrigger::is_automatic)
        && turn.status != TurnStatus::Failed
}

impl Engine {
    /// When you return: the compaction Turn starts and the user's message
    /// waits as the first queued entry behind it, in one transition.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn compact_before_message(
        &self,
        changes: &mut Vec<EntityUpdate>,
        session: &SessionState,
        mut started: super::turn_start::StartedTurn,
        entry: QueuedMessage,
    ) -> (String, Effect) {
        let mut summary = session.summary.clone();
        summary.queue = sphyrna_queue::without_stale_pause(&summary.queue);
        summary.queue.entries.insert(0, entry);
        summary.latest_turn_status = TurnStatus::Working;
        summary.latest_turn_compaction = started.turn.compaction;
        summary.limit = None;
        let turn_id = started.turn.id.clone();
        let session_id = summary.id.clone();
        changes.extend([
            EntityUpdate::TurnChanged {
                session_id: session_id.clone(),
                turn: started.turn,
            },
            EntityUpdate::ItemChanged {
                session_id: session_id.clone(),
                item: started.item,
            },
            EntityUpdate::SessionChanged { session: summary },
        ]);
        if let Some(item) = started.compaction.take() {
            changes.push(EntityUpdate::ItemChanged { session_id, item });
        }
        (turn_id, started.effect)
    }

    /// Send now on a queued message while a compaction runs: the compaction
    /// stops without holding the queue and the message, moved to the front,
    /// starts as its own Turn (T3 Code).
    pub(super) fn skip_compaction(
        &self,
        state: &State,
        receipt: &mut CommandReceipt,
        changes: &mut Vec<EntityUpdate>,
        session_id: String,
        turn: &Turn,
        message_id: &str,
    ) -> Option<Effect> {
        let session = state.sessions.get(&session_id)?;
        let Some(position) = session
            .summary
            .queue
            .entries
            .iter()
            .position(|entry| entry.id == message_id)
        else {
            receipt.error = Some("Queued message not found or already dispatched".into());
            return None;
        };
        if turn.status != TurnStatus::Working {
            receipt.error = Some("This compaction is already stopping".into());
            return None;
        }
        if let Some(live) = state.live(&session_id) {
            live.revoke_writes();
        }
        let mut summary = session.summary.clone();
        let entry = summary.queue.entries.remove(position);
        summary.queue.entries.insert(0, entry);
        summary.queue.paused = false;
        summary.queue.pause_reason = None;
        summary.latest_turn_status = TurnStatus::Stopping;
        summary.steerable_turn_id = None;
        let mut stopping = turn.clone();
        stopping.status = TurnStatus::Stopping;
        if let Some(mut item) = notice(session, &turn.id).cloned()
            && let Some(compaction) = item.compaction.as_mut()
        {
            compaction.skipped_for_queued = true;
            changes.push(EntityUpdate::ItemChanged {
                session_id: session_id.clone(),
                item,
            });
        }
        changes.extend([
            EntityUpdate::TurnChanged {
                session_id: session_id.clone(),
                turn: stopping,
            },
            EntityUpdate::SessionChanged { session: summary },
        ]);
        receipt.accepted = true;
        receipt.turn_id = Some(turn.id.clone());
        Some(Effect::Interrupt { session_id })
    }
}

/// The queued entry a message becomes behind a When you return compaction,
/// with the settings the message would have started with.
#[allow(clippy::too_many_arguments)]
pub(super) fn waiting_message(
    text: String,
    attachments: Option<Vec<sphyrna_contracts::MessageAttachment>>,
    skills: Vec<SkillSelection>,
    model_selection: sphyrna_contracts::ModelSelection,
    work_modes: Option<sphyrna_contracts::WorkModes>,
    runtime_mode: String,
) -> QueuedMessage {
    QueuedMessage {
        child_request: None,
        skills: (!skills.is_empty()).then_some(skills),
        background_task_id: None,
        sender_session_id: None,
        delegated_task_ids: None,
        child_request_id: None,
        attachments,
        work_modes,
        id: id(),
        text,
        model_selection,
        runtime_mode,
    }
}

/// The context the latest Turn reported, the compaction's "before".
pub(super) fn latest_context(session: &SessionState) -> Option<u32> {
    session
        .detail
        .turns
        .last()
        .and_then(|turn| turn.progress.as_ref())
        .and_then(|progress| progress.context)
        .map(|context| context.used_tokens)
}
