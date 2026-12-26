//! The message that tells a parent's agent its delegated child asks (GEN-69;
//! the owner's answer of 2026-12-08). When a running task's child gains an
//! open question, one ordinary queued agent message
//! goes to the parent with the child as its sender: what the child asks in
//! one line, to read with `task_status` and answer with `task_answer`. It
//! is queued once per Request, also across a restart, by a receipt under
//! the parent's own key that commits with it. It waits as any agent's
//! message does: behind a working Turn and in a held queue, which it never
//! releases. It leaves the queue unstarted once the Request is answered or
//! withdrawn or the task ends, and its start checks that again. A Stop and
//! an archive clear it, as they do an owed result; the user neither edits
//! nor steers it. A working parent Turn that takes steering is pushed it
//! instead (`delivery_push`, D-79), with the Request as `task_status` lists
//! it, so the agent answers with one call.
use super::agent_calls::cut;
use super::agent_session_start::CHILD_REQUEST_RECEIPTS;
use super::agent_task_requests::unanswered;
use super::delegated_tasks::{DelegatedTask, running_of_child};
use super::history_store::{AgentRecords, AgentRequestRecord};
use super::{Engine, State, id, now};
use bytebite_code_contracts::agent_calls::{AgentDecision, AgentTaskRequest};
use bytebite_code_contracts::{
    ApprovalRequest, ChildRequestKind, ChildRequestNotice, CommandReceipt, EntityUpdate,
    QueuedMessage,
};

/// What a notice says of the Request, at most.
const ASKS_CHARACTERS: usize = 200;
const ASKS_BYTES: usize = 800;

/// The line that leads a pushed notice, so that no provider takes it for
/// the user's words.
const PUSH_LEAD: &str = "[ByteBite Code] A task you delegated is waiting for an answer. This is not a message from the user.";
/// A pushed notice carries the Request itself up to this many bytes; a
/// longer one points to `task_status`, as the queued notice does.
const PUSHED_REQUEST_BYTES: usize = 6_000;

/// What a committed change may owe a parent: a notice for a Request its
/// child opened, or the removal of a notice whose Request or task a change
/// closed.
#[derive(Default)]
pub(super) struct NoticeChanges {
    /// A running task's child and the Request it opened.
    asked: Vec<(String, String)>,
    /// Parents whose queued notices may have gone stale.
    parents: Vec<String>,
    /// Sessions a Request of their own stopped waiting in: a push held
    /// back for it may go now.
    answered: Vec<String>,
}

impl NoticeChanges {
    /// Read before the change commits, from the change and the tasks it
    /// records: a Session that runs no task costs one lookup.
    pub(super) fn of(state: &State, changes: &[EntityUpdate], tasks: &[DelegatedTask]) -> Self {
        let mut found = Self::default();
        for change in changes {
            match change {
                EntityUpdate::RequestChanged {
                    session_id,
                    request,
                } => {
                    if !unanswered(request) && !found.answered.contains(session_id) {
                        found.answered.push(session_id.clone());
                    }
                    let Some(task) = state.running_tasks.task_of_child(session_id) else {
                        continue;
                    };
                    // The user sees approvals directly. Never wake or steer a model to review them.
                    if unanswered(request) && request.question.is_some() {
                        found.asked.push((session_id.clone(), request.id.clone()));
                    } else {
                        found.parent(&task.parent);
                    }
                }
                // A deleted child's notices leave its parent's queue.
                EntityUpdate::SessionRemoved { session_id } => {
                    if let Some(task) = state.running_tasks.task_of_child(session_id) {
                        found.parent(&task.parent);
                    }
                }
                _ => {}
            }
        }
        for task in tasks {
            found.parent(&task.parent_session_id);
        }
        found
    }

    fn parent(&mut self, parent: &str) {
        if !self.parents.iter().any(|known| known == parent) {
            self.parents.push(parent.to_string());
        }
    }
}

/// Whether a queued entry may still start in `parent`: any entry that is not
/// a notice, and a notice whose child still runs its task for `parent` with
/// the Request open and unanswered.
pub(super) fn still_open(state: &State, parent: &str, entry: &QueuedMessage) -> bool {
    let Some(request_id) = &entry.child_request_id else {
        return true;
    };
    let Some(child) = &entry.sender_session_id else {
        return false;
    };
    state
        .running_tasks
        .task_of_child(child)
        .is_some_and(|task| task.parent == parent)
        && open_request(state, child, request_id).is_some()
}

