use super::local_errors::{ErrorProvider, LocalError};
use super::session_preview;
use super::session_state::SessionState;
use super::{
    Engine, EngineUpdate, State, close_requests, has_proposed_response, id, now, question, revoke,
};
use bytebite_code_contracts::{
    ApprovalRequest, CompactionState, ContentField, EntityUpdate, HistoryItem, Item, ItemKind,
    QuestionRequest, RequestStatus, SessionSummary, Turn, TurnContextUsage, TurnOrigin,
    TurnProgress, TurnStatus, TurnTasks, TurnUsage, TurnUsageCoverage, WorkItem, WorkStatus,
};
use bytebite_code_provider::agent_endpoint::AGENT_TOKEN_BODY_LEN;
use bytebite_code_provider::protocol::{Outcome, ProviderEvent};
use bytebite_code_provider::{
    AGENT_TOKEN_PREFIX, RuntimeGeneration, redact_agent_credential_bytes, redact_agent_credentials,
};
use std::borrow::Cow;

pub(super) fn valid_failure_detail(detail: &str) -> bool {
    !detail.is_empty()
        && detail.len() <= bytebite_code_provider::protocol::MAX_FAILURE_DETAIL_BYTES
        && !detail.chars().any(char::is_control)
}

fn fork_failure_detail(message: &str) -> Option<String> {
    let clean = message.replace(char::is_control, " ");
    let clean = clean.trim();
    let end = clean.floor_char_boundary(bytebite_code_provider::protocol::MAX_FAILURE_DETAIL_BYTES);
    let detail = clean[..end].trim_end();
    valid_failure_detail(detail).then(|| detail.to_owned())
}

pub(super) fn valid_resolved_model(model: &str) -> bool {
    !model.trim().is_empty() && model.len() <= 256
}

/// Native reports and the agent endpoint replace only the task part of a Turn.
pub(super) fn task_update(session_id: &str, turn: &Turn, tasks: TurnTasks) -> Option<EntityUpdate> {
    if turn
        .progress
        .as_ref()
        .and_then(|progress| progress.tasks.as_ref())
        == Some(&tasks)
    {
        return None;
    }
    let mut turn = turn.clone();
    turn.progress
        .get_or_insert_with(TurnProgress::default)
        .tasks = Some(tasks);
    Some(EntityUpdate::TurnChanged {
        session_id: session_id.into(),
        turn,
    })
}

/// What a provider reported about a running Turn's use of its model.
pub(super) struct UsageReport {
    pub usage: Option<TurnUsage>,
    pub context: Option<TurnContextUsage>,
}

/// The usage a running Turn accepts. Its final figures come with its end.
pub(super) fn accepted_usage(usage: Option<TurnUsage>) -> Option<TurnUsage> {
    usage.filter(|usage| usage.coverage == TurnUsageCoverage::Partial && usage.is_valid())
}

pub(super) fn accepted_context(context: Option<TurnContextUsage>) -> Option<TurnContextUsage> {
    context.filter(|context| context.max_tokens != Some(0))
}

fn usage_update(session_id: &str, turn: &Turn, report: &UsageReport) -> Option<EntityUpdate> {
    let mut progress = turn.progress.clone().unwrap_or_default();
    progress.usage = accepted_usage(report.usage).or(progress.usage);
    progress.context = accepted_context(report.context).or(progress.context);
    if turn.progress.as_ref().map_or_else(
        || progress == TurnProgress::default(),
        |previous| progress == *previous,
    ) {
        return None;
    }
    let mut turn = turn.clone();
    turn.progress = Some(progress);
    Some(EntityUpdate::TurnChanged {
        session_id: session_id.into(),
        turn,
    })
}

impl Engine {
    #[cfg(test)]
    pub(super) fn ingest(&self, session_id: &str, turn_id: &str, event: ProviderEvent) {
        self.ingest_for_runtime(session_id, turn_id, None, event);
    }

    pub(super) fn ingest_for_runtime(
        &self,
        session_id: &str,
        turn_id: &str,
        generation: Option<RuntimeGeneration>,
        event: ProviderEvent,
    ) {
        self.ingest_runtime_event(session_id, turn_id, generation, event, true);
    }

    pub(super) fn ingest_runtime_event(
        &self,
        session_id: &str,
        turn_id: &str,
        generation: Option<RuntimeGeneration>,
        event: ProviderEvent,
        cessation_confirmed: bool,
    ) {
        self.ingest_reported(
            session_id,
            turn_id,
            generation,
            event,
            cessation_confirmed,
            &mut None,
        );
    }

    /// One event with the usage reported beside it. The two share a commit
    /// when the event is saved without changing its Turn, which takes `usage`;
    /// otherwise the caller still holds it.
    pub(super) fn ingest_reported(
        &self,
        session_id: &str,
        turn_id: &str,
        generation: Option<RuntimeGeneration>,
        event: ProviderEvent,
        cessation_confirmed: bool,
        usage: &mut Option<UsageReport>,
    ) {
        if let ProviderEvent::BackgroundTask { event } = event {
            if let Some(generation) = generation {
                self.ingest_background_task(session_id, Some(turn_id), generation, event);
            }
            return;
        }
        // The provider's list belongs to the Session's folder, not the Turn: one
        // whose folders were still read when the Turn ended is kept too.
        if let ProviderEvent::CommandsChanged { entries } = event {
            self.ingest_idle_commands(session_id, generation, entries);
            return;
        }
        if let ProviderEvent::ModelOptionsReported {
            model,
            efforts,
            default_effort,
            labels,
        } = event
        {
            let report = super::reported_model_options::Report {
                model,
                efforts,
                default_effort,
                labels,
            };
            self.ingest_model_options(session_id, generation, report);
            return;
        }
        if matches!(
            event,
            ProviderEvent::Subagent { .. } | ProviderEvent::Child { .. }
        ) {
            self.ingest_subagent(session_id, Some(turn_id), generation, event);
            return;
        }
        self.ingest_turn_event(
            session_id,
            turn_id,
            generation,
            event,
            cessation_confirmed,
            None,
            usage,
        );
    }

    /// Show the leading text and output deltas of `events` and return the rest.
    /// Such a delta changes memory alone, so the task that drives the Turn does
    /// it in place. Whatever could read or write history, or find the engine
    /// busy, is left for the caller's blocking path, in order.
    pub(super) fn ingest_live(
        &self,
        session_id: &str,
        turn_id: &str,
        generation: RuntimeGeneration,
        events: Vec<ProviderEvent>,
    ) -> Vec<ProviderEvent> {
        let Some(mut state) = self.0.try_lock_state() else {
            return events;
        };
        let mut iter = events.into_iter();
        for event in iter.by_ref() {
            if let Some(event) = self.show_delta(&mut state, session_id, turn_id, generation, event)
            {
                let mut rest = Vec::new();
                rest.push(event);
                rest.extend(iter);
                return rest;
            }
        }
        Vec::new()
    }

