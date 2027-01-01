//! Calls an agent makes through the agent endpoint (GEN-300). The endpoint's
//! gate accepts the credential once per request (`accept_agent_credential`,
//! which reads the runtime's sockets on a blocking thread); `agent_call` is
//! the one entry for the answer: it takes the engine lock on a blocking
//! thread, so the endpoint's async tasks never block on the lock themselves.
//! `wait`, `task_wait` and a waiting `delegate` alone stay on the async
//! runtime between their reads: each holds a subscription to the engine's
//! events and a timer, never a thread or the lock, and dropping its future
//! (the endpoint does when the client goes away) ends it. Each is capped at
//! the caller's provider's call length (`Provider::agent_call_seconds`),
//! read once at its first read.
use super::agent_credentials::{AcceptedCredential, CallerScope, TokenHash};
use super::delegated_tasks::DelegatedTask;
use super::history_store::{AgentRecords, AgentRequestRecord};
use super::{Engine, LocalError, State};
use bytebite_code_contracts::agent_calls::{
    AGENT_LISTED_MODELS, AGENT_READ_LIMIT, AGENT_READ_MAX_LIMIT, AGENT_RESULT_BYTES,
    AGENT_TEXT_CHARACTERS, AGENT_WAIT_MAX_SECONDS, AgentCall, AgentCallError, AgentCallFailure,
    AgentCaller, AgentCapabilities, AgentDelegationLimits, AgentErrorCode, AgentMessage,
    AgentMessageRole, AgentModel, AgentProvider, AgentReply, AgentRequest, AgentRequestKind,
    AgentSessionRead, AgentSessionStatus, AgentStop, AgentStopResult, AgentTurn, AgentWait,
    CapabilitiesCall, ReadSessionCall, StopSessionCall, WaitCall,
};
use bytebite_code_contracts::{
    Command, EngineUpdate, EntityUpdate, InteractionMode, PermissionLevel, ProviderCheck, Turn,
    TurnStatus, WorkModes,
};
use rusqlite::{Connection, OptionalExtension, params};
use std::net::SocketAddr;
use std::time::Duration;
use tokio::sync::broadcast::error::RecvError;

/// A title or a Turn's error is cut to this many characters and bytes in a
/// result, so the fixed part of a result stays a small share of its bound.
pub(super) const LABEL_CHARACTERS: usize = 500;
pub(super) const LABEL_BYTES: usize = 1024;
/// The most open Requests `read_session` lists.
const LISTED_REQUESTS: usize = 20;
/// Room kept in a result's byte bound for `next` and the list separators.
pub(super) const RESULT_SLACK: usize = 128;

impl Engine {
    /// The bound endpoint's address; attachments opened afterwards receive it.
    pub fn set_agent_endpoint(&self, url: String) {
        self.0.agent_credentials.set_endpoint(url);
    }

    /// The endpoint stopped serving: revoke every credential and issue no
    /// more, so attachments open without an address nobody answers.
    pub fn stop_agent_endpoint(&self) {
        self.0.agent_credentials.close();
    }

    /// The endpoint's gate, before it reads a request's body: whether the
    /// token is a live credential presented on a connection its runtime's
    /// root process holds. `client` is the connection's peer address. It
    /// takes no engine lock, and the socket lookup runs on a blocking
    /// thread. `None` is the same `401` as any other bad credential. A live
    /// credential refused for its origin is logged, once per credential.
    pub async fn accept_agent_credential(
        &self,
        token: &str,
        client: SocketAddr,
    ) -> Option<AcceptedCredential> {
        let candidate = self.0.agent_credentials.candidate(token)?;
        let hash = candidate.hash();
        let accepted = tokio::task::spawn_blocking(move || candidate.accept(client))
            .await
            .ok()?;
        if accepted.is_none() && self.0.agent_credentials.first_origin_refusal(&hash) {
            self.record_local_error(LocalError::AgentCredentialRefused);
        }
        accepted
    }

    /// Answer a request whose credential the gate accepted. `None` asks only
    /// whether the credential is still accepted, for the protocol's own
    /// requests. Dropping the future ends the call; a `wait` then holds
    /// nothing.
    pub async fn agent_call(
        &self,
        credential: &AcceptedCredential,
        call: Option<AgentCall>,
    ) -> Result<Option<AgentReply>, AgentCallFailure> {
        match call {
            Some(AgentCall::Wait(wait)) => self
                .agent_wait(credential, wait)
                .await
                .map(|reply| Some(AgentReply::Wait(reply))),
            Some(AgentCall::TaskWait(wait)) => self
                .agent_task_wait(credential, wait)
                .await
                .map(|reply| Some(AgentReply::TaskWait(reply))),
            Some(AgentCall::Extensions(call)) => self
                .agent_extensions(credential, call)
                .await
                .map(|reply| Some(AgentReply::Extensions(reply))),
            // A start holds a blocking thread through its version check, as a
            // first message does; never the lock while the check runs.
            Some(AgentCall::StartSession(start)) => {
                let (scope, hash) = (credential.scope.clone(), credential.hash);
                let engine = self.clone();
                tokio::task::spawn_blocking(move || {
                    engine.agent_start_session(&scope, &hash, start)
                })
                .await
                .unwrap_or_else(|_| Err(endpoint_error()))
                .map(|reply| Some(AgentReply::StartSession(reply)))
            }
            Some(AgentCall::SendMessage(send)) => self
                .agent_send_message(credential, send)
                .await
                .map(|reply| Some(AgentReply::SendMessage(reply))),
            // A delegated child starts as `start_session` does; a waiting
            // `delegate` then holds the call as `task_wait` on that task.
            Some(AgentCall::Delegate(delegate)) => {
                let started = tokio::time::Instant::now();
                let open = delegate.wait.then(|| self.open_wait());
                let hold = open.as_ref().map(super::agent_task_wait::OpenWait::hold);
                let (scope, hash) = (credential.scope.clone(), credential.hash);
                let engine = self.clone();
                let reply = tokio::task::spawn_blocking(move || {
                    engine.agent_delegate(&scope, &hash, delegate, hold)
                })
                .await
                .unwrap_or_else(|_| Err(endpoint_error()))?;
                match open {
                    None => Ok(reply),
                    Some(open) => self.delegate_wait(credential, reply, open, started).await,
                }
                .map(|reply| Some(AgentReply::Delegate(reply)))
            }
            call => {
                self.locked(credential, move |engine, state, scope| {
                    engine.answer_agent(state, scope, call)
                })
                .await
            }
        }
    }

