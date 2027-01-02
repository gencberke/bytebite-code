//! Compaction of a Session's provider context ([compaction](../../../docs/specs/idle-compaction.md),
//! GEN-73): a compaction Turn whose one Item, a notice, the provider's reports settle,
//! While you're away, which starts one before an idle Session's prompt cache expires, and
//! When you return, which places one before the user's message to a stale Session.
//! Every rule here reads state the engine already holds; nothing reads history.
use super::admission::AdmissionPath;
use super::command_decision::{Decision, Refused};
use super::session_state::SessionState;
use super::{Engine, State, continuation::FollowUp, id, now};
use bytebite_code_contracts::{
    COMPACTION_FLOOR_TOKENS, Command, Compaction, CompactionState, CompactionTrigger, EntityUpdate,
    IDLE_COMPACTION_SETTING_KEY, IdleCompaction, Item, ItemKind, QueuedMessage, SkillSelection,
    Turn, TurnStatus,
};

/// The message an automatic compaction sends.
pub(super) const COMMAND: &str = "/compact";
/// How long a Session stays idle before it is stale, on every provider: T3
/// Code's fallback for an unknown cache lifetime.
pub(super) const STALE_AFTER_MS: f64 = 70.0 * 60_000.0;
/// The prompt cache's lifetime where the provider reports none (Codex and
/// Antigravity): the longest idle time after which their caches were still
/// reliably read (spec, "Prompt cache lifetimes").
const UNREPORTED_CACHE_MINUTES: u32 = 30;
/// Start this long before the cache expires, the owner's choice: after 50 idle
/// minutes on a one-hour cache, 20 on an unreported one. The lifetime counts from the
/// Turn's last model request, which began before the Turn settled, and the
/// compaction still has to resume the conversation.
const CACHE_LEAD_MINUTES: u32 = 10;
/// Why a message refused to steer a compaction (T3 Code).
pub(super) const STEER_REFUSAL: &str = "Wait for context compaction to finish before steering.";
/// The queue's reason after a compaction failed or never confirmed.
pub(super) const HOLD_REASON: &str = "Compaction failed";
/// Why a due idle compaction did not start; no one is shown it.
const NOT_IDLE: &str = "This session is no longer due for compaction.";
const UNCONFIRMED: &str = "The provider did not confirm the compaction.";

impl State {
    /// The provider instance runs this message as a compaction Turn.
    pub(super) fn is_compaction(&self, instance: &str, text: &str, only_text: bool) -> bool {
        self.providers
            .adapter(instance)
            .is_some_and(|provider| provider.is_compaction(text, only_text))
    }

    pub(super) fn idle_compaction(&self) -> IdleCompaction {
        IdleCompaction::from_setting(
            self.settings
                .get(IDLE_COMPACTION_SETTING_KEY)
                .map(|setting| &setting.value),
        )
    }

    /// The rules both automatic triggers share (spec, "When a compaction is
    /// eligible"), decided from the Session's live state and its latest Turn.
    fn compacts_automatically(&self, session_id: &str, session: &SessionState) -> bool {
        let summary = &session.summary;
        session.detail.turns.last().is_some_and(worth_compacting)
            // Children are never compacted automatically: only listed Sessions are.
            && summary.delegated_by.is_none()
            && summary.side_chat_parent_id.is_none() && summary.archive.is_none()
            && summary.queue.entries.is_empty()
            && !bytebite_code_queue::holds_new_work(&summary.queue)
            && summary.pending_requests == 0
            && summary.child_requests.is_none()
            && summary.running_delegated_tasks.unwrap_or(0) == 0
            && summary.provider_conversation_reference.is_some()
            && !self.has_background_tasks(session_id)
            && !self.subagent_working(session_id)
            && self.offers_compaction(&summary.provider_instance, &summary.workspace)
    }

    /// A fork without a native boundary, as every Antigravity one, can only
    /// start while its source's latest Turn is the one it was made from.
    fn unsent_fork_needs_latest_turn(&self, source: &SessionState) -> bool {
        self.sessions.values().any(|session| {
            session.summary.provider_conversation_reference.is_none()
                && session.summary.fork.as_ref().is_some_and(|fork| {
                    fork.source_id == source.summary.id
                        && fork.boundary.is_none()
                        && u64::from(fork.position) + 1 == source.next_turn
                })
        })
    }

    /// When you return: the next message to this Session compacts its
    /// provider context first. Also covers a Session whose compaction while
    /// away was missed, because the app was closed or the computer slept.
    pub(super) fn compacts_before_message(
        &self,
        session_id: &str,
        session: &SessionState,
        text: &str,
        only_text: bool,
        now_ms: f64,
    ) -> bool {
        self.idle_compaction() != IdleCompaction::Off
            && session
                .detail
                .turns
                .last()
                .and_then(|turn| turn.settled_at_ms)
                .is_some_and(|settled| now_ms - settled >= STALE_AFTER_MS)
            && !self.is_compaction(&session.summary.provider_instance, text, only_text)
            && self.compacts_automatically(session_id, session)
    }

