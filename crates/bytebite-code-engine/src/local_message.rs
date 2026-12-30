//! Local delivery has two distinct operations. A missing saved receipt
//! never authorizes another dispatch, even after the Session was deleted.
use super::{Engine, LocalTarget};
use bytebite_code_contracts::{Command, CommandReceipt, MessageScope};
use std::panic::{AssertUnwindSafe, catch_unwind};

impl Engine {
    /// An accepted fork opening may not have bound its own provider
    /// conversation yet. Read lineage without opening the workspace.
    pub fn pending_local_fork(
        &self,
        id: &str,
    ) -> Result<Option<(String, Box<bytebite_code_contracts::SessionFork>)>, String> {
        let state = self.0.lock_state()?;
        let row = &state
            .sessions
            .get(id)
            .ok_or("The message destination is unavailable.")?
            .summary;
        Ok(match (&row.fork, &row.provider_conversation_reference) {
            (Some(lineage), None) => Some((state.epoch.clone(), lineage.clone())),
            _ => None,
        })
    }

    /// Look up an earlier delivery without starting or preparing any work.
    /// A miss cannot distinguish an unsent message from a deleted receipt.
    pub fn local_message_receipt(
        &self,
        command: &Command,
    ) -> Result<Option<CommandReceipt>, String> {
        let session = message_session(command)?;
        let state = self.0.lock_state()?;
        if !Self::history_readable(&state) {
            return Err("Message history is unavailable".into());
        }
        let store = state
            .store
            .as_ref()
            .ok_or("Message history is unavailable")?;
        store
            .receipt(command.id())?
            .map(|receipt| verify(receipt, session))
            .transpose()
    }

    /// Deliver a new local message once. After an error or loss of the
    /// response, use local_message_receipt with the original command.
    pub fn deliver_local_message(
        &self,
        command: Command,
        target: Option<&LocalTarget>,
    ) -> Result<CommandReceipt, String> {
        let session = message_session(&command)?.map(str::to_owned);
        if session.is_some() != target.is_some() {
            return Err("The message does not have the required local target".into());
        }
        // dispatch_guarded turns a panic into a refusal. Here even a panic
        // after the transaction commits must leave delivery unresolved.
        let receipt = catch_unwind(AssertUnwindSafe(|| {
            self.dispatch_prepared(command, target, None, None)
        }))
        .map_err(|_| "Message delivery could not be confirmed".to_string())?;
        if !receipt.accepted {
            // A failed publication after a successful commit also produces
            // a negative receipt. Storage faults and poison survive unlock.
            let state = self.0.lock_state()?;
            if Self::storage_failed(&state) || state.store.is_none() {
                return Err("Message delivery could not be confirmed".into());
            }
        }
        verify(receipt, session.as_deref())
    }
}

fn message_session(command: &Command) -> Result<Option<&str>, String> {
    let session = match command.message_scope().ok_or("Expected a local message")? {
        MessageScope::New => None,
        MessageScope::Session(id) => Some(id),
    };
    if command.id().trim().is_empty() || session.is_some_and(|id| id.trim().is_empty()) {
        return Err("Missing local message identity".into());
    }
    Ok(session)
}

// HistoryStore verifies the saved command id. A first Send creates a
// Session and Turn, but an existing Session can accept work into its queue.
fn verify(receipt: CommandReceipt, session: Option<&str>) -> Result<CommandReceipt, String> {
    let actual = receipt.session_id.as_deref();
    let wrong_session = session
        .zip(actual)
        .is_some_and(|(expected, id)| expected != id);
    let incomplete = receipt.accepted
        && (actual.is_none_or(|id| id.trim().is_empty())
            || session.is_none()
                && receipt
                    .turn_id
                    .as_deref()
                    .is_none_or(|id| id.trim().is_empty()));
    if wrong_session
        || incomplete
        || receipt.accepted == receipt.error.is_some()
        || receipt.provider_profile_id.is_some()
        || receipt.project_id.is_some()
        || receipt.archive_blocker.is_some()
    {
        return Err("Message receipt does not match the delivery".into());
    }
    Ok(receipt)
}