    /// Run `answer` under the engine lock on a blocking thread, once the
    /// credential has passed the attachment check there.
    pub(super) async fn locked<T: Send + 'static>(
        &self,
        credential: &AcceptedCredential,
        answer: impl FnOnce(&Engine, &mut State, &CallerScope) -> Result<T, AgentCallFailure>
        + Send
        + 'static,
    ) -> Result<T, AgentCallFailure> {
        let (scope, hash) = (credential.scope.clone(), credential.hash);
        let engine = self.clone();
        tokio::task::spawn_blocking(move || {
            let mut state = engine.0.lock_state().map_err(|_| endpoint_error())?;
            engine.check_caller(&state, &scope, &hash)?;
            answer(&engine, &mut state, &scope)
        })
        .await
        .unwrap_or_else(|_| Err(endpoint_error()))
    }

    /// The index drops a credential when its attachment's teardown begins,
    /// also after the gate accepted it for this request; this also refuses
    /// one whose attachment is no longer that live one.
    pub(super) fn check_caller(
        &self,
        state: &State,
        scope: &CallerScope,
        hash: &TokenHash,
    ) -> Result<(), AgentCallFailure> {
        if state.closing
            || !self.0.agent_credentials.is_live(hash)
            || Self::storage_failed(state)
            || state.runtime(&scope.session_id).is_none_or(|runtime| {
                runtime.generation != scope.generation || runtime.shutdown.is_none()
            })
        {
            return Err(AgentCallFailure::InvalidCredential);
        }
        Ok(())
    }

    /// Publish the receipt under the same lock as the work. Only explicit
    /// IDs need a durable record in the transaction.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn commit_agent_mutation(
        &self,
        state: &mut State,
        scope: &CallerScope,
        request_id: Option<&str>,
        digest: String,
        payload: String,
        changes: Vec<EntityUpdate>,
        tasks: Vec<DelegatedTask>,
    ) -> Result<(), AgentCallFailure> {
        let request = request_id.map(|request_id| AgentRequestRecord {
            caller_session_id: &scope.session_id,
            request_id,
            input_digest: &digest,
            payload: &payload,
        });
        let records = AgentRecords { request, tasks };
        if !self.transition_recording(state, changes, None, true, Some(&records)) {
            return Err(endpoint_error());
        }
        if request_id.is_none() {
            state
                .sessions
                .get_mut(&scope.session_id)
                .expect("working caller")
                .implicit_receipts
                .insert(digest, payload);
        }
        Ok(())
    }

    /// Named requests survive restarts. With no id, replay only identical
    /// calls in this working Turn, including races across version checks.
    pub(super) fn saved_receipt<T: serde::de::DeserializeOwned>(
        &self,
        state: &mut State,
        scope: &CallerScope,
        request_id: Option<&str>,
        digest: &str,
    ) -> Result<Option<T>, AgentCallFailure> {
        let Some(request_id) = request_id else {
            return state.sessions[&scope.session_id]
                .implicit_receipts
                .get(digest)
                .map(|payload| serde_json::from_str(payload).map_err(|_| endpoint_error()))
                .transpose();
        };
        let saved = match state.store.as_ref() {
            Some(store) => store.agent_request(&scope.session_id, request_id),
            None => return Err(endpoint_error()),
        };
        match saved {
            Ok(None) => Ok(None),
            Ok(Some((saved_digest, _))) if saved_digest != digest => Err(AgentCallError::new(
                AgentErrorCode::RequestConflict,
                "This request_id was used with other input. Use a new request_id for new work.",
            )
            .into()),
            Ok(Some((_, payload))) => serde_json::from_str(&payload)
                .map(Some)
                .map_err(|_| endpoint_error()),
            Err(error) => {
                self.fail_storage_read(state, &error);
                Err(endpoint_error())
            }
        }
    }

    fn answer_agent(
        &self,
        state: &mut State,
        scope: &CallerScope,
        call: Option<AgentCall>,
    ) -> Result<Option<AgentReply>, AgentCallFailure> {
        match call {
            None => Ok(None),
            Some(AgentCall::Capabilities(call)) => {
                let delegation = self.delegation_limits(state, scope)?;
                capabilities(state, scope, delegation, call)
                    .map(|reply| Some(AgentReply::Capabilities(reply)))
            }
            Some(AgentCall::UpdateProgress(call)) => {
                let turn = working_turn(state, &scope.session_id)?;
                if scope.progress_turn.is_none() || state.subagent_working(&scope.session_id) {
                    return Err(invalid(
                        "Native agents share this connection. Skip progress updates while they work.",
                    ));
                }
                if scope.progress_turn.as_ref() != Some(&turn.id) || turn.compaction.is_some() {
                    return Err(caller_not_active());
                }
                let tasks = progress_tasks(call)?;
                let change = super::provider_ingest::task_update(&scope.session_id, &turn, tasks);
                let updated = change.is_some();
                if let Some(change) = change
                    && !self.transition(state, vec![change], None, true)
                {
                    return Err(endpoint_error());
                }
                Ok(Some(AgentReply::UpdateProgress { updated }))
            }
            Some(AgentCall::ReadSession(read)) => self
                .read_session(state, scope, read)
                .map(|reply| Some(AgentReply::ReadSession(Box::new(reply)))),
            Some(AgentCall::StopSession(stop)) => self
                .stop_session(state, scope, stop)
                .map(|reply| Some(AgentReply::StopSession(reply))),
            Some(AgentCall::TaskStatus(call)) => self
                .task_status(state, scope, &call.task_id)
                .map(|reply| Some(AgentReply::TaskStatus(reply))),
            Some(AgentCall::TaskCancel(call)) => self
                .task_cancel(state, scope, &call.task_id)
                .map(|reply| Some(AgentReply::TaskCancel(reply))),
            Some(AgentCall::TaskAnswer(call)) => self
                .task_answer(state, scope, call)
                .map(|reply| Some(AgentReply::TaskAnswer(reply))),
            // Answered by `agent_call` itself.
            Some(
                AgentCall::Wait(_)
                | AgentCall::TaskWait(_)
                | AgentCall::StartSession(_)
                | AgentCall::SendMessage(_)
                | AgentCall::Delegate(_)
                | AgentCall::Extensions(_),
            ) => Err(endpoint_error()),
        }
    }

    fn read_session(
        &self,
        state: &mut State,
        scope: &CallerScope,
        read: ReadSessionCall,
    ) -> Result<AgentSessionRead, AgentCallFailure> {
        if read.session_id != scope.session_id
            && (state.is_side_chat(&scope.session_id) || state.is_side_chat(&read.session_id))
        {
            return Err(session_not_found(&read.session_id));
        }
        let limit = read.limit.unwrap_or(AGENT_READ_LIMIT);
        if !(1..=AGENT_READ_MAX_LIMIT).contains(&limit) {
            return Err(invalid(format!("`limit` is 1 to {AGENT_READ_MAX_LIMIT}.")));
        }
        let message = read
            .after
            .as_deref()
            .and_then(|cursor| cursor.strip_prefix("message:"));
        let after = match read.after.as_deref() {
            _ if message.is_some() => None,
            None => None,
            Some(cursor) => Some(cursor.parse::<u32>().map_err(|_| {
                invalid("Pass the `next` of an earlier page as `after`, or leave it out.")
            })?),
        };
        let session = state
            .sessions
            .get(&read.session_id)
            .ok_or_else(|| session_not_found(&read.session_id))?;
        let summary = &session.summary;
        let open_requests = session
            .detail
            .requests
            .iter()
            .take(LISTED_REQUESTS)
            .map(|request| AgentRequest {
                request_id: request.id.clone(),
                kind: if request.question.is_some() {
                    AgentRequestKind::Question
                } else {
                    AgentRequestKind::Approval
                },
            })
            .collect();
        let status = match summary.latest_turn_status {
            TurnStatus::Stopping => AgentSessionStatus::Stopping,
            // A delegated child's open Request is the parent's wait too
            // (GEN-69), also once the parent's own Turn has ended, as its
            // row shows it (sixth outside review).
            _ if summary.pending_requests > 0 || summary.child_requests.is_some() => {
                AgentSessionStatus::Waiting
            }
            TurnStatus::Working => AgentSessionStatus::Running,
            _ => AgentSessionStatus::Idle,
        };
        let mut reply = AgentSessionRead {
            session_id: summary.id.clone(),
            title: cut(&summary.title, LABEL_CHARACTERS, LABEL_BYTES).0,
            provider_instance: summary.provider_instance.clone(),
            provider: summary.provider.clone(),
            model: summary.latest_model_selection.model.clone(),
            effort: summary.latest_model_selection.effort.clone(),
            runtime_mode: summary
                .next_work_modes
                .as_ref()
                .map(|modes| modes.runtime_mode.clone()),
            interaction_mode: summary
                .next_work_modes
                .as_ref()
                .map(|modes| modes.interaction_mode),
            status,
            active_turn: None,
            latest_settled_turn: None,
            open_requests,
            created_by_session_id: summary.created_by_session_id.as_deref().map(Into::into),
            messages: vec![],
            next: None,
        };
        let session_id = summary.id.clone();
        let read_history = |store: &super::HistoryStore| -> Result<_, String> {
            let connection = &store.connection;
            let latest = latest_turn(connection, &session_id, false)?;
            let settled = match &latest {
                Some(turn) if !turn.status.is_active() => latest.clone(),
                _ => latest_turn(connection, &session_id, true)?,
            };
            let rows = if message.is_some() {
                vec![]
            } else {
                message_rows(connection, &session_id, after, limit + 1)?
            };
            Ok((latest.filter(|turn| turn.status.is_active()), settled, rows))
        };
        let (active, settled, rows) = match state.store.as_ref().map(read_history) {
            Some(Ok(read)) => read,
            Some(Err(error)) => {
                self.fail_storage_read(state, &error);
                return Err(endpoint_error());
            }
            None => return Err(endpoint_error()),
        };
        reply.active_turn = active;
        reply.latest_settled_turn = settled;
        let mut room = AGENT_RESULT_BYTES
            .saturating_sub(encoded_size(&reply))
            .saturating_sub(RESULT_SLACK);
        if let Some(cursor) = message {
            let connection = &state.store.as_ref().ok_or_else(endpoint_error)?.connection;
            read_report(connection, scope, cursor, room, &mut reply)?;
            return Ok(reply);
        }
        let fetched = rows.len();
        let mut last = None;
        for row in rows.into_iter().take(limit as usize) {
            let (text, truncated) = cut(&row.text, AGENT_TEXT_CHARACTERS, usize::MAX);
            let mut message = AgentMessage {
                turn_id: row.turn_id,
                role: row.role,
                text,
                truncated: truncated || row.truncated,
            };
            let size = encoded_size(&message) + 1;
            if size > room {
                if !reply.messages.is_empty() {
                    break;
                }
                // The first message is always shown, cut to the room left.
                let overhead = size - encoded_size(&message.text);
                (message.text, _) = cut(&message.text, usize::MAX, room.saturating_sub(overhead));
                message.truncated = true;
                reply.messages.push(message);
                last = Some(row.position);
                break;
            }
            room -= size;
            reply.messages.push(message);
            last = Some(row.position);
        }
        // A page that stops before the rows read ends names where to go on.
        if fetched > reply.messages.len() {
            reply.next = last.map(|position| position.to_string());
        }
        Ok(reply)
    }

    /// `stop_session`: the user's Stop on that Session, through the same
    /// command. The caller's Turn fence, the permission ceiling and the Stop's
    /// commit share one hold of the engine lock, so neither the caller's Turn
    /// nor the target can change between the checks and the commit.
    fn stop_session(
        &self,
        state: &mut State,
        scope: &CallerScope,
        stop: StopSessionCall,
    ) -> Result<AgentStop, AgentCallFailure> {
        if state.is_side_chat(&scope.session_id) || state.is_side_chat(&stop.session_id) {
            return Err(invalid("Side chat work is stopped from its own panel."));
        }
        if !state.sessions.contains_key(&stop.session_id) {
            return Err(session_not_found(&stop.session_id));
        }
        let caller_turn = working_turn(state, &scope.session_id)?;
        if self.load_latest_turn(state, &stop.session_id).is_err() {
            return Err(endpoint_error());
        }
        // On the caller's own delegated child too this is the user's Stop:
        // its task ends interrupted and its result is delivered, as T3
        // Code's thread interrupt does. `task_cancel` cancels a task.
        let target = &state.sessions[&stop.session_id];
        let latest = target
            .detail
            .turns
            .last()
            .filter(|turn| turn.status.is_active());
        let turn_id = match (stop.turn_id, latest) {
            (None, Some(turn)) => turn.id.clone(),
            (None, None) => {
                return Err(AgentCallError::new(
                    AgentErrorCode::NoActiveTurn,
                    "That Session has no active Turn to stop.",
                )
                .into());
            }
            (Some(turn_id), Some(turn)) if turn.id == turn_id => turn_id,
            // Only the latest Turn can be active: any other is settled or unknown.
            (Some(turn_id), _) => {
                let found = state
                    .store
                    .as_ref()
                    .map(|store| turn(&store.connection, &stop.session_id, &turn_id));
                return match found {
                    Some(Ok(Some(_))) => Ok(AgentStop {
                        turn_id,
                        result: AgentStopResult::AlreadySettled,
                    }),
                    Some(Ok(None)) => Err(turn_not_found()),
                    Some(Err(error)) => {
                        self.fail_storage_read(state, &error);
                        Err(endpoint_error())
                    }
                    None => Err(endpoint_error()),
                };
            }
        };
        let target_level = permission_level(
            state,
            &target.summary.provider_instance,
            latest.and_then(|turn| turn.work_modes.as_ref()),
        );
        let caller_level = caller_level(
            state,
            &scope.provider_instance,
            caller_turn.work_modes.as_ref(),
        );
        if wider(target_level, caller_level) {
            return Err(wider_target());
        }
        let receipt = self.dispatch_locked(
            &mut *state,
            Command::Interrupt {
                command_id: format!("agent-stop-{}", super::id()),
                session_id: stop.session_id.clone(),
                turn_id: turn_id.clone(),
            },
            None,
            &mut None,
            None,
            super::CommandReads::default(),
        );
        if !receipt.accepted {
            return Err(endpoint_error());
        }
        let status = state
            .sessions
            .get(&stop.session_id)
            .and_then(|session| session.detail.turns.last())
            .filter(|turn| turn.id == turn_id)
            .map(|turn| turn.status);
        Ok(AgentStop {
            turn_id,
            result: match status {
                Some(TurnStatus::Stopping) => AgentStopResult::Stopping,
                Some(TurnStatus::Interrupted) => AgentStopResult::Interrupted,
                _ => AgentStopResult::AlreadySettled,
            },
        })
    }

    /// `wait`: pin the Turn, then return when it settles or at the deadline.
    /// It subscribes before its first read and reads again when that Turn
    /// settles, its Session goes away, or it fell behind the broadcast. Only
    /// updates that can end a wait reach it, never streamed text or Items.
    async fn agent_wait(
        &self,
        credential: &AcceptedCredential,
        wait: WaitCall,
    ) -> Result<AgentWait, AgentCallFailure> {
        check_timeout(wait.timeout_seconds)?;
        let started = tokio::time::Instant::now();
        let mut events = self.0.waited.subscribe();
        let session_id = wait.session_id.clone();
        let (seconds, mut seen) = self
            .locked(credential, move |engine, state, scope| {
                if wait.session_id == scope.session_id {
                    return Err(invalid(
                        "A Session cannot wait for itself. Name another Session.",
                    ));
                }
                let seconds = wait_seconds(state, scope, wait.timeout_seconds);
                let seen = engine.waited_turn(
                    state,
                    &scope.session_id,
                    &wait.session_id,
                    wait.turn_id.as_deref(),
                )?;
                Ok((seconds, seen))
            })
            .await?;
        let deadline = started + Duration::from_secs(u64::from(seconds));
        loop {
            if seen.settled {
                return Ok(seen);
            }
            tokio::select! {
                event = events.recv() => match event {
                    Ok(event) if !concerns(&event.update, &session_id, &seen.turn_id) => continue,
                    Err(RecvError::Closed) => return Err(endpoint_error()),
                    // The Turn settled, or events were missed: read again.
                    Ok(_) | Err(RecvError::Lagged(_)) => {}
                },
                _ = tokio::time::sleep_until(deadline) => {
                    let mut last = self.reread(credential, &session_id, &seen.turn_id).await?;
                    last.timed_out = !last.settled;
                    return Ok(last);
                }
            }
            seen = self.reread(credential, &session_id, &seen.turn_id).await?;
        }
    }

    async fn reread(
        &self,
        credential: &AcceptedCredential,
        session_id: &str,
        turn_id: &str,
    ) -> Result<AgentWait, AgentCallFailure> {
        let (session_id, turn_id) = (session_id.to_string(), turn_id.to_string());
        self.locked(credential, move |engine, state, scope| {
            engine.waited_turn(state, &scope.session_id, &session_id, Some(&turn_id))
        })
        .await
    }

    /// The Turn a wait follows and where it stands: `turn_id`, or else the
    /// Session's active Turn, or else its latest.
    fn waited_turn(
        &self,
        state: &mut State,
        caller: &str,
        session_id: &str,
        turn_id: Option<&str>,
    ) -> Result<AgentWait, AgentCallFailure> {
        if state.is_side_chat(caller) || state.is_side_chat(session_id) {
            return Err(session_not_found(session_id));
        }
        let open_requests = state
            .sessions
            .get(session_id)
            .ok_or_else(|| session_not_found(session_id))?
            .summary
            .pending_requests;
        let read = |store: &super::HistoryStore| -> Result<_, String> {
            let connection = &store.connection;
            let turn = match turn_id {
                Some(turn_id) => turn(connection, session_id, turn_id)?,
                None => latest_turn(connection, session_id, false)?,
            };
            let reply = match &turn {
                Some(turn) if !turn.status.is_active() => {
                    final_reply(connection, session_id, &turn.turn_id)?
                }
                _ => None,
            };
            Ok((turn, reply))
        };
        let (turn, reply) = match state.store.as_ref().map(read) {
            Some(Ok(read)) => read,
            Some(Err(error)) => {
                self.fail_storage_read(state, &error);
                return Err(endpoint_error());
            }
            None => return Err(endpoint_error()),
        };
        let turn = turn.ok_or_else(turn_not_found)?;
        let settled = !turn.status.is_active();
        let mut wait = AgentWait {
            turn_id: turn.turn_id,
            status: turn.status,
            error: turn.error,
            settled,
            timed_out: false,
            final_reply: None,
            final_reply_truncated: false,
            open_requests,
        };
        if let Some((text, cut_short)) = reply {
            let room = AGENT_RESULT_BYTES
                .saturating_sub(encoded_size(&wait))
                .saturating_sub(RESULT_SLACK);
            let (text, truncated) = cut(&text, AGENT_TEXT_CHARACTERS, room);
            wait.final_reply = Some(text);
            wait.final_reply_truncated = truncated || cut_short;
        }
        Ok(wait)
    }
}

