//! The host authenticates and checks scopes before calling here. Never accept a
//! renderer command, filesystem path or account identity from the wire.
use super::{Engine, HistoryStore, SessionState, State, has_proposed_response, id, now};
use bytebite_code_contracts::{RemoteAgentCall as Call, RemoteAgentReply as Reply, *};
use rusqlite::{Connection, OptionalExtension, params};
use sha2::{Digest, Sha256};
use std::{
    collections::HashSet,
    path::PathBuf,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
};

#[path = "remote_attachments.rs"]
mod attachments;
pub use attachments::RemoteOwner;
#[path = "remote_actions.rs"]
mod actions;
#[path = "remote_updates.rs"]
mod updates;
pub(crate) use updates::RemoteUpdates;

#[path = "remote_lifecycle.rs"]
mod lifecycle;
#[path = "remote_mentions.rs"]
mod mentions;
#[path = "remote_models.rs"]
mod models;
#[path = "remote_history.rs"]
mod projection;
#[path = "remote_queue.rs"]
mod queue;
#[path = "remote_send.rs"]
mod send;
pub(super) use send::SendFence;

const MISSING: &str = "Session unavailable";
const STORAGE: &str = "Remote state unavailable";
const STALE: &str = "State changed. Refresh before trying again.";
const SIZE: &str = "Too large to display remotely. Open on the host.";

fn valid_intent(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= 128
        && value
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'))
}

fn digest(value: impl serde::Serialize) -> Result<String, String> {
    let mut hash = Sha256::new();
    serde_json::to_writer(&mut hash, &value).map_err(|_| STORAGE)?;
    Ok(format!("{:x}", hash.finalize()))
}

fn store(state: &State) -> Result<&HistoryStore, String> {
    state
        .store
        .as_ref()
        .filter(|_| Engine::history_readable(state))
        .ok_or_else(|| STORAGE.into())
}

// Additive, host-only state. A local-only installation never creates these
// tables. Deleting a Session forgets read progress, but never releases a
// previously spent intent ID for reuse.
fn metadata(state: &State) -> Result<&Connection, String> {
    let db = &store(state)?.connection;
    db.execute_batch(
        "
        CREATE TABLE IF NOT EXISTS remote_reads (
          account TEXT NOT NULL, session_id TEXT NOT NULL REFERENCES sessions(id) ON DELETE CASCADE,
          activity TEXT NOT NULL, PRIMARY KEY(account,session_id));
        CREATE TABLE IF NOT EXISTS remote_intents (
          principal TEXT NOT NULL, intent TEXT NOT NULL, digest TEXT NOT NULL,
          command TEXT NOT NULL UNIQUE, queued INTEGER NOT NULL,
          created REAL NOT NULL, refused INTEGER NOT NULL DEFAULT 0,
          PRIMARY KEY(principal,intent));",
    )
    .map_err(|_| STORAGE)?;
    Ok(db)
}

// Deleting a Session removes its previous receipts, then commits the
// deletion receipt in the same transaction. A retry with no import receipt
// must not recreate a deleted Session. Ordinary Turn activity stays unrelated.
fn import_generation(state: &State, revision: &str) -> Result<String, String> {
    let deletion: Option<String> = store(state)?
        .connection
        .query_row(
            "SELECT command_id FROM receipts r WHERE r.session_id IS NOT NULL
         AND NOT EXISTS(SELECT 1 FROM sessions s WHERE s.id=r.session_id)
         ORDER BY r.rowid DESC LIMIT 1",
            [],
            |row| row.get(0),
        )
        .optional()
        .map_err(|_| STORAGE)?;
    digest((revision, deletion))
}

fn activity(s: &SessionState) -> Result<String, String> {
    let summary = &s.summary;
    // Settled positions survive process restart. Live positions also
    // distinguish fragments appended within the same clock tick.
    digest((
        &summary.id,
        s.next_turn,
        s.next_item,
        summary.last_activity_at_ms,
        summary.latest_turn_status,
        summary.pending_requests,
        summary.pending_questions,
        summary
            .latest_turn_status
            .is_active()
            .then_some(s.content_sequence),
    ))
}

fn read_token(s: &SessionState, account: Option<&str>) -> Result<String, String> {
    let content = activity(s)?;
    if account.is_some() {
        return Ok(content);
    }
    digest((content, s.unread_generation))
}