    /// Append to an Item that is already live in this confirmed, running Turn.
    /// Returns the event, with nothing changed, for anything else.
    fn show_delta(
        &self,
        state: &mut State,
        session_id: &str,
        turn_id: &str,
        generation: RuntimeGeneration,
        event: ProviderEvent,
    ) -> Option<ProviderEvent> {
        use super::provider_runtime::DeliveryWindow;
        let (reference, kind, field, trim) = match &event {
            ProviderEvent::Text { .. } => (None, ItemKind::AssistantMessage, ContentField::Text, 0),
            ProviderEvent::ItemDelta {
                reference,
                item_kind,
                ..
            } => (Some(reference.as_str()), *item_kind, ContentField::Text, 0),
            ProviderEvent::OutputDelta {
                reference,
                trim_start_bytes,
                ..
            } => (
                Some(reference.as_str()),
                ItemKind::CommandExecution,
                ContentField::Output,
                *trim_start_bytes,
            ),
            _ => return Some(event),
        };
        let confirmed = state.runtime(session_id).is_some_and(|runtime| {
            runtime.generation == generation
                && runtime.attachment.as_ref().is_some_and(|attachment| {
                    matches!(attachment.delivery_window, DeliveryWindow::Open)
                })
                && runtime
                    .turn
                    .as_ref()
                    .is_some_and(|turn| turn.id == turn_id && turn.started && turn.confirmed_work)
        });
        if !confirmed || state.closing || Self::storage_failed(state) {
            return Some(event);
        }
        let Some(session) = state.sessions.get(session_id) else {
            return Some(event);
        };
        let active = session
            .turns
            .get(turn_id)
            .and_then(|index| session.detail.turns.get(*index))
            .is_some_and(|turn| turn.status.is_active());
        // A delivery this Turn took in still waits for its proof.
        let unproven = session
            .summary
            .queue
            .entries
            .first()
            .is_some_and(|entry| entry.delivery_turn_id.as_deref() == Some(turn_id));
        if !active
            || unproven
            || existing_item(session, turn_id, reference).is_none_or(|item| item.completed)
        {
            return Some(event);
        }
        let quiet = session
            .turns
            .get(turn_id)
            .and_then(|index| session.detail.turns.get(*index))
            .is_some_and(super::compaction::quiet);
        let (reference, text) = match event {
            ProviderEvent::Text { text } => (None, text),
            ProviderEvent::ItemDelta {
                reference, text, ..
            } => (Some(reference), text),
            ProviderEvent::OutputDelta {
                reference, text, ..
            } => (Some(reference), text),
            _ => unreachable!("variant checked above"),
        };
        let mut changes = vec![];
        match append(
            session,
            turn_id,
            (reference.as_deref(), None),
            kind,
            text,
            (field, trim, Rewrite::Defer),
            &mut changes,
        ) {
            Ok(AppendOutcome::Live) => {
                if !changes.is_empty() {
                    self.show_live(state, session_id, changes, quiet);
                }
                None
            }
            Ok(AppendOutcome::New) => {
                unreachable!("show_delta requires an existing live Item")
            }
            Ok(AppendOutcome::Rewritten(fragment)) => {
                Some(rebuild_delta(reference, kind, field, trim, fragment))
            }
            Err(AppendError { fragment, .. }) => {
                Some(rebuild_delta(reference, kind, field, trim, fragment))
            }
        }
    }

    /// Publish changes that memory alone holds, with the Session's preview line
    /// when they moved it.
    fn show_live(
        &self,
        state: &mut State,
        session_id: &str,
        changes: Vec<EntityUpdate>,
        quiet: bool,
    ) {
        let (previous, activity) = {
            let Some(session) = state.sessions.get(session_id) else {
                return;
            };
            let reply = |item: &Item| {
                item.kind == ItemKind::AssistantMessage
                    && !item.completed
                    && item.child_item_id.is_none()
            };
            let may_change = session.summary.pending_requests == 0
                && changes.iter().any(|change| match change {
                    EntityUpdate::ItemChanged { item, .. } => reply(item),
                    // Appending beyond a saturated preview cannot change it.
                    EntityUpdate::ContentAppended {
                        item_id,
                        field: ContentField::Text,
                        ..
                    } => session
                        .items
                        .get(item_id)
                        .and_then(|index| session.detail.items.get(*index))
                        .is_some_and(|item| {
                            reply(item)
                                && item.text.len() < session_preview::PREFIX_BYTES
                                && !session_preview::saturated(&item.text)
                        }),
                    _ => false,
                });
            (
                may_change.then(|| session.visible_preview()),
                live_activity(session, quiet),
            )
        };
        if !changes.is_empty() && !self.transition(state, changes, None, false) {
            return;
        }
        if previous.is_none() && activity.is_none() {
            return;
        }
        let Some(session) = state.sessions.get_mut(session_id) else {
            return;
        };
        if let Some(at) = activity {
            session.summary.last_activity_at_ms = at;
        }
        let preview = session.visible_preview();
        if activity.is_some() || previous.is_some_and(|previous| previous != preview) {
            self.publish_projection(
                state,
                EngineUpdate::SessionPreviewChanged {
                    session_id: session_id.into(),
                    preview,
                    last_activity_at_ms: activity,
                },
            );
        }
    }

