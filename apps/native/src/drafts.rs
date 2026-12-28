//! Client-owned drafts. The engine alone decides whether a command was accepted.
//! A missing receipt leaves the original command durable, never scheduled for replay.
pub mod attachments;
mod beta;
mod database;
mod message;
#[cfg(test)]
mod tests;

use bytebite_code_contracts::{Command, CommandReceipt, SkillSelection};
use bytebite_code_engine::LocalTarget;
use message::Submission;
pub use message::{Draft, ReviewComment};
use rusqlite::{Connection, OptionalExtension, Transaction, TransactionBehavior, params};
use serde::{Deserialize, Serialize};
use std::path::Path;

/// Remote clients use the beta account/host/device/grant JSON tuple verbatim.
pub const LOCAL: &str = "";

pub fn session_key(id: &str) -> String {
    serde_json::json!(["session", id]).to_string()
}

pub fn draft_key(id: &str) -> String {
    serde_json::json!(["draft", id]).to_string()
}

fn target(key: &str) -> Result<[String; 2], String> {
    let pair: [String; 2] = serde_json::from_str(key).map_err(error)?;
    if pair[1].is_empty()
        || !matches!(pair[0].as_str(), "draft" | "session")
        || serde_json::to_string(&pair).map_err(error)? != key
    {
        return Err("Invalid composer target.".into());
    }
    Ok(pair)
}

fn error(e: impl std::fmt::Display) -> String {
    e.to_string()
}

pub struct DraftStore {
    db: Connection,
}

#[derive(Serialize, Deserialize)]
struct Attempt {
    command: Command,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    observed: Option<LocalTarget>,
    sent: Draft,
    alternate: bool,
}

/// An explicit retry carries the original observation even after a restart.
/// Older session deliveries may look up a receipt but cannot start new work.
#[derive(Debug)]
pub struct Outgoing {
    pub command: Command,
    pub observed: Option<LocalTarget>,
}

impl Attempt {
    fn outgoing(self, session: bool) -> Outgoing {
        Outgoing {
            command: self.command,
            observed: self
                .observed
                .or_else(|| session.then(LocalTarget::receipt_only)),
        }
    }
}

#[derive(Default)]
struct Entry {
    draft: Draft,
    attempts: Vec<Attempt>,
}

impl DraftStore {
    pub fn open(directory: &Path) -> Result<Self, String> {
        let db = database::open(directory)?;
        Ok(Self { db })
    }

