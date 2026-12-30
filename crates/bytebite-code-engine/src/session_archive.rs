//! Archive and restore Sessions, and archive inactive ones (GEN-45).
//!
//! The archive state is part of the saved Session summary, so it commits with
//! the same transaction and receipt as any Session change. Archived Sessions
//! stay in engine memory so their history remains readable; active lists and
//! their events leave them out.
use super::delegated_tasks::{self, DelegatedTask, DeliveryState};
use super::history_store::AgentRecords;
use super::{Engine, State, now};
use bytebite_code_contracts::{
    ARCHIVE_RETENTION_SETTING_KEY, ArchiveBlocker, ArchiveDelegatedTasks, ArchiveReason,
    ArchiveWait, ArchiveWaitState, ArchivedSession, ArchivedSessionPage, ArchivedSessionQuery,
    Command, CommandReceipt, EngineUpdate, EntityUpdate, INACTIVITY_ARCHIVE_MAX_DAYS,
    INACTIVITY_ARCHIVE_MIN_DAYS, INACTIVITY_ARCHIVE_SETTING_KEY, SessionArchive, SessionSummary,
    Setting,
};
use std::{sync::Arc, time::Duration};
use tokio::task::JoinHandle;

/// A local Restore stays bound to the archive the user actually saw.
/// Wall-clock archive times can repeat. Keep the observation out of the
/// persisted and remote contracts, whose lifetimes exceed this engine's.
#[derive(Clone, Debug)]
pub struct LocalArchiveEntry {
    pub details: ArchivedSession,
    pub epoch: String,
    pub observed: u32,
}

impl LocalArchiveEntry {
    pub fn restore_target(&self) -> super::LocalTarget {
        super::LocalTarget::restore_archive(&self.epoch, &self.details.session_id, self.observed)
    }
}

pub struct LocalArchivePage {
    pub sessions: Vec<LocalArchiveEntry>,
    pub next_cursor: Option<String>,
}

pub(super) const DAY_MS: f64 = 86_400_000.0;
/// While the period is on, Sessions are checked again at least this often, so
/// a due Session that still had work, or one unpinned since, is not missed.
const RECHECK: Duration = Duration::from_secs(60 * 60);
const DEFAULT_PAGE: usize = 50;
const MAX_PAGE: usize = 200;

pub(super) const ARCHIVED_SEND: &str = "This session is archived. Restore it before sending.";
const ARCHIVED_CHANGE: &str = "This session is archived. Restore it first.";
const TASKS_UNREADABLE: &str = "This session's delegated tasks could not be read.";

/// What `ArchiveWithDelegatedTasks` commits with the archive besides the
/// Session: the tasks it cancels and the results it disposes, and the
/// children to stop once that commit stands.
#[derive(Default)]
pub(super) struct ArchivedTasks {
    pub(super) records: Vec<DelegatedTask>,
    pub(super) stopping: Vec<String>,
}

/// The Sessions waiting to be archived once their delegated tasks end that
/// a change gives new work: a Turn that starts in one, or a message that
/// joins its queue. Any way work starts or is queued ends the request, as
/// the user's own message does.
pub(super) fn archive_requests_ended(state: &State, changes: &[EntityUpdate]) -> Vec<String> {
    if state.archive_after_tasks.is_empty() {
        return vec![];
    }
    let mut ended: Vec<String> = vec![];
    for change in changes {
        let session_id = match change {
            EntityUpdate::TurnChanged { session_id, turn } if turn.status.is_active() => session_id,
            EntityUpdate::SessionChanged { session }
                if state.sessions.get(&session.id).is_some_and(|before| {
                    session.queue.entries.iter().any(|entry| {
                        !before
                            .summary
                            .queue
                            .entries
                            .iter()
                            .any(|known| known.id == entry.id)
                    })
                }) =>
            {
                &session.id
            }
            _ => continue,
        };
        if state.archive_after_tasks.contains(session_id) && !ended.contains(session_id) {
            ended.push(session_id.clone());
        }
    }
    ended
}