    /// One event of a Turn. With `child`, the event is a subagent's own work, already renamed
    /// (see `subagents`): it reaches the child's Turn even after that Turn settled, and what it
    /// creates carries the child's Item id.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn ingest_turn_event(
        &self,
        session_id: &str,
        turn_id: &str,
        generation: Option<RuntimeGeneration>,
        event: ProviderEvent,
        cessation_confirmed: bool,
        child: Option<&str>,
        reported: &mut Option<UsageReport>,
    ) {
        let Ok(mut state) = self.0.lock_state() else {
            return;
        };
        if state.closing
            || Self::storage_failed(&state)
            || generation.is_some_and(|generation| {
                state.runtime(session_id).is_none_or(|runtime| {
                    runtime.generation != generation
                        || (child.is_none()
                            && runtime.turn.as_ref().is_none_or(|turn| turn.id != turn_id))
                })
            })
        {
            return;
        }
        if let ProviderEvent::AuthenticationFailed { message } = &event {
            if child.is_none()
                && let Some(runtime) = state.runtime(session_id)
                && runtime.turn.as_ref().is_some_and(|turn| turn.id == turn_id)
            {
                let instance = runtime.provider_instance.clone();
                let checked = runtime.check_generation;
                self.reject_prompt_authentication(&mut state, &instance, checked, message);
            }
            return;
        }
        use super::provider_runtime::DeliveryWindow;
        if child.is_none()
            && let Some(attachment) = state
                .runtime_mut(session_id)
                .and_then(|runtime| runtime.attachment.as_mut())
        {
            let window = &mut attachment.delivery_window;
            match &event {
                ProviderEvent::AwaitingPrompt => *window = DeliveryWindow::AwaitingPrompt,
                ProviderEvent::PossibleWake => {
                    *window = DeliveryWindow::PossibleWake { work: false }
                }
                ProviderEvent::ModelResolved { model }
                    if valid_resolved_model(model)
                        && matches!(
                            window,
                            DeliveryWindow::AwaitingPrompt | DeliveryWindow::PossibleWake { .. }
                        ) =>
                {
                    let work = matches!(window, DeliveryWindow::PossibleWake { work: true });
                    *window = DeliveryWindow::Open;
                    if work && !self.confirm_delivery(&mut state, session_id, turn_id) {
                        return;
                    }
                }
                _ => {}
            }
        }
        match &event {
            ProviderEvent::LeadingContinuation { observed_at } => {
                self.note_leading_continuation(&mut state, session_id, turn_id, *observed_at);
                return;
            }
            ProviderEvent::AwaitingPrompt | ProviderEvent::PossibleWake => return,
            ProviderEvent::PromptWithheld => {
                let summary = state
                    .sessions
                    .get(session_id)
                    .map(|session| &session.summary);
                if child.is_none()
                    && let Some(summary) = summary
                    && summary.provider_conversation_reference.is_none()
                    && summary.continuation_unavailable_reason.as_deref()
                        == Some(super::continuation::NOT_CONFIRMED)
                {
                    let session = SessionSummary {
                        prompt_unsent: true,
                        continuation_unavailable_reason: None,
                        ..summary.clone()
                    };
                    self.transition(
                        &mut state,
                        vec![EntityUpdate::SessionChanged { session }],
                        None,
                        true,
                    );
                }
                return;
            }
            _ => {}
        }
        // Setup, conversation binding, readiness and failures alone never
        // prove the provider processed this input.
        if child.is_none()
            && match &event {
                ProviderEvent::Text { text }
                | ProviderEvent::TextCompleted { text }
                | ProviderEvent::ItemDelta { text, .. } => !text.is_empty(),
                // A complete snapshot may be the only output, with no earlier deltas.
                ProviderEvent::ItemUpdated {
                    item_kind: ItemKind::AssistantMessage | ItemKind::Reasoning | ItemKind::Plan,
                    text,
                    work: None,
                    ..
                } => !text.trim().is_empty(),
                ProviderEvent::Approval { .. }
                | ProviderEvent::Question { .. }
                | ProviderEvent::ItemUpdated { work: Some(_), .. }
                | ProviderEvent::Terminal {
                    outcome: Outcome::Completed,
                } => true,
                _ => false,
            }
            && !self.confirm_delivery(&mut state, session_id, turn_id)
        {
            return;
        }
        if !matches!(event, ProviderEvent::VersionDetected { .. })
            && let Some(turn) = state.runtime_turn_mut(session_id)
            && turn.id == turn_id
            && !turn.started
        {
            turn.started = true;
            // Some first events publish nothing, so wake the update here.
            super::wake_launch_waiters(&self.0);
        }
        match &event {
            ProviderEvent::SteeringReady | ProviderEvent::SteeringUnavailable => {
                let ready = matches!(event, ProviderEvent::SteeringReady);
                // Nothing steers into a compaction (GEN-73).
                if let Some(session) = state.sessions.get(session_id)
                    && session.summary.latest_turn_status == TurnStatus::Working
                    && session.summary.latest_turn_compaction.is_none()
                    && state
                        .runtime_turn(session_id)
                        .is_some_and(|turn| turn.id == turn_id)
                    && session.summary.steerable_turn_id.is_none()
                    && session.summary.steering_unavailable.is_none()
                {
                    let mut summary = session.summary.clone();
                    if ready {
                        summary.steerable_turn_id = Some(turn_id.into());
                    } else {
                        summary.steering_unavailable = Some(true);
                    }
                    self.publish(
                        &mut state,
                        EntityUpdate::SessionChanged { session: summary },
                    );
                    // A result queued before the Turn took steering goes now.
                    if ready {
                        self.push_deliveries(&mut state, session_id);
                    }
                }
                return;
            }
            ProviderEvent::SteerResult { command_id, result } => {
                self.settle_steer(&mut state, session_id, turn_id, command_id, result.clone());
                // Another result may wait for its turn to be pushed.
                self.push_deliveries(&mut state, session_id);
                return;
            }
            ProviderEvent::UsageLimitsUpdated { plan, windows } => {
                if let Some(instance) = state
                    .sessions
                    .get(session_id)
                    .map(|session| session.summary.provider_instance.clone())
                {
                    self.apply_usage_update(&mut state, &instance, plan.clone(), windows.clone());
                }
                return;
            }
            ProviderEvent::Terminal { .. } => {
                self.settle_interrupted_steer(&mut state, session_id, turn_id);
                if Self::storage_failed(&state) {
                    return;
                }
            }
            _ => {}
        }
        let Some(session) = state.sessions.get(session_id) else {
            return;
        };
        // Live state holds only the latest Turn. A background child's own Items still reach
        // the earlier Turn that launched it (D-64) without rebuilding that Turn from history:
        // the engine recorded the child under it, and an Item event never reads the Turn.
        let turn = session
            .turns
            .get(turn_id)
            .and_then(|index| session.detail.turns.get(*index));
        let child_item_event = child.is_some()
            && matches!(
                &event,
                ProviderEvent::ItemDelta { .. }
                    | ProviderEvent::OutputDelta { .. }
                    | ProviderEvent::ItemUpdated { .. }
            );
        match turn {
            Some(turn) if child.is_some() || turn.status.is_active() => {}
            None if child_item_event => {}
            _ => return,
        }
        if let ProviderEvent::NativeBoundary { reference } = &event {
            if child.is_none()
                && let Some(turn) = state.runtime_turn_mut(session_id)
                && turn.id == turn_id
            {
                turn.native_boundary =
                    (!reference.is_empty() && reference.len() <= 256).then(|| reference.clone());
            }
            return;
        }
        if let ProviderEvent::UsageFinalized { usage } = &event {
            if usage.is_valid()
                && let Some(turn) = state.runtime_turn_mut(session_id)
                && turn.id == turn_id
            {
                turn.final_usage = Some(*usage);
            }
            return;
        }
        if let ProviderEvent::VersionDetected { version } = &event {
            // A Turn's provider was bound at acceptance. A later draft inspection
            // belongs to a newer generation and must not be overwritten by it.
            let observed = state
                .runtime(session_id)
                .filter(|runtime| runtime.turn.as_ref().is_some_and(|turn| turn.id == turn_id))
                .map(|runtime| (runtime.provider_instance.clone(), runtime.check_generation));
            if let Some((instance, generation)) = observed {
                self.observe_provider_version(&mut state, &instance, generation, version);
            }
            return;
        }
        let item_reference = match &event {
            ProviderEvent::Text { .. } | ProviderEvent::TextCompleted { .. } => Some(None),
            ProviderEvent::ItemDelta { reference, .. }
            | ProviderEvent::OutputDelta { reference, .. }
            | ProviderEvent::ItemUpdated { reference, .. }
            | ProviderEvent::InlineCompaction { reference, .. } => Some(Some(reference.as_str())),
            ProviderEvent::Approval { item_reference, .. } => Some(Some(item_reference.as_str())),
            _ => None,
        };
        let saved_item = if let Some(reference) = item_reference
            && existing_item(session, turn_id, reference).is_none()
        {
            match state
                .store
                .as_ref()
                .ok_or("History is unavailable".to_string())
                .and_then(|store| {
                    store
                        .item_by_reference(session_id, turn_id, reference)
                        .map_err(|error| error.message)
                }) {
                Ok(item) => item,
                // A child's work is the child's, not the engine's: a failed read loses that
                // one event and leaves every Session running (Gemini round 2, 2.2).
                Err(_) if child.is_some() => return,
                Err(error) => {
                    self.fail_storage_read(&mut state, &error);
                    return;
                }
            }
        } else {
            None
        };
        let request_reference = match &event {
            ProviderEvent::Approval { reference, .. }
            | ProviderEvent::Question { reference, .. } => Some(reference.as_str()),
            _ => None,
        };
        let duplicate_request = if let Some(reference) = request_reference {
            if session
                .request_references
                .contains_key(&(turn_id.into(), reference.into()))
            {
                true
            } else {
                match state
                    .store
                    .as_ref()
                    .ok_or("History is unavailable".to_string())
                    .and_then(|store| {
                        store
                            .has_request_reference(session_id, turn_id, reference)
                            .map_err(|error| error.message)
                    }) {
                    Ok(exists) => exists,
                    Err(error) => {
                        self.fail_storage_read(&mut state, &error);
                        return;
                    }
                }
            }
        } else {
            false
        };
        let mut changes = vec![];
        let mut durable = true;
        let mut summary = Cow::Borrowed(&session.summary);
        let mut revoke_request = None;
        let mut settled_children = Vec::new();
        let terminal = matches!(&event, ProviderEvent::Terminal { .. });
        let settlement = match &event {
            ProviderEvent::RequestResolved { .. } => Some(RequestStatus::Resolved),
            ProviderEvent::RequestExpired { .. } => Some(RequestStatus::Expired),
            ProviderEvent::RequestCancelled { .. } => Some(RequestStatus::Cancelled),
            _ => None,
        };
        let verified_prompt = matches!(&event, ProviderEvent::ModelResolved { .. })
            && turn.is_some_and(|turn| {
                // A retried child result still sent a real prompt even though
                // its opening is a provider notice rather than a user message.
                turn.origin == TurnOrigin::User || turn.limit_continuation.is_some()
            });
        // An automatic compaction that has not failed leaves the shell as it was (GEN-73).
        let mut quiet = turn.is_some_and(super::compaction::quiet);
        match event {
            ProviderEvent::VersionDetected { .. }
            | ProviderEvent::AuthenticationFailed { .. }
            | ProviderEvent::UsageFinalized { .. }
            | ProviderEvent::SteeringReady
            | ProviderEvent::SteeringUnavailable
            // Handled before this match; nothing more to record.
            | ProviderEvent::SteerResult { .. }
            | ProviderEvent::UsageLimitsUpdated { .. } => return,
            ProviderEvent::BackgroundTask { .. }
            | ProviderEvent::CommandsChanged { .. }
            | ProviderEvent::ModelOptionsReported { .. }
            | ProviderEvent::Subagent { .. }
            | ProviderEvent::Child { .. } => unreachable!("handled before Turn ingestion"),
            ProviderEvent::Compacted {
                tokens_before,
                tokens_after,
            } => {
                let Some(item) = turn
                    .filter(|turn| turn.compaction.is_some())
                    .and_then(|turn| super::compaction::notice(session, &turn.id))
                    .and_then(|item| {
                        super::compaction::confirmed(item, tokens_before, tokens_after)
                    })
                else {
                    return;
                };
                changes.push(EntityUpdate::ItemChanged {
                    session_id: session_id.into(),
                    item,
                });
            }
            ProviderEvent::InlineCompaction { reference, state: reported } => {
                let old = match referenced_item(
                    session,
                    turn_id,
                    Some(&reference),
                    saved_item.as_ref(),
                    false,
                ) {
                    Ok(item) => item,
                    Err(error) => {
                        self.fail_storage_read(&mut state, &error);
                        return;
                    }
                };
                let item = match (old, reported) {
                    // A settled compaction stays as it ended, and a repeated start is no news.
                    (Some(item), _) if item.completed || item.inline_compaction == Some(reported) => {
                        return;
                    }
                    (Some(item), _) => item,
                    (None, CompactionState::Running | CompactionState::Completed) => {
                        match new_item(session, turn_id, ItemKind::Notice, Some(reference)) {
                            Ok(item) => item,
                            Err(error) => {
                                self.fail_storage(&mut state, &error);
                                return;
                            }
                        }
                    }
                    // One that was never shown has nothing to settle.
                    (None, CompactionState::Failed | CompactionState::Stopped) => return,
                };
                changes.push(EntityUpdate::ItemChanged {
                    session_id: session_id.into(),
                    item: super::compaction::inline(item, reported),
                });
            }
            ProviderEvent::TasksUpdated { tasks } => {
                let Some(turn) = turn else { return };
                if !tasks.is_valid() {
                    return;
                }
                let Some(change) = task_update(session_id, turn, tasks) else { return };
                changes.push(change);
            }
            ProviderEvent::UsageUpdated { usage, context } => {
                let Some(turn) = turn else { return };
                let Some(change) = usage_update(session_id, turn, &UsageReport { usage, context })
                else {
                    return;
                };
                changes.push(change);
            }
            ProviderEvent::ModelResolved { model } => {
                let Some(turn) = turn else { return };
                if !valid_resolved_model(&model) || turn.resolved_model.is_some() {
                    return;
                }
                let mut turn = turn.clone();
                turn.resolved_model = Some(model);
                changes.push(EntityUpdate::TurnChanged {
                    session_id: session_id.into(),
                    turn,
                });
            }
            ProviderEvent::NativeBoundary { .. } => unreachable!(),
            ProviderEvent::ConversationConfirmed { reference } => {
                if reference.is_empty() {
                    return;
                }
                if let Some(existing) = session.summary.provider_conversation_reference.as_ref().or_else(||session.summary.external_origin.as_ref().map(|origin|&origin.conversation_id)) {
                    if existing != &reference {
                        // Never replace a conversation with another provider handle.
                        if let Some(runtime) = state.runtime_mut(session_id) {
                            runtime.request_close();
                        }
                        drop(state);
                        self.ingest_runtime_event(
                            session_id,
                            turn_id,
                            generation,
                            ProviderEvent::Terminal {
                                outcome: Outcome::Failed {
                                    message: "Provider confirmed a different conversation".into(),
                                    detail: None,
                                    limit: None,
                                },
                            },
                            false,
                        );
                        return;
                    }
                    if session.summary.provider_conversation_reference.is_some() { return; }
                }
                let mut summary = summary.into_owned();
                summary.external_origin=None;
                summary.provider_conversation_reference = Some(reference);
                if state.providers.is_removed(&summary.provider_instance) {
                    // Confirmed while its provider is out of the app: restoring it is
                    // now the only thing this Session needs.
                    summary.continuation_unavailable_reason =
                        Some(bytebite_code_contracts::PROVIDER_REMOVED_REASON.into());
                } else if !state.providers.is_retired(&summary.provider_instance) {
                    summary.continuation_unavailable_reason = None;
                }
                summary.last_activity_at_ms = now();
                self.transition(
                    &mut state,
                    vec![EntityUpdate::SessionChanged { session: summary }],
                    None,
                    true,
                );
                return;
            }
            ProviderEvent::Text { text } => match append(
                session,
                turn_id,
                (None, saved_item.as_ref()),
                ItemKind::AssistantMessage,
                text,
                (ContentField::Text, 0, Rewrite::Now),
                &mut changes,
            ) {
                Ok(AppendOutcome::Live) => durable = false,
                Ok(AppendOutcome::New | AppendOutcome::Rewritten(_)) => durable = true,
                Err(AppendError { message, .. }) => {
                    self.fail_storage(&mut state, &message);
                    return;
                }
            },
            ProviderEvent::ItemDelta {
                reference,
                item_kind,
                text,
            } => match append(
                session,
                turn_id,
                (Some(&reference), saved_item.as_ref()),
                item_kind,
                text,
                (ContentField::Text, 0, Rewrite::Now),
                &mut changes,
            ) {
                Ok(AppendOutcome::Live) => durable = false,
                Ok(AppendOutcome::New | AppendOutcome::Rewritten(_)) => durable = true,
                Err(AppendError { message, .. }) => {
                    self.fail_storage(&mut state, &message);
                    return;
                }
            },
            ProviderEvent::OutputDelta {
                reference,
                text,
                trim_start_bytes,
            } => match append(
                session,
                turn_id,
                (Some(&reference), saved_item.as_ref()),
                ItemKind::CommandExecution,
                text,
                (ContentField::Output, trim_start_bytes, Rewrite::Now),
                &mut changes,
            ) {
                Ok(AppendOutcome::Live) => durable = false,
                Ok(AppendOutcome::New | AppendOutcome::Rewritten(_)) => durable = true,
                Err(AppendError { message, .. }) => {
                    self.fail_storage(&mut state, &message);
                    return;
                }
            },
            ProviderEvent::TextCompleted { text } => {
                let item = referenced_item(session, turn_id, None, saved_item.as_ref(), true)
                    .and_then(|item| {
                        item.map(Ok).unwrap_or_else(|| {
                            new_item(session, turn_id, ItemKind::AssistantMessage, None)
                        })
                    });
                let mut item = match item {
                    Ok(item) => item,
                    Err(error) => {
                        self.fail_storage(&mut state, &error);
                        return;
                    }
                };
                item.text = without_credentials(text);
                item.completed = true;
                changes.push(EntityUpdate::ItemChanged {
                    session_id: session_id.into(),
                    item,
                });
            }
            ProviderEvent::ItemUpdated {
                completed,
                reference,
                item_kind,
                text,
                work,
            } => {
                let old = referenced_item(
                    session,
                    turn_id,
                    Some(&reference),
                    saved_item.as_ref(),
                    false,
                );
                let old = match old {
                    Ok(item) => item,
                    Err(error) => {
                        self.fail_storage_read(&mut state, &error);
                        return;
                    }
                };
                if old.as_ref().is_some_and(|i| i.completed && !completed) {
                    return;
                }
                let mut item = match old
                    .map(Ok)
                    .unwrap_or_else(|| new_item(session, turn_id, item_kind, Some(reference)))
                {
                    Ok(item) => item,
                    Err(error) => {
                        self.fail_storage(&mut state, &error);
                        return;
                    }
                };
                item.completed |= completed;
                item.kind = item_kind;
                // Whole text replaces the live Item, and an adapter may have
                // assembled it from deltas that each held part of a credential.
                item.text = without_credentials(text);
                item.work = work.map(|mut work| {
                    let output = std::mem::take(&mut work.output);
                    work.output = if item.completed {
                        without_credentials(output)
                    } else {
                        // Later deltas trim by the adapter's count.
                        blanked_credentials(output)
                    };
                    work
                });
                let mut repeated = false;
                if !item.completed
                    && let Some(live) = existing_item(session, turn_id, item.provider_reference.as_deref())
                    && same_saved_form(live, &item)
                {
                    durable = false;
                    repeated = same_live_body(session, live, &item);
                }
                if repeated {
                    // It is still a sign of work, for the lists and for a
                    // parent that reads how long its child has been quiet.
                    self.show_live(&mut state, session_id, changes, quiet);
                    return;
                }
                changes.push(EntityUpdate::ItemChanged {
                    session_id: session_id.into(),
                    item,
                });
            }
            ProviderEvent::Approval {
                reference,
                item_reference,
                title,
                subject,
                is_command,
                reason,
                scope,
                details,
                options,
            } => {
                let Some(turn) = turn else { return };
                if turn.status != TurnStatus::Working || duplicate_request {
                    return;
                }
                let item_id = existing_item(session, turn_id, Some(&item_reference))
                    .map(|i| i.id.clone())
                    .or_else(|| saved_item.as_ref().map(|item| item.id.clone()));
                let request = ApprovalRequest {
                    question: None,
                    id: id(),
                    turn_id: turn_id.into(),
                    provider_reference: reference,
                    item_id,
                    title,
                    subject,
                    is_command,
                    reason,
                    scope,
                    details,
                    options,
                    status: RequestStatus::Pending,
                    selected_option: None,
                    response_submitted: false,
                    uncertain: false,
                    child_item_id: None,
                    child_title: None,
                };
                changes.push(EntityUpdate::RequestChanged {
                    session_id: session_id.into(),
                    request,
                });
                let summary = summary.to_mut();
                if let Err(error) = adjust_pending(summary, false, true) {
                    self.fail_storage(&mut state, error);
                    return;
                }
                if state.selected_session.as_deref() != Some(session_id) {
                    summary.unread = true;
                }
            }
            ProviderEvent::Question {
                reference,
                title,
                questions,
            } => {
                let Some(turn) = turn else { return };
                if turn.status != TurnStatus::Working || duplicate_request {
                    return;
                }
                if reference.is_empty() || !question::valid_questions(&questions) {
                    // A child's malformed Request is the child's problem, never the parent's
                    // Turn: it has no answer path and is dropped.
                    if child.is_some() {
                        return;
                    }
                    if let Some(runtime) = state.runtime_mut(session_id) {
                        runtime.request_close();
                    }
                    drop(state);
                    self.ingest_runtime_event(
                        session_id,
                        turn_id,
                        generation,
                        ProviderEvent::Terminal {
                            outcome: Outcome::Failed {
                                message: "Provider sent an invalid question Request".into(),
                                detail: None,
                                limit: None,
                            },
                        },
                    false,
                    );
                    return;
                }
                let request = ApprovalRequest {
                    id: id(),
                    turn_id: turn_id.into(),
                    provider_reference: reference,
                    item_id: session.question_anchor.clone(),
                    title,
                    subject: String::new(),
                    is_command: false,
                    reason: String::new(),
                    scope: String::new(),
                    details: String::new(),
                    options: vec![],
                    status: RequestStatus::Pending,
                    selected_option: None,
                    response_submitted: false,
                    uncertain: false,
                    question: Some(QuestionRequest {
                        questions,
                        answers: None,
                    }),
                    child_item_id: None,
                    child_title: None,
                };
                changes.push(EntityUpdate::RequestChanged {
                    session_id: session_id.into(),
                    request,
                });
                let summary = summary.to_mut();
                if let Err(error) = adjust_pending(summary, true, true) {
                    self.fail_storage(&mut state, error);
                    return;
                }
                if state.selected_session.as_deref() != Some(session_id) {
                    summary.unread = true;
                }
            }
            ProviderEvent::ResponseSubmitted { reference }
            | ProviderEvent::RequestResolved { reference }
            | ProviderEvent::RequestExpired { reference }
            | ProviderEvent::RequestCancelled { reference } => {
                let Some(mut request) = session
                    .request_references
                    .get(&(turn_id.into(), reference))
                    .and_then(|index| session.detail.requests.get(*index))
                    .cloned()
                else {
                    return;
                };
                if request.status != RequestStatus::Pending {
                    return;
                }
                if let Some(status) = settlement {
                    request.status = match status {
                        RequestStatus::Resolved if !request.response_submitted => {
                            RequestStatus::Expired
                        }
                        status => status,
                    };
                    if request.status != RequestStatus::Resolved {
                        request.uncertain = request.response_submitted;
                    }
                    if let Err(error) =
                        adjust_pending(summary.to_mut(), request.question.is_some(), false)
                    {
                        self.fail_storage(&mut state, error);
                        return;
                    }
                    revoke_request = Some(request.id.clone());
                } else if has_proposed_response(&request) {
                    request.response_submitted = true;
                } else {
                    return;
                }
                changes.push(EntityUpdate::RequestChanged {
                    session_id: session_id.into(),
                    request,
                });
            }
            ProviderEvent::LeadingContinuation { .. } | ProviderEvent::AwaitingPrompt | ProviderEvent::PromptWithheld | ProviderEvent::PossibleWake => unreachable!("handled before history ingestion"),
            ProviderEvent::Terminal { outcome } => {
                let Some(turn) = turn else { return };
                let stopped_by_user = turn.status == TurnStatus::Stopping;
                let mut turn = turn.clone();
                let mut failure = None;
                turn.status = match outcome {
                    Outcome::Completed => TurnStatus::Completed,
                    Outcome::Interrupted => TurnStatus::Interrupted,
                    Outcome::Failed { .. }
                        if stopped_by_user && summary.fork.is_some()
                            && summary.provider_conversation_reference.is_none() =>
                    {
                        TurnStatus::Interrupted
                    }
                    Outcome::Failed {
                        message,
                        detail,
                        limit,
                    } => {
                        failure = Some(message.clone());
                        self.record_local_error(LocalError::ProviderTurn(
                            ErrorProvider::from_name(&summary.provider),
                        ));
                        turn.failure_detail = detail.filter(|detail| valid_failure_detail(detail));
                        turn.limit = limit;
                        turn.error = Some(if turn.position > 0 {
                            format!("{message} This turn may exist only in ByteBite Code history.")
                        } else {
                            message
                        });
                        TurnStatus::Failed
                    }
                };
                if let Some(mut usage) = state
                    .runtime_turn(session_id)
                    .filter(|turn| turn.id == turn_id)
                    .and_then(|turn| turn.final_usage)
                {
                    if turn.status != TurnStatus::Completed {
                        usage.coverage = TurnUsageCoverage::Partial;
                    }
                    turn.progress
                        .get_or_insert_with(TurnProgress::default)
                        .usage = Some(usage);
                }
                turn.settled_at_ms = Some(now());
                if let Some(changes) = Self::turn_changes_at_terminal(&state, session_id, turn_id, cessation_confirmed) {
                    turn.changes = Some(changes);
                }
                if matches!(turn.status, TurnStatus::Interrupted | TurnStatus::Failed) {
                    keep_shown_replies(session, turn_id, &mut changes);
                }
                if turn.status == TurnStatus::Interrupted && cessation_confirmed {
                    interrupt_open_calls(session, turn_id, &mut changes);
                }
                super::compaction::stop_inline(session, turn_id, &mut changes);
                let compaction = turn.compaction.is_some().then(|| {
                    super::compaction::settle(
                        &mut turn,
                        super::compaction::notice(session, turn_id),
                        failure.as_deref(),
                    )
                });
                quiet = super::compaction::quiet(&turn);
                let summary = summary.to_mut();
                let hold = match compaction {
                    Some(super::compaction::Settled { item, hold }) => {
                        if let Some(item) = item {
                            changes.push(EntityUpdate::ItemChanged {
                                session_id: session_id.into(),
                                item,
                            });
                        }
                        hold
                    }
                    None => super::compaction::Hold::Ordinary,
                };
                match hold {
                    super::compaction::Hold::Reason(reason) => {
                        summary.queue = bytebite_code_queue::hold_waiting(&summary.queue, reason);
                    }
                    super::compaction::Hold::Ordinary if turn.status != TurnStatus::Completed => {
                        let reason = if turn.limit.is_some() {
                            super::limit_recovery::HOLD_REASON
                        } else {
                            super::provider_continuation::hold_reason(stopped_by_user)
                        };
                        summary.queue = bytebite_code_queue::hold_waiting(&summary.queue, reason);
                    }
                    super::compaction::Hold::Ordinary => {}
                }
                // Without a confirmed conversation nothing can continue it (GEN-72).
                let continuable = summary.provider_conversation_reference.is_some();
                summary.limit = turn
                    .limit
                    .filter(|_| turn.status == TurnStatus::Failed && continuable)
                    .map(|limit| {
                    Box::new(state.settled_limit(
                        session_id,
                        &turn,
                        limit,
                        stopped_by_user,
                    ))
                });
                if turn.status == TurnStatus::Completed {
                    turn.native_boundary = state.runtime_turn(session_id).filter(|t| t.id == turn_id).and_then(|t| t.native_boundary.clone());
                    if turn.native_boundary.is_some() {
                        summary.earlier_fork_point = Some(turn.id.clone().into());
                    }
                } else if turn.status == TurnStatus::Failed && summary.fork.is_some() && !continuable {
                    if let Some(message) = turn.error.take() {
                        let reason = match turn.failure_detail.take() {
                            Some(detail) if message.trim().is_empty() => detail,
                            Some(detail) => format!("{message} — {detail}"),
                            None => message,
                        };
                        turn.failure_detail = fork_failure_detail(&reason);
                    }
                    turn.error = Some("This fork could not be started.".into());
                }
                summary.latest_turn_status = turn.status;
                summary.steerable_turn_id = None;
                summary.steering_unavailable = None;
                if state.selected_session.as_deref() != Some(session_id) && !quiet {
                    summary.unread = true;
                }
                changes.push(EntityUpdate::TurnChanged {
                    session_id: session_id.into(),
                    turn,
                });
                close_requests(session, turn_id, RequestStatus::Expired, &mut changes);
                settled_children = super::subagents::settle_children(session, turn_id, &mut changes);
                summary.pending_requests = 0;
                summary.pending_questions = 0;
            }
        }
        if changes.is_empty() {
            return;
        }
        if let Some(child) = child {
            let title = state.sessions.get(session_id).and_then(|session| {
                let index = session.items.get(child)?;
                Some(
                    session
                        .detail
                        .items
                        .get(*index)?
                        .subagent
                        .as_ref()?
                        .title
                        .clone(),
                )
            });
            super::subagents::attribute_changes(&mut changes, child, title.as_deref());
        }
        if !durable {
            self.show_live(&mut state, session_id, changes, quiet);
            return;
        }
        if child.is_none()
            && !changes
                .iter()
                .any(|change| matches!(change, EntityUpdate::TurnChanged { .. }))
            && let Some(turn) = turn
            && let Some(report) = reported.take()
        {
            changes.extend(usage_update(session_id, turn, &report));
        }
        let mut summary = summary.into_owned();
        if !quiet {
            summary.last_activity_at_ms = now();
        }
        changes.push(EntityUpdate::SessionChanged { session: summary });
        if self.transition(&mut state, changes, None, true) {
            if verified_prompt
                && let Some(turn) = state
                    .sessions
                    .get(session_id)
                    .and_then(|session| session.detail.turns.last())
                    .cloned()
                && let Some(attachment) = state
                    .runtime_mut(session_id)
                    .and_then(|runtime| runtime.attachment.as_mut())
            {
                attachment.last_verified_turn = Some(turn);
            }
            if terminal {
                super::subagents::forget_settled(&mut state, session_id, &settled_children);
                revoke(&mut state, session_id);
                self.finish_turn_changes(&mut state, turn_id, cessation_confirmed);
                self.settle_runtime_turn(&mut state, session_id, turn_id);
            }
            if let Some(request_id) = revoke_request.take()
                && let Some(permit) = state
                    .update_live(session_id, |live| live.response_permits.remove(&request_id))
                    .flatten()
            {
                permit.revoke();
            }
        }
    }
}
fn adjust_pending(
    summary: &mut SessionSummary,
    question: bool,
    add: bool,
) -> Result<(), &'static str> {
    let requests = if add {
        summary.pending_requests.checked_add(1)
    } else {
        summary.pending_requests.checked_sub(1)
    }
    .ok_or("Pending Request count is invalid")?;
    let questions = if question {
        if add {
            summary.pending_questions.checked_add(1)
        } else {
            summary.pending_questions.checked_sub(1)
        }
        .ok_or("Pending question count is invalid")?
    } else {
        summary.pending_questions
    };
    if questions > requests {
        return Err("Pending question count exceeds pending Requests");
    }
    summary.pending_requests = requests;
    summary.pending_questions = questions;
    Ok(())
}
/// A Turn the provider ended by Stop or failure keeps the reply text it had
/// already shown, as T3 Code does: each still-streaming assistant message
/// settles as completed with exactly its accepted text. A completed Item that
/// arrived first is already saved and is skipped; one arriving later is ignored
/// because the Turn is no longer active. Reasoning and plans stay unsaved.
fn keep_shown_replies(session: &SessionState, turn_id: &str, changes: &mut Vec<EntityUpdate>) {
    for item in &session.detail.items {
        // A child's message is its own: a background child may still be streaming it.
        if item.turn_id == turn_id
            && !item.completed
            && item.kind == ItemKind::AssistantMessage
            && item.child_item_id.is_none()
            && item.work.is_none()
            && !item.text.is_empty()
        {
            changes.push(EntityUpdate::ItemChanged {
                session_id: session.summary.id.clone(),
                item: Item {
                    completed: true,
                    ..item.clone()
                },
            });
        }
    }
}
/// A tool call still open when its Turn is confirmed stopped was cut off by that stop.
/// `CommandExecution` is left out: Codex can keep such a command running in the background.
/// Claude's Bash is a Tool, and one it moves to the background returns its result first.
fn interrupt_open_calls(session: &SessionState, turn_id: &str, changes: &mut Vec<EntityUpdate>) {
    for item in &session.detail.items {
        if item.turn_id != turn_id
            || item.completed
            || item.child_item_id.is_some()
            || !matches!(
                item.kind,
                ItemKind::Tool | ItemKind::McpToolCall | ItemKind::WebSearch
            )
        {
            continue;
        }
        let Some(work) = item
            .work
            .as_ref()
            .filter(|work| work.status == WorkStatus::Running)
        else {
            continue;
        };
        changes.push(EntityUpdate::ItemChanged {
            session_id: session.summary.id.clone(),
            item: Item {
                completed: true,
                work: Some(WorkItem {
                    status: WorkStatus::Interrupted,
                    ..work.clone()
                }),
                ..item.clone()
            },
        });
    }
}
fn existing_item<'a>(
    session: &'a SessionState,
    turn_id: &str,
    reference: Option<&str>,
) -> Option<&'a Item> {
    session
        .item_references
        .get(&(turn_id.into(), reference.unwrap_or_default().into()))
        .and_then(|i| session.detail.items.get(*i))
}
/// Whether two versions of an unfinished Item are saved as the same row: see
/// `history_store::saved_item` for what an unfinished one leaves out.
fn same_saved_form(live: &Item, item: &Item) -> bool {
    !live.completed
        && live.kind == item.kind
        && match (&live.work, &item.work) {
            (None, None) => true,
            (Some(live), Some(work)) => {
                live.title == work.title
                    && live.status == work.status
                    && live.action == work.action
                    && live.changes.len() == work.changes.len()
                    && live
                        .changes
                        .iter()
                        .zip(&work.changes)
                        .all(|(live, change)| {
                            live.path == change.path && live.change == change.change
                        })
            }
            _ => false,
        }
}
/// Whether the parts [`same_saved_form`] ignores are unchanged too.
fn same_live_body(session: &SessionState, live: &Item, item: &Item) -> bool {
    live.text == item.text
        && match (&live.work, &item.work) {
            (Some(live_work), Some(work)) => {
                live_work.output_dropped_bytes == work.output_dropped_bytes
                    && live_work.changes == work.changes
                    && session.live_outputs.get(&live.id).map_or_else(
                        || live_work.output == work.output,
                        |tail| tail.equals_str(&work.output),
                    )
            }
            _ => true,
        }
}
fn referenced_item(
    session: &SessionState,
    turn_id: &str,
    reference: Option<&str>,
    saved: Option<&HistoryItem>,
    preserve_work: bool,
) -> Result<Option<Item>, String> {
    if let Some(item) = existing_item(session, turn_id, reference) {
        return Ok(Some(Item {
            child_request: None,
            skills: None,
            attachments: item.attachments.clone(),
            position: item.position,
            completed: item.completed,
            id: item.id.clone(),
            session_id: item.session_id.clone(),
            turn_id: item.turn_id.clone(),
            kind: item.kind,
            text: String::new(),
            created_at_ms: item.created_at_ms,
            provider_reference: item.provider_reference.clone(),
            work: if preserve_work {
                item.work.clone().map(|mut work| {
                    if let Some(tail) = session.live_outputs.get(&item.id) {
                        work.output = tail.slice(0, tail.len());
                    }
                    work
                })
            } else {
                None
            },
            subagent: item.subagent.clone(),
            child_item_id: item.child_item_id.clone(),
            sender_session_id: item.sender_session_id.clone(),
            compaction: item.compaction.clone(),
            inline_compaction: item.inline_compaction,
            delegated_task_ids: item.delegated_task_ids.clone(),
        }));
    }
    let Some(saved) = saved else { return Ok(None) };
    if !saved.completed {
        return Err("An unfinished provider Item is missing from live state".into());
    }
    if preserve_work && saved.work.is_some() {
        return Err("Completed assistant work is missing from provider state".into());
    }
    Ok(Some(Item {
        child_request: None,
        skills: None,
        attachments: None,
        id: saved.id.clone(),
        session_id: saved.session_id.clone(),
        turn_id: saved.turn_id.clone(),
        position: saved.position,
        completed: true,
        kind: saved.kind,
        text: String::new(),
        created_at_ms: saved.created_at_ms,
        provider_reference: reference.map(str::to_string),
        work: None,
        subagent: saved.subagent.clone(),
        child_item_id: saved.child_item_id.clone(),
        sender_session_id: saved.sender_session_id.clone(),
        compaction: saved.compaction.clone(),
        inline_compaction: saved.inline_compaction,
        delegated_task_ids: saved.delegated_task_ids.clone().map(Vec::into_boxed_slice),
    }))
}
/// How far a Session's last activity may fall behind live progress. That
/// progress can arrive many times a second, and ages are shown in minutes.
const LIVE_ACTIVITY_STEP_MS: f64 = 5_000.0;

