//! Remote projections for the desktop history reader. Never expose a local
//! snapshot, provider binding, checkout or queued attachment through a read.
use super::*;
use sha2::{Digest, Sha256};

const TASK_TOKEN_PREFIX: &str = "corr-";

fn is_task_token(value: &str) -> bool {
    value
        .strip_prefix(TASK_TOKEN_PREFIX)
        .is_some_and(|hex| hex.len() == 64 && hex.bytes().all(|byte| byte.is_ascii_hexdigit()))
}

// The task identifiers are internal addresses. Remote clients only need a
// deterministic token that joins the same task across every projected field.
pub(super) fn task_token(id: &str) -> String {
    if id.is_empty() || is_task_token(id) {
        return id.to_string();
    }
    let mut hash = Sha256::new();
    hash.update(b"bytebite-remote-task\0");
    hash.update(id.as_bytes());
    format!("{TASK_TOKEN_PREFIX}{:x}", hash.finalize())
}

fn replace_known_tasks(value: &mut String, known: &[String]) -> bool {
    let mut ids: Vec<String> = known
        .iter()
        .filter(|id| !id.is_empty() && !is_task_token(id))
        .cloned()
        .collect();
    ids.sort();
    ids.dedup();
    ids.sort_by_key(|id| std::cmp::Reverse(id.len()));
    let mut changed = false;
    for id in ids {
        if value.contains(&id) {
            let token = task_token(&id);
            *value = value.replace(&id, &token);
            changed = true;
        }
    }
    changed
}

// Only typed engine metadata identifies a task. A JSON key in a user's
// message or an unrelated tool's output is ordinary application content.
fn project_text(value: &mut HistoryTextValue, known: &[String]) {
    if replace_known_tasks(&mut value.preview, known) {
        bound_history_text(value);
    }
}

fn bound_history_text(value: &mut HistoryTextValue) {
    value.complete = true;
    value.byte_length = value.preview.len().to_string();
    value.text_ref.id.clear();
    value.text_ref.revision.clear();
}

pub(super) fn folder(path: &str) -> String {
    path.rsplit(['/', '\\'])
        .find(|part| !part.is_empty() && !matches!(*part, "." | "..") && !part.ends_with(':'))
        .unwrap_or("Workspace")
        .chars()
        .filter(|c| !c.is_control())
        .take(256)
        .collect()
}

fn label(value: &str) -> String {
    if value.starts_with(['/', '\\']) || value.as_bytes().get(1) == Some(&b':') {
        return folder(value);
    }
    value.chars().take(256).collect()
}

fn selection(model: &ModelSelection) -> ModelSelection {
    ModelSelection {
        provider: label(&model.provider),
        model: label(&model.model),
        effort: model.effort.as_deref().map(label),
        modes: model.modes.clone(),
    }
}