/// The inactivity sweep waiting for its next due time.
pub(super) struct SweepTimer(JoinHandle<()>);

impl Drop for SweepTimer {
    fn drop(&mut self) {
        self.0.abort();
    }
}

/// The latest activity that restarts the inactivity period: the last user
/// message or Turn request, start or settlement (all recorded as the Session's
/// last activity), a restore, or else its creation.
pub(super) fn inactivity_anchor(summary: &SessionSummary) -> f64 {
    summary
        .last_activity_at_ms
        .max(summary.restored_at_ms.unwrap_or(f64::MIN))
        .max(summary.created_at_ms)
}

/// The inactivity period a saved setting value selects; anything else is Off.
pub(super) fn inactivity_days(value: &serde_json::Value) -> Option<u32> {
    value
        .as_u64()
        .and_then(|days| u32::try_from(days).ok())
        .filter(|days| (INACTIVITY_ARCHIVE_MIN_DAYS..=INACTIVITY_ARCHIVE_MAX_DAYS).contains(days))
}

pub(super) fn retention_days(value: &serde_json::Value) -> Option<u32> {
    inactivity_days(value).filter(|days| matches!(days, 3 | 7 | 14 | 20 | 30))
}

pub(super) fn validate_archive_setting(setting: &Setting) -> Result<(), String> {
    if setting.key == ARCHIVE_RETENTION_SETTING_KEY {
        return retention_days(&setting.value)
            .map(|_| ())
            .ok_or_else(|| "Choose 3, 7, 14, 20 or 30 days in Archived".into());
    }
    inactivity_days(&setting.value).map(|_| ()).ok_or_else(|| {
        format!(
            "Choose a whole number of days from {INACTIVITY_ARCHIVE_MIN_DAYS} to {INACTIVITY_ARCHIVE_MAX_DAYS}"
        )
    })
}

fn cursor(row: &ArchivedSession) -> String {
    format!("{}:{}", row.archived_at_ms, row.session_id)
}

fn parse_cursor(cursor: &str) -> Result<(f64, &str), String> {
    cursor
        .split_once(':')
        .and_then(|(at, id)| Some((at.parse::<f64>().ok()?, id)))
        .filter(|(at, id)| at.is_finite() && !id.is_empty())
        .ok_or_else(|| "The archived Session list changed; read it from the start".to_string())
}

impl State {
    pub(super) fn archived(&self, session_id: &str) -> bool {
        self.sessions
            .get(session_id)
            .is_some_and(|session| session.summary.archive.is_some())
    }

    pub(super) fn inactivity_archive_days(&self) -> Option<u32> {
        self.settings
            .get(INACTIVITY_ARCHIVE_SETTING_KEY)
            .and_then(|setting| inactivity_days(&setting.value))
    }

    pub(super) fn archive_retention_days(&self) -> Option<u32> {
        self.settings
            .get(ARCHIVE_RETENTION_SETTING_KEY)
            .and_then(|setting| retention_days(&setting.value))
    }

    /// The clock the archive time and the inactivity sweep read.
    pub(super) fn archive_now(&self) -> f64 {
        #[cfg(test)]
        return now() + self.archive_clock_offset_ms;
        #[cfg(not(test))]
        now()
    }

    /// Why this Session cannot be archived now, worded for the user, checked in
    /// the spec's order. Archive never interrupts work, so every kind of pending
    /// work refuses it.
    pub(super) fn archive_blocker(&self, session_id: &str) -> Option<String> {
        self.archive_refusal(session_id, true).map(|(text, _)| text)
    }

    /// The blocker, with or without the delegated tasks the Session still runs:
    /// `ArchiveWithDelegatedTasks` deals with those itself.
    pub(super) fn archive_blocker_with(
        &self,
        session_id: &str,
        delegated_tasks: bool,
    ) -> Option<String> {
        self.archive_refusal(session_id, delegated_tasks)
            .map(|(text, _)| text)
    }

