use super::attachments::{self, LoadAttachments};
use super::command_catalog::SkillResolution;
use super::command_decision::{Decision, Refused};
use super::{Effect, Engine, State, history_canonical, id, now};
use bytebite_code_contracts::{
    CommandRefusal, EntityUpdate, Item, ItemKind, RequestStatus, SessionSummary, SkillSelection,
    SteerReceipt, SteerStatus, Turn, TurnChangesUnavailableReason, TurnOrigin, TurnStatus,
    TurnUsage,
};
use bytebite_code_provider::protocol::SteerResult;
use bytebite_code_provider::{ProviderControl, RuntimeGeneration, SteerOrigin, SteerPermit};

pub(super) enum SteerInput<'a> {
    /// Draft guidance with its prepared photos and resolved Skills.
    Draft(String, Option<LoadAttachments>, Vec<SkillSelection>),
    Queued(String, &'a attachments::ImageCopies),
    /// A delivery entry's results, pushed by the engine itself (GEN-69,
    /// D-79): the entry `entry_id`, and what the provider receives.
    Delivery {
        entry_id: String,
        text: String,
    },
    /// A child's Request notice, pushed by the engine the same way: the
    /// queued notice `entry_id`, and what the provider receives.
    ChildRequest {
        entry_id: String,
        text: String,
    },
    /// An agent's message. Child reports include a pointer to the saved Item.
    AgentMessage {
        text: String,
        sender: String,
    },
}

pub(super) struct SteerTarget {
    pub session_id: String,
    pub turn_id: String,
    pub provider_instance: String,
}

pub(super) fn accepts_images(
    state: &State,
    instance: &str,
    inputs: &[bytebite_code_contracts::MessageAttachment],
) -> bool {
    state
        .providers
        .descriptor(instance)
        .is_some_and(|provider| {
            provider.capabilities.image_steering == Some(true) && provider.capabilities.attachments
        })
        && inputs.iter().all(|input| input.sends_as_image())
}

fn pending<'a>(summary: &'a SessionSummary, turn_id: &str) -> Option<&'a SteerReceipt> {
    summary
        .latest_steer
        .as_deref()
        .filter(|steer| steer.turn_id == turn_id && steer.status == SteerStatus::Submitting)
}

pub(super) fn pending_queue_message(summary: &SessionSummary, message_id: &str) -> bool {
    summary.latest_steer.as_ref().is_some_and(|steer| {
        steer.status == SteerStatus::Submitting
            && steer.queue_message_id.as_deref() == Some(message_id)
    })
}