/// When live progress counts as new Session activity: at most once per step, in
/// memory alone, so lists and parent waits see the Session as still working.
/// It travels without the summary, whose queue can hold megabytes of prompts.
fn live_activity(session: &SessionState, quiet: bool) -> Option<f64> {
    let at = now();
    (!quiet && at - session.summary.last_activity_at_ms >= LIVE_ACTIVITY_STEP_MS).then_some(at)
}

/// The most of an Item's live content a credential completed by the next
/// delta can start in: the prefix and all but one character of a body.
pub(super) const CREDENTIAL_SPAN: usize = AGENT_TOKEN_PREFIX.len() + AGENT_TOKEN_BODY_LEN - 1;

/// Room for the live content's window, which a character boundary can move
/// back by three bytes, and the head of a fragment that can end a credential.
const BOUNDARY_BYTES: usize = 2 * CREDENTIAL_SPAN + 4;

/// `text` without any agent credential, kept as it is when it holds none.
pub(super) fn without_credentials(text: String) -> String {
    let scrubbed = match redact_agent_credentials(&text) {
        Cow::Owned(scrubbed) => Some(scrubbed),
        Cow::Borrowed(_) => None,
    };
    scrubbed.unwrap_or(text)
}

/// `text` without any agent credential, at its original length. Adapters count
/// the trims of running output in the bytes they sent, so what replaces a
/// credential there takes exactly its place.
fn blanked_credentials(text: String) -> String {
    if matches!(redact_agent_credentials(&text), Cow::Borrowed(_)) {
        return text;
    }
    let outside = |c: char| !(c.is_ascii_alphanumeric() || c == '-' || c == '_');
    let mut blanked = String::with_capacity(text.len());
    for run in text.split_inclusive(outside) {
        // A credential reaches to the end of its run of token characters.
        let word = run.strip_suffix(outside).unwrap_or(run);
        let clean = redact_agent_credentials(word);
        blanked.push_str(&clean);
        blanked.extend(std::iter::repeat_n(' ', word.len() - clean.len()));
        blanked.push_str(&run[word.len()..]);
    }
    debug_assert_eq!(blanked.len(), text.len());
    blanked
}

