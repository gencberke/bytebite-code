//! Recall and retry copy saved content. Only a verified failed Turn permits a retry.
use super::{LocalTarget, LocalWorkspace, PreparedFiles};
use crate::{connection::CommandOutcome, dispatch::Dispatch, history::copy_delivery_text};
use bytebite_code_contracts::{
    AttachedMessageTarget, Command, HistoryItem, ItemKind, RequestStatus, SessionControl,
    SessionSummary, TurnOrigin, TurnStatus, WorkModes,
};

pub fn original(control: &SessionControl) -> Option<&HistoryItem> {
    let turn = control.latest_turn.as_ref()?;
    let item = turn.user_message.as_ref()?;
    (turn.origin == TurnOrigin::User
        && turn.session_id == control.session_id
        && item.session_id == turn.session_id
        && item.turn_id == turn.id
        && item.kind == ItemKind::UserMessage
        && item.completed
        && item.sender_session_id.is_none()
        && item.child_request.is_none()
        && item.child_item_id.is_none()
        && item.attachments.as_ref().is_none_or(|a| a.len() <= 100))
    .then_some(item)
}

pub struct Prepared {
    pub text: String,
    pub files: PreparedFiles,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Recall {
    Up,
    Stopped,
}

impl Recall {
    pub fn accepts(self, row: &SessionSummary) -> bool {
        self == Self::Up
            || (row.latest_turn_status == TurnStatus::Interrupted
                && row.queue.entries.is_empty()
                && !row.queue.paused)
    }

    /// Copy inline only for text already in the view. Workers verify the
    /// source before reading and after the last text or file chunk.
    pub fn prepare(
        self,
        engine: LocalWorkspace,
        epoch: &str,
        message: &HistoryItem,
        cancelled: impl Fn() -> bool,
    ) -> Result<Prepared, String> {
        let prepared = Prepared::copy_message(&engine, epoch, message, &cancelled)?;
        if !message.text.complete || !prepared.files.metadata().is_empty() {
            let current = Prepared::verify_original(&engine, epoch, message, &cancelled)?;
            if !self.accepts(&current) {
                return Err("The latest message changed. Try again.".into());
            }
        }
        Ok(prepared)
    }
}

impl Prepared {
    fn verify_original(
        engine: &LocalWorkspace,
        epoch: &str,
        message: &HistoryItem,
        cancelled: &impl Fn() -> bool,
    ) -> Result<SessionSummary, String> {
        if cancelled() {
            return Err("Message copy cancelled.".into());
        }
        let current = engine
            .read_session_activity(&message.session_id)
            .map_err(|e| e.message)?;
        if current.epoch != epoch
            || current.summary.archive.is_some()
            || original(&current) != Some(message)
        {
            return Err("The latest message changed. Try again.".into());
        }
        Ok(current.summary)
    }

    fn copy_message(
        engine: &LocalWorkspace,
        epoch: &str,
        message: &HistoryItem,
        cancelled: &impl Fn() -> bool,
    ) -> Result<Self, String> {
        if !message.text.complete || message.attachments.as_ref().is_some_and(|a| !a.is_empty()) {
            Self::verify_original(engine, epoch, message, cancelled)?;
        }
        let text =
            copy_delivery_text(engine, epoch, &message.session_id, &message.text, cancelled)?;
        if cancelled() {
            return Err("Message copy cancelled.".into());
        }
        let mut prepared = Prepared {
            text,
            files: engine.prepare_files(Some(&message.session_id)),
        };
        for file in message.attachments.iter().flatten() {
            if cancelled() {
                return Err("Message copy cancelled.".into());
            }
            prepared.files.copy_saved(&message.id, &file.id)?;
        }
        Ok(prepared)
    }
}

#[derive(Clone, PartialEq)]
pub struct Target {
    pub epoch: String,
    provider: String,
    workspace: String,
    pub observed: LocalTarget,
    pub modes: WorkModes,
    pub message: HistoryItem,
}

impl Target {
    pub fn from_control(control: &SessionControl) -> Option<Self> {
        let turn = control.latest_turn.as_ref()?;
        let message = original(control)?;
        let row = &control.summary;
        let modes = row.next_work_modes.as_ref().or(turn.work_modes.as_ref())?;
        if turn.status != TurnStatus::Failed
            || turn.error.is_none()
            || turn.limit.is_some()
            || turn.compaction.is_some()
            || control.runtime_present
            || turn.text_only_retry == Some(false)
            || control
                .pending_requests
                .iter()
                .any(|r| r.status == RequestStatus::Pending)
            || control.restart_continuation.is_some()
            || control.waiting_for_background_tasks == Some(true)
        {
            return None;
        }
        let target = Self {
            epoch: control.epoch.clone(),
            provider: control.summary.provider_instance.clone(),
            workspace: control.summary.workspace.clone(),
            observed: LocalTarget::message(&control.epoch, row, Some(turn))?,
            modes: modes.clone(),
            message: message.clone(),
        };
        target.matches(&control.summary).then_some(target)
    }