    /// The blocker worded for the user and, where the refusal offers a way
    /// past it, typed (GEN-69).
    fn archive_refusal(
        &self,
        session_id: &str,
        delegated_tasks: bool,
    ) -> Option<(String, Option<ArchiveBlocker>)> {
        let session = self.sessions.get(session_id)?;
        let blocker = |text: &str| Some((text.to_string(), None));
        if session.summary.side_chat_parent_id.is_some() {
            return blocker("Close Side chat from its tab.");
        }
        if self.sessions.values().any(|s| {
            s.summary.side_chat_parent_id.as_deref() == Some(session_id)
                && s.summary.side_chat_expires_at_ms.is_none()
        }) {
            return blocker("Close Side chat before archiving this session.");
        }
        if session.remote_workspace_busy() {
            return blocker(
                "Close remote terminals and finish file transfers before archiving this session.",
            );
        }
        if session.summary.pending_requests != 0 {
            return blocker("This session is waiting for your answer. Answer it, then archive.");
        }
        if session.summary.latest_turn_status.is_active() || self.runtime_turn(session_id).is_some()
        {
            return blocker(
                "This session has a working turn. Stop it or wait for it to finish, then archive.",
            );
        }
        // Archive would end the runtime a background subagent runs in.
        if self.subagent_working(session_id) {
            return blocker(
                "This session has a subagent running. Wait for it to finish, then archive.",
            );
        }
        // Archive never interrupts work, and a task's result would be lost.
        if delegated_tasks && let Some(running) = self.delegated_tasks_blocker(session_id) {
            return Some(running);
        }
        if self.task_pinned(session_id) {
            return blocker(
                "This session has background tasks running. Stop them or wait for them to finish, then archive.",
            );
        }
        // A delegated child's Request notice goes with the archive, as an
        // owed result does (GEN-69).
        if session
            .summary
            .queue
            .entries
            .iter()
            .any(|entry| entry.child_request_id.is_none())
        {
            return blocker("This session has queued messages. Send or remove them, then archive.");
        }
        if self
            .restart_offer(session_id)
            .is_some_and(|offer| offer.armed())
        {
            return blocker(
                "This session is about to continue its interrupted turn. Cancel the continuation, then archive.",
            );
        }
        // An archived Session never wakes, so archiving an armed one would drop
        // the resume the user chose.
        if session
            .summary
            .limit
            .as_ref()
            .is_some_and(|limit| limit.auto_resume_at_ms.is_some())
        {
            return blocker(
                "This session will resume when its usage limit resets. Cancel the resume, then archive.",
            );
        }
        if self.deleting_sessions.contains(session_id) {
            return blocker("This session is being deleted.");
        }
        if self.recovering_worktrees.contains(session_id) {
            return blocker(super::session_worktrees::CLEANING_UP_WORKTREE);
        }
        None
    }

    /// The delegated tasks this Session runs, named, as the blocker the
    /// archive dialog offers its two ways past (GEN-69).
    fn delegated_tasks_blocker(
        &self,
        session_id: &str,
    ) -> Option<(String, Option<ArchiveBlocker>)> {
        let tasks = match delegated_tasks::running_of_parent_named(self, session_id) {
            Ok(tasks) => tasks,
            Err(_) => return Some((TASKS_UNREADABLE.into(), None)),
        };
        let text = match tasks.as_slice() {
            [] => return None,
            [task] => format!(
                "This Session has a delegated task running: {}. Archive it when the task \
                 ends, or stop it and archive.",
                task.title
            ),
            _ => format!(
                "This Session has delegated tasks running: {}. Archive it when they end, or \
                 stop them and archive.",
                tasks
                    .iter()
                    .map(|task| task.title.as_str())
                    .collect::<Vec<_>>()
                    .join(", ")
            ),
        };
        Some((text, Some(ArchiveBlocker::DelegatedTasks { tasks })))
    }

    /// The Session's latest Turn, which a request to archive it once its
    /// delegated tasks end is shown after.
    fn latest_turn_id(&self, session_id: &str) -> Option<String> {
        self.sessions
            .get(session_id)?
            .detail
            .turns
            .last()
            .map(|turn| turn.id.clone())
    }