impl Engine {
    pub(super) fn steer(
        &self,
        state: &State,
        command_id: String,
        target: SteerTarget,
        input: SteerInput<'_>,
    ) -> Result<Decision, Refused> {
        let SteerTarget {
            session_id,
            turn_id,
            provider_instance,
        } = target;
        let session = state.sessions.get(&session_id).ok_or("Session not found")?;
        // Nothing steers into a compaction, nor stops it for a queued message:
        // the message waits until the compaction settles (GEN-73, the owner's
        // decision of 2026-12-08).
        if session.summary.provider_instance == provider_instance
            && session
                .detail
                .turns
                .last()
                .is_some_and(|turn| turn.id == turn_id && turn.compaction.is_some())
        {
            return Err(super::compaction::STEER_REFUSAL.into());
        }
        // `/compact` never steers: it waits in the queue for the Turn to end.
        if let SteerInput::Draft(text, None, skills) = &input
            && state.is_compaction(&provider_instance, text, skills.is_empty())
        {
            let selection = session
                .summary
                .next_model_selection
                .clone()
                .unwrap_or_else(|| session.summary.latest_model_selection.clone());
            return self.decide_queue_command(
                state,
                session_id,
                bytebite_code_queue::Command::Enqueue {
                    stopping_turn_id: None,
                    attachments: None,
                    skills: skills.clone(),
                    entry_id: id(),
                    text: text.clone(),
                    selection,
                    timestamp: now(),
                },
            );
        }
        if session.summary.provider_instance != provider_instance
            || state.runtime(&session_id).is_none_or(|runtime| {
                runtime.turn.as_ref().is_none_or(|turn| turn.id != turn_id)
                    || runtime.provider_instance != provider_instance
            })
            || session.summary.latest_turn_status != TurnStatus::Working
            || session.summary.steerable_turn_id.as_deref() != Some(&turn_id)
        {
            return Err((
                Some(CommandRefusal::SteeringClosed),
                "This turn no longer accepts steering",
            )
                .into());
        }
        state.admit_while_updating(&provider_instance)?;
        if pending(&session.summary, &turn_id).is_some() {
            return Err((
                Some(CommandRefusal::SteerSettling),
                "Wait for the current steering request to settle",
            )
                .into());
        }
        // A pushed delivery shows its entry's notice and gives the provider
        // the results, and a pushed Request notice shows who asked and gives
        // the provider the Request; every other steer gives the provider
        // what it shows.
        let mut pushed: Option<(String, Option<Box<[String]>>)> = None;
        let mut child_request = None;
        let mut attached = None;
        let can_steer = |inputs: &[bytebite_code_contracts::MessageAttachment]| {
            accepts_images(state, &provider_instance, inputs)
        };
        let (text, skills, queue_message_id, sender_session_id) = match input {
            SteerInput::Draft(text, prepared, skills) => {
                if prepared
                    .as_ref()
                    .is_some_and(|files| !can_steer(&files.metadata))
                {
                    return Err("These attachments cannot steer this turn.".into());
                }
                attached = prepared;
                (text, skills, None, None)
            }
            SteerInput::AgentMessage { text, sender } => (text, vec![], None, Some(sender)),
            SteerInput::ChildRequest { entry_id, text } => {
                let Some((entry, notice)) = session
                    .summary
                    .queue
                    .entries
                    .iter()
                    .find(|entry| entry.id == entry_id && entry.child_request_id.is_some())
                    .and_then(|entry| Some((entry, entry.child_request.clone()?)))
                else {
                    return Err((
                        Some(CommandRefusal::MessageNotQueued),
                        "Queued message not found or already dispatched",
                    )
                        .into());
                };
                pushed = Some((text, None));
                let line = super::child_request_notices::visible_line(&notice);
                child_request = Some(notice);
                (
                    line,
                    vec![],
                    Some(entry_id),
                    entry.sender_session_id.clone(),
                )
            }
            SteerInput::Delivery { entry_id, text } => {
                let Some(entry) = session
                    .summary
                    .queue
                    .entries
                    .iter()
                    .find(|entry| entry.id == entry_id && entry.delegated_task_ids.is_some())
                else {
                    return Err((
                        Some(CommandRefusal::MessageNotQueued),
                        "Queued message not found or already dispatched",
                    )
                        .into());
                };
                pushed = Some((
                    text,
                    entry.delegated_task_ids.clone().map(Vec::into_boxed_slice),
                ));
                (entry.text.clone(), vec![], Some(entry_id), None)
            }
            SteerInput::Queued(message_id, images) => {
                let Some(entry) = session
                    .summary
                    .queue
                    .entries
                    .iter()
                    .find(|entry| entry.id == message_id)
                else {
                    return Err((
                        Some(CommandRefusal::MessageNotQueued),
                        "Queued message not found or already dispatched",
                    )
                        .into());
                };
                if state.is_compaction(
                    &provider_instance,
                    &entry.text,
                    entry.attachments.as_deref().is_none_or(<[_]>::is_empty)
                        && entry.skills.as_deref().is_none_or(<[_]>::is_empty),
                ) {
                    return Err(
                        "Compaction starts as its own Turn. The command remains queued.".into(),
                    );
                }
                if entry.background_task_id.is_some() {
                    return Err("A background task continuation starts as its own Turn".into());
                }
                if entry.delegated_task_ids.is_some() {
                    return Err("A delegated task's result starts as its own Turn".into());
                }
                if entry.child_request_id.is_some() {
                    return Err("A delegated task's Request notice starts as its own Turn".into());
                }
                if let Some(inputs) = entry
                    .attachments
                    .as_deref()
                    .filter(|inputs| !inputs.is_empty())
                {
                    if !can_steer(inputs) {
                        return Err("These attachments cannot steer this turn. The message and attachments remain queued.".into());
                    }
                    attached = Some(attachments::load_queued(
                        state,
                        &session_id,
                        &message_id,
                        inputs,
                        &entry.text,
                        images,
                    )?);
                }
                // Its Skills resolve in this Session's own instance and folder now.
                let skills = match entry.skills.as_deref() {
                    None | Some([]) => Vec::new(),
                    Some(chosen) => {
                        match state.resolve_skills(
                            &session.summary.provider_instance,
                            &session.summary.workspace,
                            chosen,
                        ) {
                            SkillResolution::Ready(skills) => skills,
                            SkillResolution::Loading => {
                                return Err("The provider's Skills are still loading. Steer again in a moment."
                                    .into());
                            }
                            SkillResolution::Refused(reason) => {
                                return Err(reason.into());
                            }
                        }
                    }
                };
                (
                    entry.text.clone(),
                    skills,
                    Some(message_id),
                    entry.sender_session_id.clone(),
                )
            }
        };
        if text.trim().is_empty() && skills.is_empty() && attached.is_none() {
            return Err((Some(CommandRefusal::EmptyMessage), "Enter a message").into());
        }
        let Ok(position) = u32::try_from(session.next_item) else {
            return Err((
                Some(CommandRefusal::HistoryLimitReached),
                "History position limit reached",
            )
                .into());
        };
        let mut summary = session.summary.clone();
        let item_id = id();
        let steer = SteerReceipt {
            command_id,
            turn_id: turn_id.clone(),
            item_id: item_id.clone(),
            queue_message_id,
            text,
            status: SteerStatus::Submitting,
            reason: None,
        };
        let timestamp = now();
        // A push's notice stays as it is shown; a steer's records its outcome.
        let shown_as_is = pushed.is_some();
        // A push and a child's message are the app's own text (D-79).
        let child_message = sender_session_id
            .as_deref()
            .filter(|_| !shown_as_is)
            .and_then(|sender| {
                super::delivery_push::from_child(
                    state,
                    &session_id,
                    sender,
                    &steer.text,
                    &item_id,
                    true,
                )
            });
        let origin = if shown_as_is || child_message.is_some() {
            SteerOrigin::App
        } else if sender_session_id.is_some() {
            SteerOrigin::Agent
        } else {
            SteerOrigin::User
        };
        let (provider_text, delegated_task_ids) = match pushed {
            Some((text, task_ids)) => (text, task_ids),
            None => (child_message.unwrap_or_else(|| steer.text.clone()), None),
        };
        let item = Item {
            child_request,
            skills: (!skills.is_empty()).then(|| skills.clone()),
            id: item_id,
            session_id: session_id.clone(),
            turn_id: turn_id.clone(),
            position,
            completed: true,
            kind: ItemKind::Notice,
            text: if shown_as_is {
                steer.text.clone()
            } else {
                notice_text(&steer)
            },
            created_at_ms: timestamp,
            // A queued image stays owned by its entry until delivery settles.
            attachments: if steer.queue_message_id.is_none() {
                attached.as_ref().and_then(LoadAttachments::summaries)
            } else {
                None
            },
            provider_reference: None,
            work: None,
            subagent: None,
            child_item_id: None,
            sender_session_id,
            compaction: None,
            inline_compaction: None,
            delegated_task_ids,
        };
        let control = ProviderControl::Steer {
            command_id: steer.command_id.clone(),
            text: provider_text,
            attachments: attached.map(|files| files.input).unwrap_or_default(),
            skills,
            permit: SteerPermit::default(),
            origin,
        };
        summary.last_activity_at_ms = timestamp;
        summary.latest_steer = Some(Box::new(steer));
        let changes = vec![
            EntityUpdate::ItemChanged {
                session_id: session_id.clone(),
                item,
            },
            EntityUpdate::SessionChanged { session: summary },
        ];
        Ok(Decision {
            turn_id: Some(turn_id),
            changes,
            effect: Some(Effect::Steer {
                session_id,
                control,
            }),
            ..Default::default()
        })
    }