/// A waiting call's `timeout_seconds`: at least 1; above the caller's cap it
/// is clamped, not refused ([`wait_seconds`]).
pub(super) fn check_timeout(requested: Option<u32>) -> Result<(), AgentCallFailure> {
    match requested {
        Some(0) => Err(invalid("`timeout_seconds` is at least 1.")),
        _ => Ok(()),
    }
}

/// The longest the caller's provider holds one tool call open, which caps
/// every waiting call; the default for an instance no longer registered.
pub(super) fn call_seconds(state: &State, scope: &CallerScope) -> u32 {
    state
        .providers
        .adapter(&scope.provider_instance)
        .map_or(AGENT_WAIT_MAX_SECONDS, |provider| {
            provider.agent_call_seconds()
        })
        .max(1)
}

/// How long a waiting call holds: what it asked for, at most the cap.
pub(super) fn wait_seconds(state: &State, scope: &CallerScope, requested: Option<u32>) -> u32 {
    let cap = call_seconds(state, scope);
    requested.map_or(cap, |seconds| seconds.min(cap))
}

/// Whether an engine event can end a wait on this Turn: the Turn settling or
/// its Session going away. A working Turn changes with every Item, task,
/// usage and model event, none of which ends the wait, so those are not
/// read again.
pub(super) fn concerns(update: &EngineUpdate, session: &str, turn: &str) -> bool {
    match update {
        EngineUpdate::TurnChanged {
            session_id,
            turn: changed,
        } => session_id == session && changed.id == turn && !changed.status.is_active(),
        EngineUpdate::SessionRemoved { session_id } => session_id == session,
        _ => false,
    }
}