/// What the provider receives for a pushed notice: the lead line, then the
/// Request as `task_status` lists it and how to answer it. A Request too
/// long for that goes as the queued notice's own line, `queued`, which
/// points to `task_status`.
pub(super) fn push_text(task: &DelegatedTask, listed: &AgentTaskRequest, queued: &str) -> String {
    let request = serde_json::to_string(listed).unwrap_or_default();
    if request.is_empty() || request.len() > PUSHED_REQUEST_BYTES {
        return format!(
            "{PUSH_LEAD}\n{}",
            queued.strip_prefix("[ByteBite Code] ").unwrap_or(queued)
        );
    }
    // The arguments are spelled out: an agent whose provider loads the tool
    // only when it is first used would otherwise guess them (seen live).
    let how = if !listed.questions.is_empty() {
        "answers, one object per question with its question_id and its option_ids, or text where the question takes free text".to_string()
    } else {
        let decisions: Vec<String> = listed
            .decisions
            .iter()
            .filter_map(|decision| serde_json::to_string(decision).ok())
            .collect();
        format!("decision {}", decisions.join(" or "))
    };
    let answer = if listed.user_only {
        "Only the user can answer this one; it is shown to them. Go on with your work.".to_string()
    } else if listed.decisions == [AgentDecision::Deny] {
        format!(
            "Only the user can allow this. Leave it to them unless it should be denied. To deny, call task_answer with task_id {}, request_id {} and {how}.",
            task.id, listed.request_id
        )
    } else {
        format!(
            "If you can decide, call task_answer with task_id {}, request_id {} and {how}. Otherwise leave it to the user, who sees it too.",
            task.id, listed.request_id
        )
    };
    format!(
        "{PUSH_LEAD}\nDelegated task {} ({}) asks:\n{request}\n{answer}",
        task.id, task.title
    )
}

/// What the parent's history shows for a pushed notice: the task and what
/// its child asked, in the words the queue tray uses.
pub(super) fn visible_line(notice: &ChildRequestNotice) -> String {
    match notice.kind {
        ChildRequestKind::Approval => format!("{} asked for approval", notice.task_title),
        ChildRequestKind::Question => format!("{} asked a question", notice.task_title),
    }
}

/// The child's Request `request_id` while it is open and unanswered.
pub(super) fn open_request<'a>(
    state: &'a State,
    child: &str,
    request_id: &str,
) -> Option<&'a ApprovalRequest> {
    let session = state.sessions.get(child)?;
    session
        .requests
        .get(request_id)
        .and_then(|index| session.detail.requests.get(*index))
        .filter(|request| request.question.is_some() && unanswered(request))
}

/// The notice's text, in one line: which task asks, what, and how to read
/// and answer it with this app's tools.
fn notice(task: &DelegatedTask, request: &ApprovalRequest) -> String {
    let asks = match &request.question {
        Some(question) => format!(
            "asks: {}",
            one_line(
                question
                    .questions
                    .first()
                    .map_or(request.title.as_str(), |question| question.prompt.as_str())
            )
        ),
        None if request.subject.trim().is_empty() => {
            format!("asks for approval: {}", one_line(&request.title))
        }
        None => format!(
            "asks for approval: {} ({})",
            one_line(&request.title),
            one_line(&request.subject)
        ),
    };
    format!(
        "[ByteBite Code] Your delegated task {} {asks} Read task_status (task_id {}) before deciding. Leave incomplete or user-only decisions to the user.",
        one_line(&task.title),
        task.id
    )
}

fn one_line(text: &str) -> String {
    let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
    match cut(&text, ASKS_CHARACTERS, ASKS_BYTES) {
        (text, true) => format!("{text}…"),
        (text, false) => text,
    }
}

impl Engine {
    /// After a change committed: remove the notices it made stale, then
    /// queue one for each Request a running task's child opened. Runs under
    /// the lock that committed the change; each queue change is a commit of
    /// its own.
    pub(super) fn tell_parents(&self, state: &mut State, notices: NoticeChanges) {
        if state.closing || Self::storage_failed(state) {
            return;
        }
        for parent in &notices.parents {
            self.drop_stale_notices(state, parent);
        }
        for (child, request) in &notices.asked {
            self.tell_parent(state, child, request);
        }
        for session in &notices.answered {
            self.push_deliveries(state, session);
        }
    }