    pub(super) fn execute_steer(
        &self,
        state: &mut State,
        session_id: String,
        control: ProviderControl,
    ) {
        let ProviderControl::Steer {
            command_id, permit, ..
        } = &control
        else {
            // A Steer effect always carries a steer control.
            return;
        };
        let command_id = command_id.clone();
        state.live_mut(&session_id).steer_permit = Some(permit.clone());
        let sent = match state.runtime_turn(&session_id) {
            Some(turn) => Some((turn.id.clone(), turn.controls.send(control).is_ok())),
            None => state
                .sessions
                .get(&session_id)
                .and_then(|session| session.summary.latest_steer.as_ref())
                .map(|steer| (steer.turn_id.clone(), false)),
        };
        let Some((turn_id, delivered)) = sent else {
            return;
        };
        if !delivered {
            self.settle_steer(
                state,
                &session_id,
                &turn_id,
                &command_id,
                SteerResult::Rejected {
                    reason: "The provider connection closed before the steer was sent".into(),
                },
            );
        }
    }

    pub(super) fn stop_steer(&self, state: &mut State, session_id: &str) {
        if state
            .live(session_id)
            .and_then(|live| live.steer_permit.as_ref())
            .is_some_and(SteerPermit::revoke_before_submit)
            && let Some(steer) = state
                .sessions
                .get(session_id)
                .and_then(|session| session.summary.latest_steer.clone())
        {
            self.settle_steer(
                state,
                session_id,
                &steer.turn_id,
                &steer.command_id,
                SteerResult::Rejected {
                    reason: "Stop reached the turn before the steer was sent".into(),
                },
            );
        }
    }

