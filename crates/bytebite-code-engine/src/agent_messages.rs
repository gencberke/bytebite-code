//! `send_message` (GEN-301): an agent's message to any Session, its own
//! included. The target's provider receives the literal text as it would
//! the user's; the app records which Session sent it on the Item or queued
//! entry. How the message goes in (steered, a started Turn or queued), the
//! permission ceiling and the commit with its receipt share one hold of the
//! engine lock, so messages to one Session commit in one order and each
//! appears once. A started Turn first makes the version check the user's
//! Send makes, off the lock, and is decided again once it returns. An
//! agent's message never releases a held queue. A Turn the owning parent's
//! agent starts on its own child whose task has settled is a new delegated
//! task on that child Session (GEN-69).
use super::admission::{AdmissionPath, CheckedStart, Obstacle};
use super::agent_calls::{
    caller_interaction, caller_level, caller_not_active, endpoint_error, invalid, permission_level,
    session_not_found, wider, working_turn,
};
use super::agent_credentials::{AcceptedCredential, CallerScope, TokenHash};
use super::agent_delegate::{Delegation, delegated_parts};
use super::agent_session_start::{caller_request_id, provider_unavailable};
use super::continuation::FollowUp;
use super::delegated_tasks::{self, DelegatedTask};
use super::delivery_push::from_child;
use super::session_state::SessionState;
use super::steering::{SteerInput, SteerTarget, notice_status};
use super::{
    AdmissionFences, AdmissionResult, Effect, Engine, PreparedVersion, State, StoreRuntimeRegistry,
    history_canonical, id, now,
};
use bytebite_code_contracts::agent_calls::{
    AGENT_MESSAGE_CHARACTERS, AGENT_WAIT_MAX_SECONDS, AgentAdmissionReason, AgentCall,
    AgentCallError, AgentCallFailure, AgentDelivery, AgentErrorCode, AgentSend, AgentSendMode,
    AgentStart, SendMessageCall,
};
use bytebite_code_contracts::{
    CommandReceipt, EngineEvent, EngineUpdate, EntityUpdate, InteractionMode, ModelSelection,
    SteerStatus, TurnStatus, WorkModes,
};
use bytebite_code_provider::{AGENT_SERVER, Provider};
use sha2::{Digest, Sha256};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;
use tokio::sync::broadcast::{Receiver, error::RecvError};

/// The `session_id` by which a delegated child names its parent Session,
/// whose id it is never told.
const PARENT: &str = "parent";

/// Why a message waits that background tasks of an older runtime hold.
const BACKGROUND_HOLD: &str = "Waiting for the Session's background tasks to end";

/// How a message goes into its target, decided under the lock.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Disposition {
    /// Into the target's working Turn, which accepts guidance.
    Steer,
    /// As the first message of a new Turn on the idle target.
    Start,
    /// At the end of the target's queue.
    Queue,
}

/// What a started Turn's entry captured, carried across the version check.
struct Admission {
    caller_turn: String,
    message_hash: [u8; 32],
    fences: AdmissionFences,
    provider: Arc<dyn Provider>,
    provider_instance: String,
    workspace: PathBuf,
}

/// The source and destination Turns of a direct agent start, without retaining its text.
pub(super) struct AgentMessageStart {
    turn_id: String,
    caller_session_id: String,
    caller_turn_id: String,
    message_hash: [u8; 32],
    settings_hash: [u8; 32],
}

fn settings_hash(selection: &ModelSelection, modes: Option<&WorkModes>) -> Option<[u8; 32]> {
    let encoded = serde_json::to_vec(&(selection, modes)).ok()?;
    Some(Sha256::digest(encoded).into())
}

/// A reciprocal cycle is evidence only when each direct start replies from
/// the Turn opened by the preceding message. Queue and steer history cannot
/// prove that provenance, including when the user edited a queued message.
fn repeats_reciprocal_cycle(
    state: &State,
    caller: &str,
    target: &str,
    message_hash: [u8; 32],
    disposition: Disposition,
) -> bool {
    if caller == target || disposition == Disposition::Steer {
        return false;
    }
    let (Some(source), Some(destination)) =
        (state.sessions.get(caller), state.sessions.get(target))
    else {
        return false;
    };
    let queue = &destination.summary.queue;
    if destination.summary.latest_turn_status != TurnStatus::Completed
        || !queue.entries.is_empty()
        || bytebite_code_queue::without_stale_pause(queue).paused
        || !source.summary.queue.entries.is_empty()
    {
        return false;
    }
    let (Some(source_live), Some(target_live)) = (state.live(caller), state.live(target)) else {
        return false;
    };
    let ([Some(a2), Some(a1)], [Some(b2), Some(b1)]) = (
        &source_live.agent_message_starts,
        &target_live.agent_message_starts,
    ) else {
        return false;
    };
    if a2.caller_turn_id != b2.turn_id
        || b2.caller_turn_id != a1.turn_id
        || a1.caller_turn_id != b1.turn_id
        || b1.caller_session_id != caller
        || a2.message_hash != a1.message_hash
        || b2.message_hash != b1.message_hash
        || b2.message_hash != message_hash
        || a2.settings_hash != a1.settings_hash
        || b2.settings_hash != b1.settings_hash
        || next_settings_hash(state, source) != Some(a2.settings_hash)
        || next_settings_hash(state, destination) != Some(b2.settings_hash)
    {
        return false;
    }
    state.store.as_ref().is_some_and(|store| {
        recent_exchange_turns(
            &store.connection,
            caller,
            &[&a2.turn_id, &a1.turn_id, &b1.caller_turn_id],
            true,
        ) && recent_exchange_turns(
            &store.connection,
            target,
            &[&b2.turn_id, &b1.turn_id],
            false,
        )
    })
}