fn wider_target() -> AgentCallFailure {
    AgentCallError::new(
        AgentErrorCode::PermissionEscalationDenied,
        "That Session works at a wider permission level than yours; only the user can stop it.",
    )
    .into()
}

pub(super) fn endpoint_error() -> AgentCallFailure {
    AgentCallFailure::Refused(AgentCallError {
        code: AgentErrorCode::EndpointError,
        message: "The app could not answer this call. Try again.".into(),
        retryable: true,
        reason: None,
    })
}

pub(super) fn invalid(message: impl Into<String>) -> AgentCallFailure {
    AgentCallError::new(AgentErrorCode::InvalidRequest, message).into()
}

fn turn_not_found() -> AgentCallFailure {
    AgentCallError::new(
        AgentErrorCode::TurnNotFound,
        "That Session has no such Turn. Call read_session for its Turns.",
    )
    .into()
}

pub(super) fn caller_not_active() -> AgentCallFailure {
    AgentCallError::new(
        AgentErrorCode::CallerNotActive,
        "Your Turn is no longer working, so this call cannot change anything.",
    )
    .into()
}

fn progress_tasks(
    call: bytebite_code_contracts::agent_calls::UpdateProgressCall,
) -> Result<bytebite_code_contracts::TurnTasks, AgentCallFailure> {
    use bytebite_code_contracts::{TaskStatus, TurnTask, TurnTasks};
    if call.steps.len() > TurnTasks::MAX_STEPS
        || call
            .steps
            .iter()
            .filter(|step| step.status == TaskStatus::InProgress)
            .count()
            > 1
    {
        return Err(invalid("Send up to 64 steps with at most one in progress."));
    }
    let tasks = TurnTasks {
        explanation: None,
        steps: call
            .steps
            .into_iter()
            .enumerate()
            .map(|(index, step)| TurnTask {
                id: format!("progress-{index}"),
                text: bytebite_code_provider::redact_agent_credentials(&step.text).into_owned(),
                status: step.status,
            })
            .collect(),
    };
    if !tasks.is_valid() {
        return Err(invalid(
            "Each step needs nonblank text of at most 512 UTF-8 bytes.",
        ));
    }
    Ok(tasks)
}