    pub(super) fn settle_interrupted_steer(
        &self,
        state: &mut State,
        session_id: &str,
        turn_id: &str,
    ) {
        let Some(steer) = state
            .sessions
            .get(session_id)
            .and_then(|session| pending(&session.summary, turn_id))
            .cloned()
        else {
            return;
        };
        let result = if state
            .live(session_id)
            .and_then(|live| live.steer_permit.as_ref())
            .is_some_and(SteerPermit::revoke_before_submit)
        {
            SteerResult::Rejected {
                reason: "The turn ended before the steer was sent".into(),
            }
        } else {
            SteerResult::Uncertain {
                reason: "The turn ended before the provider acknowledged the steer".into(),
            }
        };
        self.settle_steer(state, session_id, turn_id, &steer.command_id, result);
    }

    /// A provider started a submitted message after completing the old prompt.
    /// Commit both sides together. There is no idle interval, Send or queue dispatch.
    pub(super) fn advance_steer(
        &self,
        session_id: &str,
        turn_id: &str,
        generation: RuntimeGeneration,
        command_id: &str,
        previous_usage: Option<TurnUsage>,
    ) -> Option<String> {
        let mut state = self.0.lock_state().ok()?;
        if state.closing || Self::storage_failed(&state) {
            return None;
        }
        let runtime = state.runtime(session_id)?;
        if runtime.generation != generation || runtime.turn.as_ref()?.id != turn_id {
            return None;
        }
        let session = state.sessions.get(session_id)?;
        let mut previous = session.detail.turns.last()?.clone();
        let chain_start = session.steer_chain_start.unwrap_or(previous.position);
        if previous.id != turn_id
            || !previous.status.is_active()
            || pending(&session.summary, turn_id)?.command_id != command_id
        {
            return None;
        }
        // A successful result proves delivery even without text or a tool.
        if !self.confirm_delivery(&mut state, session_id, turn_id) {
            return None;
        }
        let session = state.sessions.get(session_id)?;
        let (Ok(position), Ok(first_item)) = (
            u32::try_from(session.next_turn),
            u32::try_from(session.next_item),
        ) else {
            self.fail_storage_read(&mut state, "History position limit reached");
            return None;
        };
        let mut summary = session.summary.clone();
        let mut notice = match settle_item(
            &state.store.as_ref()?.connection,
            &mut summary,
            SteerResult::StartedNextTurn { previous_usage },
        ) {
            Ok(settled) => settled.item,
            Err(error) => {
                self.fail_storage_read(&mut state, &error);
                return None;
            }
        };
        let timestamp = now();
        let next_id = id();
        let next = Turn {
            native_boundary: None,
            id: next_id.clone(),
            position,
            started_at_ms: timestamp,
            origin: TurnOrigin::User,
            background_task_id: None,
            delegated_task_ids: None,
            automatic_restart_chain: None,
            limit_continuation: None,
            progress: None,
            changes: Some(super::turn_changes::unavailable(
                TurnChangesUnavailableReason::MissingBaseline,
            )),
            // A Stop racing the acknowledgement still owns this control channel.
            ..previous.clone()
        };
        previous.native_boundary = state.runtime_turn(session_id)?.native_boundary.clone();
        if previous.native_boundary.is_some() {
            summary.earlier_fork_point = Some(previous.id.clone().into());
        }
        previous.status = TurnStatus::Completed;
        previous.settled_at_ms = Some(timestamp);
        if let Some(usage) = previous_usage {
            previous.progress.get_or_insert_with(Default::default).usage = Some(usage);
        }
        // The next prompt is already running. A fresh Git snapshot would
        // incorrectly attribute changes across the boundary.
        previous.changes = super::turn_changes::lost_boundary(previous.changes);
        let steer = summary.latest_steer.as_ref()?;
        let message = Item {
            id: id(),
            position: first_item,
            session_id: session_id.into(),
            turn_id: next_id.clone(),
            created_at_ms: timestamp,
            kind: ItemKind::UserMessage,
            text: steer.text.clone(),
            attachments: notice.attachments.take(),
            skills: notice.skills.take(),
            sender_session_id: notice.sender_session_id.take(),
            ..notice.clone()
        };
        summary.latest_turn_started_at_ms = Some(timestamp);
        summary.last_activity_at_ms = timestamp;
        summary.pending_requests = 0;
        summary.pending_questions = 0;
        summary.steerable_turn_id =
            (next.status == TurnStatus::Working).then(|| next_id.as_str().into());
        let mut changes = vec![
            EntityUpdate::ItemChanged {
                session_id: session_id.into(),
                item: notice,
            },
            EntityUpdate::TurnChanged {
                session_id: session_id.into(),
                turn: previous,
            },
        ];
        super::compaction::stop_inline(session, turn_id, &mut changes);
        super::close_requests(session, turn_id, RequestStatus::Expired, &mut changes);
        let settled = super::subagents::settle_children(session, turn_id, &mut changes);
        changes.extend([
            EntityUpdate::TurnChanged {
                session_id: session_id.into(),
                turn: next.clone(),
            },
            EntityUpdate::ItemChanged {
                session_id: session_id.into(),
                item: message,
            },
            EntityUpdate::SessionChanged { session: summary },
        ]);
        if !self.transition(&mut state, changes, None, true) {
            return None;
        }
        super::subagents::forget_settled(&mut state, session_id, &settled);
        super::revoke(&mut state, session_id);
        state.update_live(session_id, |live| live.steer_permit = None);
        state.sessions.get_mut(session_id)?.steer_chain_start = Some(chain_start);
        state.turn_changes.advance_steer(turn_id, &next_id);
        let runtime = state.runtime_mut(session_id)?;
        let active = runtime.turn.as_mut()?;
        active.id = next_id.clone();
        active.final_usage = None;
        active.native_boundary = None;
        active.confirmed_work = true;
        if let Some(attachment) = runtime.attachment.as_mut() {
            attachment.last_verified_turn = Some(next);
        }
        state.bind_agent_progress(session_id);
        self.push_deliveries(&mut state, session_id);
        Some(next_id)
    }