fn next_settings_hash(state: &State, session: &SessionState) -> Option<[u8; 32]> {
    let summary = &session.summary;
    let latest = session.detail.turns.last()?;
    let selection = summary
        .next_model_selection
        .as_ref()
        .unwrap_or(&latest.model_selection);
    let default_modes = state
        .providers
        .adapter(&summary.provider_instance)
        .and_then(|provider| provider.work_mode_catalog())
        .map(|catalog| catalog.default_modes);
    settings_hash(
        selection,
        summary.next_work_modes.as_ref().or(default_modes.as_ref()),
    )
}

fn check_reciprocal_cycle(
    state: &State,
    caller: &str,
    target: &str,
    message_hash: [u8; 32],
    disposition: Disposition,
) -> Result<(), AgentCallFailure> {
    if repeats_reciprocal_cycle(state, caller, target, message_hash, disposition) {
        return Err(invalid(
            "This repeats the same exchange with that Session. End your Turn, or send new information that advances the task.",
        ));
    }
    Ok(())
}

/// At most three indexed Turn headers per Session. A user's steer is a Notice,
/// and any Request, notice or visible independent work breaks the proof. The
/// provider's own compaction is no work, so its notice does not. The
/// optional third Turn seeded the exchange and can contain the original work.
fn recent_exchange_turns(
    connection: &rusqlite::Connection,
    session: &str,
    expected: &[&str],
    working: bool,
) -> bool {
    // Only a single identifiable send fits the exchange. Two tool Items
    // suffice to rule out that proof without walking the rest of the Turn.
    let Ok(mut statement) = connection.prepare_cached(
        r#"SELECT recent.id, recent.status,
                  (recent.notice_count=0 OR recent.notice_count=(
                       SELECT COUNT(*) FROM paging_items
                       WHERE session_id=?1 AND turn_id=recent.id AND kind='"notice"'
                       AND child_item_id IS NULL
                       AND json_extract(header, '$.inlineCompaction') IS NOT NULL))
                      AND recent.request_count=0,
                  EXISTS(SELECT 1 FROM paging_items
                         WHERE session_id=?1 AND turn_id=recent.id
                         AND kind IN ('"commandExecution"','"fileChange"','"webSearch"','"plan"','"subagent"')),
                  (SELECT COUNT(*)=0 OR (COUNT(*)=1 AND MAX(is_send)=1)
                   FROM (
                       SELECT CASE item.kind
                           WHEN '"mcpToolCall"' THEN title.preview=?3 AND title.byte_length=length(?3)
                           WHEN '"tool"' THEN title.preview=?4 AND title.byte_length=length(?4)
                               AND json_extract(item.header, '$.work.action.kind')='mcp'
                               AND json_extract(item.header, '$.work.action.target')=?3
                           END AS is_send
                       FROM paging_items AS item
                       LEFT JOIN paging_texts AS title
                         ON title.session_id=item.session_id AND title.owner_id=item.id AND title.field='title'
                       WHERE item.session_id=?1 AND item.turn_id=recent.id AND item.kind IN ('"tool"','"mcpToolCall"')
                       LIMIT 2
                   ))
           FROM (SELECT id, status, notice_count, request_count, position FROM paging_turns
                 WHERE session_id=?1 ORDER BY position DESC LIMIT ?2) AS recent
           ORDER BY recent.position DESC"#,
    ) else {
        return false;
    };
    // Codex joins the MCP server and tool names. Claude keeps the raw tool name
    // and a normalized MCP action. Other generic tool titles alone are ambiguous.
    let Ok(mut rows) = statement.query(rusqlite::params![
        session,
        expected.len() as i64,
        format!("{AGENT_SERVER}.send_message"),
        format!("mcp__{AGENT_SERVER}__send_message"),
    ]) else {
        return false;
    };
    expected.iter().enumerate().all(|(position, expected_id)| {
        let Some(row) = rows.next().ok().flatten() else {
            return false;
        };
        let status = if position == 0 && working {
            "\"working\""
        } else {
            "\"completed\""
        };
        row.get::<_, String>(0)
            .is_ok_and(|id| id.as_str() == *expected_id)
            && row.get::<_, String>(1).is_ok_and(|value| value == status)
            && row.get::<_, bool>(2).unwrap_or(false)
            && (position == 2
                || (row.get::<_, bool>(3).is_ok_and(|independent| !independent)
                    && row.get::<_, bool>(4).unwrap_or(false)))
    })
}

/// The parts of a message's commit that differ by disposition.
struct Prepared {
    changes: Vec<EntityUpdate>,
    effect: Option<Effect>,
    reply: AgentSend,
    /// The delegated task a started Turn on the caller's own child opens.
    task: Option<DelegatedTask>,
}

impl Engine {
    /// Commit the message, then, for a steer, wait within the call's bound
    /// for the provider's answer. The subscription comes first so that the
    /// answer cannot pass unseen between the commit and the wait. A steer
    /// into the caller's own Turn is not waited for: its provider may take
    /// it only once this call has returned. Nor is a child's message to the
    /// parent that delegated it.
    pub(super) async fn agent_send_message(
        &self,
        credential: &AcceptedCredential,
        send: SendMessageCall,
    ) -> Result<AgentSend, AgentCallFailure> {
        let events = self.0.updates.subscribe();
        let closing = self.0.agent_credentials.closing();
        let (scope, hash) = (credential.scope.clone(), credential.hash);
        let engine = self.clone();
        let (reply, report) = tokio::task::spawn_blocking(move || {
            let reply = engine.send_now(&scope, &hash, send)?;
            let report = engine.0.lock_state().is_ok_and(|state| {
                parent_of(&state, &scope).is_ok_and(|parent| parent == reply.session_id)
            });
            Ok::<_, AgentCallFailure>((reply, report))
        })
        .await
        .unwrap_or_else(|_| Err(endpoint_error()))?;
        // A replay reports the steer as it stands now (its first call waited).
        // A child's report to its parent is not waited for either: a
        // provider may read it only at its next step, and the child would
        // stand still until then (34 s measured on Claude Code).
        if reply.replayed || report || reply.session_id == credential.scope.session_id {
            return Ok(reply);
        }
        Ok(self.steer_answer(reply, events, closing).await)
    }