fn record_read(db: &Connection, account: &str, session: &str, seen: &str) -> Result<(), String> {
    db.execute(
        "INSERT INTO remote_reads VALUES (?1,?2,?3)
            ON CONFLICT(account,session_id) DO UPDATE SET activity=excluded.activity
            WHERE activity<>excluded.activity",
        params![account, session, seen],
    )
    .map_err(|_| STORAGE)?;
    Ok(())
}

fn summary(
    db: &Connection,
    account: Option<&str>,
    s: &SessionState,
) -> Result<RemoteSession, String> {
    let v = &s.summary;
    let activity = read_token(s, account)?;
    let unread = if let Some(account) = account {
        db.query_row(
            "SELECT NOT EXISTS(SELECT 1 FROM remote_reads
         WHERE account=?1 AND session_id=?2 AND activity=?3)",
            params![account, v.id, activity],
            |r| r.get(0),
        )
        .map_err(|_| STORAGE)?
    } else {
        v.unread
    };
    Ok(RemoteSession {
        id: v.id.clone(),
        title: if v.title == v.workspace {
            projection::folder(&v.workspace)
        } else {
            v.title.chars().take(512).collect()
        },
        project_id: v.project_id.clone(),
        archived: v.archive.is_some(),
        last_activity_at_ms: v.last_activity_at_ms,
        activity,
        unread,
        status: v.latest_turn_status,
        pending_requests: v.pending_requests,
        pending_questions: v.pending_questions,
        queued: v.queue.entries.len() as u32,
        paused: v.queue.paused,
        limited: v.limit.is_some(),
    })
}

fn turn(mut t: TurnOverview, files: bool) -> RemoteTurn {
    projection::sanitize_turn(&mut t, files);
    RemoteTurn {
        id: t.id,
        position: t.position,
        status: t.status,
        started_at_ms: t.started_at_ms,
        settled_at_ms: t.settled_at_ms,
        progress: t.progress,
        changes: t.changes,
        item_count: t.item_count,
        request_count: t.request_count,
        user: t.user_message.map(|i| i.text),
        assistant: t.final_assistant_message.map(|i| i.text),
        error: t.error,
    }
}

fn allowed(r: &ApprovalRequest, option: &str) -> bool {
    r.options.len() <= 128
        && !option.is_empty()
        && r.question.is_none()
        && r.options.iter().filter(|o| o.id == option).count() == 1
        && r.options.iter().any(|o| {
            o.id == option
                && matches!(
                    o.kind,
                    Some(ApprovalOptionKind::AllowOnce | ApprovalOptionKind::Deny)
                )
        })
}

fn pending(r: &ApprovalRequest) -> bool {
    r.status == RequestStatus::Pending
        && !r.uncertain
        && !r.response_submitted
        && !has_proposed_response(r)
}

fn request(r: &ApprovalRequest) -> RemoteRequest {
    let options: Vec<_> = r
        .options
        .iter()
        .filter(|o| allowed(r, &o.id))
        .cloned()
        .collect();
    let questions = r.question.as_ref().map(|q| q.questions.clone());
    let local_only = !pending(r)
        || questions
            .as_ref()
            .map_or(options.is_empty(), |q| !super::question::valid_questions(q));
    RemoteRequest {
        id: r.id.clone(),
        turn_id: r.turn_id.clone(),
        title: r.title.clone(),
        subject: r.subject.clone(),
        is_command: r.is_command,
        reason: r.reason.clone(),
        scope: r.scope.clone(),
        details: r.details.clone(),
        child_title: r.child_title.clone(),
        options,
        questions,
        local_only,
    }
}

fn history(_: HistoryReadError) -> String {
    "History unavailable or outdated. Refresh this session.".into()
}

struct Cancel(Arc<AtomicBool>);
impl Drop for Cancel {
    fn drop(&mut self) {
        self.0.store(true, Ordering::Release);
    }
}