    /// While you're away: when this Session's idle compaction is due, while
    /// its prompt cache still lives. What only matters at that moment, such
    /// as running background work, is checked then.
    fn compaction_wake_at(&self, session_id: &str, now_ms: f64) -> Option<f64> {
        if !self.restart_ready
            || self.closing
            || Engine::storage_failed(self)
            || self.deleting_sessions.contains(session_id)
            || self.idle_compaction() != IdleCompaction::BeforeCacheExpires
        {
            return None;
        }
        let session = self.sessions.get(session_id)?;
        if session.summary.side_chat_parent_id.is_some()
            || session.summary.archive.is_some()
            || session.summary.delegated_by.is_some()
        {
            return None;
        }
        let latest = session.detail.turns.last()?;
        if !worth_compacting(latest) {
            return None;
        }
        let lifetime = latest
            .progress
            .as_ref()?
            .context?
            .prompt_cache_minutes
            .unwrap_or(UNREPORTED_CACHE_MINUTES);
        // A five-minute cache leaves no time to tell away from reading.
        let idle = lifetime
            .checked_sub(CACHE_LEAD_MINUTES)
            .filter(|idle| *idle > 0)?;
        let settled = latest.settled_at_ms?;
        (now_ms < settled + f64::from(lifetime) * 60_000.0)
            .then(|| settled + f64::from(idle) * 60_000.0)
    }

    /// The provider compacts, and its folder's command list, once read,
    /// still lists `compact`. Claude Code and Antigravity read theirs; Codex
    /// lists it from its own operation table.
    fn offers_compaction(&self, instance: &str, workspace: &str) -> bool {
        self.is_compaction(instance, COMMAND, true)
            && self
                .command_catalogs
                .get(instance, workspace)
                // A failed refresh does not undo a confirmed empty list.
                .filter(|catalog| catalog.checked_at_ms.is_some())
                .is_none_or(|catalog| catalog.entries.iter().any(|entry| entry.name == "compact"))
    }
}

