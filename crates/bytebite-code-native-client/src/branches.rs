//! A launch can change the engine selection before its receipt reaches the UI.
//! Reserve the exact operation before dispatch, then hold its destination until
//! the session appears. Loading this journal never dispatches a command.
mod journal;

use crate::{connection::CommandOutcome, dispatch::Dispatch};
use bytebite_code_contracts::{Command, SessionSummary};
use bytebite_code_engine::Engine;
use journal::Journal;
use std::path::Path;

pub const UNCONFIRMED: &str = "Delivery is unknown. Check the original request.";
pub const STORAGE: &str =
    "Could not save or read Side chat and fork data. Check the profile storage before continuing.";

pub struct Launch {
    command: Command,
    destination: Option<String>,
    sending: bool,
}

impl Launch {
    pub fn token(&self) -> &str {
        self.command.id()
    }

    pub fn question(&self) -> Option<&str> {
        match &self.command {
            Command::StartSideChat { text, .. } => Some(text),
            _ => None,
        }
    }

    pub fn destination(&self) -> Option<&str> {
        self.destination.as_deref()
    }

    pub fn sending(&self) -> bool {
        self.sending
    }

    pub fn source(&self) -> &str {
        match &self.command {
            Command::CreateFork { session_id, .. } | Command::StartSideChat { session_id, .. } => {
                session_id
            }
            _ => unreachable!("only validated branch commands enter the journal"),
        }
    }

    pub fn fork(&self) -> bool {
        matches!(self.command, Command::CreateFork { .. })
    }

    pub fn matches(&self, row: &SessionSummary) -> bool {
        self.destination.as_ref() == Some(&row.id)
            && match &self.command {
                Command::CreateFork {
                    session_id,
                    turn_id: Some(turn),
                    ..
                } => row
                    .fork
                    .as_ref()
                    .is_some_and(|f| f.source_id == *session_id && f.turn_id == *turn),
                Command::StartSideChat { session_id, .. } => {
                    row.side_chat_parent_id.as_ref() == Some(session_id)
                }
                _ => false,
            }
    }
}

/// The caller chooses a completed boundary or the first question. Only the
/// client creates an id or obtains a command from a durable retry.
pub enum Intent {
    Fork { turn_id: String },
    SideChat { text: String },
}

/// Constructible only by a client read against the host's engine.
pub struct Destination {
    token: String,
    epoch: String,
    id: String,
    available: bool,
}

impl Destination {
    pub fn available(&self) -> bool {
        self.available
    }

    pub fn epoch(&self) -> &str {
        &self.epoch
    }
}

pub struct Branches {
    journal: Journal,
    pending: Vec<Launch>,
    engine: Engine,
    dispatch: Dispatch,
}

impl Branches {
    pub(crate) fn open(dir: &Path, engine: Engine, dispatch: Dispatch) -> Result<Self, String> {
        let (journal, pending) = Journal::open(dir)?;
        Ok(Self {
            journal,
            pending,
            engine,
            dispatch,
        })
    }

    pub fn pending(&self) -> &[Launch] {
        &self.pending
    }

    pub fn initial_question(&self, parent: &str) -> Result<String, String> {
        self.journal.draft(parent)
    }

    pub fn discard_initial_question(&self, parent: &str) -> Result<(), String> {
        self.journal.save(parent, "")
    }

    pub fn start(&mut self, session_id: String, intent: Intent) -> Result<String, String> {
        let command_id = crate::dispatch::delivery_id();
        let command = match intent {
            Intent::Fork { turn_id } => Command::CreateFork {
                session_id,
                command_id: command_id.clone(),
                turn_id: Some(turn_id),
            },
            Intent::SideChat { text } => Command::StartSideChat {
                session_id,
                command_id: command_id.clone(),
                text,
            },
        };
        let mut launch = self.journal.reserve(command)?;
        if !self.dispatch.submit_branch(launch.command.clone()) {
            // A full lane declined before admission. The original editor is
            // still present. A failed cleanup must keep its recovery handle.
            if let Err(error) = self.journal.reject(&launch) {
                self.pending.push(launch);
                return Err(error);
            }
            return Err("The engine is busy or disconnected. Nothing was sent.".into());
        }
        launch.sending = true;
        self.pending.push(launch);
        Ok(command_id)
    }

    pub fn check(&mut self, token: &str) -> Result<(), String> {
        let launch = self
            .pending
            .iter_mut()
            .find(|op| op.token() == token && !op.sending && op.destination.is_none())
            .ok_or("This operation is no longer waiting to be checked.")?;
        if !self.dispatch.check_branch(launch.command.clone()) {
            return Err("The engine is busy. Check delivery again.".into());
        }
        launch.sending = true;
        Ok(())
    }

    /// A lost result only releases the in-memory dispatch guard. The journal
    /// changes only for a sealed response to the exact operation on disk.
    pub fn received(
        &mut self,
        token: &str,
        outcome: Option<&CommandOutcome>,
    ) -> Result<(), String> {
        let index = self
            .pending
            .iter()
            .position(|op| op.token() == token && op.sending && op.destination.is_none())
            .ok_or("Unexpected receipt. Check the original request.")?;
        let launch = &mut self.pending[index];
        launch.sending = false;
        let result = outcome.ok_or(UNCONFIRMED)?;
        let receipt = result.receipt();
        if receipt.command_id != token || result.branch.as_deref() != Some(&launch.command) {
            return Err("Unexpected receipt. Check the original request.".into());
        }
        if !receipt.accepted {
            self.journal.reject(launch)?;
            self.pending.remove(index);
            return Err(receipt
                .error
                .clone()
                .unwrap_or_else(|| "The operation was declined.".into()));
        }
        let dest = receipt
            .session_id
            .as_deref()
            .ok_or("Missing session in receipt. Check the original request.")?;
        self.journal.accept(launch, dest)?;
        launch.destination = Some(dest.into());
        Ok(())
    }

    /// Skip workspace inspection. Even this bounded store read may wait
    /// on an engine lock, so never perform it on the foreground thread.
    pub fn verify_destination(
        &self,
        token: &str,
    ) -> Result<tokio::task::JoinHandle<Result<Destination, String>>, String> {
        let launch = self
            .pending
            .iter()
            .find(|op| op.token() == token)
            .ok_or(STORAGE)?;
        let id = launch.destination().ok_or(STORAGE)?.to_owned();
        let command = launch.command.clone();
        let engine = self.engine.clone();
        Ok(tokio::task::spawn_blocking(move || {
            let proof = engine.local_branch_receipt(&command)?;
            if !proof.receipt.accepted || proof.receipt.session_id.as_ref() != Some(&id) {
                return Err("The created session does not match its source.".into());
            }
            Ok(Destination {
                token: proof.receipt.command_id,
                epoch: proof.epoch,
                id,
                available: proof.available,
            })
        }))
    }

    pub fn reconcile(&mut self, checked: Destination) -> Result<Launch, String> {
        let index = self
            .pending
            .iter()
            .position(|op| op.token() == checked.token)
            .ok_or(STORAGE)?;
        let launch = &self.pending[index];
        if launch.destination() != Some(checked.id.as_str()) {
            return Err("The created session does not match its source.".into());
        }
        self.journal.finish(launch)?;
        Ok(self.pending.remove(index))
    }
}