/// The caller's Turn, which a mutation needs working at its commit.
pub(super) fn working_turn(state: &State, session_id: &str) -> Result<Turn, AgentCallFailure> {
    state
        .sessions
        .get(session_id)
        .and_then(|session| session.detail.turns.last())
        .filter(|turn| turn.status == TurnStatus::Working)
        .cloned()
        .ok_or_else(caller_not_active)
}

/// Where `modes` sit on the shared permission ladder for this provider
/// instance, or `None` for a provider without work modes.
pub(super) fn permission_level(
    state: &State,
    provider_instance: &str,
    modes: Option<&WorkModes>,
) -> Option<PermissionLevel> {
    let catalog = state
        .providers
        .adapter(provider_instance)?
        .work_mode_catalog()?;
    let modes = modes.unwrap_or(&catalog.default_modes);
    catalog
        .runtime_modes
        .iter()
        .find(|mode| mode.id == modes.runtime_mode)
        .map(|mode| mode.level)
}

/// The ceiling a caller's Turn gives its calls. A Turn in Plan counts as the
/// narrowest level whatever its runtime mode: Claude Code and Antigravity
/// replace the runtime mode with their own plan mode, which asks for
/// anything past reading, and on Codex, where Plan only changes how the
/// agent collaborates, a caller in Plan still never reaches past the
/// narrowest level through the app (lead decision, 2026-12-07).
pub(super) fn caller_level(
    state: &State,
    provider_instance: &str,
    modes: Option<&WorkModes>,
) -> Option<PermissionLevel> {
    if caller_interaction(state, provider_instance, modes) == InteractionMode::Plan {
        return Some(PermissionLevel::ReadOnly);
    }
    permission_level(state, provider_instance, modes)
}

