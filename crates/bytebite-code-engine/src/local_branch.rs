//! Only a saved opening receipt can settle a local Side chat or fork.
//! Its source owns the receipt even after the child has been removed.
use super::{Engine, history_store::HistoryStore};
use bytebite_code_contracts::{Command, CommandReceipt, ItemKind, SessionFork, SessionSummary};

pub struct LocalBranchReceipt {
    pub receipt: CommandReceipt,
    pub epoch: String,
    pub available: bool,
}

enum MissingOpening {
    KeepPending,
    Close,
}

impl Engine {
    /// Resolve the original request and its destination under one engine lock.
    /// No folder checks, preparation or provider call can occur on this path.
    pub fn local_branch_receipt(&self, command: &Command) -> Result<LocalBranchReceipt, String> {
        self.opening_result(command, MissingOpening::KeepPending)
    }

    /// An explicit user check may retire a reservation left by a crash before
    /// admission. The same lock and receipt ID guard dispatch, so a delayed
    /// original can only observe the recorded decision. Never retry the work.
    pub fn resolve_local_branch(&self, command: &Command) -> Result<LocalBranchReceipt, String> {
        self.opening_result(command, MissingOpening::Close)
    }

    fn opening_result(
        &self,
        command: &Command,
        missing: MissingOpening,
    ) -> Result<LocalBranchReceipt, String> {
        const UNKNOWN: &str =
            "Delivery is unconfirmed. Check the original request before starting new work.";
        let (source, turn) = match command {
            Command::CreateFork {
                session_id,
                turn_id: Some(id),
                ..
            } if !id.is_empty() => (session_id, Some(id)),
            Command::StartSideChat { session_id, .. } => (session_id, None),
            _ => return Err("Expected a Side chat or fork opening.".into()),
        };
        let mut state = self.0.lock_state()?;
        if !Self::history_readable(&state) || command.id().is_empty() || source.is_empty() {
            return Err(UNKNOWN.into());
        }
        let store = state.store.as_ref().ok_or(UNKNOWN)?;
        let receipt = match store.opening_receipt(command.id(), source)? {
            Some(receipt) => receipt,
            None => {
                // A scoped miss can mean a different owner. Never write in a
                // degraded store or after deleting the source and its receipts.
                if matches!(missing, MissingOpening::KeepPending)
                    || state.closing
                    || Self::storage_failed(&state)
                    || !state.sessions.contains_key(source)
                    || store.receipt(command.id())?.is_some()
                {
                    return Err(UNKNOWN.into());
                }
                let mut refusal = Self::refused(
                    command.id().to_owned(),
                    "No opening was recorded. Review this session before trying again.",
                );
                refusal.session_id = Some(source.clone());
                if !self.commit_transition(&mut state, vec![], Some(&refusal), true, None, None) {
                    return Err(UNKNOWN.into());
                }
                state
                    .store
                    .as_ref()
                    .ok_or(UNKNOWN)?
                    .opening_receipt(command.id(), source)?
                    .filter(|saved| *saved == refusal)
                    .ok_or(UNKNOWN)?
            }
        };
        let destination = receipt
            .session_id
            .as_ref()
            .filter(|id| !id.is_empty())
            .ok_or(UNKNOWN)?;
        let available = if receipt.accepted {
            let valid_turn = match turn {
                Some(_) => receipt.turn_id.is_none(),
                None => receipt.turn_id.as_ref().is_some_and(|id| !id.is_empty()),
            };
            if destination == source || !valid_turn {
                return Err(UNKNOWN.into());
            }
            if let Some(child) = state.sessions.get(destination) {
                let row = &child.summary;
                let matches = match turn {
                    Some(id) => row
                        .fork
                        .as_ref()
                        .is_some_and(|f| &f.source_id == source && &f.turn_id == id),
                    None => row.side_chat_parent_id.as_ref() == Some(source),
                };
                if !matches {
                    return Err("The created session does not match its source.".into());
                }
                row.archive.is_none() && row.side_chat_expires_at_ms.is_none()
            } else {
                false
            }
        } else if destination == source {
            false
        } else {
            return Err(UNKNOWN.into());
        };
        Ok(LocalBranchReceipt {
            receipt,
            available,
            epoch: state.epoch.clone(),
        })
    }
}