/// Where the last [`CREDENTIAL_SPAN`] bytes of content `length` bytes long
/// start, moved back to a character boundary.
fn credential_window(length: usize, boundary: impl Fn(usize) -> bool) -> usize {
    let mut start = length.saturating_sub(CREDENTIAL_SPAN);
    while !boundary(start) {
        start -= 1;
    }
    start
}

/// Whether `more` ends an agent credential that starts in `text`. Neither part
/// holds a whole one: adapters remove those from each provider frame.
pub(super) fn completes_credential(text: &str, more: &str) -> bool {
    let window = &text[credential_window(text.len(), |at| text.is_char_boundary(at))..];
    let head = &more[..more.floor_char_boundary(CREDENTIAL_SPAN + 1)];
    let mut joined = [0u8; BOUNDARY_BYTES];
    let size = window.len() + head.len();
    joined[..window.len()].copy_from_slice(window.as_bytes());
    joined[window.len()..size].copy_from_slice(head.as_bytes());
    matches!(
        redact_agent_credential_bytes(&joined[..size]),
        Cow::Owned(_)
    )
}

/// Whether [`append`] may rewrite a live Item to remove a credential.
#[derive(Clone, Copy, PartialEq)]
enum Rewrite {
    Now,
    /// Only report that it is needed: the caller hands the event to a path
    /// that may block, and assembling the whole body twice would be waste.
    Defer,
}

