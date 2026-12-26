//! A delegated task's open Requests as its parent's agent reads and answers
//! them (GEN-69): `task_status` lists them with what they ask, and
//! `task_answer` answers one. The answer is the child Session's own Request
//! answered, through the path the user's answer takes, so the first answer
//! wins and the parent's dock clears as it does for the user's. A question
//! takes any answer it allows. An approval is denied with its plain
//! denial, or allowed once only while the caller's own Turn works at full
//! access outside Plan, where the caller's provider would run any action
//! unasked: the parent never grants what it could not do itself (owner's
//! answer of 2026-12-08, the spec's question 7). Anything else stays the
//! user's, in the parent's chat or the child Session.
use super::agent_calls::{
    LABEL_BYTES, LABEL_CHARACTERS, caller_interaction, caller_level, cut, encoded_size,
    endpoint_error, invalid, working_turn,
};
use super::agent_credentials::CallerScope;
use super::agent_session_start::{REQUEST_ID_BYTES, TASK_ANSWER_RECEIPTS};
use super::delegated_tasks::TaskState;
use super::history_store::{AgentRecords, AgentRequestRecord};
use super::question::valid_answers;
use super::{Engine, State, id};
use bytebite_code_contracts::agent_calls::{
    AGENT_MESSAGE_CHARACTERS, AgentAnswer, AgentCall, AgentCallError, AgentCallFailure,
    AgentDecision, AgentErrorCode, AgentQuestion, AgentQuestionOption, AgentRequestKind,
    AgentTaskAnswer, AgentTaskRequest, TaskAnswerCall,
};
use bytebite_code_contracts::{
    ApprovalOptionKind, ApprovalRequest, CommandReceipt, InteractionMode, PermissionLevel,
    QuestionAnswer, RequestStatus, WorkModes,
};
use rusqlite::OptionalExtension;
use sha2::{Digest, Sha256};
use std::collections::HashSet;