    fn transaction(&self) -> Result<Transaction<'_>, String> {
        Transaction::new_unchecked(&self.db, TransactionBehavior::Immediate).map_err(error)
    }

    fn entry(&self, scope: &str, key: &str) -> Result<Entry, String> {
        target(key)?;
        let row: Option<(String, String)> = self
            .db
            .query_row(
                "SELECT draft, attempts FROM composer WHERE scope=? AND target=?",
                [scope, key],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()
            .map_err(error)?;
        let Some((draft, attempts)) = row else {
            return Ok(Entry::default());
        };
        let entry = Entry {
            draft: serde_json::from_str(&draft).map_err(error)?,
            attempts: serde_json::from_str(&attempts).map_err(error)?,
        };
        for attempt in &entry.attempts {
            Submission::inspect(key, &attempt.command)?;
        }
        Ok(entry)
    }

    pub fn load(&self, scope: &str, key: &str) -> Result<Draft, String> {
        Ok(self.entry(scope, key)?.draft)
    }

    /// Read editor state and its unresolved flag from the same row.
    pub fn composer(&self, scope: &str, key: &str) -> Result<(Draft, bool), String> {
        let Entry { draft, attempts } = self.entry(scope, key)?;
        Ok((draft, !attempts.is_empty()))
    }

    /// An explicitly cleared target retains an empty row so importing an old
    /// export again cannot resurrect sent or intentionally discarded work.
    pub fn save(&self, scope: &str, key: &str, draft: &Draft) -> Result<(), String> {
        target(key)?;
        self.db
            .execute(
                "INSERT INTO composer(scope,target,draft) VALUES(?,?,?)
             ON CONFLICT(scope,target) DO UPDATE SET draft=excluded.draft",
                params![scope, key, serde_json::to_string(draft).map_err(error)?],
            )
            .map_err(error)?;
        Ok(())
    }

    fn save_attempts(&self, scope: &str, key: &str, attempts: &[Attempt]) -> Result<(), String> {
        let updated = self
            .db
            .execute(
                "UPDATE composer SET attempts=? WHERE scope=? AND target=?",
                params![serde_json::to_string(attempts).map_err(error)?, scope, key],
            )
            .map_err(error)?;
        if updated != 1 {
            return Err("Could not persist the delivery record.".into());
        }
        Ok(())
    }

    pub fn discard_session(&self, scope: &str, id: &str) -> Result<(), String> {
        self.db
            .execute(
                "DELETE FROM composer WHERE scope=? AND target=?",
                params![scope, session_key(id)],
            )
            .map_err(error)?;
        Ok(())
    }

    /// Retry only the draft that was actually submitted. Subsequent words
    /// survive settlement, but a correction starts a different message.
    pub fn retry(
        &self,
        scope: &str,
        key: &str,
        alternate: bool,
    ) -> Result<Option<Command>, String> {
        Ok(self
            .retry_attempt(scope, key, alternate)?
            .map(|a| a.command))
    }

    fn retry_attempt(
        &self,
        scope: &str,
        key: &str,
        alternate: bool,
    ) -> Result<Option<Attempt>, String> {
        let Entry { draft, attempts } = self.entry(scope, key)?;
        Ok(attempts
            .into_iter()
            .rev()
            .find(|attempt| attempt.alternate == alternate && draft.continues(&attempt.sent)))
    }

    pub fn retry_local(&self, key: &str, alternate: bool) -> Result<Option<Outgoing>, String> {
        let session = target(key)?[0] == "session";
        Ok(self
            .retry_attempt(LOCAL, key, alternate)?
            .map(|a| a.outgoing(session)))
    }

    /// All unresolved receipts, including ones whose draft has since changed.
    pub fn pending(&self, scope: &str, key: &str) -> Result<Vec<Command>, String> {
        Ok(self
            .entry(scope, key)?
            .attempts
            .into_iter()
            .map(|a| a.command)
            .collect())
    }

    /// Call only on an explicit primary action. Dispatch the returned command
    /// (possibly a previously saved Queue even if the Session is now idle).
    pub fn prepare(&self, scope: &str, key: &str, command: Command) -> Result<Command, String> {
        self.prepare_action(scope, key, command, false)
    }

    pub fn prepare_action(
        &self,
        scope: &str,
        key: &str,
        command: Command,
        alternate: bool,
    ) -> Result<Command, String> {
        Ok(self
            .prepare_current(scope, key, command, alternate, None, None)?
            .command)
    }

    // Side text lives in the window. Only an unresolved dispatch may survive
    // process loss. Install its recovery text and command in the same commit.
    pub fn prepare_side(
        &self,
        key: &str,
        draft: &Draft,
        command: Command,
    ) -> Result<Command, String> {
        Ok(self
            .prepare_current(LOCAL, key, command, false, Some(draft), None)?
            .command)
    }

    pub fn prepare_local(
        &self,
        key: &str,
        command: Command,
        alternate: bool,
        side: Option<&Draft>,
        observed: Option<LocalTarget>,
    ) -> Result<Outgoing, String> {
        if (target(key)?[0] == "session") != observed.is_some() {
            return Err("Check the current session before sending.".into());
        }
        self.prepare_current(LOCAL, key, command, alternate, side, observed)
    }

    fn prepare_current(
        &self,
        scope: &str,
        key: &str,
        command: Command,
        alternate: bool,
        side: Option<&Draft>,
        observed: Option<LocalTarget>,
    ) -> Result<Outgoing, String> {
        let tx = self.transaction()?;
        if let Some(draft) = side {
            if !matches!(&command, Command::SendMessage { session_id, .. } if session_key(session_id) == key)
            {
                return Err("Invalid side chat message.".into());
            }
            if !self.pending(scope, key)?.is_empty() {
                return Err("Check the original side message before sending again.".into());
            }
            self.save(scope, key, draft)?;
        }
        let Entry {
            draft,
            mut attempts,
        } = self.entry(scope, key)?;
        let proposed = Submission::inspect(key, &command)?;
        for index in (0..attempts.len()).rev() {
            let attempt = &attempts[index];
            let previous = Submission::inspect(key, &attempt.command)?;
            if attempt.command.id() == command.id() {
                if attempt.command != command {
                    return Err("A different message already uses this command ID.".into());
                }
                return Ok(attempts.remove(index).outgoing(observed.is_some()));
            }
            let same_action = if previous.mode == "steer" && proposed.mode == "steer" {
                previous.turn == proposed.turn
            } else {
                previous.mode == proposed.mode
                    || (!alternate && !attempt.alternate && proposed.mode != "steer")
            };
            if (same_action || (!alternate && !attempt.alternate)) && draft.continues(&attempt.sent)
            {
                return Ok(attempts.remove(index).outgoing(observed.is_some()));
            }
            if !previous.files.is_empty()
                && (scope != LOCAL || draft.attachment_ids == attempt.sent.attachment_ids)
            {
                return Err(
                    "Resolve the previous attachment delivery before sending again.".into(),
                );
            }
        }
        if proposed.text != draft.outgoing_text()
            || proposed.skills != draft.skills
            || proposed.files != draft.attachment_ids
        {
            return Err("Check the current draft, Skills and attachments before sending.".into());
        }
        if proposed.text.trim().is_empty()
            && proposed.skills.is_empty()
            && proposed.files.is_empty()
        {
            return Err("The draft is empty.".into());
        }
        attempts.retain(|a| {
            Submission::inspect(key, &a.command).is_ok_and(|s| s.mode != proposed.mode)
        });
        attempts.push(Attempt {
            command,
            observed,
            sent: draft,
            alternate,
        });
        self.save_attempts(scope, key, &attempts)?;
        tx.commit().map_err(error)?;
        let saved = attempts.pop().expect("the new attempt was just appended");
        Ok(Outgoing {
            command: saved.command,
            observed: saved.observed,
        })
    }

    /// The provider failed to bind the first fork turn after the engine had
    /// accepted it. Retire this send only after the consumed file handles and
    /// any edits made while waiting can be committed together.
    pub fn restore_failed_fork(
        &self,
        key: &str,
        token: &str,
        restored: &[(String, String)],
    ) -> Result<Draft, String> {
        let tx = self.transaction()?;
        let Entry {
            mut draft,
            mut attempts,
        } = self.entry(LOCAL, key)?;
        let index = attempts
            .iter()
            .position(|a| a.command.id() == token)
            .ok_or("This fork message is no longer waiting for delivery.")?;
        let attempt = &attempts[index];
        let submission = Submission::inspect(key, &attempt.command)?;
        let originals = &attempt.sent.attachment_ids;
        let mut replacements = std::collections::HashSet::new();
        if target(key)?[0] != "session"
            || submission.mode != "send"
            || submission.files.len() != originals.len()
            || !restored
                .iter()
                .map(|(old, _)| old)
                .eq(submission.files.iter())
            || restored.iter().any(|(_, new)| {
                new.is_empty()
                    || !replacements.insert(new)
                    || submission.files.contains(new)
                    || originals.contains(new)
                    || draft.attachment_ids.contains(new)
            })
        {
            return Err("The fork message or its attachments have changed.".into());
        }
        for id in &mut draft.attachment_ids {
            if let Some(index) = originals.iter().position(|old| old == id) {
                id.clone_from(&restored[index].1);
            }
        }
        attempts.remove(index);
        self.save(LOCAL, key, &draft)?;
        self.save_attempts(LOCAL, key, &attempts)?;
        tx.commit().map_err(error)?;
        Ok(draft)
    }

    /// No receipt means no call. A refused delivery retires only that identity.
    /// The editor is disabled until the receipt arrives. On refusal its text
    /// stays in memory for correction, never in the next window.
    pub fn settle_side(&self, key: &str, receipt: &CommandReceipt) -> Result<(), String> {
        let tx = self.transaction()?;
        let pending = self.pending(LOCAL, key)?;
        let [
            Command::SendMessage {
                command_id,
                session_id,
                ..
            },
        ] = pending.as_slice()
        else {
            return Err("Missing side chat delivery record.".into());
        };
        if command_id != &receipt.command_id
            || session_key(session_id) != key
            || receipt.session_id.as_ref().is_some_and(|s| s != session_id)
            || (receipt.accepted && receipt.session_id.is_none())
        {
            return Err("Could not verify the side chat receipt.".into());
        }
        self.discard_session(LOCAL, session_id)?;
        tx.commit().map_err(error)
    }

    pub fn settle(
        &self,
        scope: &str,
        key: &str,
        receipt: &CommandReceipt,
    ) -> Result<(Draft, bool), String> {
        let tx = self.transaction()?;
        let destination = if receipt.accepted && target(key)?[0] == "draft" {
            Some(session_key(
                receipt
                    .session_id
                    .as_deref()
                    .filter(|s| !s.is_empty())
                    .ok_or("Missing destination for accepted message.")?,
            ))
        } else {
            None
        };
        let destination = destination.as_deref().unwrap_or(key);
        let Entry {
            draft,
            mut attempts,
        } = self.entry(scope, key)?;
        let Some(index) = attempts
            .iter()
            .position(|a| a.command.id() == receipt.command_id)
        else {
            // A duplicate receipt does not subtract the submitted text twice.
            return self.composer(scope, destination);
        };
        let resolved = attempts.remove(index);
        if receipt.accepted {
            let [kind, id] = target(key)?;
            if kind == "session" && receipt.session_id.as_ref().is_some_and(|s| *s != id) {
                return Err("The receipt belongs to a different Session.".into());
            }
            if let Some(mut rest) = draft.after_acceptance(&resolved.sent) {
                attempts.retain(|a| !draft.continues(&a.sent));
                if kind == "draft"
                    && let Some(session) = receipt.session_id.as_deref()
                    && !(rest.text.is_empty() && rest.comments.is_empty() && rest.skills.is_empty())
                {
                    let destination = session_key(session);
                    let mut existing = self.load(scope, &destination)?;
                    existing.take_context(&mut rest);
                    self.save(scope, &destination, &existing)?;
                }
                self.save(scope, key, &rest)?;
            } else if !resolved.sent.attachment_ids.is_empty() {
                // The engine took ownership of these handles even when the
                // text was corrected or the remaining files were reordered.
                let mut corrected = draft;
                corrected
                    .attachment_ids
                    .retain(|id| !resolved.sent.attachment_ids.contains(id));
                self.save(scope, key, &corrected)?;
            }
        }
        self.save_attempts(scope, key, &attempts)?;
        // Never retire the retry identity before the UI can install its result.
        // A failed destination read rolls back the entire settlement.
        let editor = self.composer(scope, destination)?;
        tx.commit().map_err(error)?;
        Ok(editor)
    }
}