// Construct the allowed metadata explicitly so adding a local field cannot
// silently widen the remote protocol. Avoid cloning potentially large queues.
fn session_summary(state: &State, v: &SessionSummary, remote: &RemoteSession) -> SessionSummary {
    SessionSummary {
        id: remote.id.clone(),
        title: if v.title == v.workspace {
            folder(&v.workspace)
        } else {
            remote.title.clone()
        },
        workspace: folder(&v.workspace),
        provider: label(&v.provider),
        provider_instance: label(&v.provider),
        provider_conversation_reference: None,
        provider_config_home: None,
        external_origin: None,
        side_chat_parent_id: None,
        side_chat_expires_at_ms: None,
        remote_fork: Some(bytebite_code_contracts::RemoteForkState {
            bound: v.provider_conversation_reference.is_some(),
            available: v.archive.is_none() && v.delegated_by.is_none() && state.fork_available(v),
        }),
        fork: v.fork.as_ref().map(|fork| {
            Box::new(bytebite_code_contracts::SessionFork {
                source_id: fork.source_id.clone(),
                source_reference: String::new(),
                turn_id: fork.turn_id.clone(),
                position: fork.position,
                boundary: None,
            })
        }),
        fork_markers: None,
        earlier_fork_point: v.earlier_fork_point.clone(),
        steerable_turn_id: None,
        steering_unavailable: Some(true),
        latest_steer: None,
        next_work_modes: None,
        next_model_selection: v.next_model_selection.as_ref().map(selection),
        queue: MessageQueue {
            paused: remote.paused,
            ..Default::default()
        },
        project_id: v.project_id.clone(),
        pinned: v.pinned,
        unread: remote.unread,
        created_at_ms: v.created_at_ms,
        last_activity_at_ms: v.last_activity_at_ms,
        continuation_unavailable_reason: v
            .continuation_unavailable_reason
            .as_ref()
            .map(|_| "Continue on the host.".into()),
        latest_turn_status: v.latest_turn_status,
        latest_turn_started_at_ms: v.latest_turn_started_at_ms,
        latest_turn_compaction: v.latest_turn_compaction,
        latest_turn_preview: v
            .latest_turn_preview
            .as_ref()
            .map(|p| p.chars().take(512).collect()),
        latest_model_selection: selection(&v.latest_model_selection),
        pending_requests: v.pending_requests,
        pending_questions: v.pending_questions,
        archive: v.archive,
        restored_at_ms: v.restored_at_ms,
        limit: v.limit.as_ref().map(|l| {
            Box::new(SessionLimit {
                turn_id: l.turn_id.clone(),
                resets_at_ms: l.resets_at_ms,
                auto_resume_at_ms: l.auto_resume_at_ms,
                obstacle: None,
            })
        }),
        worktree: None,
        created_by_session_id: None,
        // Link the same readable Sessions and their outstanding Requests.
        // The private task identifier becomes an opaque correlation token.
        delegated_by: v.delegated_by.as_ref().map(|link| DelegatedBy {
            parent_session_id: link.parent_session_id.clone(),
            task_id: task_token(&link.task_id),
        }),
        child_requests: v.child_requests.clone(),
        archive_wait: None,
        prompt_unsent: false,
        running_delegated_tasks: v.running_delegated_tasks,
        subagent_wait: v.subagent_wait.clone(),
    }
}

impl Engine {
    // Streaming updates usually affect one Session. Avoid paging through the
    // whole workspace under the engine lock for every change in its history.
    pub(super) fn remote_rows(
        &self,
        account: Option<&str>,
        ids: &[String],
    ) -> Result<Reply, String> {
        if ids.is_empty() || ids.len() > 32 || ids.iter().any(|id| id.is_empty() || id.len() > 256)
        {
            return Err(SIZE.into());
        }
        let state = self.0.lock_state().map_err(|_| STORAGE)?;
        let db = metadata(&state)?;
        let sessions = ids
            .iter()
            .filter_map(|id| state.sessions.get(id))
            .filter(|s| s.summary.side_chat_parent_id.is_none() && s.summary.archive.is_none())
            .map(|s| {
                summary(db, account, s).map(|remote| session_summary(&state, &s.summary, &remote))
            })
            .collect::<Result<_, _>>()?;
        Ok(Reply::SessionRows {
            epoch: state.epoch.clone(),
            sequence: state.sequence,
            sessions,
        })
    }