impl State {
    fn remote_workspace(&self, session_id: &str) -> Result<PathBuf, String> {
        store(self)?;
        let session = self.sessions.get(session_id).ok_or(MISSING)?;
        let path = PathBuf::from(&session.summary.workspace);
        if self.closing
            || session.summary.side_chat_parent_id.is_some()
            || session.summary.archive.is_some()
            || self.deleting_sessions.contains(session_id)
            || self.recovering_worktrees.contains(session_id)
            || session
                .summary
                .worktree
                .as_ref()
                .is_some_and(|t| t.state != SessionWorktreeState::Ready)
            || !path.is_absolute()
        {
            return Err(MISSING.into());
        }
        Ok(path)
    }
}

impl Engine {
    pub fn remote_workspace(&self, session_id: &str) -> Result<PathBuf, String> {
        self.0
            .lock_state()
            .map_err(|_| STORAGE)?
            .remote_workspace(session_id)
    }

    /// Validation, the idle-shutdown decision and checkout claims share
    /// one lock. Hold the guard for the resource's full lifetime, including
    /// detached terminals and in-flight I/O after a client disconnects.
    pub fn reserve_remote_workspace(&self, session_id: &str) -> Result<(PathBuf, Arc<()>), String> {
        let mut state = self.0.lock_state().map_err(|_| STORAGE)?;
        let path = state.remote_workspace(session_id)?;
        // An existing resource can still resolve its binding during a
        // switch attempt it will block. Only new reservations wait.
        state.admit_during_branch_switch(path.to_str().ok_or(MISSING)?)?;
        let guard = state
            .sessions
            .get_mut(session_id)
            .ok_or(MISSING)?
            .reserve_remote_workspace();
        Ok((path, guard))
    }

    pub async fn remote_call(
        &self,
        principal: &str,
        account: &str,
        call: Call,
    ) -> Result<Reply, String> {
        let scope = call.scope();
        self.remote_call_if(principal, account, call, move |required| required == scope)
            .await
    }

    /// The host supplies a live, nonblocking grant check. This also runs
    /// under the admission lock, so it must never re-enter the engine.
    pub async fn remote_call_if(
        &self,
        principal: &str,
        account: &str,
        call: Call,
        permitted: impl Fn(RemoteScope) -> bool + Send + Sync + 'static,
    ) -> Result<Reply, String> {
        self.remote_call_with_reader(principal, Some(account), None, call, permitted)
            .await
    }

    /// Only a device authenticated against the host's own account may use
    /// its read state. It has no authority to move the host's selection.
    pub async fn remote_owner_call_if(
        &self,
        owner: &RemoteOwner,
        call: Call,
        permitted: impl Fn(RemoteScope) -> bool + Send + Sync + 'static,
    ) -> Result<Reply, String> {
        self.remote_call_with_reader(&owner.principal, None, Some(owner.clone()), call, permitted)
            .await
    }

    // Independent accounts keep separate progress. The owner's devices all
    // use the Session's durable unread bit, including the host itself.
    async fn remote_call_with_reader(
        &self,
        principal: &str,
        account: Option<&str>,
        owner: Option<RemoteOwner>,
        call: Call,
        permitted: impl Fn(RemoteScope) -> bool + Send + Sync + 'static,
    ) -> Result<Reply, String> {
        if principal.is_empty() || account.is_some_and(str::is_empty) {
            return Err("Identity required".into());
        }
        let engine = self.clone();
        let account = account.map(str::to_owned);
        let principal = principal.to_owned();
        let guard = Cancel(Arc::new(AtomicBool::new(false)));
        let cancelled = guard.0.clone();
        let result = tokio::task::spawn_blocking(move || {
            let scope = call.scope();
            let files = matches!(
                &call,
                Call::Timeline { .. }
                    | Call::Turns { .. }
                    | Call::Control { .. }
                    | Call::SessionView { .. }
                    | Call::SessionChanges { .. }
            ) && permitted(RemoteScope::FileRead);
            let revoked = || {
                cancelled.load(Ordering::Acquire)
                    || !permitted(scope)
                    || (files && !permitted(RemoteScope::FileRead))
            };
            if revoked() {
                return Err(STALE.into());
            }
            let mut reply = engine.remote_operation(
                &principal,
                account.as_deref(),
                owner.as_ref(),
                call,
                files,
                &revoked,
            )?;
            if revoked() {
                return Err(STALE.into());
            }
            if serde_json::to_vec(&reply).map_err(|_| STORAGE)?.len() > 960 * 1024 {
                // A large control still opens through the normal anchored read.
                if let Reply::SessionView { updates, .. } = &mut reply
                    && updates.take().is_some()
                    && serde_json::to_vec(&reply).map_err(|_| STORAGE)?.len() <= 960 * 1024
                {
                    return Ok(reply);
                }
                return Err(SIZE.into());
            }
            Ok(reply)
        })
        .await
        .map_err(|_| STORAGE)?;
        drop(guard);
        result
    }