/// The interaction mode a caller's Turn works in: its own, or for a Turn
/// that recorded none its provider's default, as [`caller_level`] reads it
/// (sixth outside review).
pub(super) fn caller_interaction(
    state: &State,
    provider_instance: &str,
    modes: Option<&WorkModes>,
) -> InteractionMode {
    match modes {
        Some(modes) => modes.interaction_mode,
        None => state
            .providers
            .adapter(provider_instance)
            .and_then(|adapter| adapter.work_mode_catalog())
            .map_or(InteractionMode::Default, |catalog| {
                catalog.default_modes.interaction_mode
            }),
    }
}

pub(super) fn rank(level: PermissionLevel) -> u8 {
    match level {
        PermissionLevel::ReadOnly => 0,
        PermissionLevel::ApprovalRequired => 1,
        PermissionLevel::Auto => 2,
        PermissionLevel::FullAccess => 3,
    }
}

/// Whether `level` is wider than the caller's. Two providers without work
/// modes are alike; otherwise an unknown level counts as the narrowest for
/// the caller and the widest for the other side, so it never widens.
pub(super) fn wider(level: Option<PermissionLevel>, caller: Option<PermissionLevel>) -> bool {
    match (level, caller) {
        (None, None) => false,
        (level, caller) => level.map_or(3, rank) > caller.map_or(0, rank),
    }
}

pub(super) fn session_not_found(session_id: &str) -> AgentCallFailure {
    AgentCallError::new(
        AgentErrorCode::SessionNotFound,
        format!("There is no Session {session_id}. Check the id."),
    )
    .into()
}

pub(super) fn encoded_size(value: &impl serde::Serialize) -> usize {
    serde_json::to_vec(value).map_or(usize::MAX, |encoded| encoded.len())
}

/// `text` cut to at most `characters` characters and `bytes` bytes of JSON
/// string content, and whether anything was cut.
pub(super) fn cut(text: &str, characters: usize, bytes: usize) -> (String, bool) {
    let mut size = 0;
    for (count, (index, character)) in text.char_indices().enumerate() {
        size += match character {
            '"' | '\\' | '\n' | '\r' | '\t' | '\u{8}' | '\u{c}' => 2,
            character if character < ' ' => 6,
            character => character.len_utf8(),
        };
        if count == characters || size > bytes {
            return (text[..index].to_string(), true);
        }
    }
    (text.to_string(), false)
}

/// A Turn as a wait or a read reports it.
fn turn(connection: &Connection, session: &str, turn: &str) -> Result<Option<AgentTurn>, String> {
    connection
        .query_row(
            "SELECT id,status,json_extract(header,'$.error.preview') FROM paging_turns
             WHERE session_id=?1 AND id=?2",
            params![session, turn],
            turn_row,
        )
        .optional()
        .map_err(|error| error.to_string())?
        .transpose()
}

/// The Session's latest Turn, or its latest settled one. Only the latest
/// Turn can be active, so either reads at most two rows of the position index.
fn latest_turn(
    connection: &Connection,
    session: &str,
    settled: bool,
) -> Result<Option<AgentTurn>, String> {
    let filter = if settled {
        "AND status NOT IN ('\"working\"','\"stopping\"')"
    } else {
        ""
    };
    connection
        .query_row(
            &format!(
                "SELECT id,status,json_extract(header,'$.error.preview') FROM paging_turns
                 WHERE session_id=?1 {filter} ORDER BY position DESC LIMIT 1"
            ),
            [session],
            turn_row,
        )
        .optional()
        .map_err(|error| error.to_string())?
        .transpose()
}

fn turn_row(row: &rusqlite::Row<'_>) -> rusqlite::Result<Result<AgentTurn, String>> {
    let (id, status, error): (String, String, Option<String>) =
        (row.get(0)?, row.get(1)?, row.get(2)?);
    Ok(serde_json::from_str::<TurnStatus>(&status)
        .map_err(|error| format!("Invalid saved Turn status: {error}"))
        .map(|status| AgentTurn {
            turn_id: id,
            status,
            error: error.map(|error| cut(&error, LABEL_CHARACTERS, LABEL_BYTES).0),
        }))
}