    /// Runs on a blocking thread: a started Turn's version check in between
    /// holds no lock.
    fn send_now(
        &self,
        scope: &CallerScope,
        hash: &TokenHash,
        mut send: SendMessageCall,
    ) -> Result<AgentSend, AgentCallFailure> {
        if send.message.trim().is_empty() {
            return Err(invalid("Give the message some text."));
        }
        if send.message.chars().count() > AGENT_MESSAGE_CHARACTERS {
            return Err(invalid(format!(
                "A message is at most {AGENT_MESSAGE_CHARACTERS} characters."
            )));
        }
        caller_request_id(send.request_id.as_deref())?;
        let mode = send.mode.unwrap_or_default();
        // Hashed before the lock: a message can be up to the endpoint's 1 MiB.
        let named_digest = send.request_id.as_ref().map(|_| digest(&send, mode));
        let message_hash = Sha256::digest(send.message.as_bytes());
        let digest;
        let (admission, guard, worker) =
            {
                let mut state = self.0.lock_state().map_err(|_| endpoint_error())?;
                self.check_caller(&state, scope, hash)?;
                let caller_turn = fence(&state, scope)?;
                // Durable IDs keep their original wire digest. A Turn-local
                // retry can use the real parent id learned from the receipt.
                digest = match named_digest {
                    Some(saved) => saved,
                    None => {
                        if send.session_id == PARENT {
                            send.session_id = parent_of(&state, scope)?;
                        }
                        format!("send:{mode:?}:{message_hash:x}:{}", send.session_id)
                    }
                };
                let message_hash = message_hash.into();
                if let Some(replay) = self.replay_message(&mut state, scope, &send, &digest)? {
                    return Ok(replay);
                }
                if send.session_id == PARENT {
                    send.session_id = parent_of(&state, scope)?;
                }
                let disposition = self.disposition(&mut state, scope, &send.session_id, mode)?;
                // Only a user can request manual compaction. Reject before saving
                // an entry: some providers interpret the literal text themselves.
                let instance = &state.sessions[&send.session_id].summary.provider_instance;
                if state.providers.adapter(instance).is_some_and(|provider| {
                    provider.is_user_compaction_command(&send.message, true)
                }) {
                    return Err(invalid("Only the user can request compaction."));
                }
                check_reciprocal_cycle(
                    &state,
                    &scope.session_id,
                    &send.session_id,
                    message_hash,
                    disposition,
                )?;
                if disposition != Disposition::Start {
                    return self.commit_message(&mut state, scope, &send, digest, disposition);
                }
                // A Turn started on the caller's own settled child is a task.
                if settled_child_of(&state, scope, &send.session_id) {
                    self.check_delegation_limits(&mut state, scope)?;
                }
                let session = &state.sessions[&send.session_id];
                let provider_instance = session.summary.provider_instance.clone();
                let workspace = PathBuf::from(&session.detail.workspace);
                let Some(provider) = state
                    .providers
                    .adapter(&provider_instance)
                    .map(|adapter| adapter.for_turn())
                else {
                    return Err(provider_unavailable(
                        "That Session's provider instance is gone; only the user can continue it.",
                    ));
                };
                let fences = AdmissionFences::capture(&state, &provider_instance);
                let registry = Arc::new(StoreRuntimeRegistry::new(
                    Arc::downgrade(&self.0),
                    provider_instance.clone(),
                ));
                let admission = Self::begin_admission(
                    &mut state,
                    Arc::downgrade(&self.0),
                    provider.clone(),
                    workspace.clone(),
                    Some(registry),
                    Some(&send.session_id),
                    None,
                );
                let (guard, worker) = match admission {
                    Ok((guard, worker)) => (Some(guard), Ok(worker)),
                    Err(error) => (None, Err(error)),
                };
                (
                    Admission {
                        caller_turn,
                        message_hash,
                        fences,
                        provider,
                        provider_instance,
                        workspace,
                    },
                    guard,
                    worker,
                )
            };
        let result = match worker {
            Ok(worker) => Self::finish_admission(worker),
            Err(error) => AdmissionResult::Unavailable(error),
        };
        let reply = self.send_checked(scope, hash, &send, digest, mode, admission, result);
        // The admission's entry is removed under the lock, so only now.
        drop(guard);
        reply
    }

    /// The second hold of the lock, once a started Turn's version check has
    /// returned: the caller, its Turn and the target are read again, and the
    /// message goes in as the target now allows.
    #[allow(clippy::too_many_arguments)]
    fn send_checked(
        &self,
        scope: &CallerScope,
        hash: &TokenHash,
        send: &SendMessageCall,
        digest: String,
        mode: AgentSendMode,
        admission: Admission,
        result: AdmissionResult,
    ) -> Result<AgentSend, AgentCallFailure> {
        let mut state = self.0.lock_state().map_err(|_| endpoint_error())?;
        if self.check_caller(&state, scope, hash).is_err()
            || fence(&state, scope).ok().as_ref() != Some(&admission.caller_turn)
        {
            return Err(caller_not_active());
        }
        if let Some(replay) = self.replay_message(&mut state, scope, send, &digest)? {
            return Ok(replay);
        }
        let disposition = self.disposition(&mut state, scope, &send.session_id, mode)?;
        check_reciprocal_cycle(
            &state,
            &scope.session_id,
            &send.session_id,
            admission.message_hash,
            disposition,
        )?;
        match disposition {
            Disposition::Start => {
                self.commit_started(&mut state, scope, send, digest, admission, result)
            }
            other => self.commit_message(&mut state, scope, send, digest, other),
        }
    }