    fn remote_operation(
        &self,
        principal: &str,
        account: Option<&str>,
        owner: Option<&RemoteOwner>,
        call: Call,
        files: bool,
        cancelled: &dyn Fn() -> bool,
    ) -> Result<Reply, String> {
        // Side chats are temporary tabs on the host, never independently
        // addressable Sessions. This identity is immutable for a Session ID.
        if let Some(id) = call.session_id()
            && self.0.lock_state().map_err(|_| STORAGE)?.is_side_chat(id)
        {
            return Err(MISSING.into());
        }
        let session_view = matches!(
            &call,
            Call::SessionView { .. } | Call::SessionChanges { .. }
        );
        let checkpoint = match &call {
            Call::SessionChanges { epoch, after, .. } => Some((epoch.clone(), *after)),
            _ => None,
        };
        match call {
            Call::SessionAction { .. } | Call::QueueAction { .. } | Call::SetModel { .. } => {
                self.remote_action(principal, account, call, cancelled)
            }
            Call::MessageBlock {
                session_id,
                intent_id,
                index,
                offset,
                data_base64,
            } => {
                let owner = owner.ok_or(STALE)?;
                let state = self.0.lock_state().map_err(|_| STORAGE)?;
                let session = state.sessions.get(&session_id).ok_or(MISSING)?;
                if state.closing
                    || cancelled()
                    || session.summary.archive.is_some()
                    || !state
                        .providers
                        .descriptor(&session.summary.provider_instance)
                        .is_some_and(|d| d.capabilities.attachments)
                    || send::reserved(&state, principal, &intent_id)?
                {
                    return Err(STALE.into());
                }
                drop(state);
                owner.append(&session_id, &intent_id, index, offset, data_base64)
            }
            Call::Mentions { session_id } => self.remote_mentions(&session_id, cancelled),
            Call::LaunchProviders { session_id } => self.remote_launch_providers(&session_id),
            Call::Models { session_id } => self.remote_models(&session_id),
            Call::ImportPreview {
                session_id,
                revision,
            } => self.remote_import(&session_id, &revision, None, cancelled),
            Call::ImportSession {
                session_id,
                revision,
                source_revision,
            } => self.remote_import(&session_id, &revision, Some(&source_revision), cancelled),
            Call::Search { query, titles_only } => {
                if query.query.len() > 1024 {
                    return Err(SIZE.into());
                }
                let mut results = if titles_only {
                    self.search_session_titles(query)
                } else {
                    self.search_sessions(query)
                }
                .map_err(|_| STORAGE)?;
                let state = self.0.lock_state().map_err(|_| STORAGE)?;
                results.sessions.retain_mut(|row| {
                    let Some(session) = state.sessions.get(&row.session_id) else {
                        return false;
                    };
                    if row.title == session.summary.workspace {
                        row.title = projection::folder(&row.title);
                        row.title_matches.clear();
                    }
                    true
                });
                Ok(Reply::Search { results })
            }
            Call::Find { query } => {
                if query.query.len() > 1024 {
                    return Err(SIZE.into());
                }
                Ok(Reply::Find {
                    results: self.find_in_session(query).map_err(|_| STORAGE)?,
                })
            }
            Call::Diff { session_id } => self.remote_changes(&session_id, None, true),
            Call::SessionRows { session_ids } => self.remote_rows(account, &session_ids),
            Call::Overview { archived, offset } => self.remote_overview(account, archived, offset),
            Call::Timeline { session_id, window } => {
                let mut page = self
                    .read_session_history(&session_id, window)
                    .map_err(history)?;
                for turn in &mut page.entries {
                    projection::sanitize_turn(turn, files);
                }
                Ok(Reply::Timeline { page })
            }
            Call::Activity {
                session_id,
                turn_id,
                collection,
                window,
            } => projection::items(self.read_turn_items(&session_id, &turn_id, collection, window)),
            Call::Children {
                session_id,
                window,
                list,
            } => projection::items(if list {
                self.read_session_subagent_list(&session_id, window)
            } else {
                self.read_session_subagents(&session_id, window)
            }),
            Call::ChildActivity {
                session_id,
                child_item_id,
                window,
            } => {
                projection::items(self.read_subagent_activity(&session_id, &child_item_id, window))
            }
            Call::Browse {
                query,
                archived,
                project_id,
                offset,
            } => self.remote_browse(account, query, archived, project_id, offset),
            Call::Control { session_id }
            | Call::SessionView { session_id }
            | Call::SessionChanges { session_id, .. } => {
                let mut state = self.0.lock_state().map_err(|_| STORAGE)?;
                let s = state.sessions.get(&session_id).ok_or(MISSING)?;
                let latest = if s.next_turn == 0 {
                    None
                } else {
                    Some(store(&state)?.latest_turn(&session_id).map_err(history)?)
                };
                let template = latest
                    .as_ref()
                    .and_then(|latest| Self::remote_template_allowed(&state, &s.summary, latest))
                    .map(Box::new);
                let session = summary(metadata(&state)?, account, s)?;
                let revision = send::revision(&state, s)?;
                if session_view {
                    let mut control =
                        Box::new(projection::control(&state, s, &session, latest, files)?);
                    if checkpoint.is_some() {
                        projection::fork_markers(&s.summary, &mut control.summary);
                        if let Some(fork) = &mut control.summary.remote_fork {
                            fork.available &= template.is_some();
                        }
                    } else {
                        // Older clients cannot confirm binding without a provider reference.
                        control.summary.fork = None;
                    }
                    let editable_queue_ids = (checkpoint.is_some()
                        && control.summary.queue.entries.len() == s.summary.queue.entries.len())
                    .then(|| queue::editable_ids(s, &control.summary.queue));
                    let updates = checkpoint.and_then(|(epoch, after)| {
                        let after = after.filter(|_| epoch == control.epoch);
                        state
                            .remote_updates
                            .read(&session_id, after, control.sequence, files)
                    });
                    return Ok(Reply::SessionView {
                        control,
                        updates,
                        editable_queue_ids,
                        revision,
                        activity: session.activity,
                        template,
                    });
                }
                let latest = latest.map(|t| turn(t, files)).map(Box::new);
                let mut requests = vec![];
                let mut remaining = 512 * 1024usize;
                for r in s
                    .detail
                    .requests
                    .iter()
                    .filter(|r| r.status == RequestStatus::Pending)
                {
                    let size = serde_json::to_vec(r).map_err(|_| STORAGE)?.len();
                    remaining = remaining.checked_sub(size).ok_or(SIZE)?;
                    requests.push(request(r));
                }
                Ok(Reply::Control {
                    epoch: state.epoch.clone(),
                    sequence: state.sequence,
                    session,
                    template,
                    revision,
                    latest,
                    requests,
                })
            }
            Call::Turns { session_id, window } => {
                let p = self
                    .read_session_history(&session_id, window)
                    .map_err(history)?;
                Ok(Reply::Turns {
                    page: HistoryPage {
                        epoch: p.epoch,
                        sequence: p.sequence,
                        session_id: p.session_id,
                        parent_id: p.parent_id,
                        collection_revision: p.collection_revision,
                        entries: p.entries.into_iter().map(|t| turn(t, files)).collect(),
                        before_cursor: p.before_cursor,
                        after_cursor: p.after_cursor,
                        has_older: p.has_older,
                        has_newer: p.has_newer,
                    },
                })
            }
            Call::Items {
                session_id,
                turn_id,
                window,
            } => {
                let mut page = self
                    .read_turn_items(&session_id, &turn_id, HistoryItemCollection::All, window)
                    .map_err(history)?;
                for i in &mut page.entries {
                    projection::sanitize_item(i);
                    i.subagent = None;
                }
                Ok(Reply::Items { page })
            }
            Call::Requests {
                session_id,
                turn_id,
                window,
            } => Ok(Reply::Requests {
                page: self
                    .read_turn_requests(&session_id, &turn_id, window)
                    .map_err(history)?,
            }),
            Call::Questions {
                session_id,
                request_id,
                window,
            } => Ok(Reply::Questions {
                page: self
                    .read_request_questions(&session_id, &request_id, window)
                    .map_err(history)?,
            }),
            Call::Selections {
                session_id,
                request_id,
                question_id,
                window,
            } => Ok(Reply::Selections {
                page: self
                    .read_question_selections(&session_id, &request_id, &question_id, window)
                    .map_err(history)?,
            }),
            Call::ItemChanges {
                session_id,
                item_id,
                window,
            } => Ok(Reply::ItemChanges {
                page: self
                    .read_item_changes(&session_id, &item_id, window)
                    .map_err(history)?,
            }),
            Call::Text {
                session_id,
                text_ref,
                window,
            } => Ok(Reply::Text {
                chunk: self
                    .read_history_text(&session_id, text_ref, window)
                    .map_err(history)?,
            }),
            Call::Workspace { session_id } => self.remote_changes(&session_id, None, false),
            Call::Patch {
                session_id,
                revision,
                path,
                layer,
            } => self.remote_changes(&session_id, Some((revision, path, layer)), false),
            Call::MarkRead {
                session_id,
                activity: seen,
            } => {
                let state = self.0.lock_state().map_err(|_| STORAGE)?;
                let s = state.sessions.get(&session_id).ok_or(MISSING)?;
                if read_token(s, account)? != seen || cancelled() {
                    return Err(STALE.into());
                }
                if let Some(account) = account {
                    record_read(metadata(&state)?, account, &session_id, &seen)?;
                } else if s.summary.unread && s.summary.archive.is_none() {
                    // The activity fence and the actual write share the same
                    // lock. A delayed reader cannot clear a newer completion.
                    let command = Command::MarkSession {
                        command_id: id(),
                        session_id,
                        unread: false,
                    };
                    let receipt = self.dispatch_locked(
                        state,
                        command,
                        None,
                        &mut None,
                        None,
                        crate::CommandReads::default(),
                    );
                    if !receipt.accepted {
                        return Err(STALE.into());
                    }
                }
                Ok(Reply::Accepted)
            }
            Call::Start { .. }
            | Call::Send { .. }
            | Call::Receipt { .. }
            | Call::CloseUnseen { .. } => self.remote_send(principal, owner, call, cancelled),
            Call::Stop { .. } | Call::Approve { .. } | Call::Answer { .. } => {
                self.remote_response(call, cancelled)
            }
        }
    }