    pub(super) fn settle_steer(
        &self,
        state: &mut State,
        session_id: &str,
        turn_id: &str,
        command_id: &str,
        result: SteerResult,
    ) {
        let Some(session) = state.sessions.get(session_id) else {
            return;
        };
        let Some(steer) = session
            .summary
            .latest_steer
            .as_ref()
            .filter(|steer| steer.turn_id == turn_id && steer.command_id == command_id)
        else {
            return;
        };
        // Codex can consume a recorded note on a later model step. Only a
        // still-owned result in the same working Turn may take a late receipt.
        let late = steer.status == SteerStatus::Uncertain
            && matches!(result, SteerResult::Applied)
            && session.summary.latest_turn_status == TurnStatus::Working
            && state
                .runtime_turn(session_id)
                .is_some_and(|turn| turn.id == turn_id)
            && session.summary.queue.entries.iter().any(|entry| {
                Some(&entry.id) == steer.queue_message_id.as_ref()
                    && entry.delegated_task_ids.is_some()
                    && entry.delivery_turn_id.is_none()
                    && entry.possible_repeat == Some(true)
            });
        if steer.status != SteerStatus::Submitting && !late {
            return;
        }
        let mut summary = session.summary.clone();
        let settled = state
            .store
            .as_ref()
            .ok_or("History is unavailable".into())
            .and_then(|store| settle_item(&store.connection, &mut summary, result))
            .and_then(|settled| {
                // An applied push delivers its entry's tasks in the commit
                // that takes the entry out of the queue.
                let tasks = match &settled.delivered {
                    Some((entry_id, task_ids)) => {
                        super::delegated_tasks::pushed(state, entry_id, task_ids)?
                    }
                    None => vec![],
                };
                Ok((settled, tasks))
            });
        let (settled, tasks) = match settled {
            Ok(settled) => settled,
            Err(error) => {
                self.fail_storage_read(state, &error);
                return;
            }
        };
        let status = summary.latest_steer.as_ref().map(|steer| steer.status);
        // A Turn whose provider refused a push, or never confirmed one, is
        // offered no other: a provider that does not answer would otherwise
        // be pushed the same entry again and again.
        let unconfirmed_push = settled.pushed
            && matches!(status, Some(SteerStatus::Rejected | SteerStatus::Uncertain));

        let records = super::history_store::AgentRecords {
            request: None,
            tasks,
        };
        if self.transition_recording(
            state,
            vec![
                EntityUpdate::ItemChanged {
                    session_id: session_id.into(),
                    item: settled.item,
                },
                EntityUpdate::SessionChanged { session: summary },
            ],
            None,
            true,
            Some(&records),
        ) {
            state.update_live(session_id, |live| {
                live.steer_permit = None;
                // What it was pushed waits for a Turn of its own.
                if unconfirmed_push {
                    live.refused_push_turn = Some(turn_id.to_string());
                } else if late {
                    live.refused_push_turn = None;
                }
            });
        }
    }
}