    /// The refusal for a command naming an archived Session. Reading, selecting,
    /// deleting, archiving again and restoring stay available.
    pub(super) fn archived_refusal(&self, command: &Command) -> Option<String> {
        let session_id = command.session_id()?;
        if !self.archived(session_id) {
            return None;
        }
        match command {
            Command::SelectSession { .. }
            | Command::CreateFork { .. }
            | Command::DeleteSession { .. }
            | Command::ArchiveSession { .. }
            | Command::ArchiveWithDelegatedTasks { .. }
            | Command::CancelArchiveWait { .. }
            | Command::RestoreSession { .. } => None,
            Command::SendMessage { .. }
            | Command::QueueMessage { .. }
            | Command::SteerTurn { .. }
            | Command::SteerQueuedMessage { .. }
            | Command::ResumeQueue { .. }
            | Command::ContinueInterruptedTurn { .. }
            | Command::ResumeLimitedTurn { .. }
            | Command::CompactIdleSession { .. } => Some(ARCHIVED_SEND.into()),
            _ => Some(ARCHIVED_CHANGE.into()),
        }
    }

    /// The wire form of a committed Session change: an archived Session leaves
    /// the active lists instead of updating them.
    pub(super) fn session_update(&self, session_id: &str) -> Result<EngineUpdate, String> {
        let session = self.sessions.get(session_id).ok_or("Session is missing")?;
        Ok(if session.summary.archive.is_some() {
            EngineUpdate::SessionArchived {
                session_id: session_id.into(),
            }
        } else {
            EngineUpdate::SessionChanged {
                session: session.visible_summary(),
            }
        })
    }

    pub(super) fn archived_sessions(
        &self,
        query: &ArchivedSessionQuery,
    ) -> Result<ArchivedSessionPage, String> {
        let limit = match query.limit {
            None | Some(0) => DEFAULT_PAGE,
            Some(limit) => (limit as usize).min(MAX_PAGE),
        };
        let after = query.cursor.as_deref().map(parse_cursor).transpose()?;
        let mut rows: Vec<ArchivedSession> = self
            .sessions
            .values()
            .filter_map(|session| {
                let summary = &session.summary;
                let archive = summary.archive?;
                Some(ArchivedSession {
                    session_id: summary.id.clone(),
                    provider_conversation_reference: summary
                        .provider_conversation_reference
                        .clone(),
                    title: summary.title.clone(),
                    project_id: summary.project_id.clone(),
                    project_name: summary
                        .project_id
                        .as_ref()
                        .and_then(|id| self.projects.get(id))
                        .map(|project| project.name.clone()),
                    workspace: summary.workspace.clone(),
                    archived_at_ms: archive.archived_at_ms,
                    reason: archive.reason,
                })
            })
            .collect();
        // Newest archived first; the id orders Sessions archived at the same time.
        rows.sort_by(|a, b| {
            b.archived_at_ms
                .total_cmp(&a.archived_at_ms)
                .then_with(|| a.session_id.cmp(&b.session_id))
        });
        let start = after.map_or(0, |(at, id)| {
            rows.partition_point(|row| {
                row.archived_at_ms > at
                    || (row.archived_at_ms == at && row.session_id.as_str() <= id)
            })
        });
        let mut sessions: Vec<_> = rows.into_iter().skip(start).take(limit + 1).collect();
        let next_cursor = (sessions.len() > limit).then(|| {
            sessions.truncate(limit);
            cursor(sessions.last().expect("a full page"))
        });
        Ok(ArchivedSessionPage {
            sessions,
            next_cursor,
        })
    }
}

