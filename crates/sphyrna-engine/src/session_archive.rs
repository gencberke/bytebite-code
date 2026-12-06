//! Archive and restore Sessions, and archive inactive ones (GEN-45).
//!
//! The archive state is part of the saved Session summary, so it commits with
//! the same transaction and receipt as any Session change. Archived Sessions
//! stay in engine memory so their history remains readable; active lists and
//! their events leave them out.
use super::{Engine, State, now};
use sphyrna_contracts::{
    ArchiveReason, ArchivedSession, ArchivedSessionPage, ArchivedSessionQuery, Command,
    CommandReceipt, EngineUpdate, EntityUpdate, INACTIVITY_ARCHIVE_MAX_DAYS,
    INACTIVITY_ARCHIVE_MIN_DAYS, INACTIVITY_ARCHIVE_SETTING_KEY, SessionArchive, SessionSummary,
    Setting,
};
use std::{sync::Arc, time::Duration};
use tokio::task::JoinHandle;

const DAY_MS: f64 = 86_400_000.0;
/// While the period is on, Sessions are checked again at least this often, so
/// a due Session that still had work, or one unpinned since, is not missed.
const RECHECK: Duration = Duration::from_secs(60 * 60);
const DEFAULT_PAGE: usize = 50;
const MAX_PAGE: usize = 200;

pub(super) const ARCHIVED_SEND: &str = "This Session is archived. Restore it before sending.";
const ARCHIVED_CHANGE: &str = "This Session is archived. Restore it first.";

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
fn inactivity_anchor(summary: &SessionSummary) -> f64 {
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

pub(super) fn validate_inactivity_setting(setting: &Setting) -> Result<(), String> {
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
    pub(super) fn archive_blocker(&self, session_id: &str) -> Option<&'static str> {
        let session = self.sessions.get(session_id)?;
        if session.summary.pending_requests != 0 {
            return Some("This Session is waiting for your answer. Answer it, then archive.");
        }
        if session.summary.latest_turn_status.is_active() || self.runtime_turn(session_id).is_some()
        {
            return Some(
                "This Session has a working Turn. Stop it or wait for it to finish, then archive.",
            );
        }
        // Archive would end the runtime a background subagent runs in.
        if self.subagent_working(session_id) {
            return Some(
                "This Session has a subagent running. Wait for it to finish, then archive.",
            );
        }
        if self.task_pinned(session_id) {
            return Some(
                "This Session has background tasks running. Stop them or wait for them to finish, then archive.",
            );
        }
        if !session.summary.queue.entries.is_empty() {
            return Some("This Session has queued messages. Send or remove them, then archive.");
        }
        if self
            .restart_offer(session_id)
            .is_some_and(|offer| offer.armed())
        {
            return Some(
                "This Session is about to continue its interrupted Turn. Cancel the continuation, then archive.",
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
            return Some(
                "This Session will resume when its usage limit resets. Cancel the resume, then archive.",
            );
        }
        if self.deleting_sessions.contains(session_id) {
            return Some("This Session is being deleted.");
        }
        if self.recovering_worktrees.contains(session_id) {
            return Some(super::session_worktrees::CLEANING_UP_WORKTREE);
        }
        None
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
            | Command::DeleteSession { .. }
            | Command::ArchiveSession { .. }
            | Command::RestoreSession { .. } => None,
            Command::SendMessage { .. }
            | Command::QueueMessage { .. }
            | Command::SteerTurn { .. }
            | Command::SteerQueuedMessage { .. }
            | Command::ResumeQueue { .. }
            | Command::ContinueInterruptedTurn { .. }
            | Command::ResumeLimitedTurn { .. } => Some(ARCHIVED_SEND.into()),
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
            if let Some(blocker) = state.archive_blocker(session_id) {
                receipt.error = Some(blocker.into());
                return;
            }
            let mut summary = session.summary.clone();
            summary.archive = Some(SessionArchive {
                archived_at_ms: state.archive_now(),
                reason,
            });
            changes.push(EntityUpdate::SessionChanged { session: summary });
        }
        receipt.accepted = true;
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
                if let Err(error) = validate_inactivity_setting(&setting) {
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

    /// Archive every unpinned Session inactive for longer than the configured
    /// period, then wait for the next one to come due. Runs once startup
    /// recovery has settled, when the period changes and at each due time.
    pub(super) fn sweep_inactive(&self, state: &mut State) {
        state.archive_sweep = None;
        if state.closing || !state.restart_ready || Self::storage_failed(state) {
            return;
        }
        let Some(days) = state.inactivity_archive_days() else {
            return;
        };
        let period = f64::from(days) * DAY_MS;
        let timestamp = state.archive_now();
        let mut due = Vec::new();
        let mut wait_ms = RECHECK.as_millis() as f64;
        for id in &state.order {
            let Some(session) = state.sessions.get(id) else {
                continue;
            };
            if session.summary.archive.is_some() || session.summary.pinned {
                continue;
            }
            let anchor = inactivity_anchor(&session.summary);
            if timestamp - anchor > period {
                if state.archive_blocker(id).is_none() {
                    due.push(id.clone());
                }
            } else {
                wait_ms = wait_ms.min(anchor + period - timestamp + 1.0);
            }
        }
        for id in due {
            let mut receipt = CommandReceipt {
                provider_profile_id: None,
                project_id: None,
                command_id: String::new(),
                accepted: false,
                session_id: None,
                turn_id: None,
                error: None,
            };
            let mut changes = Vec::new();
            self.archive_session(
                state,
                &mut receipt,
                &mut changes,
                &id,
                ArchiveReason::Inactivity,
            );
            if changes.is_empty() {
                continue;
            }
            if !self.transition(state, changes, None, true) {
                return;
            }
            self.after_archive(state, &id);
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