fn notice_label(status: SteerStatus) -> &'static str {
    match status {
        SteerStatus::Submitting => "Steering submitted",
        SteerStatus::Rejected => "Steering was refused",
        SteerStatus::Uncertain => "Steering delivery is uncertain",
        SteerStatus::Applied => "Steering applied",
    }
}

fn notice_text(steer: &SteerReceipt) -> String {
    format!("{}\n\n{}", notice_label(steer.status), steer.text)
}

const CONTINUED_NOTICE: &str = "Steering continued in the next turn.";

/// The status a steer's notice records: the outcome of a steer that the
/// Session's latest steer no longer names (`notice_text` in reverse).
pub(super) fn notice_status(text: &str) -> Option<SteerStatus> {
    if text == CONTINUED_NOTICE {
        return Some(SteerStatus::Applied);
    }
    [
        SteerStatus::Submitting,
        SteerStatus::Rejected,
        SteerStatus::Uncertain,
        SteerStatus::Applied,
    ]
    .into_iter()
    .find(|status| {
        text.strip_prefix(notice_label(*status))
            .is_some_and(|rest| rest.starts_with("\n\n"))
    })
}

/// A steer's notice as its outcome records it.
pub(super) struct SettledSteer {
    pub item: Item,
    /// Whether the engine pushed it: a delivery or a child's Request notice.
    pub pushed: bool,
    /// The entry an applied push delivered and the tasks it carried.
    pub delivered: Option<(String, Vec<String>)>,
}