impl Engine {
    /// The guarded archive decision, rechecked under the engine lock that
    /// commits it. Archiving an archived Session changes nothing.
    pub(super) fn archive_session(
        &self,
        state: &State,
        receipt: &mut CommandReceipt,
        changes: &mut Vec<EntityUpdate>,
        session_id: &str,
        reason: ArchiveReason,
    ) {
        receipt.session_id = Some(session_id.into());
        let Some(session) = state.sessions.get(session_id) else {
            receipt.error = Some("Session not found".into());
            return;
        };
        if session.summary.archive.is_none() {
            if let Some((text, blocker)) = state.archive_refusal(session_id, true) {
                receipt.error = Some(text);
                receipt.archive_blocker = blocker;
                return;
            }
            let mut summary = session.summary.clone();
            summary.archive = Some(SessionArchive {
                archived_at_ms: state.archive_now(),
                reason,
            });
            summary.archive_wait = None;
            summary
                .queue
                .entries
                .retain(|entry| entry.child_request_id.is_none());
            changes.push(EntityUpdate::SessionChanged { session: summary });
        }
        receipt.accepted = true;
    }

    /// `ArchiveWithDelegatedTasks` (GEN-69, the owner's answer of 2026-12-07
    /// to question 4): past every other blocker, either stop the tasks the
    /// Session still runs, cancelled as its Stop cancels them, and archive
    /// now, or keep the request until the last of them ends. With none
    /// running it archives now. Stopping them and archiving is one commit
    /// with the receipt: each running task cancelled, each result still
    /// owed disposed, and the archive, so a commit that fails leaves every
    /// task as it was; `archived_tasks.stopping` names the children to stop
    /// once it has committed. It fulfils a request to archive after they
    /// end that still stands.
    pub(super) fn archive_with_delegated_tasks(
        &self,
        state: &mut State,
        receipt: &mut CommandReceipt,
        changes: &mut Vec<EntityUpdate>,
        archived_tasks: &mut ArchivedTasks,
        session_id: &str,
        tasks: ArchiveDelegatedTasks,
    ) {
        receipt.session_id = Some(session_id.into());
        let Some(session) = state.sessions.get(session_id) else {
            receipt.error = Some("Session not found".into());
            return;
        };
        if session.summary.archive.is_some() {
            receipt.accepted = true;
            return;
        }
        if let Some(blocker) = state.archive_blocker_with(session_id, false) {
            receipt.error = Some(blocker);
            return;
        }
        let running = state.running_tasks.of_parent(session_id);
        let read = state.store.as_ref().map(|store| {
            let running = if running {
                delegated_tasks::running_of_parent(&store.connection, session_id)?
            } else {
                vec![]
            };
            delegated_tasks::owed_of_parent(&store.connection, session_id)
                .map(|owed| (running, owed))
        });
        let (running, owed) = match read {
            Some(Ok(read)) => read,
            Some(Err(error)) => {
                self.fail_storage_read(state, &error);
                receipt.error = Some(TASKS_UNREADABLE.into());
                return;
            }
            None => {
                receipt.error = Some("History is unavailable".into());
                return;
            }
        };
        if matches!(tasks, ArchiveDelegatedTasks::AfterTheyEnd) && !running.is_empty() {
            // Asking again while it waits changes nothing.
            if state.archive_after_tasks.insert(session_id.into()) {
                let mut summary = state.sessions[session_id].summary.clone();
                summary.archive_wait = Some(Box::new(ArchiveWait {
                    turn_id: state.latest_turn_id(session_id),
                    state: ArchiveWaitState::Waiting,
                }));
                changes.push(EntityUpdate::SessionChanged { session: summary });
            }
            receipt.accepted = true;
            return;
        }
        let mut cancelled = ArchivedTasks::default();
        let mut entries = vec![];
        for task in running {
            match self.cancelled(state, task) {
                Ok((task, entry)) => {
                    cancelled.stopping.push(task.child_session_id.clone());
                    cancelled.records.push(task);
                    entries.extend(entry);
                }
                Err(error) => {
                    self.fail_storage_read(state, &error);
                    receipt.error = Some(TASKS_UNREADABLE.into());
                    return;
                }
            }
        }
        cancelled
            .records
            .extend(owed.into_iter().map(|task| DelegatedTask {
                delivery: DeliveryState::Disposed,
                ..task
            }));
        let mut summary = state.sessions[session_id].summary.clone();
        summary.archive = Some(SessionArchive {
            archived_at_ms: state.archive_now(),
            reason: ArchiveReason::Manual,
        });
        summary.archive_wait = None;
        summary
            .queue
            .entries
            .retain(|entry| entry.child_request_id.is_none());
        // No task of its runs once this commits: its live counts go with
        // the archive rather than in a second announcement of it.
        if !cancelled.stopping.is_empty() {
            summary.running_delegated_tasks = None;
            summary.child_requests = None;
        }
        changes.extend(entries);
        changes.push(EntityUpdate::SessionChanged { session: summary });
        *archived_tasks = cancelled;
        receipt.accepted = true;
    }