    pub(super) fn remote_overview(
        &self,
        account: Option<&str>,
        archived: bool,
        offset: u32,
    ) -> Result<Reply, String> {
        const PAGE: usize = 32;
        let state = self.0.lock_state().map_err(|_| STORAGE)?;
        let db = metadata(&state)?;
        let mut projects: Vec<_> = state.projects.values().collect();
        projects.sort_unstable_by_key(|p| (!p.pinned, p.position, &p.id));
        let mut sessions: Vec<_> = state
            .sessions
            .values()
            .filter(|s| {
                s.summary.side_chat_parent_id.is_none() && s.summary.archive.is_some() == archived
            })
            .collect();
        sessions.sort_unstable_by(|a, b| {
            b.summary
                .last_activity_at_ms
                .total_cmp(&a.summary.last_activity_at_ms)
                .then_with(|| a.summary.id.cmp(&b.summary.id))
        });
        let next_offset = offset
            .checked_add(PAGE as u32)
            .filter(|n| (*n as usize) < projects.len().max(sessions.len()));
        Ok(Reply::Overview {
            epoch: state.epoch.clone(),
            sequence: state.sequence,
            projects: projects
                .into_iter()
                .skip(offset as usize)
                .take(PAGE)
                .map(|p| Project {
                    id: p.id.clone(),
                    name: label(&p.name),
                    root: folder(&p.root),
                    pinned: p.pinned,
                    position: p.position,
                })
                .collect(),
            sessions: sessions
                .into_iter()
                .skip(offset as usize)
                .take(PAGE)
                .map(|s| {
                    summary(db, account, s)
                        .map(|remote| session_summary(&state, &s.summary, &remote))
                })
                .collect::<Result<_, _>>()?,
            next_offset,
        })
    }
}

pub(super) fn queue_entries(
    state: &State,
    queued: &[QueuedMessage],
) -> Result<Vec<QueuedMessage>, String> {
    let mut entries = Vec::new();
    let mut remaining = 128 * 1024usize;
    for q in queued {
        let child_request = q.child_request.clone();
        let mut text = if let Some(notice) = &child_request {
            super::super::child_request_notices::visible_line(notice)
        } else if q.text.trim().is_empty()
            && q.attachments
                .as_ref()
                .is_some_and(|files| !files.is_empty())
        {
            "Attachments".into()
        } else {
            q.text.clone()
        };
        if let Some(ids) = &q.delegated_task_ids {
            replace_known_tasks(&mut text, ids);
        }
        let entry = QueuedMessage {
            id: q.id.clone(),
            text: text.chars().take(4096).collect(),
            model_selection: selection(&q.model_selection),
            runtime_mode: label(&q.runtime_mode),
            delivery_turn_id: q.delivery_turn_id.clone(),
            possible_repeat: q.possible_repeat,
            skills: None,
            attachments: None,
            work_modes: None,
            background_task_id: None,
            sender_session_id: q
                .sender_session_id
                .clone()
                .filter(|id| !state.is_side_chat(id)),
            delegated_task_ids: q
                .delegated_task_ids
                .as_ref()
                .map(|ids| ids.iter().map(|id| task_token(id)).collect()),
            child_request_id: q.child_request_id.clone(),
            child_request,
        };
        let Some(left) =
            remaining.checked_sub(serde_json::to_vec(&entry).map_err(|_| STORAGE)?.len())
        else {
            break;
        };
        remaining = left;
        entries.push(entry);
    }
    Ok(entries)
}

/// Markers are needed only for an open timeline, not every list row.
pub(super) fn fork_markers(source: &SessionSummary, summary: &mut SessionSummary) {
    if let Some(markers) = &source.fork_markers {
        // Keep control replies bounded even for heavily branched histories.
        let start = markers.len().saturating_sub(128);
        summary.fork_markers = Some(markers[start..].to_vec());
    }
}

