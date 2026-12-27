//! Remote projections for the desktop history reader. Never expose a local
//! snapshot, provider binding, checkout or queued attachment through a read.
use super::*;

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
    }
}

// Construct the allowed metadata explicitly so adding a local field cannot
// silently widen the remote protocol. Avoid cloning potentially large queues.
fn session_summary(v: &SessionSummary, remote: &RemoteSession) -> SessionSummary {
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
        fork: None,
        fork_markers: None,
        earlier_fork_point: None,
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
        // The task identifier stays local, as it does in a subagent Item.
        delegated_by: v.delegated_by.as_ref().map(|link| DelegatedBy {
            parent_session_id: link.parent_session_id.clone(),
            task_id: String::new(),
        }),
        child_requests: v.child_requests.clone(),
        archive_wait: None,
        running_delegated_tasks: v.running_delegated_tasks,
    }
}

impl Engine {
    // Streaming updates usually affect one Session. Avoid paging through the
    // whole workspace under the engine lock for every change in its history.
    pub(super) fn remote_rows(&self, account: &str, ids: &[String]) -> Result<Reply, String> {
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
            .map(|s| summary(db, account, s).map(|remote| session_summary(&s.summary, &remote)))
            .collect::<Result<_, _>>()?;
        Ok(Reply::SessionRows {
            epoch: state.epoch.clone(),
            sequence: state.sequence,
            sessions,
        })
    }

    pub(super) fn remote_overview(
        &self,
        account: &str,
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
                .map(|s| summary(db, account, s).map(|remote| session_summary(&s.summary, &remote)))
                .collect::<Result<_, _>>()?,
            next_offset,
        })
    }
}

pub(super) fn control(
    state: &State,
    s: &SessionState,
    remote: &RemoteSession,
    mut latest: Option<TurnOverview>,
    files: bool,
) -> Result<SessionControl, String> {
    let mut summary = session_summary(&s.summary, remote);
    let mut remaining = 128 * 1024usize;
    for q in &s.summary.queue.entries {
        let entry = QueuedMessage {
            id: q.id.clone(),
            text: q.text.chars().take(4096).collect(),
            model_selection: selection(&q.model_selection),
            runtime_mode: label(&q.runtime_mode),
            delivery_turn_id: q.delivery_turn_id.clone(),
            possible_repeat: q.possible_repeat,
            skills: None,
            attachments: None,
            work_modes: None,
            background_task_id: None,
            sender_session_id: None,
            delegated_task_ids: None,
            child_request_id: None,
            child_request: None,
        };
        let Some(left) =
            remaining.checked_sub(serde_json::to_vec(&entry).map_err(|_| STORAGE)?.len())
        else {
            break;
        };
        remaining = left;
        summary.queue.entries.push(entry);
    }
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
    t.native_boundary = None;
    t.background_task_id = None;
    t.delegated_task_ids = None;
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
        sanitize_item(item);
    }
}

pub(super) fn sanitize_item(item: &mut HistoryItem) {
    item.attachments = None;
    item.skills = None;
    item.compaction = None;
    item.delegated_task_ids = None;
    item.sender_session_id = None;
    if let Some(work) = &mut item.work {
        work.delegated_task_id = None;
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
            }
        }
    }
    if let Some(child) = &mut item.subagent {
        child.provider_instance = None;
        child.provider = None;
        child.task_id = None;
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