impl Engine {
    /// `task_answer`: one open Request of a running task's child answered,
    /// with its receipt, in one hold of the lock. It needs the caller's
    /// working Turn; a refusal commits nothing and leaves the Request to
    /// the user.
    pub(super) fn task_answer(
        &self,
        state: &mut State,
        scope: &CallerScope,
        call: TaskAnswerCall,
    ) -> Result<AgentTaskAnswer, AgentCallFailure> {
        if call.request_id.is_empty() || call.request_id.len() > REQUEST_ID_BYTES {
            return Err(invalid(
                "Name the Request by the `request_id` task_status lists.",
            ));
        }
        if call.decision.is_some() == call.answers.is_some() {
            return Err(invalid(
                "Give `answers` for a question or `decision` for an approval.",
            ));
        }
        if call
            .answers
            .iter()
            .flatten()
            .any(|answer| answer.text.chars().count() > AGENT_MESSAGE_CHARACTERS)
        {
            return Err(invalid(format!(
                "An answer's text is at most {AGENT_MESSAGE_CHARACTERS} characters."
            )));
        }
        let caller_turn = working_turn(state, &scope.session_id)?;
        // Only a task the caller delegated answers for its receipts.
        let task = self.owned_task(state, scope, &call.task_id)?;
        let key = format!("{TASK_ANSWER_RECEIPTS}{}", call.request_id);
        let digest = digest(&call);
        if let Some(replay) = self.saved_answer(state, scope, &key, &digest)? {
            return Ok(replay);
        }
        if task.state != TaskState::Running {
            return Err(not_open(
                "That task has ended; its child's Requests are the user's.",
            ));
        }
        let child = task.child_session_id;
        // Answering directs the child as a message would: a child working
        // wider than the caller's Turn allows, or out of Plan while the
        // caller is in it, is the user's to answer (sixth outside review).
        if self.child_wider_than_caller(state, scope, &caller_turn, &child)?
            || outside_plan(
                state,
                &child,
                &scope.provider_instance,
                caller_turn.work_modes.as_ref(),
            )
        {
            return Err(AgentCallError::new(
                AgentErrorCode::PermissionEscalationDenied,
                "That task's Session works at a wider permission level than yours; only the user can answer its Requests.",
            )
            .into());
        }
        let Some(request) = state
            .sessions
            .get(&child)
            .and_then(|session| {
                session
                    .requests
                    .get(&call.request_id)
                    .and_then(|index| session.detail.requests.get(*index))
            })
            .cloned()
        else {
            return Err(self.closed_request(state, &child, &call.request_id));
        };
        if !unanswered(&request) {
            return Err(already_answered());
        }
        if user_approval(state, &child, &request) {
            return Err(AgentCallError::new(
                AgentErrorCode::PermissionEscalationDenied,
                "The provider asked the user for approval in Auto. Leave this request open.",
            )
            .into());
        }
        // Recheck the same disclosure limit even for a direct call by ID.
        if call.decision != Some(AgentDecision::Deny) && listed_request(&request, true).truncated {
            return Err(AgentCallError::new(
                AgentErrorCode::PermissionEscalationDenied,
                "The full Request exceeds the agent limit. Leave it to the user.",
            )
            .into());
        }
        let mut receipt = command_receipt(&child);
        let mut changes = vec![];
        let (effect, answer) = match (&request.question, call.decision, &call.answers) {
            (Some(question), None, Some(answers)) => {
                // Text of white space alone is no text: it is neither kept
                // nor taken as free text a question does not allow.
                let answers: Vec<QuestionAnswer> = answers
                    .iter()
                    .map(|answer| QuestionAnswer {
                        question_id: answer.question_id.clone(),
                        option_ids: answer.option_ids.clone(),
                        text: if answer.text.trim().is_empty() {
                            String::new()
                        } else {
                            answer.text.clone()
                        },
                    })
                    .collect();
                if !valid_answers(&question.questions, &answers) {
                    return Err(invalid(
                        "Those answers do not fit the questions: answer each required question once, with its own option_ids, and text only where it allows free text.",
                    ));
                }
                let effect = self.answer_question(
                    state,
                    &mut receipt,
                    &mut changes,
                    child.clone(),
                    request.id.clone(),
                    answers,
                );
                (effect, AgentAnswer::Answered)
            }
            (None, Some(decision), None) => {
                let (kind, answer) = match decision {
                    AgentDecision::Allow => (ApprovalOptionKind::AllowOnce, AgentAnswer::Allowed),
                    AgentDecision::Deny => (ApprovalOptionKind::Deny, AgentAnswer::Denied),
                };
                let option = request
                    .options
                    .iter()
                    .find(|option| option.kind == Some(kind));
                let option = match (decision, option) {
                    (AgentDecision::Allow, Some(option))
                        if may_allow(state, scope, caller_turn.work_modes.as_ref()) =>
                    {
                        option
                    }
                    (AgentDecision::Allow, _) => {
                        return Err(AgentCallError::new(
                            AgentErrorCode::PermissionEscalationDenied,
                            "You may allow only what you could do yourself without asking (full access, not Plan), and only an approval that allows its one action once. The user answers this one; it stays open for them. You may deny it.",
                        )
                        .into());
                    }
                    (AgentDecision::Deny, Some(option)) => option,
                    (AgentDecision::Deny, None) => {
                        return Err(invalid(
                            "This approval offers no plain denial; only the user can answer it.",
                        ));
                    }
                };
                let effect = self.answer(
                    state,
                    &mut receipt,
                    &mut changes,
                    child.clone(),
                    request.id.clone(),
                    option.id.clone(),
                );
                (effect, answer)
            }
            (Some(_), _, _) => {
                return Err(invalid(
                    "That Request is a question: answer it with `answers`.",
                ));
            }
            (None, _, _) => {
                return Err(invalid(
                    "That Request is an approval: answer it with `decision`.",
                ));
            }
        };
        // What remains is the child's Turn or its response path ending
        // first, which leaves nothing to answer.
        let Some(effect) = effect.filter(|_| receipt.accepted) else {
            return Err(not_open(
                "That Request can no longer be answered: its Turn ended.",
            ));
        };
        let reply = AgentTaskAnswer {
            task_id: call.task_id,
            request_id: call.request_id,
            answer,
            replayed: false,
        };
        let payload = serde_json::to_string(&reply).map_err(|_| endpoint_error())?;
        let records = AgentRecords {
            request: Some(AgentRequestRecord {
                caller_session_id: &scope.session_id,
                request_id: &key,
                input_digest: &digest,
                payload: &payload,
            }),
            tasks: vec![],
        };
        if !self.transition_recording(state, changes, None, true, Some(&records)) {
            return Err(endpoint_error());
        }
        self.execute(state, effect, None);
        Ok(reply)
    }

    /// The first receipt of an answer this caller gave the Request: the
    /// same answer replays it, another one finds the Request answered.
    fn saved_answer(
        &self,
        state: &mut State,
        scope: &CallerScope,
        key: &str,
        digest: &str,
    ) -> Result<Option<AgentTaskAnswer>, AgentCallFailure> {
        let saved = match state.store.as_ref() {
            Some(store) => store.agent_request(&scope.session_id, key),
            None => return Err(endpoint_error()),
        };
        match saved {
            Ok(None) => Ok(None),
            Ok(Some((saved, _))) if saved != digest => Err(already_answered()),
            Ok(Some((_, payload))) => serde_json::from_str(&payload)
                .map(|receipt: AgentTaskAnswer| {
                    Some(AgentTaskAnswer {
                        replayed: true,
                        ..receipt
                    })
                })
                .map_err(|_| endpoint_error()),
            Err(error) => {
                self.fail_storage_read(state, &error);
                Err(endpoint_error())
            }
        }
    }