    pub fn matches(&self, row: &SessionSummary) -> bool {
        row.id == self.message.session_id
            && row.provider_instance == self.provider
            && row.workspace == self.workspace
            && self.message.skills.iter().flatten().all(|skill| {
                skill.workspace == row.workspace && skill.provider_instance == row.provider_instance
            })
            && row.latest_turn_status == TurnStatus::Failed
            && row.limit.is_none()
            && row.archive.is_none()
            && row.side_chat_parent_id.is_none()
            && row.continuation_unavailable_reason.is_none()
            && row.pending_requests == 0
            && row.queue.entries.is_empty()
            && !row.queue.paused
    }

    pub fn prepare(
        &self,
        engine: LocalWorkspace,
        cancelled: &dyn Fn() -> bool,
    ) -> Result<Retry, String> {
        let prepared = Prepared::copy_message(&engine, &self.epoch, &self.message, &cancelled)?;
        if cancelled() {
            return Err("Message copy cancelled.".into());
        }
        // A new Turn, mode or queue can arrive while attachment copies are made.
        let current = engine
            .read_session_control(&self.message.session_id)
            .map_err(|e| e.message)?;
        if Self::from_control(&current).as_ref() != Some(self) {
            return Err("This session changed. Review the latest turn before sending.".into());
        }
        let command_id = crate::dispatch::delivery_id();
        let session_id = self.message.session_id.clone();
        let skills = self.message.skills.clone().filter(|s| !s.is_empty());
        let attachment_ids: Vec<String> = prepared
            .files
            .metadata()
            .iter()
            .map(|f| f.id.clone())
            .collect();
        let command = if attachment_ids.is_empty() && skills.is_none() {
            Command::SendMessage {
                command_id,
                session_id,
                text: prepared.text,
            }
        } else {
            Command::SubmitAttachedMessage {
                command_id,
                target: AttachedMessageTarget::Session { session_id },
                text: prepared.text,
                attachment_ids,
                skills,
            }
        };
        Ok(Retry {
            turn: self.message.turn_id.clone(),
            session: self.message.session_id.clone(),
            observed: self.observed.clone(),
            command,
            files: Some(prepared.files),
            phase: Phase::New,
        })
    }
}

enum Phase {
    New,
    Submitted,
    Complete,
}

pub struct Retry {
    turn: String,
    session: String,
    observed: LocalTarget,
    command: Command,
    files: Option<PreparedFiles>,
    phase: Phase,
}

pub enum Resolution {
    Accepted,
    Refused(String),
    Unconfirmed,
}

impl Retry {
    pub fn turn(&self) -> &str {
        &self.turn
    }
    pub fn token(&self) -> &str {
        self.command.id()
    }

    pub fn submit(&mut self, dispatch: &Dispatch) -> bool {
        match self.phase {
            Phase::New => {
                // Arm retention before enqueue, including unwind across the handoff.
                self.phase = Phase::Submitted;
                if dispatch.submit_message(self.command.clone(), Some(self.observed.clone())) {
                    true
                } else {
                    self.phase = Phase::New;
                    false
                }
            }
            Phase::Submitted => dispatch.check_message(self.command.clone()),
            Phase::Complete => false,
        }
    }

    pub fn confirm(&mut self, outcome: &CommandOutcome) -> Resolution {
        let receipt = outcome.receipt();
        if !matches!(self.phase, Phase::Submitted)
            || receipt.command_id != self.token()
            || receipt
                .session_id
                .as_ref()
                .is_some_and(|id| id != &self.session)
            || (receipt.accepted && receipt.session_id.is_none())
            || receipt.accepted == receipt.error.is_some()
        {
            return Resolution::Unconfirmed;
        }
        if receipt.accepted {
            self.retain_files();
            self.phase = Phase::Complete;
            Resolution::Accepted
        } else {
            self.phase = Phase::Complete;
            drop(self.files.take());
            Resolution::Refused(
                receipt
                    .error
                    .clone()
                    .unwrap_or_else(|| "Your message was not accepted.".into()),
            )
        }
    }

    fn retain_files(&mut self) {
        if let Some(files) = self.files.take() {
            drop(files.adopt());
        }
    }
}

impl Drop for Retry {
    fn drop(&mut self) {
        if matches!(self.phase, Phase::Submitted) {
            // Closing a pane cannot prove that its queued send was refused.
            self.retain_files();
        }
    }
}