enum AppendOutcome {
    /// The live Item grew in memory alone.
    Live,
    /// A new Item changed memory and its metadata is history.
    New,
    /// A credential was removed by rewriting the Item; the original fragment
    /// is returned so the live fast path can leave the event for its caller.
    Rewritten(String),
}

struct AppendError {
    message: String,
    fragment: String,
}

fn rebuild_delta(
    reference: Option<String>,
    item_kind: ItemKind,
    field: ContentField,
    trim_start_bytes: u32,
    fragment: String,
) -> ProviderEvent {
    match (reference, field) {
        (None, ContentField::Text) => ProviderEvent::Text { text: fragment },
        (Some(reference), ContentField::Text) => ProviderEvent::ItemDelta {
            reference,
            item_kind,
            text: fragment,
        },
        (Some(reference), ContentField::Output) => ProviderEvent::OutputDelta {
            reference,
            text: fragment,
            trim_start_bytes,
        },
        (None, ContentField::Output) => unreachable!("output deltas have a reference"),
    }
}

/// Returns whether the changes must be committed: a new Item's metadata, or a
/// live Item rewritten to remove a credential. Other deltas do no SQL.
fn append(
    session: &SessionState,
    turn_id: &str,
    (reference, saved): (Option<&str>, Option<&HistoryItem>),
    kind: ItemKind,
    fragment: String,
    (field, trim_start_bytes, rewrite): (ContentField, u32, Rewrite),
    changes: &mut Vec<EntityUpdate>,
) -> Result<AppendOutcome, AppendError> {
    if fragment.is_empty() && trim_start_bytes == 0 {
        return Ok(AppendOutcome::Live);
    }
    let existing = existing_item(session, turn_id, reference);
    if existing.is_some_and(|i| i.completed) {
        return Ok(AppendOutcome::Live);
    }
    if let Some(saved) = saved {
        return if saved.completed {
            Ok(AppendOutcome::Live)
        } else {
            Err(AppendError {
                message: "An unfinished provider Item is missing from live state".into(),
                fragment,
            })
        };
    }
    if field == ContentField::Output && trim_start_bytes > 0 {
        let valid = match existing.and_then(|item| session.live_outputs.get(&item.id)) {
            Some(tail) => tail.valid_trim(&fragment, trim_start_bytes),
            None => {
                let trim = trim_start_bytes as usize;
                trim <= fragment.len() && fragment.is_char_boundary(trim)
            }
        };
        if !valid {
            return Err(AppendError {
                message: "Invalid provider output trim".into(),
                fragment,
            });
        }
    }
    // Adapters remove credentials from each provider frame, but one an agent
    // echoes or a command prints can stream across deltas. Only the end of
    // the live content can hold the start of one this fragment completes,
    // and only the fragment's head its end, so only those bytes are read,
    // copied to the stack; the rare delta that completes one rewrites the
    // live Item (GEN-300).
    let mut fragment = fragment;
    if let Some(item) = existing {
        let (start, window, length) = match field {
            ContentField::Text => {
                let start = credential_window(item.text.len(), |at| item.text.is_char_boundary(at));
                (start, Cow::Borrowed(&item.text[start..]), item.text.len())
            }
            ContentField::Output => match session.live_outputs.get(&item.id) {
                Some(tail) => {
                    let start = credential_window(tail.len(), |at| tail.is_char_boundary(at));
                    (start, Cow::Owned(tail.slice(start, tail.len())), tail.len())
                }
                None => (0, Cow::Borrowed(""), 0),
            },
        };
        let head = fragment.floor_char_boundary(CREDENTIAL_SPAN + 1);
        let mut joined = [0u8; BOUNDARY_BYTES];
        let size = window.len() + head;
        joined[..window.len()].copy_from_slice(window.as_bytes());
        joined[window.len()..size].copy_from_slice(&fragment.as_bytes()[..head]);
        if let Cow::Owned(scrubbed) = redact_agent_credential_bytes(&joined[..size]) {
            // Both parts end on character boundaries, and only ASCII changed.
            let scrubbed = match field {
                ContentField::Text => String::from_utf8(scrubbed),
                ContentField::Output => {
                    String::from_utf8(joined[..size].to_vec()).map(blanked_credentials)
                }
            };
            let scrubbed = match scrubbed {
                Ok(scrubbed) => scrubbed,
                Err(_) => {
                    return Err(AppendError {
                        message: "Invalid provider text".into(),
                        fragment,
                    });
                }
            };
            let rest = &fragment[head..];
            match scrubbed.strip_prefix(window.as_ref()) {
                Some(scrubbed_head) => fragment = format!("{scrubbed_head}{rest}"),
                _ if rewrite == Rewrite::Defer => {
                    return Ok(AppendOutcome::Rewritten(fragment));
                }
                _ if field == ContentField::Text => {
                    // The appended pieces replace the whole body, so a client
                    // that has it open keeps it open and growing.
                    let Ok(mut trim) = u32::try_from(length) else {
                        return Err(AppendError {
                            message: "Live text is too large".into(),
                            fragment,
                        });
                    };
                    let body = format!("{}{scrubbed}{rest}", &item.text[..start]);
                    for (piece, _) in super::live_fragments::pieces(&body, 0) {
                        changes.push(EntityUpdate::ContentAppended {
                            session_id: session.summary.id.clone(),
                            item_id: item.id.clone(),
                            field,
                            fragment: piece.into(),
                            trim_start_bytes: std::mem::take(&mut trim),
                        });
                    }
                    return Ok(AppendOutcome::Rewritten(fragment));
                }
                _ => {
                    let rewritten = match output_without_credential(
                        session,
                        turn_id,
                        (reference, item),
                        trim_start_bytes,
                        &fragment,
                    ) {
                        Ok(rewritten) => rewritten,
                        Err(message) => {
                            return Err(AppendError { message, fragment });
                        }
                    };
                    changes.push(EntityUpdate::ItemChanged {
                        session_id: session.summary.id.clone(),
                        item: rewritten,
                    });
                    return Ok(AppendOutcome::Rewritten(fragment));
                }
            }
        }
    }
    let item_id = if let Some(item) = existing {
        item.id.clone()
    } else {
        let mut item = match new_item(session, turn_id, kind, reference.map(str::to_owned)) {
            Ok(item) => item,
            Err(message) => {
                return Err(AppendError { message, fragment });
            }
        };
        if field == ContentField::Output {
            item.work = Some(WorkItem {
                title: "Command".into(),
                status: WorkStatus::Running,
                output: String::new(),
                output_dropped_bytes: 0,
                action: None,
                changes: vec![],
            });
        }
        let id = item.id.clone();
        changes.push(EntityUpdate::ItemChanged {
            session_id: session.summary.id.clone(),
            item,
        });
        id
    };
    changes.push(EntityUpdate::ContentAppended {
        session_id: session.summary.id.clone(),
        item_id,
        field,
        fragment,
        trim_start_bytes,
    });
    Ok(if existing.is_none() {
        AppendOutcome::New
    } else {
        AppendOutcome::Live
    })
}
/// The live Item with `fragment` appended to its output and the credential it
/// completed removed, before a trim could cut that credential in two.
fn output_without_credential(
    session: &SessionState,
    turn_id: &str,
    (reference, existing): (Option<&str>, &Item),
    trim_start_bytes: u32,
    fragment: &str,
) -> Result<Item, String> {
    let mut item =
        referenced_item(session, turn_id, reference, None, true)?.ok_or("Live Item is missing")?;
    item.text = existing.text.clone();
    if let Some(work) = &mut item.work {
        let output = &work.output;
        let start = credential_window(output.len(), |at| output.is_char_boundary(at));
        let end = blanked_credentials(format!("{}{fragment}", &output[start..]));
        work.output.truncate(start);
        work.output.push_str(&end);
        let trim = trim_start_bytes as usize;
        if !work.output.is_char_boundary(trim) {
            return Err("Invalid provider output trim".into());
        }
        work.output.drain(..trim);
        work.output_dropped_bytes = work.output_dropped_bytes.saturating_add(trim_start_bytes);
    }
    Ok(item)
}
fn new_item(
    session: &SessionState,
    turn_id: &str,
    kind: ItemKind,
    provider_reference: Option<String>,
) -> Result<Item, String> {
    Ok(Item {
        delegated_task_ids: None,
        child_request: None,
        skills: None,
        attachments: None,
        completed: false,
        id: id(),
        session_id: session.summary.id.clone(),
        turn_id: turn_id.into(),
        position: u32::try_from(session.next_item).map_err(|_| "History position limit reached")?,
        kind,
        text: String::new(),
        created_at_ms: now(),
        provider_reference,
        work: None,
        subagent: None,
        child_item_id: None,
        sender_session_id: None,
        compaction: None,
        inline_compaction: None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use bytebite_code_provider::protocol::ProviderEvent;

    #[test]
    fn continuous_live_fragments_advance_activity_without_commits() {
        let (_dir, engine, session, turn_id) = crate::history_paging_tests::live_engine_fixture();
        engine.ingest(
            &session,
            &turn_id,
            ProviderEvent::Text {
                text: "start".into(),
            },
        );
        engine.ingest(
            &session,
            &turn_id,
            ProviderEvent::OutputDelta {
                reference: "cmd".into(),
                text: "one".into(),
                trim_start_bytes: 0,
            },
        );
        let set_activity = |at: f64| {
            let mut state = engine.0.lock_state().unwrap();
            state
                .sessions
                .get_mut(&session)
                .unwrap()
                .summary
                .last_activity_at_ms = at;
        };
        let activity = || -> f64 {
            let state = engine.0.lock_state().unwrap();
            state.sessions[&session].summary.last_activity_at_ms
        };
        let stream = |n: usize| {
            engine.ingest(
                &session,
                &turn_id,
                ProviderEvent::Text {
                    text: format!(" t{n}"),
                },
            );
            engine.ingest(
                &session,
                &turn_id,
                ProviderEvent::OutputDelta {
                    reference: "cmd".into(),
                    text: format!(" o{n}"),
                    trim_start_bytes: 0,
                },
            );
        };

        // Within the throttle window live deltas update memory but not activity.
        let recent = crate::now() - 100.0;
        set_activity(recent);
        let mut events = engine.subscribe().events;
        let meter = crate::commit_meter::CommitMeter::start(&engine);
        for n in 0..20 {
            stream(n);
        }
        assert_eq!(activity(), recent);
        assert!(
            !std::iter::from_fn(|| events.try_recv().ok())
                .any(|event| matches!(event.update, EngineUpdate::SessionChanged { .. }))
        );

        // Once five seconds have passed, a later fragment advances activity
        // in memory only, so no SQLite commit happens.
        let old = crate::now() - 2.0 * super::LIVE_ACTIVITY_STEP_MS;
        set_activity(old);
        for n in 20..40 {
            stream(n);
        }
        let work = meter.take();
        drop(meter);
        let after = activity();
        assert!(after > old + super::LIVE_ACTIVITY_STEP_MS);
        let bumps: Vec<_> = std::iter::from_fn(|| events.try_recv().ok())
            .filter_map(|event| match event.update {
                EngineUpdate::SessionPreviewChanged {
                    session_id,
                    last_activity_at_ms: Some(at),
                    ..
                } if session_id == session && at == after => Some(()),
                // The summary holds the whole queue, so timers never repeat it.
                EngineUpdate::SessionChanged { .. } => panic!("live progress sent a summary"),
                _ => None,
            })
            .collect();
        assert_eq!(bumps.len(), 1, "one throttled activity update per window");
        assert_eq!(work.commits, 0, "{work:?}");
    }
}