    /// The first receipt of this caller's `request_id`, with a steer's
    /// status as it stands now.
    fn replay_message(
        &self,
        state: &mut State,
        scope: &CallerScope,
        send: &SendMessageCall,
        digest: &str,
    ) -> Result<Option<AgentSend>, AgentCallFailure> {
        let saved: Option<AgentSend> =
            self.saved_receipt(state, scope, send.request_id.as_deref(), digest)?;
        Ok(saved.map(|mut receipt| {
            receipt.replayed = true;
            if receipt.delivery == AgentDelivery::Steered {
                let _ = steer_status(state, &mut receipt);
            }
            receipt
        }))
    }

    /// How the message goes in, and whether the caller may send it there:
    /// the target's permission level and interaction mode for that work may
    /// not be wider than the caller's, unless the target is the parent that
    /// delegated the caller.
    fn disposition(
        &self,
        state: &mut State,
        scope: &CallerScope,
        target: &str,
        mode: AgentSendMode,
    ) -> Result<Disposition, AgentCallFailure> {
        if !state.sessions.contains_key(target) || state.deleting_sessions.contains(target) {
            return Err(session_not_found(target));
        }
        if state.is_side_chat(target) || state.is_side_chat(&scope.session_id) {
            return Err(invalid(
                "Side chat does not exchange messages with other Sessions.",
            ));
        }
        if state.archived(target) {
            return Err(AgentCallError::new(
                AgentErrorCode::SessionArchived,
                "That Session is archived and takes no messages. The user can restore it.",
            )
            .into());
        }
        if self.load_latest_turn(state, target).is_err() {
            return Err(endpoint_error());
        }
        let session = &state.sessions[target];
        if target == scope.session_id && session.self_input_item.is_some() {
            return Err(invalid(
                "This Turn already received a message from itself. Do not send another to yourself.",
            ));
        }
        let latest = session.detail.turns.last();
        let steerable = accepts_guidance(state, target);
        let idle = latest.is_none_or(|turn| !turn.status.is_active());
        let queue = &session.summary.queue;
        let held = bytebite_code_queue::without_stale_pause(queue).paused;
        let can_start = idle && queue.entries.is_empty() && !held;
        let disposition = match mode {
            AgentSendMode::Steer if steerable => Disposition::Steer,
            AgentSendMode::Steer => {
                return Err(AgentCallError::new(
                    AgentErrorCode::NotSteerable,
                    "That Session has no working Turn that accepts guidance now. \
                     Send with mode auto or queue instead.",
                )
                .into());
            }
            // With nothing ahead of it, Queue would start this Turn right
            // away. Admit it as the parent's new task so the same limits,
            // result delivery and Stop apply as for Auto.
            AgentSendMode::Queue if can_start && settled_child_of(state, scope, target) => {
                Disposition::Start
            }
            AgentSendMode::Auto if steerable => Disposition::Steer,
            AgentSendMode::Auto if can_start => Disposition::Start,
            AgentSendMode::Auto | AgentSendMode::Queue => Disposition::Queue,
        };
        // The modes the message works in: the working Turn's for a steer,
        // otherwise those the target's next Turn starts with.
        let instance = &session.summary.provider_instance;
        let catalog = state
            .providers
            .adapter(instance)
            .and_then(|adapter| adapter.work_mode_catalog());
        let target_modes: Option<WorkModes> = match disposition {
            Disposition::Steer => latest.and_then(|turn| turn.work_modes.clone()),
            _ => session.summary.next_work_modes.clone(),
        }
        .or_else(|| catalog.map(|catalog| catalog.default_modes));
        let caller = state
            .sessions
            .get(&scope.session_id)
            .and_then(|caller| caller.detail.turns.last());
        let caller_modes = caller.and_then(|turn| turn.work_modes.as_ref());
        let caller_plan = caller_interaction(state, &scope.provider_instance, caller_modes)
            == InteractionMode::Plan;
        let target_plan = target_modes
            .as_ref()
            .is_some_and(|modes| modes.interaction_mode == InteractionMode::Plan);
        // A delegated child reports to the parent that delegated it whatever
        // their levels (owner, 2026-12-08): the parent takes its result the
        // same way, and the message goes in marked as the task's, not as
        // work the user sent.
        let report = parent_of(state, scope).is_ok_and(|parent| parent == target);
        if session.summary.delegated_by.is_some()
            && !report
            && permission_level(state, instance, target_modes.as_ref())
                == Some(bytebite_code_contracts::PermissionLevel::ApprovalRequired)
        {
            return Err(AgentCallError::new(
                AgentErrorCode::PermissionEscalationDenied,
                "A delegated task cannot run in Ask. Choose another task or start a new one.",
            )
            .into());
        }
        if !report
            && (wider(
                permission_level(state, instance, target_modes.as_ref()),
                caller_level(state, &scope.provider_instance, caller_modes),
            ) || (caller_plan && !target_plan))
        {
            return Err(AgentCallError::new(
                AgentErrorCode::PermissionEscalationDenied,
                "That Session would work at a wider permission level or interaction mode than \
                 yours; only the user can send it work.",
            )
            .into());
        }
        Ok(disposition)
    }