/// A completed Turn that is no compaction itself, so one idle spell compacts
/// at most once, and whose context is over the floor.
fn worth_compacting(turn: &Turn) -> bool {
    turn.status == TurnStatus::Completed
        && turn.compaction.is_none()
        && turn
            .progress
            .as_ref()
            .and_then(|progress| progress.context)
            .is_some_and(|context| context.used_tokens >= COMPACTION_FLOOR_TOKENS)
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
        delegated_task_ids: None,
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
        inline_compaction: None,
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

/// The notice of the provider's own compaction inside an ordinary Turn. It
/// controls nothing: the Turn, its queue and its steering go on around it.
/// Its words are for readers that do not know the state.
pub(super) fn inline(item: Item, state: CompactionState) -> Item {
    Item {
        completed: state != CompactionState::Running,
        text: match state {
            CompactionState::Running => "Compacting context",
            CompactionState::Completed => "Context compacted",
            CompactionState::Failed => "Context compaction failed",
            CompactionState::Stopped => "Context compaction stopped",
        }
        .into(),
        inline_compaction: Some(state),
        ..item
    }
}

/// The Turn ends while the provider's own compaction still runs: nothing
/// confirmed it, so it stopped with the Turn.
pub(super) fn stop_inline(session: &SessionState, turn_id: &str, changes: &mut Vec<EntityUpdate>) {
    changes.extend(
        session
            .detail
            .items
            .iter()
            .filter(|item| {
                item.turn_id == turn_id && item.inline_compaction == Some(CompactionState::Running)
            })
            .map(|item| EntityUpdate::ItemChanged {
                session_id: session.summary.id.clone(),
                item: inline(item.clone(), CompactionState::Stopped),
            }),
    );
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
    // The context after is only ever the provider's own figure (`confirmed`):
    // the compaction Turn's reported usage is the compaction request's, not
    // what is left (live Codex, GEN-73 CPL1), so none is taken from it here.
    if let Some(compaction) = compaction
        && compaction.state == CompactionState::Running
    {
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
    if let Some(notice) = &mut notice {
        notice.completed = true;
    }
    let hold = match turn.status {
        TurnStatus::Completed => Hold::Ordinary,
        _ if limited => Hold::Reason(super::limit_recovery::HOLD_REASON),
        TurnStatus::Failed => Hold::Reason(HOLD_REASON),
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
    /// Make each named Session's compaction wake match its latest Turn and
    /// the setting.
    pub(super) fn sync_compaction_wakes<'a>(
        &self,
        state: &mut State,
        session_ids: impl IntoIterator<Item = &'a str>,
    ) {
        for session_id in session_ids {
            let at = state.compaction_wake_at(session_id, now());
            let current = state
                .live(session_id)
                .and_then(|live| live.compaction_wake.as_ref())
                .map(|wake| wake.at);
            if current == at {
                continue;
            }
            let turn_id = state
                .sessions
                .get(session_id)
                .and_then(|session| session.detail.turns.last())
                .map(|turn| turn.id.clone());
            if let (Some(at), Some(turn_id)) = (at, turn_id) {
                let session = session_id.to_owned();
                let wake = self.wake_at(at, move |engine, ticket| {
                    // Admission and provider I/O happen on the ordinary dispatch path.
                    engine.dispatch_prepared(
                        Command::CompactIdleSession {
                            command_id: ticket.clone(),
                            session_id: session,
                            turn_id,
                        },
                        None,
                        None,
                        Some(ticket),
                    );
                });
                state.live_mut(session_id).compaction_wake = Some(wake);
            } else {
                state.update_live(session_id, |live| live.compaction_wake = None);
            }
        }
    }

    pub(super) fn sync_all_compaction_wakes(&self, state: &mut State) {
        let ids: Vec<String> = state.sessions.keys().cloned().collect();
        self.sync_compaction_wakes(state, ids.iter().map(String::as_str));
    }

    /// While you're away: start the compaction its wake asks for, if the
    /// Session is still idle and its cache still lives. A refusal skips this
    /// idle spell; the wake stays spent until another Turn completes.
    pub(super) fn compact_idle_session(
        &self,
        state: &mut State,
        target: (&str, &str),
        ticket: Option<&str>,
        admitted: bool,
    ) -> Result<Decision, Refused> {
        let (session_id, turn_id) = target;
        let now_ms = now();
        let ticket_matched = state
            .live(session_id)
            .and_then(|live| live.compaction_wake.as_ref())
            .is_some_and(|wake| Some(wake.ticket.as_str()) == ticket);
        let current = ticket_matched
            && state
                .compaction_wake_at(session_id, now_ms)
                .is_some_and(|at| at <= now_ms);
        let eligible = state.sessions.get(session_id).is_some_and(|session| {
            let summary = &session.summary;
            session
                .detail
                .turns
                .last()
                .is_some_and(|turn| turn.id == turn_id)
                // The cache belongs to the model, so another one reads cold.
                && summary
                    .next_model_selection
                    .as_ref()
                    .is_none_or(|next| next.model == summary.latest_model_selection.model)
                && state.compacts_automatically(session_id, session)
                && !state.unsent_fork_needs_latest_turn(session)
        });
        // A message already being admitted goes first; this compaction's own
        // admission is the one its second pass still holds.
        let others = state
            .admissions
            .values()
            .filter(|admission| admission.session_id.as_deref() == Some(session_id))
            .count()
            > usize::from(admitted);
        if !current || !eligible || others {
            // Release a spent wake instead of retaining an otherwise empty SessionLive entry.
            if ticket_matched {
                state.update_live(session_id, |live| live.compaction_wake = None);
            }
            return Err(NOT_IDLE.into());
        }
        let mut decision = self.send_follow_up(
            state,
            session_id.into(),
            COMMAND.into(),
            None,
            Vec::new(),
            FollowUp::IdleCompaction,
        )?;
        decision.start = Some(AdmissionPath::IdleCompaction);
        Ok(decision)
    }

    /// An automatic compaction Turn starts. When you return, the user's
    /// message waits as the first queued entry behind it, in one transition.
    pub(super) fn start_automatic_compaction(
        &self,
        session: &SessionState,
        mut started: super::turn_start::StartedTurn,
        waiting: Option<QueuedMessage>,
    ) -> Decision {
        let mut summary = session.summary.clone();
        bytebite_code_queue::clear_stale_pause(&mut summary.queue);
        if let Some(entry) = waiting {
            summary.queue.entries.insert(0, entry);
        }
        summary.latest_turn_status = TurnStatus::Working;
        summary.latest_turn_compaction = started.turn.compaction;
        summary.latest_turn_started_at_ms = Some(started.turn.started_at_ms);
        summary.limit = None;
        let turn_id = started.turn.id.clone();
        let session_id = summary.id.clone();
        let mut changes = vec![
            EntityUpdate::TurnChanged {
                session_id: session_id.clone(),
                turn: started.turn,
            },
            EntityUpdate::ItemChanged {
                session_id: session_id.clone(),
                item: started.item,
            },
            EntityUpdate::SessionChanged { session: summary },
        ];
        if let Some(item) = started.compaction.take() {
            changes.push(EntityUpdate::ItemChanged { session_id, item });
        }
        Decision {
            turn_id: Some(turn_id),
            changes,
            effect: Some(started.effect),
            ..Default::default()
        }
    }
}

/// The queued entry a message becomes behind a When you return compaction,
/// with the settings the message would have started with.
#[allow(clippy::too_many_arguments)]
pub(super) fn waiting_message(
    text: String,
    attachments: Option<Vec<bytebite_code_contracts::MessageAttachment>>,
    skills: Vec<SkillSelection>,
    model_selection: bytebite_code_contracts::ModelSelection,
    work_modes: Option<bytebite_code_contracts::WorkModes>,
    runtime_mode: String,
) -> QueuedMessage {
    QueuedMessage {
        delivery_turn_id: None,
        possible_repeat: None,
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