    fn remote_import(
        &self,
        session_id: &str,
        revision: &str,
        source: Option<&str>,
        cancelled: &dyn Fn() -> bool,
    ) -> Result<Reply, String> {
        const UNAVAILABLE: &str = "Choose an available Project and provider that support import.";
        let (project, instance, home) = {
            let state = self.0.lock_state().map_err(|_| STORAGE)?;
            let s = state.sessions.get(session_id).ok_or(MISSING)?;
            if send::revision(&state, s)? != revision || cancelled() {
                return Err(STALE.into());
            }
            let latest = store(&state)?.latest_turn(session_id).map_err(history)?;
            Self::remote_template_allowed(&state, &s.summary, &latest).ok_or(UNAVAILABLE)?;
            let project = s
                .summary
                .project_id
                .as_ref()
                .and_then(|id| state.projects.get(id))
                .filter(|p| p.root == s.summary.workspace)
                .ok_or(UNAVAILABLE)?;
            let home = s.summary.provider_config_home.clone().ok_or(UNAVAILABLE)?;
            (
                project.id.clone(),
                s.summary.provider_instance.clone(),
                home,
            )
        };
        let current = |state: &State| {
            !cancelled()
                && state.sessions.get(session_id).is_some_and(|s| {
                    s.summary.provider_config_home.as_ref() == Some(&home)
                        && state
                            .projects
                            .get(&project)
                            .is_some_and(|p| p.root == s.summary.workspace)
                        && send::revision(state, s).is_ok_and(|r| r == revision)
                        && Self::remote_template(state, &s.summary).is_some()
                })
        };
        let source = source
            .map(|token| token.split_once('.').ok_or(STALE))
            .transpose()?;
        let allow_create = |state: &State| {
            source.is_some_and(|(file, stamp)| {
                import_generation(state, revision)
                    .and_then(|generation| digest((file, generation)))
                    .is_ok_and(|expected| expected == stamp)
            })
        };
        let review = super::external_sessions::RemoteReview {
            session_id,
            home: &home,
            current: &current,
            allow_create: &allow_create,
        };
        if let Some((source, _)) = source {
            let session_id = self
                .import_external_if(&project, &instance, source, Some(&review), cancelled)
                .map_err(|_| "Import unavailable. Review the conversations again.")?;
            return Ok(Reply::Imported { session_id });
        }
        let mut sessions = self
            .preview_external_if(&project, &instance, Some(&review))
            .map_err(|_| UNAVAILABLE)?;
        // The provider's conversation identifier is not a remote capability.
        // Reuse the bounded, project- and file-specific revision as the row key.
        let generation = {
            let state = self.0.lock_state().map_err(|_| STORAGE)?;
            import_generation(&state, revision)?
        };
        for entry in &mut sessions.entries {
            if entry.title.contains(&entry.conversation_id)
                || entry.title.split_whitespace().any(|word| {
                    word.starts_with(['/', '\\']) || word.as_bytes().get(1) == Some(&b':')
                })
            {
                entry.title = "Imported Session".into();
            }
            let stamp = digest((&entry.revision, &generation))?;
            entry.revision.push('.');
            entry.revision.push_str(&stamp);
            entry.conversation_id.clone_from(&entry.revision);
        }
        Ok(Reply::ImportPreview { sessions })
    }