    /// Why a Request the child no longer holds open cannot be answered, by
    /// how its history saved it.
    fn closed_request(&self, state: &mut State, child: &str, request: &str) -> AgentCallFailure {
        let found = match state.store.as_ref() {
            Some(store) => store
                .connection
                .query_row(
                    "SELECT status FROM paging_requests WHERE session_id=?1 AND id=?2",
                    [child, request],
                    |row| row.get::<_, String>(0),
                )
                .optional()
                .map_err(|error| error.to_string()),
            None => return endpoint_error(),
        };
        match found
            .map(|status| status.map(|status| serde_json::from_str::<RequestStatus>(&status)))
        {
            Ok(Some(Ok(RequestStatus::Resolved))) => already_answered(),
            Ok(Some(Ok(_))) => {
                not_open("That Request is no longer open: it expired or was cancelled.")
            }
            Ok(None) => invalid(
                "That task's child has no Request with that id. task_status lists its open Requests.",
            ),
            Ok(Some(Err(_))) => endpoint_error(),
            Err(error) => {
                self.fail_storage_read(state, &error);
                endpoint_error()
            }
        }
    }
}

/// How many of the child's open Requests are not yet answered.
pub(super) fn unanswered_requests(state: &State, child: &str) -> u32 {
    u32::try_from(iter_unanswered(state, child).count()).unwrap_or(u32::MAX)
}

pub(super) fn iter_unanswered<'a>(
    state: &'a State,
    child: &str,
) -> impl Iterator<Item = &'a ApprovalRequest> {
    state
        .sessions
        .get(child)
        .into_iter()
        .flat_map(|session| &session.detail.requests)
        .filter(|request| unanswered(request))
}

/// The child's open Requests not yet answered, but those `shown` names,
/// with what each asks and the decisions the caller may make now, as many
/// as fit in `room` bytes of a result.
pub(super) fn open_requests(
    state: &State,
    scope: &CallerScope,
    child: &str,
    mut room: usize,
    shown: &HashSet<String>,
) -> Vec<AgentTaskRequest> {
    let Some(session) = state.sessions.get(child) else {
        return vec![];
    };
    // Advice only: `task_answer` decides again from the caller's working Turn.
    let caller_modes = state
        .sessions
        .get(&scope.session_id)
        .and_then(|session| session.detail.turns.last())
        .and_then(|turn| turn.work_modes.as_ref());
    let mut listed = vec![];
    for request in session
        .detail
        .requests
        .iter()
        .filter(|request| unanswered(request) && !shown.contains(&request.id))
    {
        let entry = listed_for(
            state,
            child,
            &scope.provider_instance,
            caller_modes,
            request,
        );
        let size = encoded_size(&entry) + 1;
        if size > room {
            break;
        }
        room -= size;
        listed.push(entry);
    }
    listed
}

/// A child's open Request as `task_status` lists it for a parent whose
/// working Turn runs in `modes` on `provider_instance`: what its pushed
/// notice carries, so the agent can answer without reading it first.
pub(super) fn listed_for(
    state: &State,
    child: &str,
    provider_instance: &str,
    modes: Option<&WorkModes>,
    request: &ApprovalRequest,
) -> AgentTaskRequest {
    let caller = caller_level(state, provider_instance, modes);
    let mut entry = listed_request(request, caller == Some(PermissionLevel::FullAccess));
    if user_approval(state, child, request)
        || super::agent_tasks::child_is_wider(state, child, caller)
        || outside_plan(state, child, provider_instance, modes)
    {
        entry.decisions.clear();
        entry.user_only = true;
    }
    entry
}

fn outside_plan(state: &State, child: &str, provider: &str, modes: Option<&WorkModes>) -> bool {
    if caller_interaction(state, provider, modes) != InteractionMode::Plan {
        return false;
    }
    state.sessions.get(child).is_some_and(|session| {
        let modes = session
            .detail
            .turns
            .last()
            .and_then(|turn| turn.work_modes.as_ref());
        caller_interaction(state, &session.summary.provider_instance, modes)
            != InteractionMode::Plan
    })
}

fn user_approval(state: &State, child: &str, request: &ApprovalRequest) -> bool {
    request.question.is_none()
        && super::agent_tasks::child_level(state, child) == Some(PermissionLevel::Auto)
}