/// The first characters of a stored text, one past the cut, so a caller can
/// tell a cut text from a complete one. Every text's first part is at most
/// 64 KiB, so no read takes more than that.
const TEXT_HEAD: &str = "substr(part.content,1,4001)";

/// A settled Turn's final reply, the start of it, and whether it is longer.
fn final_reply(
    connection: &Connection,
    session: &str,
    turn: &str,
) -> Result<Option<(String, bool)>, String> {
    connection
        .query_row(
            &format!(
                "SELECT coalesce({TEXT_HEAD},''),text.byte_length FROM paging_turns turn
                 JOIN paging_texts text ON text.session_id=turn.session_id
                   AND text.owner_id=turn.final_item_id AND text.field='text'
                 LEFT JOIN paging_text_parts part ON part.text_id=text.id AND part.position=0
                 WHERE turn.session_id=?1 AND turn.id=?2"
            ),
            params![session, turn],
            |row| Ok(head(row.get(0)?, row.get(1)?)),
        )
        .optional()
        .map_err(|error| error.to_string())
}

/// A text's head as read, and whether the stored text goes on past it.
fn head(text: String, byte_length: i64) -> (String, bool) {
    let longer = usize::try_from(byte_length).is_ok_and(|length| length > text.len());
    (text, longer)
}

/// A pointer to one immutable message, independent of history paging and later Turns.
pub(super) fn message_lookup(session: &str, item: &str) -> String {
    format!(
        "read_session with session_id `{session}` and after `message:{item}:0`. Follow next until absent."
    )
}

/// Read one bounded piece of a final reply or a report sent to this caller.
/// A steer can settle between pages. Its status prefix is not message content,
/// so offsets always count from the first byte of the sender's literal text.
fn read_report(
    db: &Connection,
    scope: &CallerScope,
    cursor: &str,
    room: usize,
    reply: &mut AgentSessionRead,
) -> Result<(), AgentCallFailure> {
    let bad_cursor =
        || invalid("Use the message cursor and Session from the original report or its next page.");
    let (item, offset) = cursor.split_once(':').ok_or_else(bad_cursor)?;
    let offset = offset
        .parse::<i64>()
        .ok()
        .filter(|n| *n >= 0)
        .ok_or_else(bad_cursor)?;
    let (turn_id, kind, text_id, length, preview): (String, String, String, i64, String) = db.query_row(
        r#"SELECT item.turn_id,item.kind,text.id,text.byte_length,text.preview
         FROM paging_items item
         JOIN paging_turns turn ON turn.id=item.turn_id AND turn.session_id=item.session_id
         JOIN paging_texts text ON text.owner_id=item.id AND text.session_id=item.session_id AND text.field='text'
         WHERE item.session_id=?1 AND item.id=?2 AND item.completed AND (
            (turn.final_item_id=item.id AND item.kind='"assistantMessage"' AND item.child_item_id IS NULL)
            OR (?1=?3 AND item.kind IN ('"userMessage"','"notice"')
                AND json_type(item.header,'$.senderSessionId')='text'))"#,
        params![reply.session_id,item,scope.session_id],
        |row| Ok((row.get(0)?, row.get(1)?,row.get(2)?,row.get(3)?,row.get(4)?)),
    ).optional().map_err(|_| endpoint_error())?.ok_or_else(bad_cursor)?;
    let prefix = if kind == r#""notice""# {
        super::steering::notice_status(&preview).ok_or_else(bad_cursor)?;
        preview.find("\n\n").ok_or_else(bad_cursor)? + 2
    } else {
        0
    };
    let start = offset
        .checked_add(prefix as i64)
        .filter(|start| *start < length)
        .ok_or_else(bad_cursor)?;
    // The (text_id, start_byte) index seeks directly to one 64 KiB part.
    let (base, part): (i64, String) = db
        .query_row(
            "SELECT start_byte,content FROM paging_text_parts
         WHERE text_id=?1 AND start_byte<=?2 ORDER BY start_byte DESC LIMIT 1",
            params![text_id, start],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .map_err(|_| endpoint_error())?;
    let tail = part
        .get(usize::try_from(start - base).map_err(|_| bad_cursor())?..)
        .ok_or_else(bad_cursor)?;
    let mut message = AgentMessage {
        turn_id,
        role: if kind == r#""assistantMessage""# {
            AgentMessageRole::Assistant
        } else {
            AgentMessageRole::Agent
        },
        text: String::new(),
        truncated: true,
    };
    let available = room.saturating_sub(encoded_size(&message));
    message.text = cut(tail, AGENT_TEXT_CHARACTERS, available).0;
    if message.text.is_empty() {
        return Err(endpoint_error());
    }
    message.truncated = start + (message.text.len() as i64) < length;
    if message.truncated {
        reply.next = Some(format!(
            "message:{item}:{}",
            offset + message.text.len() as i64
        ));
    }
    reply.messages.push(message);
    Ok(())
}

struct MessageRow {
    position: u32,
    turn_id: String,
    role: AgentMessageRole,
    text: String,
    truncated: bool,
}

/// A Session's own completed user and assistant messages after `after`, by
/// position, through the partial index of exactly those Items.
fn message_rows(
    connection: &Connection,
    session: &str,
    after: Option<u32>,
    limit: u32,
) -> Result<Vec<MessageRow>, String> {
    let mut statement = connection
        .prepare(&format!(
            "SELECT item.position,item.turn_id,item.kind,coalesce({TEXT_HEAD},''),
                    coalesce(text.byte_length,0)
             FROM paging_items item
             LEFT JOIN paging_texts text ON text.session_id=item.session_id
               AND text.owner_id=item.id AND text.field='text'
             LEFT JOIN paging_text_parts part ON part.text_id=text.id AND part.position=0
             WHERE item.session_id=?1 AND item.position>?2 AND {}
             ORDER BY item.position LIMIT ?3",
            super::history_store::MESSAGE_ITEMS
        ))
        .map_err(|error| error.to_string())?;
    let rows = statement
        .query_map(
            params![session, after.map_or(-1, i64::from), limit],
            |row| {
                let kind: String = row.get(2)?;
                let (text, truncated) = head(row.get(3)?, row.get(4)?);
                Ok(MessageRow {
                    position: row.get(0)?,
                    turn_id: row.get(1)?,
                    role: if kind == "\"userMessage\"" {
                        AgentMessageRole::User
                    } else {
                        AgentMessageRole::Assistant
                    },
                    text,
                    truncated,
                })
            },
        )
        .map_err(|error| error.to_string())?;
    rows.collect::<Result<_, _>>()
        .map_err(|error| error.to_string())
}