    fn remote_browse(
        &self,
        account: Option<&str>,
        query: String,
        archived: bool,
        project_id: Option<String>,
        offset: u32,
    ) -> Result<Reply, String> {
        const PAGE: usize = 64;
        let query = query.trim().chars().take(200).collect::<String>();
        let matches = if query.is_empty() || archived {
            HashSet::new()
        } else {
            let result = self
                .search_sessions(SessionSearchQuery {
                    query: query.clone(),
                    active_session_id: None,
                    picked_session_id: None,
                })
                .map_err(|_| STORAGE)?;
            result
                .messages
                .into_iter()
                .map(|m| m.session_id)
                .chain(result.sessions.into_iter().map(|s| s.session_id))
                .collect()
        };
        let query = query.to_lowercase();
        let state = self.0.lock_state().map_err(|_| STORAGE)?;
        let db = metadata(&state)?;
        let mut projects: Vec<_> = state.projects.values().collect();
        projects.sort_unstable_by_key(|p| p.position);
        let projects = projects
            .into_iter()
            .map(|p| RemoteProject {
                id: p.id.clone(),
                name: p.name.chars().take(256).collect(),
            })
            .collect();
        let mut results: Vec<_> = state
            .sessions
            .values()
            .filter(|s| {
                let v = &s.summary;
                v.side_chat_parent_id.is_none()
                    && v.archive.is_some() == archived
                    && (project_id.is_none() || project_id == v.project_id)
                    && (query.is_empty()
                        || matches.contains(&v.id)
                        || v.title.to_lowercase().contains(&query))
            })
            .collect();
        results.sort_unstable_by(|a, b| {
            b.summary
                .last_activity_at_ms
                .total_cmp(&a.summary.last_activity_at_ms)
                .then_with(|| a.summary.id.cmp(&b.summary.id))
        });
        let next_offset = offset
            .checked_add(PAGE as u32)
            .filter(|n| (*n as usize) < results.len());
        let sessions = results
            .into_iter()
            .skip(offset as usize)
            .take(PAGE)
            .map(|s| summary(db, account, s))
            .collect::<Result<_, _>>()?;
        Ok(Reply::Browse {
            epoch: state.epoch.clone(),
            sequence: state.sequence,
            projects,
            sessions,
            next_offset,
        })
    }