/// Record a steer's outcome on the Session and its notice. A steered
/// queued message leaves the queue unless refused. A pushed delivery
/// (GEN-69, D-79) keeps its notice as it is shown: applied, its entry
/// leaves the queue delivered; refused, it stays for the delivery Turn;
/// uncertain, it stays too, marked as a possible repeat, since the agent
/// would otherwise never be sure to have its results. A pushed Request
/// notice leaves the queue only when applied; kept, it starts its own
/// Turn later if the Request is still open then, unmarked, since asking
/// an open question again does no harm.
pub(super) fn settle_item(
    connection: &rusqlite::Connection,
    summary: &mut SessionSummary,
    result: SteerResult,
) -> Result<SettledSteer, String> {
    let steer = summary
        .latest_steer
        .as_mut()
        .ok_or("Steering is no longer pending")?;
    let mut item = history_canonical::item(connection, &steer.item_id)?;
    if item.turn_id != steer.turn_id
        || item.session_id != summary.id
        || item.kind != ItemKind::Notice
    {
        return Err("Steering history item identity differs".into());
    }
    let continued = matches!(result, SteerResult::StartedNextTurn { .. });
    (steer.status, steer.reason) = match result {
        SteerResult::Applied | SteerResult::StartedNextTurn { .. } => (SteerStatus::Applied, None),
        SteerResult::Rejected { reason } => (SteerStatus::Rejected, Some(reason)),
        SteerResult::Uncertain { reason } => (SteerStatus::Uncertain, Some(reason)),
    };
    if item.child_request.is_some() {
        let entry = steer.queue_message_id.as_ref().and_then(|id| {
            summary
                .queue
                .entries
                .iter()
                .position(|entry| &entry.id == id)
        });
        // An entry already gone was answered or withdrawn meanwhile.
        if let (SteerStatus::Applied, Some(index)) = (steer.status, entry) {
            summary.queue.entries.remove(index);
        }
        return Ok(SettledSteer {
            item,
            pushed: true,
            delivered: None,
        });
    }
    let pushed = item.delegated_task_ids.is_some();
    let mut delivered = None;
    if pushed {
        let entry = steer.queue_message_id.as_ref().and_then(|id| {
            summary
                .queue
                .entries
                .iter()
                .position(|entry| &entry.id == id)
        });
        match (steer.status, entry) {
            (SteerStatus::Applied, Some(index)) => {
                let entry = summary.queue.entries.remove(index);
                delivered = Some((entry.id, entry.delegated_task_ids.unwrap_or_default()));
            }
            (SteerStatus::Uncertain, Some(index)) => {
                summary.queue.entries[index].possible_repeat = Some(true);
            }
            _ => {}
        }
        return Ok(SettledSteer {
            item,
            pushed,
            delivered,
        });
    }
    if steer.status != SteerStatus::Rejected
        && let Some(id) = &steer.queue_message_id
    {
        // A possibly delivered message is recoverable in history but cannot be
        // replayed by the ordinary Resume action.
        if let Some(index) = summary
            .queue
            .entries
            .iter()
            .position(|entry| &entry.id == id)
        {
            item.attachments = summary.queue.entries.remove(index).attachments;
        }
    }
    // Item positions are immutable. Keep the admission slot as a receipt
    // without duplicating a late message in search or the conversation.
    item.text = if continued {
        CONTINUED_NOTICE.into()
    } else {
        notice_text(steer)
    };
    Ok(SettledSteer {
        item,
        pushed,
        delivered,
    })
}

pub(super) fn recover_steer(
    connection: &rusqlite::Connection,
    summary: &mut SessionSummary,
) -> Result<Option<EntityUpdate>, String> {
    summary.steerable_turn_id = None;
    summary.steering_unavailable = None;
    if summary
        .latest_steer
        .as_ref()
        .is_none_or(|steer| steer.status != SteerStatus::Submitting)
    {
        return Ok(None);
    }
    let settled = settle_item(
        connection,
        summary,
        SteerResult::Uncertain {
            reason: "The application stopped before steer delivery was confirmed".into(),
        },
    )?;
    Ok(Some(EntityUpdate::ItemChanged {
        session_id: summary.id.clone(),
        item: settled.item,
    }))
}
