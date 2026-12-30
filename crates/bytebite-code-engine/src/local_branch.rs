//! Only a saved opening receipt can settle a local Side chat or fork.
//! Its source owns the receipt even after the child has been removed.
use super::Engine;
use bytebite_code_contracts::{Command, CommandReceipt};

pub struct LocalBranchReceipt {
    pub receipt: CommandReceipt,
    pub epoch: String,
    pub available: bool,
}

impl Engine {
    /// Resolve the original request and its destination under one engine lock.
    /// No folder checks, preparation or provider call can occur on this path.
    pub fn local_branch_receipt(&self, command: &Command) -> Result<LocalBranchReceipt, String> {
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
        let state = self.0.lock_state()?;
        if !Self::history_readable(&state) {
            return Err(UNKNOWN.into());
        }
        let store = state.store.as_ref().ok_or(UNKNOWN)?;
        let receipt = store
            .opening_receipt(command.id(), source)?
            .ok_or(UNKNOWN)?;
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