    /// A steer or a queued entry: no version check, so it commits in the
    /// hold of the lock that chose it.
    fn commit_message(
        &self,
        state: &mut State,
        scope: &CallerScope,
        send: &SendMessageCall,
        digest: String,
        disposition: Disposition,
    ) -> Result<AgentSend, AgentCallFailure> {
        let prepared = match disposition {
            Disposition::Steer => self.steered(state, scope, send)?,
            _ => self.queued(state, scope, send)?,
        };
        self.commit(state, scope, send, digest, prepared, None)
    }

    fn steered(
        &self,
        state: &State,
        scope: &CallerScope,
        send: &SendMessageCall,
    ) -> Result<Prepared, AgentCallFailure> {
        let session = &state.sessions[&send.session_id];
        let Some(turn) = session.detail.turns.last() else {
            return Err(endpoint_error());
        };
        if let Err(message) = state.admit_while_updating(&session.summary.provider_instance) {
            return Err(self.refusal(
                Obstacle::ProviderUpdating(message),
                &session.summary.provider,
            ));
        }
        let mut receipt = command_receipt(&send.session_id);
        let mut changes = vec![];
        let effect = self.steer(
            state,
            &mut receipt,
            &mut changes,
            SteerTarget {
                session_id: send.session_id.clone(),
                turn_id: turn.id.clone(),
                provider_instance: session.summary.provider_instance.clone(),
            },
            SteerInput::AgentMessage {
                text: send.message.clone(),
                sender: scope.session_id.clone(),
            },
        );
        if !receipt.accepted {
            // Chosen as steerable under this hold of the lock, so only a
            // limit of the history itself refuses it here.
            return Err(AgentCallError::new(
                AgentErrorCode::NotSteerable,
                receipt
                    .error
                    .unwrap_or_else(|| "That Turn does not accept guidance now.".into()),
            )
            .into());
        }
        let message_id = attribute_item(&mut changes, &scope.session_id)?;
        Ok(Prepared {
            changes,
            effect,
            reply: AgentSend {
                session_id: send.session_id.clone(),
                message_id,
                delivery: AgentDelivery::Steered,
                turn_id: Some(turn.id.clone()),
                steer: Some(SteerStatus::Submitting),
                steer_reason: None,
                held: None,
                task_id: None,
                replayed: false,
            },
            task: None,
        })
    }

    /// The message at the end of the target's queue with the target's next
    /// model selection and work modes, as the user's queued message takes
    /// them. A held queue stays held.
    fn queued(
        &self,
        state: &State,
        scope: &CallerScope,
        send: &SendMessageCall,
    ) -> Result<Prepared, AgentCallFailure> {
        let session = &state.sessions[&send.session_id];
        let instance = &session.summary.provider_instance;
        if let Err(message) = state.admit_while_updating(instance) {
            return Err(self.refusal(
                Obstacle::ProviderUpdating(message),
                &session.summary.provider,
            ));
        }
        // On an idle Session nothing would start the entry: it is refused
        // as a started Turn would be, rather than queued to be held.
        if !session.summary.latest_turn_status.is_active()
            && let Some(refusal) = self.cannot_run(state, &send.session_id)
        {
            return Err(refusal);
        }
        if state.providers.is_retired(instance) {
            return Err(provider_unavailable(
                "That Session's provider instance is gone; only the user can continue it.",
            ));
        }
        let Some(selection) = session.summary.next_model_selection.clone().or_else(|| {
            session
                .detail
                .turns
                .last()
                .map(|turn| turn.model_selection.clone())
        }) else {
            return Err(endpoint_error());
        };
        let entry_id = id();
        let mut receipt = command_receipt(&send.session_id);
        let mut changes = vec![];
        let effect = self.decide_queue_command(
            state,
            &mut receipt,
            &mut changes,
            send.session_id.clone(),
            bytebite_code_queue::Command::Enqueue {
                stopping_turn_id: None,
                attachments: None,
                skills: vec![],
                entry_id: entry_id.clone(),
                text: send.message.clone(),
                selection,
                timestamp: now(),
            },
        );
        if !receipt.accepted {
            // A worktree still being made, or a model or work mode the
            // provider no longer offers.
            let error = receipt.error.unwrap_or_default();
            let reason = if session.summary.worktree.is_some() && error.contains("worktree") {
                AgentAdmissionReason::WorkspaceUnavailable
            } else {
                AgentAdmissionReason::ProviderChanged
            };
            return Err(not_admitted(error, reason));
        }
        let mut held = None;
        for change in &mut changes {
            if let EntityUpdate::SessionChanged { session } = change
                && session.id == send.session_id
            {
                for entry in &mut session.queue.entries {
                    if entry.id == entry_id {
                        entry.sender_session_id = Some(scope.session_id.clone());
                    }
                }
                if session.queue.paused {
                    held = session.queue.pause_reason.clone().or(Some(String::new()));
                }
            }
        }
        Ok(Prepared {
            changes,
            effect,
            reply: AgentSend {
                session_id: send.session_id.clone(),
                message_id: entry_id,
                delivery: AgentDelivery::Queued,
                turn_id: None,
                steer: None,
                steer_reason: None,
                held,
                task_id: None,
                replayed: false,
            },
            task: None,
        })
    }

    /// Why the target could not run a new Turn now, as the user's Send
    /// would find: recovery pending, a worktree not made or still cleaned
    /// up, or a provider conversation never confirmed.
    pub(super) fn cannot_run(&self, state: &State, target: &str) -> Option<AgentCallFailure> {
        let session = &state.sessions[target];
        if let Some(error) = &state.runtime_recovery_error {
            return Some(self.refusal(
                Obstacle::RecoveryFailed(error.to_string()),
                &session.summary.provider,
            ));
        }
        if Self::not_created(&session.summary).is_some() {
            return Some(not_admitted(
                "That Session's worktree was not created; the user's next message makes it.".into(),
                AgentAdmissionReason::WorkspaceUnavailable,
            ));
        }
        if state.recovering_worktrees.contains(target) {
            return Some(not_admitted(
                "That Session is still cleaning up its worktree.".into(),
                AgentAdmissionReason::WorkspaceUnavailable,
            ));
        }
        if session.detail.provider_conversation_reference.is_none() {
            return Some(not_admitted(
                "That Session's provider conversation was never confirmed, so it cannot be \
                 continued."
                    .into(),
                AgentAdmissionReason::ConversationUnavailable,
            ));
        }
        None
    }