    fn remote_changes(
        &self,
        session: &str,
        patch: Option<(String, String, WorkspaceChangeLayer)>,
        include_patches: bool,
    ) -> Result<Reply, String> {
        let path = self.remote_workspace(session)?;
        let workspace = path.to_str().ok_or(MISSING)?;
        let checkout = super::draft::checkout_for(workspace);
        let mut snapshot = self.read_workspace_changes(session).map_err(|_| STALE)?;
        if snapshot.workspace != workspace
            || checkout != super::draft::checkout_for(workspace)
            || self.remote_workspace(session)? != path
        {
            return Err(STALE.into());
        }
        // The full content participates, not just counts or filenames. A
        // patch request never feeds a client-provided path to Git.
        let revision = digest((&checkout, &snapshot))?;
        if let Some((expected, path, layer)) = patch {
            if revision == expected
                && let WorkspaceChangesData::Ready { files, .. } = snapshot.data
                && let Some(file) = files
                    .into_iter()
                    .find(|f| f.path == path && f.layer == layer)
            {
                return Ok(Reply::Patch { file });
            }
            return Err(STALE.into());
        }
        match &mut snapshot.data {
            WorkspaceChangesData::Ready { files, .. } => {
                // Share a single Git read across the panel. An unusually
                // large patch must not prevent the rest of the list loading.
                let mut budget = if include_patches { 920 * 1024usize } else { 0 };
                for file in files.iter_mut() {
                    let body = file.patch.take();
                    budget = budget
                        .saturating_sub(serde_json::to_vec(file).map_err(|_| STORAGE)?.len() + 1);
                    file.patch = body;
                }
                for file in files {
                    if let Some(patch) = &file.patch {
                        let length = serde_json::to_vec(patch).map_err(|_| STORAGE)?.len();
                        if length > budget {
                            file.patch = None;
                        } else {
                            budget -= length;
                        }
                    }
                }
            }
            WorkspaceChangesData::Unavailable { message } => {
                *message = "Workspace changes unavailable".into()
            }
            WorkspaceChangesData::PlatformUnavailable { message } => {
                *message = "Unsupported on this host".into()
            }
            WorkspaceChangesData::NoGit => {}
        }
        Ok(Reply::Workspace {
            revision,
            data: snapshot.data,
        })
    }