    /// A Session the user asked to archive once its delegated tasks end is
    /// archived when none runs any more: the results its tasks settled with
    /// meanwhile are disposed in the archive's own commit. If something else
    /// blocks it then, the request ends, it stays, and those results are
    /// queued as usual.
    pub(super) fn archive_after_tasks_end(&self, state: &mut State, session_id: &str) {
        if !state.archive_after_tasks.contains(session_id) {
            return;
        }
        if state.running_tasks.of_parent(session_id) {
            return;
        }
        state.archive_after_tasks.remove(session_id);
        let mut receipt = CommandReceipt {
            provider_profile_id: None,
            project_id: None,
            command_id: String::new(),
            accepted: false,
            session_id: None,
            turn_id: None,
            error: None,
            archive_blocker: None,
        };
        let mut changes = Vec::new();
        self.archive_session(
            state,
            &mut receipt,
            &mut changes,
            session_id,
            ArchiveReason::Manual,
        );
        if !receipt.accepted {
            if let Some(reason) = receipt.error {
                self.show_archive_wait_end(state, session_id, ArchiveWaitState::Blocked { reason });
            }
            self.queue_owed_deliveries(state, session_id);
            return;
        }
        let owed = match state
            .store
            .as_ref()
            .map(|store| delegated_tasks::owed_of_parent(&store.connection, session_id))
        {
            Some(Ok(owed)) => owed,
            Some(Err(error)) => {
                self.fail_storage_read(state, &error);
                return;
            }
            None => return,
        };
        let archived = !changes.is_empty();
        let records = AgentRecords {
            request: None,
            tasks: owed
                .into_iter()
                .map(|task| DelegatedTask {
                    delivery: DeliveryState::Disposed,
                    ..task
                })
                .collect(),
        };
        if (archived || !records.tasks.is_empty())
            && self.transition_recording(state, changes, None, true, Some(&records))
            && archived
        {
            self.after_archive(state, session_id);
        }
    }

    /// New work in a Session, its user's message or its deletion ends a
    /// request to archive it once its delegated tasks end; the Session says
    /// so, and the results its tasks settled with meanwhile are then queued
    /// as usual.
    pub(super) fn end_archive_request(&self, state: &mut State, session_id: &str) {
        if state.archive_after_tasks.remove(session_id) && !state.closing {
            self.show_archive_wait_end(state, session_id, ArchiveWaitState::NewWork);
            self.queue_owed_deliveries(state, session_id);
        }
    }

    /// `CancelArchiveWait` (GEN-69): the user drops the request, so the
    /// Session shows nothing of it. Without a request it changes nothing.
    /// The caller queues the owed results once this has committed.
    pub(super) fn cancel_archive_wait(
        &self,
        state: &mut State,
        receipt: &mut CommandReceipt,
        changes: &mut Vec<EntityUpdate>,
        session_id: &str,
    ) -> bool {
        receipt.session_id = Some(session_id.into());
        let Some(session) = state.sessions.get(session_id) else {
            receipt.error = Some("Session not found".into());
            return false;
        };
        receipt.accepted = true;
        if !state.archive_after_tasks.contains(session_id) {
            return false;
        }
        let mut summary = session.summary.clone();
        summary.archive_wait = None;
        changes.push(EntityUpdate::SessionChanged { session: summary });
        state.archive_after_tasks.remove(session_id);
        true
    }