/// The child owns the Send receipt. Its Turn can cease to be the latest
/// before the window learns the outcome of the provider handshake.
#[derive(Clone)]
pub struct LocalForkOpening {
    session: String,
    turn: String,
    epoch: String,
    lineage: Box<SessionFork>,
}

impl LocalForkOpening {
    pub fn matches(&self, row: &SessionSummary, epoch: &str) -> bool {
        row.id == self.session && row.fork.as_ref() == Some(&self.lineage) && self.epoch == epoch
    }

    pub fn session(&self) -> &str {
        &self.session
    }
}

pub enum LocalForkProgress {
    Waiting,
    Bound,
    Failed { item: String },
}

fn bound_for(
    store: &HistoryStore,
    row: &SessionSummary,
    lineage: &SessionFork,
    turn: &str,
) -> Result<bool, String> {
    let Some(reference) = &row.provider_conversation_reference else {
        return Ok(false);
    };
    if reference.is_empty() || reference == &lineage.source_reference {
        return Err("Could not verify the fork conversation.".into());
    }
    store.fork_bound_for(&row.id, turn)
}

impl Engine {
    /// Only session Sends can open a new provider conversation on a fork.
    pub fn pending_local_fork(
        &self,
        receipt: &CommandReceipt,
    ) -> Result<Option<LocalForkOpening>, String> {
        const UNKNOWN: &str = "Could not verify the fork message.";
        let session = receipt.session_id.as_ref().ok_or(UNKNOWN)?;
        let state = self.0.lock_state()?;
        let row = &state.sessions.get(session).ok_or(UNKNOWN)?.summary;
        let Some(lineage) = &row.fork else {
            return Ok(None);
        };
        let turn = receipt
            .turn_id
            .as_ref()
            .filter(|id| !id.is_empty())
            .ok_or(UNKNOWN)?;
        let store = state.store.as_ref().ok_or(UNKNOWN)?;
        if !receipt.accepted
            || !Self::history_readable(&state)
            || store.receipt(&receipt.command_id)?.as_ref() != Some(receipt)
        {
            return Err(UNKNOWN.into());
        }
        if bound_for(store, row, lineage, turn)? {
            return Ok(None);
        }
        Ok(Some(LocalForkOpening {
            session: session.clone(),
            turn: turn.clone(),
            epoch: state.epoch.clone(),
            lineage: lineage.clone(),
        }))
    }

    /// Read binding and the admitted Turn under one publication lock.
    /// A failed older opening can still own files that need copying back.
    pub fn local_fork_progress(
        &self,
        opening: &LocalForkOpening,
    ) -> Result<LocalForkProgress, String> {
        const UNKNOWN: &str = "Could not verify the fork message.";
        let state = self.0.lock_state()?;
        let row = &state.sessions.get(&opening.session).ok_or(UNKNOWN)?.summary;
        if !Self::history_readable(&state) || !opening.matches(row, &state.epoch) {
            return Err(UNKNOWN.into());
        }
        let store = state.store.as_ref().ok_or(UNKNOWN)?;
        if bound_for(store, row, &opening.lineage, &opening.turn)? {
            return Ok(LocalForkProgress::Bound);
        }
        let turn = store
            .read_one_turn(&opening.session, &opening.turn)
            .map_err(|_| UNKNOWN)?;
        if turn.session_id != opening.session || turn.id != opening.turn {
            return Err(UNKNOWN.into());
        }
        if turn.status.is_active() {
            return Ok(LocalForkProgress::Waiting);
        }
        let message = turn
            .user_message
            .filter(|m| {
                m.session_id == opening.session
                    && m.turn_id == opening.turn
                    && m.kind == ItemKind::UserMessage
                    && !m.id.is_empty()
            })
            .ok_or(UNKNOWN)?;
        Ok(LocalForkProgress::Failed { item: message.id })
    }
}