    /// A Turn the message starts on the idle target, through the checks the
    /// user's Send makes. Any obstacle is `not_admitted` and commits nothing.
    fn commit_started(
        &self,
        state: &mut State,
        scope: &CallerScope,
        send: &SendMessageCall,
        digest: String,
        admission: Admission,
        result: AdmissionResult,
    ) -> Result<AgentSend, AgentCallFailure> {
        let session = &state.sessions[&send.session_id];
        let provider = session.summary.provider.clone();
        if let Some(refusal) = self.cannot_run(state, &send.session_id) {
            return Err(refusal);
        }
        let mut receipt = command_receipt(&send.session_id);
        let mut changes = vec![];
        let effect = self.send_follow_up(
            state,
            &mut receipt,
            &mut changes,
            send.session_id.clone(),
            send.message.clone(),
            None,
            vec![],
            FollowUp::AgentMessage,
        );
        let Some(mut effect) = effect.filter(|_| receipt.accepted) else {
            let error = receipt.error.unwrap_or_default();
            let obstacle = match state.admit_while_updating(&admission.provider_instance) {
                Err(message) => Obstacle::ProviderUpdating(message),
                Ok(()) => match state.admit_during_branch_switch(&session.summary.workspace) {
                    Err(message) => Obstacle::SavedTargetUnavailable(message),
                    // The target's next model or work mode is no longer offered.
                    Ok(()) => {
                        return Err(not_admitted(error, AgentAdmissionReason::ProviderChanged));
                    }
                },
            };
            return Err(self.refusal(obstacle, &provider));
        };
        let Effect::Start {
            launch, request, ..
        } = &effect
        else {
            return Err(endpoint_error());
        };
        let obstacle = state
            .obstacle_after_check(&CheckedStart {
                path: AdmissionPath::AgentStart,
                fences: &admission.fences,
                checked_instance: &admission.provider_instance,
                provider_instance: &launch.provider_instance,
                result: &result,
                draft: Default::default(),
            })
            .or_else(|| {
                (launch.workspace != admission.workspace).then(|| {
                    Obstacle::SavedTargetUnavailable(
                        "The session workspace no longer exists or has changed".into(),
                    )
                })
            });
        if let Some(obstacle) = obstacle {
            return Err(self.refusal(obstacle, &provider));
        }
        let prepared = PreparedVersion {
            workspace: admission.workspace,
            model_selection: Some(request.model_selection.clone()),
            work_modes: request.work_modes.clone(),
            provider: admission.provider,
            provider_instance: admission.provider_instance,
            fences: admission.fences,
            result,
            generate_title: true,
        };
        // Background tasks of an older runtime keep it, as for the user's
        // Send: the message waits in the queue until they end.
        if self.must_wait_for_background(state, &send.session_id, launch, &prepared) {
            let mut queued = self.queued(state, scope, send)?;
            queued.reply.held = queued
                .reply
                .held
                .or_else(|| Some(BACKGROUND_HOLD.to_string()));
            queued.effect = Some(Effect::HoldQueueForTasks {
                session_id: send.session_id.clone(),
            });
            return self.commit(state, scope, send, digest, queued, None);
        }
        let turn_id = match &effect {
            Effect::Start { turn_id, .. } => turn_id.clone(),
            _ => return Err(endpoint_error()),
        };
        let message_start = settings_hash(&request.model_selection, request.work_modes.as_ref())
            .map(|settings_hash| AgentMessageStart {
                turn_id: turn_id.clone(),
                caller_session_id: scope.session_id.clone(),
                caller_turn_id: admission.caller_turn.clone(),
                message_hash: admission.message_hash,
                settings_hash,
            });
        let message_id = attribute_item(&mut changes, &scope.session_id)?;
        // A child's message to its parent opens the Turn as written and
        // reaches the provider as the app's text naming its task (D-79).
        if let Effect::Start { request, .. } = &mut effect
            && !request.compaction
            && let Some(text) = from_child(
                state,
                &send.session_id,
                &scope.session_id,
                &send.message,
                &message_id,
                false,
            )
        {
            request.text = text;
        }
        let task = if settled_child_of(state, scope, &send.session_id) {
            self.check_delegation_limits(state, scope)?;
            Some(self.follow_up_task(state, scope, send, &admission.caller_turn, &mut changes)?)
        } else {
            None
        };
        let started = Prepared {
            changes,
            effect: Some(effect),
            reply: AgentSend {
                session_id: send.session_id.clone(),
                message_id,
                delivery: AgentDelivery::Started,
                turn_id: Some(turn_id),
                steer: None,
                steer_reason: None,
                held: None,
                task_id: task.as_ref().map(|task| task.id.clone()),
                replayed: false,
            },
            task,
        };
        let reply = self.commit(state, scope, send, digest, started, Some(prepared))?;
        state.update_live(&send.session_id, |live| {
            live.agent_message_starts[1] = live.agent_message_starts[0].take();
            live.agent_message_starts[0] = message_start;
        });
        Ok(reply)
    }