    /// A request that ended without an archive stays after the Turn it was
    /// asked at, saying why. Live only: nothing of it is saved.
    fn show_archive_wait_end(&self, state: &mut State, session_id: &str, ended: ArchiveWaitState) {
        let Some(session) = state.sessions.get(session_id) else {
            return;
        };
        if state.deleting_sessions.contains(session_id) || session.summary.archive.is_some() {
            return;
        }
        let mut summary = session.summary.clone();
        let turn_id = summary
            .archive_wait
            .take()
            .map_or_else(|| state.latest_turn_id(session_id), |wait| wait.turn_id);
        summary.archive_wait = Some(Box::new(ArchiveWait {
            turn_id,
            state: ended,
        }));
        self.transition(
            state,
            vec![EntityUpdate::SessionChanged { session: summary }],
            None,
            false,
        );
    }

    /// Return the Session to the active lists and restart its inactivity period.
    /// Restoring an active Session changes nothing.
    pub(super) fn restore_session(
        &self,
        state: &State,
        receipt: &mut CommandReceipt,
        changes: &mut Vec<EntityUpdate>,
        session_id: &str,
    ) {
        receipt.session_id = Some(session_id.into());
        let Some(session) = state.sessions.get(session_id) else {
            receipt.error = Some("Session not found".into());
            return;
        };
        if session.summary.archive.is_some() {
            let mut summary = session.summary.clone();
            summary.archive = None;
            summary.restored_at_ms = Some(state.archive_now());
            changes.push(EntityUpdate::SessionChanged { session: summary });
        }
        receipt.accepted = true;
    }

    pub(super) fn set_inactivity_archive(
        &self,
        state: &State,
        receipt: &mut CommandReceipt,
        changes: &mut Vec<EntityUpdate>,
        days: Option<u32>,
    ) {
        let saved = state.settings.get(INACTIVITY_ARCHIVE_SETTING_KEY);
        match days {
            None => {
                if saved.is_some() {
                    changes.push(EntityUpdate::SettingRemoved {
                        key: INACTIVITY_ARCHIVE_SETTING_KEY.into(),
                    });
                }
            }
            Some(days) => {
                let setting = Setting {
                    key: INACTIVITY_ARCHIVE_SETTING_KEY.into(),
                    value: days.into(),
                };
                if let Err(error) = validate_archive_setting(&setting) {
                    receipt.error = Some(error);
                    return;
                }
                if saved != Some(&setting) {
                    changes.push(EntityUpdate::SettingChanged { setting });
                }
            }
        }
        receipt.accepted = true;
    }

    /// After an archive commits: nothing hidden keeps running. The quiet
    /// provider runtime closes through the ordinary release path, which keeps
    /// its owned-runtime record for startup cleanup if the close fails.
    pub(super) fn after_archive(&self, state: &mut State, session_id: &str) {
        state.cancel_title(session_id);
        self.remove_restart(state, session_id);
        if state.selected_session.as_deref() == Some(session_id) {
            state.selected_session = None;
        }
        if state
            .runtime(session_id)
            .is_some_and(|runtime| runtime.turn.is_none())
        {
            self.close_attachment(state, session_id);
        }
    }