    /// Remove from `parent`'s queue each notice that may no longer start,
    /// and let the queue go on to the next entry.
    pub(super) fn drop_stale_notices(&self, state: &mut State, parent: &str) {
        let Some(session) = state.sessions.get(parent) else {
            return;
        };
        let mut summary = session.summary.clone();
        summary
            .queue
            .entries
            .retain(|entry| still_open(state, parent, entry));
        if summary.queue.entries.len() == session.summary.queue.entries.len() {
            return;
        }
        let kick = !summary.queue.paused && !summary.queue.entries.is_empty();
        if self.transition(
            state,
            vec![EntityUpdate::SessionChanged { session: summary }],
            None,
            true,
        ) && kick
        {
            self.schedule_queue(state, parent.to_string());
        }
    }

    /// Queue the notice of `child`'s Request `request_id` in its parent,
    /// once: nothing when its receipt exists, the Request is answered, the
    /// parent goes or waits to be archived once its tasks end, or nothing
    /// could start the notice in an idle parent. The Request is shown and
    /// counted on the parent either way.
    fn tell_parent(&self, state: &mut State, child: &str, request_id: &str) {
        let Some(parent) = state
            .running_tasks
            .task_of_child(child)
            .map(|task| task.parent.clone())
        else {
            return;
        };
        let Some(session) = state.sessions.get(&parent) else {
            return;
        };
        if session.summary.archive.is_some()
            || state.deleting_sessions.contains(&parent)
            || state.archive_after_tasks.contains(&parent)
        {
            return;
        }
        let Some(request) = open_request(state, child, request_id).cloned() else {
            return;
        };
        let key = format!("{CHILD_REQUEST_RECEIPTS}{request_id}");
        let read = state.store.as_ref().map(|store| {
            store
                .agent_request(&parent, &key)
                .and_then(|saved| match saved {
                    Some(_) => Ok(None),
                    None => running_of_child(&store.connection, child),
                })
        });
        let task = match read {
            Some(Ok(Some(task))) => task,
            Some(Ok(None)) | None => return,
            Some(Err(error)) => {
                self.fail_storage_read(state, &error);
                return;
            }
        };
        let session = &state.sessions[&parent];
        if !session.summary.latest_turn_status.is_active()
            && self.cannot_run(state, &parent).is_some()
        {
            return;
        }
        let Some(selection) = session.summary.next_model_selection.clone().or_else(|| {
            session
                .detail
                .turns
                .last()
                .map(|turn| turn.model_selection.clone())
        }) else {
            return;
        };
        let entry_id = id();
        let mut receipt = CommandReceipt {
            provider_profile_id: None,
            project_id: None,
            command_id: format!("child-request-{}", id()),
            accepted: false,
            session_id: Some(parent.clone()),
            turn_id: None,
            error: None,
            archive_blocker: None,
        };
        let mut changes = vec![];
        let effect = self.decide_queue_command(
            state,
            &mut receipt,
            &mut changes,
            parent.clone(),
            bytebite_code_queue::Command::Enqueue {
                stopping_turn_id: None,
                attachments: None,
                skills: vec![],
                entry_id: entry_id.clone(),
                text: notice(&task, &request),
                selection,
                timestamp: now(),
            },
        );
        // A provider updating or a worktree not yet made: the Request is
        // still shown and counted on the parent, and `task_status` lists it.
        if !receipt.accepted {
            return;
        }
        for change in &mut changes {
            if let EntityUpdate::SessionChanged { session } = change
                && session.id == parent
            {
                for entry in &mut session.queue.entries {
                    if entry.id == entry_id {
                        entry.sender_session_id = Some(child.to_string());
                        entry.child_request_id = Some(request_id.to_string());
                        entry.child_request = Some(ChildRequestNotice {
                            task_title: task.title.clone(),
                            kind: if request.question.is_some() {
                                ChildRequestKind::Question
                            } else {
                                ChildRequestKind::Approval
                            },
                        });
                    }
                }
            }
        }
        let payload = serde_json::json!({ "message_id": entry_id }).to_string();
        let records = AgentRecords {
            request: Some(AgentRequestRecord {
                caller_session_id: &parent,
                request_id: &key,
                input_digest: "",
                payload: &payload,
            }),
            tasks: vec![],
        };
        if self.transition_recording(state, changes, None, true, Some(&records)) {
            if let Some(effect) = effect {
                self.execute(state, effect, None);
            }
            // A working parent Turn that takes steering gets it now.
            self.push_deliveries(state, &parent);
        }
    }
}