pub(super) fn control(
    state: &State,
    s: &SessionState,
    remote: &RemoteSession,
    mut latest: Option<TurnOverview>,
    files: bool,
) -> Result<SessionControl, String> {
    let mut summary = session_summary(state, &s.summary, remote);
    if summary.archive.is_none() && summary.latest_turn_status == TurnStatus::Working {
        summary
            .steerable_turn_id
            .clone_from(&s.summary.steerable_turn_id);
        summary.steering_unavailable = s.summary.steering_unavailable;
    }
    summary.queue.entries = queue_entries(state, &s.summary.queue.entries)?;
    let mut pending_requests = vec![];
    if let Some(turn) = &mut latest {
        sanitize_turn(turn, files);
        if turn.status == TurnStatus::Working && summary.archive.is_none() {
            let mut budget = 512 * 1024usize;
            for r in s
                .detail
                .requests
                .iter()
                .filter(|r| r.turn_id == turn.id && pending(r))
            {
                // Never truncate a permission prompt or offer a partial set of questions.
                let Some(left) =
                    budget.checked_sub(serde_json::to_vec(r).map_err(|_| STORAGE)?.len())
                else {
                    continue;
                };
                let safe = request(r);
                if safe.local_only || safe.questions.as_ref().is_some_and(|q| q.len() > 128) {
                    continue;
                }
                budget = left;
                pending_requests.push(ApprovalRequest {
                    id: safe.id,
                    turn_id: safe.turn_id,
                    item_id: r.item_id.clone(),
                    provider_reference: String::new(),
                    title: safe.title,
                    subject: safe.subject,
                    is_command: safe.is_command,
                    reason: safe.reason,
                    scope: safe.scope,
                    details: safe.details,
                    options: safe.options,
                    question: safe.questions.map(|questions| QuestionRequest {
                        questions,
                        answers: None,
                    }),
                    status: RequestStatus::Pending,
                    selected_option: None,
                    response_submitted: false,
                    uncertain: false,
                    child_item_id: r.child_item_id.clone(),
                    child_title: safe.child_title,
                });
            }
        }
    }
    Ok(SessionControl {
        restart_continuation: None,
        extension_proposal: None,
        checkout: None,
        epoch: state.epoch.clone(),
        sequence: state.sequence,
        session_id: remote.id.clone(),
        summary,
        latest_turn: latest,
        runtime_present: state.runtime_blocks(&remote.id),
        has_background_tasks: Some(state.has_background_tasks(&remote.id)),
        waiting_for_background_tasks: Some(state.waiting_for_background_tasks(&remote.id)),
        pending_requests,
    })
}

pub(super) fn sanitize_turn(t: &mut TurnOverview, file_read: bool) {
    // Decide before removing private metadata. Older hosts omit this bit,
    // so clients cannot retry a partial prompt by mistake.
    t.text_only_retry = (t.status == TurnStatus::Failed
        && t.user_message.as_ref().is_some_and(|item| {
            item.sender_session_id.is_none()
                && item.child_request.is_none()
                && item.attachments.as_ref().is_none_or(Vec::is_empty)
                && item.skills.as_ref().is_none_or(Vec::is_empty)
        }))
    .then_some(true);
    if t.native_boundary.take().is_some() {
        t.has_native_boundary = Some(true);
    }
    t.background_task_id = None;
    let delivered = t.delegated_task_ids.take();
    t.delegated_task_ids = delivered
        .as_ref()
        .map(|ids| ids.iter().map(|id| task_token(id)).collect());
    t.failure_detail = None;
    t.limit_continuation = None;
    t.resolved_model = None;
    t.work_modes = None;
    if let Some(tasks) = t.progress.as_mut().and_then(|p| p.tasks.as_mut()) {
        for (position, step) in tasks.steps.iter_mut().enumerate() {
            step.id = position.to_string();
        }
    }
    for value in [&mut t.model_provider, &mut t.model_id, &mut t.runtime_mode]
        .into_iter()
        .chain(t.model_effort.iter_mut())
    {
        if value.preview.starts_with(['/', '\\']) || value.preview.as_bytes().get(1) == Some(&b':')
        {
            value.preview = folder(&value.preview);
            value.complete = true;
            value.byte_length = value.preview.len().to_string();
            value.text_ref.id.clear();
            value.text_ref.revision.clear();
        }
    }
    if let Some(TurnChanges::Measured {
        single_path, files, ..
    }) = &mut t.changes
    {
        if let Some(path) = single_path {
            *path = folder(path);
        }
        // Cards link to the actual relative file. A basename alone could open
        // an unrelated file at the root. Only share paths with file readers.
        if file_read {
            files.retain(|file| {
                !file.path.contains([':', '\\'])
                    && file
                        .path
                        .split('/')
                        .all(|part| !matches!(part, "" | "." | ".."))
            });
        } else {
            files.clear();
        }
    }
    for item in [
        &mut t.user_message,
        &mut t.opening_notice,
        &mut t.final_assistant_message,
    ]
    .into_iter()
    .flatten()
    {
        sanitize_item_with_tasks(item, delivered.as_deref().unwrap_or_default());
    }
}