    /// The delegated task of the Turn `changes` starts on the caller's own
    /// child, whose earlier task has settled: its child entry in the
    /// caller's working Turn joins the changes and the child's lineage
    /// names it. The child keeps its conversation, so the message is the
    /// whole brief; the role and workspace are the earlier task's.
    fn follow_up_task(
        &self,
        state: &mut State,
        scope: &CallerScope,
        send: &SendMessageCall,
        caller_turn: &str,
        changes: &mut Vec<EntityUpdate>,
    ) -> Result<DelegatedTask, AgentCallFailure> {
        let child = &state.sessions[&send.session_id];
        let Some(turn) = changes.iter().find_map(|change| match change {
            EntityUpdate::TurnChanged { turn, .. } => Some(turn),
            _ => None,
        }) else {
            return Err(endpoint_error());
        };
        let started = AgentStart {
            session_id: send.session_id.clone(),
            turn_id: turn.id.clone(),
            provider_instance: child.summary.provider_instance.clone(),
            provider: child.summary.provider.clone(),
            model: turn.model_selection.model.clone(),
            effort: turn.model_selection.effort.clone(),
            runtime_mode: turn
                .work_modes
                .as_ref()
                .map(|modes| modes.runtime_mode.clone()),
            interaction_mode: turn.work_modes.as_ref().map(|modes| modes.interaction_mode),
            replayed: false,
        };
        let earlier = match child
            .summary
            .delegated_by
            .as_ref()
            .zip(state.store.as_ref())
            .map(|(lineage, store)| delegated_tasks::by_id(&store.connection, &lineage.task_id))
        {
            Some(Ok(earlier)) => earlier,
            Some(Err(error)) => {
                self.fail_storage_read(state, &error);
                return Err(endpoint_error());
            }
            None => None,
        };
        let child = &state.sessions[&send.session_id];
        let (lineage, entry, task, _) = delegated_parts(
            state,
            scope,
            caller_turn,
            &child.summary.title,
            Delegation::follow_up(&send.message, earlier.as_ref()),
            &started,
            turn.started_at_ms,
        )?;
        let Some(summary) = changes.iter_mut().find_map(|change| match change {
            EntityUpdate::SessionChanged { session } if session.id == send.session_id => {
                Some(session)
            }
            _ => None,
        }) else {
            return Err(endpoint_error());
        };
        summary.delegated_by = Some(lineage);
        changes.push(entry);
        Ok(task)
    }

    /// The message's changes and its receipt in one transaction, then its
    /// effect: the steer sent, the queue kicked or the Turn started.
    fn commit(
        &self,
        state: &mut State,
        scope: &CallerScope,
        send: &SendMessageCall,
        digest: String,
        prepared: Prepared,
        version: Option<PreparedVersion>,
    ) -> Result<AgentSend, AgentCallFailure> {
        let Prepared {
            changes,
            effect,
            reply,
            task,
        } = prepared;
        let payload = serde_json::to_string(&reply).map_err(|_| endpoint_error())?;
        self.commit_agent_mutation(
            state,
            scope,
            send.request_id.as_deref(),
            digest,
            payload,
            changes,
            task.into_iter().collect(),
        )?;
        // A new message ends any offer to continue an interrupted Turn, as
        // the user's Send and queued message do.
        if reply.delivery != AgentDelivery::Steered {
            self.remove_restart(state, &send.session_id);
        }
        let observed = match version.as_ref().map(|version| &version.result) {
            Some(AdmissionResult::Completed(Ok(Some(checked)))) => {
                version.as_ref().map(|version| {
                    (
                        version.provider_instance.clone(),
                        version.fences.check_generation,
                        checked.version.clone(),
                    )
                })
            }
            _ => None,
        };
        if let Some(effect) = effect {
            self.execute(state, effect, version);
        }
        if let Some((instance, generation, version)) = observed {
            self.observe_provider_version(state, &instance, generation, &version);
        }
        Ok(reply)
    }

    /// A steer still submitting when the call committed: wait for the
    /// provider's answer, within the bound every waiting call has, and no
    /// longer than the app runs. The target's summary in each event names
    /// its latest steer, so most events are decided without the lock; it is
    /// taken, on a blocking thread, only when a later steer has replaced
    /// this one, the target went away, or events were missed.
    pub(super) async fn steer_answer(
        &self,
        mut reply: AgentSend,
        mut events: Receiver<EngineEvent>,
        mut closing: tokio::sync::watch::Receiver<bool>,
    ) -> AgentSend {
        let deadline =
            tokio::time::Instant::now() + Duration::from_secs(u64::from(AGENT_WAIT_MAX_SECONDS));
        while reply.steer == Some(SteerStatus::Submitting) {
            tokio::select! {
                event = events.recv() => match event {
                    Ok(event) => match answer_in(&event.update, &reply) {
                        Answer::Unrelated => continue,
                        Answer::Settled(status, reason) => {
                            reply.steer = Some(status);
                            reply.steer_reason = reason;
                            break;
                        }
                        Answer::Read => {}
                    },
                    Err(RecvError::Closed) => break,
                    Err(RecvError::Lagged(_)) => {}
                },
                _ = closing.wait_for(|closing| *closing) => break,
                _ = tokio::time::sleep_until(deadline) => break,
            }
            let engine = self.clone();
            let read = reply.clone();
            match tokio::task::spawn_blocking(move || {
                let state = engine.0.lock_state().ok().filter(|state| !state.closing)?;
                let mut read = read;
                steer_status(&state, &mut read).map(|done| (read, done))
            })
            .await
            {
                Ok(Some((read, done))) => {
                    reply = read;
                    if done {
                        break;
                    }
                }
                // The target is gone, the app is closing or the engine
                // failed: report what is known.
                _ => break,
            }
        }
        reply
    }
}