    /// Independent clocks share one wake-up. Decide from committed state under
    /// the engine lock, never from an earlier timer's list of candidates.
    pub(super) fn sweep_inactive(&self, state: &mut State) {
        state.archive_sweep = None;
        if state.closing || !state.restart_ready || Self::storage_failed(state) {
            return;
        }
        let inactivity = state.inactivity_archive_days();
        let retention = state.archive_retention_days();
        if inactivity.is_none() && retention.is_none() {
            return;
        }
        let timestamp = state.archive_now();
        let mut due = Vec::new();
        let mut wait_ms = RECHECK.as_millis() as f64;
        for id in &state.order {
            let Some(session) = state.sessions.get(id) else {
                continue;
            };
            let summary = &session.summary;
            let deadline = match (summary.archive, retention, inactivity) {
                (Some(archive), Some(days), _) => archive.archived_at_ms + f64::from(days) * DAY_MS,
                (None, _, Some(days)) if !summary.pinned => {
                    inactivity_anchor(summary) + f64::from(days) * DAY_MS + 1.0
                }
                _ => continue,
            };
            if deadline <= timestamp {
                due.push(id.clone());
            } else {
                wait_ms = wait_ms.min(deadline - timestamp);
            }
        }
        for id in due {
            if state.archive_blocker(&id).is_some() {
                continue;
            }
            let mut receipt = CommandReceipt {
                provider_profile_id: None,
                project_id: None,
                command_id: String::new(),
                accepted: false,
                session_id: None,
                turn_id: None,
                error: None,
                archive_blocker: None,
            };
            let mut changes = Vec::new();
            let deleting = state.archived(&id);
            if deleting {
                let Ok(tree) = state.deletion_tree(&id) else {
                    continue;
                };
                // Check every descendant before releasing even one idle attachment.
                if tree
                    .iter()
                    .any(|child| state.archive_blocker(child).is_some())
                {
                    continue;
                }
                if tree.iter().any(|child| state.has_runtime(child)) {
                    for child in &tree {
                        if state
                            .runtime(child)
                            .is_some_and(|runtime| runtime.shutdown.is_some())
                        {
                            self.close_attachment(state, child);
                            // Recheck restore, work and retention under the lock
                            // after cleanup. A stuck close keeps the usual hourly backoff.
                            wait_ms = wait_ms.min(1_000.0);
                        }
                    }
                    continue;
                }
                changes.extend(
                    tree.into_iter()
                        .map(|session_id| EntityUpdate::SessionRemoved { session_id }),
                );
            } else {
                self.archive_session(
                    state,
                    &mut receipt,
                    &mut changes,
                    &id,
                    ArchiveReason::Inactivity,
                );
            }
            if changes.is_empty() {
                continue;
            }
            if !self.transition(state, changes, None, true) {
                return;
            }
            if !deleting {
                self.after_archive(state, &id);
            }
        }
        let Ok(runtime) = tokio::runtime::Handle::try_current() else {
            return;
        };
        let wait = Duration::from_millis(wait_ms.max(1.0) as u64);
        let engine = Arc::downgrade(&self.0);
        state.archive_sweep = Some(SweepTimer(runtime.spawn(async move {
            tokio::time::sleep(wait).await;
            let _ = tokio::task::spawn_blocking(move || {
                if let Some(inner) = engine.upgrade() {
                    let engine = Self(inner);
                    if let Ok(mut state) = engine.0.lock_state() {
                        engine.sweep_inactive(&mut state);
                    }
                }
            })
            .await;
        })));
    }

    /// Read both the displayed page and each transition from one snapshot.
    /// An unrelated event must not invalidate an unchanged archive row.
    pub fn read_local_archived_sessions(
        &self,
        query: ArchivedSessionQuery,
    ) -> Result<LocalArchivePage, String> {
        let state = self.0.lock_state()?;
        if !Self::history_readable(&state) || state.store.is_none() {
            return Err("History is unavailable".into());
        }
        let page = state.archived_sessions(&query)?;
        Ok(LocalArchivePage {
            sessions: page
                .sessions
                .into_iter()
                .map(|details| LocalArchiveEntry {
                    observed: state.sessions[&details.session_id].archive_sequence,
                    epoch: state.epoch.clone(),
                    details,
                })
                .collect(),
            next_cursor: page.next_cursor,
        })
    }

    /// Archived Sessions, newest archived first, with their title, Project and archive time.
    pub fn read_archived_sessions(
        &self,
        query: ArchivedSessionQuery,
    ) -> Result<ArchivedSessionPage, String> {
        let state = self.0.lock_state()?;
        if !Self::history_readable(&state) || state.store.is_none() {
            return Err("History is unavailable".into());
        }
        state.archived_sessions(&query)
    }
}