fn listed_request(request: &ApprovalRequest, allow: bool) -> AgentTaskRequest {
    // Leave room for the task and wait envelopes, including title and activity.
    // This limit is per Request, independent of earlier tasks in the same reply.
    const REQUEST_BYTES: usize = 12 * 1024;
    let offers = |kind| {
        request
            .options
            .iter()
            .any(|option| option.kind == Some(kind))
    };
    let mut decisions = vec![];
    if request.question.is_none() {
        if allow && offers(ApprovalOptionKind::AllowOnce) {
            decisions.push(AgentDecision::Allow);
        }
        if offers(ApprovalOptionKind::Deny) {
            decisions.push(AgentDecision::Deny);
        }
    }
    let mut entry = AgentTaskRequest {
        request_id: request.id.clone(),
        kind: if request.question.is_some() {
            AgentRequestKind::Question
        } else {
            AgentRequestKind::Approval
        },
        title: request.title.clone(),
        subject: request.subject.clone(),
        reason: request.reason.clone(),
        details: request.details.clone(),
        scope: request.scope.clone(),
        truncated: false,
        user_only: false,
        decisions,
        questions: vec![],
    };
    // Avoid copying an arbitrarily large option list just to discard it.
    if request.question.as_ref().is_some_and(|question| {
        serde_json::to_writer(&mut [0u8; REQUEST_BYTES][..], question).is_err()
    }) {
        entry.truncated = true;
    } else {
        entry.questions = request
            .question
            .iter()
            .flat_map(|question| &question.questions)
            .map(|question| AgentQuestion {
                question_id: question.id.clone(),
                header: question.header.clone(),
                prompt: question.prompt.clone(),
                options: question
                    .options
                    .iter()
                    .map(|option| AgentQuestionOption {
                        option_id: option.id.clone(),
                        label: option.label.clone(),
                        description: option.description.clone(),
                    })
                    .collect(),
                multi_select: question.multi_select,
                allow_free_text: question.allow_free_text,
                optional: question.optional,
            })
            .collect();
        entry.truncated = encoded_size(&entry) > REQUEST_BYTES;
    }
    if entry.truncated {
        entry.title = cut(&entry.title, LABEL_CHARACTERS, LABEL_BYTES).0;
        entry.subject = cut(&entry.subject, LABEL_CHARACTERS, LABEL_BYTES).0;
        entry.reason.clear();
        entry.details.clear();
        entry.scope.clear();
        entry.questions.clear();
        entry
            .decisions
            .retain(|decision| *decision == AgentDecision::Deny);
    }
    entry.user_only = entry.questions.is_empty() && entry.decisions.is_empty();
    entry
}

/// A single hint for status, waiting delegation and task waits.
pub(super) fn request_hint<'a>(
    requests: impl Iterator<Item = &'a AgentTaskRequest>,
) -> Option<&'static str> {
    let mut hint = None;
    for request in requests {
        if !request.user_only
            && (!request.questions.is_empty() || request.decisions.contains(&AgentDecision::Allow))
        {
            return Some(
                "Use task_answer only for complete Requests you can decide. Leave the rest to the user. Then use task_wait.",
            );
        }
        if request.decisions.contains(&AgentDecision::Deny) {
            hint = Some(
                "Only the user can allow this. Leave it to them unless you need to deny it with task_answer.",
            );
        } else if hint.is_none() {
            hint =
                Some("Leave these Requests to the user. Use task_wait when you need the result.");
        }
    }
    hint
}

/// Pending, and no answer chosen or submitting yet.
pub(super) fn unanswered(request: &ApprovalRequest) -> bool {
    request.status == RequestStatus::Pending
        && request.selected_option.is_none()
        && request
            .question
            .as_ref()
            .is_none_or(|question| question.answers.is_none())
}

/// Whether the caller's Turn would run any action without asking: full
/// access, outside Plan (which counts as the narrowest level). Below that
/// the app cannot tell which actions the caller's provider would ask
/// about, so allowing stays the user's.
fn may_allow(state: &State, scope: &CallerScope, modes: Option<&WorkModes>) -> bool {
    caller_level(state, &scope.provider_instance, modes) == Some(PermissionLevel::FullAccess)
}

fn already_answered() -> AgentCallFailure {
    AgentCallError::new(
        AgentErrorCode::AlreadyAnswered,
        "That Request was answered already; the first answer stands.",
    )
    .into()
}

fn not_open(message: &str) -> AgentCallFailure {
    AgentCallError::new(AgentErrorCode::RequestNotOpen, message).into()
}

/// A receipt the engine's answer commands fill; it is not saved.
fn command_receipt(session_id: &str) -> CommandReceipt {
    CommandReceipt {
        provider_profile_id: None,
        project_id: None,
        command_id: format!("agent-answer-{}", id()),
        accepted: false,
        session_id: Some(session_id.to_string()),
        turn_id: None,
        error: None,
        archive_blocker: None,
    }
}

/// The digest of the whole call: the Request's id is the receipt's key, so
/// every argument is the answer's input.
fn digest(call: &TaskAnswerCall) -> String {
    let encoded = serde_json::to_vec(&AgentCall::TaskAnswer(call.clone())).unwrap_or_default();
    Sha256::digest(&encoded)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}