fn capabilities(
    state: &State,
    scope: &CallerScope,
    delegation: AgentDelegationLimits,
    call: CapabilitiesCall,
) -> Result<AgentCapabilities, AgentCallFailure> {
    let session = state
        .sessions
        .get(&scope.session_id)
        .ok_or(AgentCallFailure::InvalidCredential)?;
    // The calling Turn's settings, which `start_session` and `stop_session`
    // hold the caller to, not those the user chose for its next Turn.
    let latest = session.detail.turns.last();
    let selection = latest.map(|turn| &turn.model_selection);
    let modes = latest.and_then(|turn| turn.work_modes.as_ref());
    let offset = call.model_offset.unwrap_or_default();
    if call.model_offset.is_some() && call.provider_instance.is_none() {
        return Err(invalid("Specify provider_instance with model_offset."));
    }
    let mut providers = Vec::new();
    for check in state.provider_checks.values() {
        if call
            .provider_instance
            .as_ref()
            .is_some_and(|id| id != &check.provider_instance)
        {
            continue;
        }
        let current = selection
            .filter(|_| check.provider_instance == scope.provider_instance)
            .map(|s| s.model.as_str());
        providers.push(provider(
            check,
            &super::hidden_models::of(state, &check.provider_instance),
            current,
            offset,
            call.provider_instance.is_some(),
        ));
    }
    if call.provider_instance.is_some() && providers.is_empty() {
        return Err(invalid(
            "Unknown provider_instance. Call capabilities without arguments.",
        ));
    }
    let mut reply = AgentCapabilities {
        caller: AgentCaller {
            session_id: session.summary.id.clone(),
            provider_instance: scope.provider_instance.clone(),
            provider: session.summary.provider.clone(),
            model: selection.map(|selection| selection.model.clone()),
            effort: selection.and_then(|selection| selection.effort.clone()),
            runtime_mode: modes.map(|modes| modes.runtime_mode.clone()),
            interaction_mode: modes.map(|modes| modes.interaction_mode),
        },
        providers,
        wait_max_seconds: call_seconds(state, scope),
        delegation,
    };
    // Very long catalog labels or multiple profiles can exceed even a short page.
    // Preserve provider discovery and never return a cursor that cannot advance.
    while encoded_size(&reply) > AGENT_RESULT_BYTES {
        let Some(page) = reply
            .providers
            .iter_mut()
            .filter(|p| !p.models.is_empty())
            .max_by_key(|p| p.models.len())
        else {
            let message = if call.provider_instance.is_none() && reply.providers.len() > 1 {
                "Provider metadata exceeds the reply limit. Specify one provider_instance."
            } else {
                "Provider metadata exceeds the reply limit."
            };
            return Err(invalid(message));
        };
        page.models.pop();
        if page.models.is_empty() && call.provider_instance.is_some() {
            let without_models = encoded_size(&reply);
            let message = if without_models > AGENT_RESULT_BYTES {
                "Provider metadata exceeds the reply limit."
            } else {
                "This model exceeds the reply limit. Advance model_offset by one."
            };
            return Err(invalid(message));
        }
        page.omitted_models += 1;
        page.next_model_offset = Some(offset + page.models.len());
    }
    Ok(reply)
}

fn provider(
    check: &ProviderCheck,
    hidden: &bytebite_code_contracts::HiddenModels,
    current: Option<&str>,
    offset: usize,
    detailed: bool,
) -> AgentProvider {
    let models = check
        .availability
        .as_ref()
        .map(|availability| &availability.models)
        .or(check
            .last_successful_catalog
            .as_ref()
            .map(|catalog| &catalog.models));
    let available = check.availability.is_some() && check.error.is_none() && !check.checking;
    let models: Vec<_> = models
        .into_iter()
        .flatten()
        .filter(|model| !hidden.hides(model))
        .collect();
    let active = |model: &&&bytebite_code_contracts::ModelInfo| Some(model.id.as_str()) == current;
    let listed: Vec<_> = models
        .iter()
        .filter(active)
        .chain(models.iter().filter(|m| !active(m) && m.is_default))
        .chain(models.iter().filter(|m| !active(m) && !m.is_default))
        .skip(offset)
        .take(AGENT_LISTED_MODELS)
        .map(|model| {
            let efforts = if detailed && available {
                super::agent_session_start::agent_efforts(model)
            } else {
                vec![]
            };
            AgentModel {
                id: model.id.clone(),
                label: model.label.clone(),
                default_effort: efforts
                    .contains(&model.default_effort)
                    .then(|| model.default_effort.clone()),
                efforts,
            }
        })
        .collect();
    let next = offset + listed.len();
    let omitted_models = models.len().saturating_sub(next);
    AgentProvider {
        provider_instance: check.provider_instance.clone(),
        provider: check.provider.clone(),
        available,
        unavailable_reason: (!available).then(|| {
            let reason = check.error.as_deref().unwrap_or(if check.checking {
                "The app is checking this provider."
            } else {
                "This provider has not passed its check."
            });
            cut(reason, LABEL_CHARACTERS, LABEL_BYTES).0
        }),
        omitted_models,
        next_model_offset: (omitted_models > 0).then_some(next),
        models: listed,
        runtime_modes: check
            .work_mode_catalog
            .iter()
            .flat_map(|catalog| &catalog.runtime_modes)
            .map(|mode| mode.id.clone())
            .collect(),
    }
}