/// Every message needs the caller's working Turn, at entry and at commit,
/// also one to the caller's own Session (decided by the lead on 2026-12-07,
/// departing from T3 Code, which checks the live caller only for another
/// thread): a runtime and its credential outlive the Turn, so an idle
/// Session's leftover process could otherwise start work the user stopped.
/// The Session that delegated the caller's task, for a message addressed
/// to [`PARENT`].
fn parent_of(state: &State, scope: &CallerScope) -> Result<String, AgentCallFailure> {
    state
        .sessions
        .get(&scope.session_id)
        .and_then(|session| session.summary.delegated_by.as_ref())
        .map(|lineage| lineage.parent_session_id.clone())
        .ok_or_else(|| {
            invalid("Only a delegated task's Session has a parent. Give the Session's id.")
        })
}

/// Whether `target` is the caller's own delegated child with no task
/// running: a Turn the caller's message starts there is a new task.
fn settled_child_of(state: &State, scope: &CallerScope, target: &str) -> bool {
    state.sessions.get(target).is_some_and(|session| {
        session
            .summary
            .delegated_by
            .as_ref()
            .is_some_and(|lineage| lineage.parent_session_id == scope.session_id)
    }) && !state.running_tasks.of_child(target)
}

fn fence(state: &State, scope: &CallerScope) -> Result<String, AgentCallFailure> {
    working_turn(state, &scope.session_id).map(|turn| turn.id)
}

/// Whether the target's working Turn takes guidance now: the provider said
/// so for this Turn, its runtime holds it, and no other steer waits for an
/// answer.
fn accepts_guidance(state: &State, target: &str) -> bool {
    let Some(session) = state.sessions.get(target) else {
        return false;
    };
    let Some(turn) = session.detail.turns.last() else {
        return false;
    };
    turn.status == TurnStatus::Working
        && session.summary.steerable_turn_id.as_deref() == Some(turn.id.as_str())
        && state
            .runtime_turn(target)
            .is_some_and(|running| running.id == turn.id)
        && session
            .summary
            .latest_steer
            .as_ref()
            .is_none_or(|steer| steer.turn_id != turn.id || steer.status != SteerStatus::Submitting)
}

/// The steer's status as the target records it now, and whether that is
/// final; `None` once the target no longer exists. A Session holds only its
/// latest steer, and a later steer is accepted only once this one settled,
/// so a steer the latest no longer names is settled: its notice keeps the
/// outcome, though not a refusal's reason.
fn steer_status(state: &State, reply: &mut AgentSend) -> Option<bool> {
    let session = state.sessions.get(&reply.session_id)?;
    if let Some(steer) = session
        .summary
        .latest_steer
        .as_ref()
        .filter(|steer| steer.item_id == reply.message_id)
    {
        reply.steer = Some(steer.status);
        reply.steer_reason = steer.reason.clone();
        return Some(steer.status != SteerStatus::Submitting);
    }
    let noticed = state
        .store
        .as_ref()
        .and_then(|store| history_canonical::item(&store.connection, &reply.message_id).ok())
        .and_then(|item| notice_status(&item.text));
    if let Some(status) = noticed {
        reply.steer = Some(status);
        reply.steer_reason = None;
    }
    Some(true)
}

/// What an engine event says about a steer's answer.
enum Answer {
    Unrelated,
    /// The target's latest steer is this one, settled.
    Settled(SteerStatus, Option<String>),
    /// Read the target again: a later steer replaced this one, the target
    /// went away or was archived.
    Read,
}

fn answer_in(update: &EngineUpdate, reply: &AgentSend) -> Answer {
    match update {
        EngineUpdate::SessionChanged { session } if session.id == reply.session_id => match session
            .latest_steer
            .as_ref()
            .filter(|steer| steer.item_id == reply.message_id)
        {
            Some(steer) if steer.status == SteerStatus::Submitting => Answer::Unrelated,
            Some(steer) => Answer::Settled(steer.status, steer.reason.clone()),
            None => Answer::Read,
        },
        EngineUpdate::SessionArchived { session_id }
        | EngineUpdate::SessionRemoved { session_id }
            if *session_id == reply.session_id =>
        {
            Answer::Read
        }
        _ => Answer::Unrelated,
    }
}

/// Name the sender on the one Item the message created, and return its id.
fn attribute_item(changes: &mut [EntityUpdate], sender: &str) -> Result<String, AgentCallFailure> {
    changes
        .iter_mut()
        .find_map(|change| match change {
            EntityUpdate::ItemChanged { item, .. } => {
                item.sender_session_id = Some(sender.to_string());
                Some(item.id.clone())
            }
            _ => None,
        })
        .ok_or_else(endpoint_error)
}

/// A receipt the engine's own commands fill; it is not saved.
fn command_receipt(session_id: &str) -> CommandReceipt {
    CommandReceipt {
        provider_profile_id: None,
        project_id: None,
        command_id: format!("agent-message-{}", id()),
        accepted: false,
        session_id: Some(session_id.to_string()),
        turn_id: None,
        error: None,
        archive_blocker: None,
    }
}

fn not_admitted(message: String, reason: AgentAdmissionReason) -> AgentCallFailure {
    AgentCallFailure::Refused(AgentCallError {
        code: AgentErrorCode::NotAdmitted,
        message: format!("{message} Nothing was sent; try again later."),
        retryable: false,
        reason: Some(reason),
    })
}

/// The digest of the call with its tool name and every argument but the
/// `request_id`, the mode as resolved, so `auto` and an omitted mode match.
fn digest(send: &SendMessageCall, mode: AgentSendMode) -> String {
    let call = AgentCall::SendMessage(SendMessageCall {
        request_id: None,
        mode: Some(mode),
        ..send.clone()
    });
    let encoded = serde_json::to_vec(&call).unwrap_or_default();
    Sha256::digest(&encoded)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}