pub(super) fn sanitize_item(item: &mut HistoryItem) {
    sanitize_item_with_tasks(item, &[]);
}

fn sanitize_item_with_tasks(item: &mut HistoryItem, delivered: &[String]) {
    let mut known = delivered.to_vec();
    if let Some(ids) = &item.delegated_task_ids {
        known.extend(ids.iter().cloned());
    }
    if let Some(id) = item
        .work
        .as_ref()
        .and_then(|work| work.delegated_task_id.as_ref())
    {
        known.push(id.clone());
    }
    if let Some(id) = item
        .subagent
        .as_ref()
        .and_then(|child| child.task_id.as_ref())
    {
        known.push(id.clone());
    }
    if item.text.complete
        && item.text.preview.trim().is_empty()
        && item
            .attachments
            .as_ref()
            .is_some_and(|files| !files.is_empty())
    {
        item.text.preview = "Attachments".into();
        bound_history_text(&mut item.text);
    }
    item.attachments = None;
    item.skills = None;
    item.compaction = None;
    item.delegated_task_ids = item
        .delegated_task_ids
        .take()
        .map(|ids| ids.into_iter().map(|id| task_token(&id)).collect());
    project_text(&mut item.text, &known);
    if let Some(work) = &mut item.work {
        project_text(&mut work.title, &known);
        project_text(&mut work.output, &known);
        if crate::history_index::is_delegation(item.kind, &work.title.preview) {
            // The engine indexes the full receipt when the tool completes.
            // A partial JSON fragment cannot safely carry its task address.
            if work.status == WorkStatus::Running {
                work.output.preview.clear();
            }
            bound_history_text(&mut work.output);
        }
        work.delegated_task_id = work.delegated_task_id.take().map(|id| task_token(&id));
        if let Some(action) = &mut work.action {
            action.path = None;
            if matches!(
                action.kind,
                ToolActionKind::Read
                    | ToolActionKind::List
                    | ToolActionKind::Edit
                    | ToolActionKind::Create
            ) {
                action.target = label(&action.target);
            } else {
                replace_known_tasks(&mut action.target, &known);
            }
            if let Some(intent) = &mut action.intent {
                replace_known_tasks(intent, &known);
            }
        }
    }
    if let Some(child) = &mut item.subagent {
        let provider = child.provider.as_deref().map(label);
        child.provider_instance.clone_from(&provider);
        child.provider = provider;
        child.task_id = child.task_id.take().map(|id| task_token(&id));
        for text in [
            Some(&mut child.title),
            child.role.as_mut(),
            child.brief.as_mut(),
            child.model.as_mut(),
            child.effort.as_mut(),
            child.progress.as_mut(),
            child.last_message.as_mut(),
            child.result.as_mut(),
            child.failure.as_mut(),
        ]
        .into_iter()
        .flatten()
        {
            replace_known_tasks(text, &known);
        }
    }
}

pub(super) fn items(
    page: Result<HistoryPage<HistoryItem>, HistoryReadError>,
) -> Result<Reply, String> {
    let mut page = page.map_err(history)?;
    for item in &mut page.entries {
        sanitize_item(item);
    }
    Ok(Reply::Activity { page })
}