    fn remote_response(&self, call: Call, cancelled: &dyn Fn() -> bool) -> Result<Reply, String> {
        // Check identity and adapter semantics under the dispatch lock. Local
        // Interrupt intentionally follows steering; a remote Stop never does.
        let state = self.0.lock_state().map_err(|_| STORAGE)?;
        let (session, turn) = match &call {
            Call::Stop {
                session_id,
                turn_id,
            }
            | Call::Approve {
                session_id,
                turn_id,
                ..
            }
            | Call::Answer {
                session_id,
                turn_id,
                ..
            } => (session_id, turn_id),
            _ => return Err(STALE.into()),
        };
        let s = state.sessions.get(session).ok_or(MISSING)?;
        if s.summary.archive.is_some()
            || !s
                .detail
                .turns
                .last()
                .is_some_and(|t| &t.id == turn && t.status == TurnStatus::Working)
        {
            return Err(STALE.into());
        }
        let request = |rid: &str| {
            s.detail
                .requests
                .iter()
                .find(|r| r.id == rid && &r.turn_id == turn && pending(r))
        };
        let command_id = id();
        let command = match &call {
            Call::Stop { .. } => Command::Interrupt {
                command_id,
                session_id: session.clone(),
                turn_id: turn.clone(),
            },
            Call::Approve {
                request_id,
                option_id,
                ..
            } if request(request_id).is_some_and(|r| allowed(r, option_id)) => {
                Command::AnswerRequest {
                    command_id,
                    session_id: session.clone(),
                    request_id: request_id.clone(),
                    option_id: option_id.clone(),
                }
            }
            Call::Answer {
                request_id,
                answers,
                ..
            } if request(request_id)
                .and_then(|r| r.question.as_ref())
                .is_some_and(|q| super::question::valid_questions(&q.questions))
                && answers.len() <= 128
                && answers
                    .iter()
                    .all(|a| a.option_ids.len() <= 256 && a.text.len() <= 65536) =>
            {
                Command::AnswerQuestion {
                    command_id,
                    session_id: session.clone(),
                    request_id: request_id.clone(),
                    answers: answers.clone(),
                }
            }
            _ => return Err(STALE.into()),
        };
        if cancelled() {
            return Err(STALE.into());
        }
        let receipt = self.dispatch_locked(
            state,
            command,
            None,
            &mut None,
            None,
            super::CommandReads::default(),
        );
        if receipt.accepted {
            Ok(Reply::Accepted)
        } else {
            Err(STALE.into())
        }
    }
}
