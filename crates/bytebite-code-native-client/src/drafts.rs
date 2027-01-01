//! Client-owned drafts. The engine alone decides whether a command was accepted.
//! A missing receipt leaves the original command durable, never scheduled for replay.
pub mod attachments;
// The app itself reads only preferences of the beta. The transfer and the
// acceptance host read the whole profile.
#[cfg_attr(
    not(any(feature = "acceptance", feature = "transfer")),
    allow(dead_code)
)]
mod beta;
mod database;
mod message;
mod shortcuts;
use shortcuts::same_turn;
pub use shortcuts::{Action, Mode, ReceiptHints, Shortcuts};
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

#[derive(Clone, Copy)]
pub(super) enum Edit<'a> {
    Stored(&'a Draft, Option<&'a str>),
    Side(&'a Draft),
}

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

/// A corrected first message belongs to the original editor even when
/// the engine accepted its predecessor into a new Session.
pub struct Settlement {
    /// Only a receipt matched in this transaction can move the visible editor.
    pub matched_attempt: bool,
    pub draft: Draft,
    pub uncertain: bool,
    pub keep_editor: bool,
    pub unclaimed: Vec<String>,
}

pub struct DraftStore {
    db: Connection,
    paired: bool,
}

#[derive(Debug, Serialize, Deserialize)]
struct Attempt {
    command: Command,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    observed: Option<LocalTarget>,
    sent: Draft,
    alternate: bool,
    // Set only when the user submitted a replacement for a pending edit.
    // Imported or reconstructed journal order alone cannot prove an edit.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    correction: bool,
    // A correction superseded this edit or a sibling already consumed it.
    // The receipt is still checkable without owning the next draft.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    check_only: bool,
}

/// An explicit retry carries the original observation even after a restart.
/// Older session deliveries may look up a receipt but cannot start new work.
#[derive(Debug)]
pub struct Outgoing {
    pub command: Command,
    pub observed: Option<LocalTarget>,
    pub admission: Option<Admission>,
}

/// Only a newly prepared message may undo its write on a definite refusal
/// before dispatch. A retry may already have reached the provider.
#[derive(Debug)]
pub struct Admission {
    side: bool,
}

impl Attempt {
    // Journal order is submission order, not receipt order. A later
    // correction may also be missing its receipt. Protect the retyped
    // prefix now and persist that protection when the correction retires.
    // Refusals and failures before dispatch must leave older retries intact.
    fn accept(attempts: &mut Vec<Self>, index: usize) -> Self {
        let mut accepted = attempts.remove(index);
        let (earlier, later) = attempts.split_at_mut(index);
        if accepted.correction {
            for previous in earlier {
                if !accepted.sent.continues(&previous.sent) {
                    previous.check_only = true;
                }
            }
        }
        accepted.check_only |= later
            .iter()
            .any(|next| next.correction && !next.sent.continues(&accepted.sent));
        accepted
    }

    /// Only local handles whose final journal owner is gone may be
    /// reclaimed. Imported attempts can refer to different host copies.
    fn retire(attempts: &mut Vec<Self>, index: usize, draft: &Draft) -> Vec<String> {
        let removed = attempts.remove(index);
        let Command::SubmitAttachedMessage {
            mut attachment_ids, ..
        } = removed.command
        else {
            return vec![];
        };
        if attachment_ids != removed.sent.attachment_ids {
            return vec![];
        }
        attachment_ids.retain(|id| Self::unclaimed(id, draft, attempts));
        attachment_ids
    }

    fn unclaimed(id: &String, draft: &Draft, attempts: &[Self]) -> bool {
        !draft.attachment_ids.contains(id) && !attempts.iter().any(|other| {
            other.sent.attachment_ids.contains(id)
                || matches!(&other.command, Command::SubmitAttachedMessage { attachment_ids, .. } if attachment_ids.contains(id))
        })
    }

    fn outgoing(self, session: bool) -> Outgoing {
        Outgoing {
            command: self.command,
            admission: None,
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

impl Entry {
    fn decode(owner: &[String; 2], draft: &str, attempts: &str) -> Result<Self, String> {
        let entry = Entry {
            draft: serde_json::from_str(draft).map_err(error)?,
            attempts: serde_json::from_str(attempts).map_err(error)?,
        };
        for attempt in &entry.attempts {
            Submission::inspect_target(owner, &attempt.command)?;
        }
        Ok(entry)
    }
}

pub(crate) struct PendingJournal {
    draft: String,
    attempts: String,
}

impl PendingJournal {
    /// Check visible attachment conflicts first, then newest to oldest.
    /// Removing a chip must not hide a delivery with a different host ID.
    pub(crate) fn commands(self, key: &str) -> Result<Vec<Command>, String> {
        let Entry { draft, attempts } = Entry::decode(&target(key)?, &self.draft, &self.attempts)?;
        drop(self);
        if attempts.is_empty() {
            return Err("No message delivery is pending.".into());
        }
        let newest = attempts.into_iter().rev();
        if draft.attachment_ids.is_empty() {
            return Ok(newest.map(|a| a.command).collect());
        }
        // Stable priority in one pass. Compare each sent attachment set
        // once, dropping the duplicate sent draft as soon as it is read.
        let mut visible = Vec::new();
        let mut other = Vec::new();
        for attempt in newest {
            if attempt
                .sent
                .attachment_ids
                .iter()
                .any(|id| draft.attachment_ids.contains(id))
            {
                visible.push(attempt.command);
            } else {
                other.push(attempt.command);
            }
        }

        visible.extend(other);
        Ok(visible)
    }
}

impl DraftStore {
    pub fn open(directory: &Path) -> Result<Self, String> {
        let db = database::open(directory)?;
        Ok(Self { db, paired: false })
    }

    /// Pair only this profile's LOCAL rows with the history writer. A
    /// rollback to a different history invalidates old cleanup obligations.
    /// Rotation and discard either both commit or both retry on next open.
    pub(crate) fn recover_local_drafts(
        &mut self,
        engine: &bytebite_code_engine::Engine,
    ) -> Result<(), String> {
        let tx = self.transaction()?;
        database::prepare_recovery(&tx)?;
        let previous: Option<String> = tx
            .query_row(
                "SELECT epoch FROM local_history_epoch WHERE id=1",
                [],
                |row| row.get(0),
            )
            .optional()
            .map_err(error)?;
        let Some((epoch, removed)) = engine.begin_local_drafts(previous.as_deref())? else {
            // Leave the previous pair intact until history can be read.
            return tx.commit().map_err(error);
        };
        for id in removed {
            tx.execute(
                "DELETE FROM composer WHERE scope=?1 AND target=?2
                 AND NOT EXISTS(SELECT 1 FROM local_unpaired_edits WHERE target=?2)",
                params![LOCAL, session_key(&id)],
            )
            .map_err(error)?;
        }
        tx.execute("DELETE FROM local_unpaired_edits", [])
            .map_err(error)?;
        tx.execute(
            "INSERT OR REPLACE INTO local_history_epoch(id,epoch) VALUES(1,?1)",
            [epoch],
        )
        .map_err(error)?;
        tx.commit().map_err(error)?;
        self.paired = true;
        Ok(())
    }

    fn transaction(&self) -> Result<Transaction<'_>, String> {
        Transaction::new_unchecked(&self.db, TransactionBehavior::Immediate).map_err(error)
    }

    fn read_row<T>(
        &self,
        scope: &str,
        key: &str,
        read: impl FnOnce(&str, &str) -> Result<T, String>,
    ) -> Result<Option<T>, String> {
        let mut statement = self
            .db
            .prepare_cached("SELECT draft, attempts FROM composer WHERE scope=? AND target=?")
            .map_err(error)?;
        let mut rows = statement.query([scope, key]).map_err(error)?;
        let Some(row) = rows.next().map_err(error)? else {
            return Ok(None);
        };
        let text = |index: usize| row.get_ref(index).map_err(error)?.as_str().map_err(error);
        read(text(0)?, text(1)?).map(Some)
    }

    fn entry(&self, scope: &str, key: &str) -> Result<Entry, String> {
        let owner = target(key)?;
        self.read_row(scope, key, |draft, attempts| {
            Entry::decode(&owner, draft, attempts)
        })
        .map(Option::unwrap_or_default)
    }

    pub fn load(&self, scope: &str, key: &str) -> Result<Draft, String> {
        Ok(self.entry(scope, key)?.draft)
    }

    /// Read editor state and its unresolved flag from the same row.
    pub fn composer(&self, scope: &str, key: &str) -> Result<(Draft, bool), String> {
        let Entry { draft, attempts } = self.entry(scope, key)?;
        Ok((draft, !attempts.is_empty()))
    }

    pub(crate) fn remove_chip(
        &self,
        key: &str,
        before: &Draft,
        index: usize,
    ) -> Result<(Draft, Option<String>), String> {
        let tx = self.transaction()?;
        let Entry {
            mut draft,
            attempts,
        } = self.entry(LOCAL, key)?;
        if draft != *before || index >= draft.attachment_ids.len() {
            return Err("The draft changed. Check the attachment again.".into());
        }
        let removed = draft.attachment_ids.remove(index);
        self.save(LOCAL, key, &draft)?;
        tx.commit().map_err(error)?;
        let unclaimed = Attempt::unclaimed(&removed, &draft, &attempts).then_some(removed);
        Ok((draft, unclaimed))
    }

    /// An explicitly cleared target retains an empty row so importing an old
    /// export again cannot resurrect sent or intentionally discarded work.
    /// Each Send saves the draft before and after it, mostly unchanged. That
    /// must not cost a synced write.
    pub fn save(&self, scope: &str, key: &str, draft: &Draft) -> Result<(), String> {
        target(key)?;
        let mut encoded = serde_json::to_string(draft).map_err(error)?;
        // The v1 row stores the journal after the draft. Changing the byte
        // length shifts every following overflow page on each keystroke.
        // JSON permits trailing spaces. Keep large local edits in 256-byte
        // steps so SQLite can skip identical pages without deferring a save.
        if scope == LOCAL && encoded.len() >= 4096 {
            encoded.extend(std::iter::repeat_n(
                ' ',
                encoded.len().next_multiple_of(256) - encoded.len(),
            ));
        }
        self.db
            .execute(
                if self.paired && scope == LOCAL {
                    "INSERT INTO composer(scope,target,draft,paired_edit) VALUES(?,?,?,1)
                     ON CONFLICT(scope,target) DO UPDATE SET draft=excluded.draft, paired_edit=paired_edit+1
                     WHERE draft IS NOT excluded.draft"
                } else {
                    "INSERT INTO composer(scope,target,draft) VALUES(?,?,?)
                     ON CONFLICT(scope,target) DO UPDATE SET draft=excluded.draft
                     WHERE draft IS NOT excluded.draft"
                },
                params![scope, key, encoded],
            )
            .map_err(error)?;
        Ok(())
    }

    /// How many local drafts hold something, and how many messages wait for an
    /// answer.
    #[cfg(feature = "transfer")]
    pub(crate) fn unsent(&self) -> Result<(usize, usize), String> {
        let mut rows = self
            .db
            .prepare("SELECT draft,attempts FROM composer WHERE scope=?")
            .map_err(error)?;
        let mut rows = rows.query([LOCAL]).map_err(error)?;
        let (mut drafts, mut pending) = (0, 0);
        while let Some(row) = rows.next().map_err(error)? {
            let (draft, attempts): (String, String) =
                (row.get(0).map_err(error)?, row.get(1).map_err(error)?);
            let draft: Draft = serde_json::from_str(&draft).map_err(error)?;
            let attempts: Vec<Attempt> = serde_json::from_str(&attempts).map_err(error)?;
            drafts += usize::from(draft != Draft::default());
            pending += attempts.len();
        }
        Ok((drafts, pending))
    }

    fn save_attempts(&self, scope: &str, key: &str, attempts: &[Attempt]) -> Result<(), String> {
        let updated = self
            .db
            .execute(
                if self.paired && scope == LOCAL {
                    "UPDATE composer SET attempts=?, paired_edit=paired_edit+1 WHERE scope=? AND target=?"
                } else {
                    "UPDATE composer SET attempts=? WHERE scope=? AND target=?"
                },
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
    #[cfg(test)]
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

    #[cfg(test)]
    fn retry_attempt(
        &self,
        scope: &str,
        key: &str,
        alternate: bool,
    ) -> Result<Option<Attempt>, String> {
        let Entry { draft, attempts } = self.entry(scope, key)?;
        Ok(attempts.into_iter().rev().find(|attempt| {
            !attempt.check_only && attempt.alternate == alternate && draft.continues(&attempt.sent)
        }))
    }

    /// Keep one consistent read on the owning connection. Decoding the
    /// journal and choosing a page can outlive the window's borrow.
    pub(crate) fn pending_journal(&self, key: &str) -> Result<PendingJournal, String> {
        self.read_row(LOCAL, key, |draft, attempts| {
            Ok(PendingJournal {
                draft: draft.to_owned(),
                attempts: attempts.to_owned(),
            })
        })?
        .ok_or_else(|| "No message delivery is pending.".into())
    }

    /// A storage check proved that every handle is still unclaimed by the
    /// engine. Remove only this attempt. The user decides whether to send.
    pub fn release_unclaimed(&self, key: &str, token: &str) -> Result<(bool, Vec<String>), String> {
        let tx = self.transaction()?;
        let Entry {
            draft,
            mut attempts,
        } = self.entry(LOCAL, key)?;
        let index = attempts.iter().position(|a| a.command.id() == token && matches!(
            &a.command, Command::SubmitAttachedMessage { attachment_ids, .. } if !attachment_ids.is_empty()
        )).ok_or("The pending delivery changed. Check it again.")?;
        let unclaimed = Attempt::retire(&mut attempts, index, &draft);
        self.save_attempts(LOCAL, key, &attempts)?;
        tx.commit().map_err(error)?;
        Ok((!attempts.is_empty(), unclaimed))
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
    #[cfg(test)]
    pub fn prepare(&self, scope: &str, key: &str, command: Command) -> Result<Command, String> {
        self.prepare_action(scope, key, command, false)
    }

    #[cfg(test)]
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
    #[cfg(test)]
    pub fn prepare_side(
        &self,
        key: &str,
        draft: &Draft,
        command: Command,
    ) -> Result<Command, String> {
        Ok(self
            .prepare_current(LOCAL, key, command, false, Some(Edit::Side(draft)), None)?
            .command)
    }

    pub fn prepare_local(
        &self,
        key: &str,
        command: Command,
        alternate: bool,
        edit: Option<Edit<'_>>,
        observed: Option<LocalTarget>,
    ) -> Result<Outgoing, String> {
        if (target(key)?[0] == "session") != observed.is_some() {
            return Err("Check the current session before sending.".into());
        }
        self.prepare_current(LOCAL, key, command, alternate, edit, observed)
    }

    fn prepare_current(
        &self,
        scope: &str,
        key: &str,
        command: Command,
        alternate: bool,
        edit: Option<Edit<'_>>,
        observed: Option<LocalTarget>,
    ) -> Result<Outgoing, String> {
        let tx = self.transaction()?;
        if let Some(Edit::Side(draft)) = edit {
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
        if let Some(Edit::Stored(visible, _)) = edit
            && visible != &draft
        {
            return Err("The saved draft has changed. Review it before sending.".into());
        }
        let proposed = Submission::inspect(key, &command)?;
        if let Some(Edit::Stored(_, latest)) = edit
            && !same_turn(proposed.turn, latest)
        {
            return Err("The active turn changed. Review the latest turn before steering.".into());
        }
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
            // Do not let the primary fallback resurrect a stale Steer. Keep
            // checking file ownership below, even for a superseded Turn.
            let current = match edit {
                Some(Edit::Stored(_, latest)) => {
                    if !attempt.check_only
                        && previous.turn.is_some()
                        && latest.is_none()
                        && draft.continues(&attempt.sent)
                    {
                        return Err("Check the latest turn before sending.".into());
                    }
                    same_turn(previous.turn, latest)
                }
                _ => true,
            };
            if !attempt.check_only
                && current
                && (same_action || (!alternate && !attempt.alternate))
                && draft.continues(&attempt.sent)
            {
                return Ok(attempts.remove(index).outgoing(observed.is_some()));
            }
            if !previous.files.is_empty()
                && (scope != LOCAL
                    || draft
                        .attachment_ids
                        .iter()
                        .any(|id| attempt.sent.attachment_ids.contains(id)))
            {
                return Err("Check the previous attachment delivery before sending again.".into());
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
        // Record the transition with the new reservation. Removing it
        // before admission or on refusal also removes this evidence.
        let correction = scope == LOCAL
            && attempts
                .iter()
                .rev()
                .any(|previous| !previous.check_only && !draft.continues(&previous.sent));
        attempts.push(Attempt {
            command,
            observed,
            sent: draft,
            alternate,
            correction,
            check_only: false,
        });
        self.save_attempts(scope, key, &attempts)?;
        tx.commit().map_err(error)?;
        let saved = attempts.pop().expect("the new attempt was just appended");
        Ok(Outgoing {
            command: saved.command,
            observed: saved.observed,
            admission: Some(Admission {
                side: matches!(edit, Some(Edit::Side(_))),
            }),
        })
    }

    /// Retire only the newly appended action if the ordinary lane was full.
    /// This does not run after admission, even when no reply ever arrives.
    pub fn not_dispatched(
        &self,
        key: &str,
        token: &str,
        admission: Option<Admission>,
    ) -> Result<bool, String> {
        let Some(admission) = admission else {
            return Ok(true);
        };
        let tx = self.transaction()?;
        let mut attempts = self.entry(LOCAL, key)?.attempts;
        if attempts.last().is_none_or(|a| a.command.id() != token) {
            return Err("The pending delivery changed. Check it before sending.".into());
        }
        attempts.pop();
        if admission.side && attempts.is_empty() {
            self.discard_session(LOCAL, &target(key)?[1])?;
        } else {
            self.save_attempts(LOCAL, key, &attempts)?;
        }
        tx.commit().map_err(error)?;
        Ok(!attempts.is_empty())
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
        Attempt::accept(&mut attempts, index);
        self.save(LOCAL, key, &draft)?;
        self.save_attempts(LOCAL, key, &attempts)?;
        tx.commit().map_err(error)?;
        Ok(draft)
    }

    /// No receipt means no call. A refused delivery retires only that identity.
    /// The editor is disabled until the receipt arrives. On refusal its text
    /// stays in memory for correction, never in the next window.
    pub fn settle_side(&self, key: &str, receipt: &CommandReceipt) -> Result<Draft, String> {
        let tx = self.transaction()?;
        let mut attempts = self.entry(LOCAL, key)?.attempts;
        let [attempt] = attempts.as_slice() else {
            return Err("Missing side chat delivery record.".into());
        };
        let Command::SendMessage {
            command_id,
            session_id,
            text,
        } = &attempt.command
        else {
            return Err("Invalid side chat delivery record.".into());
        };
        if command_id != &receipt.command_id
            || session_key(session_id) != key
            || receipt.session_id.as_ref().is_some_and(|s| s != session_id)
            || (receipt.accepted && receipt.session_id.is_none())
            || attempt.sent.outgoing_text() != *text
        {
            return Err("Could not verify the side chat receipt.".into());
        }
        self.discard_session(LOCAL, session_id)?;
        tx.commit().map_err(error)?;
        Ok(attempts.remove(0).sent)
    }

    pub fn settle(
        &self,
        scope: &str,
        key: &str,
        receipt: &CommandReceipt,
    ) -> Result<Settlement, String> {
        self.settle_editor(scope, key, receipt, false)
    }

    /// Recovery may find an accepted first message after its Session left
    /// the active list. Keep later edits out of a closed or archived editor.
    pub fn settle_unavailable(
        &self,
        key: &str,
        receipt: &CommandReceipt,
    ) -> Result<Settlement, String> {
        if target(key)?[0] != "draft" || !receipt.accepted {
            return Err("Expected an accepted first message.".into());
        }
        self.settle_editor(LOCAL, key, receipt, true)
    }

    fn settle_editor(
        &self,
        scope: &str,
        key: &str,
        receipt: &CommandReceipt,
        unavailable: bool,
    ) -> Result<Settlement, String> {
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
        let destination = destination
            .as_deref()
            .filter(|_| !unavailable)
            .unwrap_or(key);
        let mut keep_editor = unavailable;
        let Entry {
            draft,
            mut attempts,
        } = self.entry(scope, key)?;
        let Some(index) = attempts
            .iter()
            .position(|a| a.command.id() == receipt.command_id)
        else {
            // A duplicate receipt does not subtract the submitted text twice.
            let (draft, uncertain) = self.composer(scope, destination)?;
            return Ok(Settlement {
                matched_attempt: false,
                unclaimed: vec![],
                draft,
                uncertain,
                keep_editor,
            });
        };
        let mut unclaimed = Vec::new();
        if receipt.accepted {
            let resolved = Attempt::accept(&mut attempts, index);
            let [kind, id] = target(key)?;
            if kind == "session" && receipt.session_id.as_ref().is_some_and(|s| *s != id) {
                return Err("The receipt belongs to a different Session.".into());
            }
            if !resolved.check_only
                && let Some(mut rest) = draft.after_acceptance(&resolved.sent)
            {
                // A second receipt must not consume a retyped prefix or move
                // a new edit to an earlier first message's Session.
                for other in &mut attempts {
                    other.check_only = true;
                }
                if kind == "draft" && scope == LOCAL && !rest.attachment_ids.is_empty() {
                    // A later file is owned by this draft. Keep its words with
                    // it, in the same visible editor, after the older receipt.
                    keep_editor = true;
                } else if kind == "draft"
                    && !unavailable
                    && let Some(session) = receipt.session_id.as_deref()
                    && !(rest.text.is_empty() && rest.comments.is_empty() && rest.skills.is_empty())
                {
                    let destination = session_key(session);
                    let mut existing = self.load(scope, &destination)?;
                    existing.take_context(&mut rest);
                    self.save(scope, &destination, &existing)?;
                }
                self.save(scope, key, &rest)?;
            } else {
                keep_editor = kind == "draft" && scope == LOCAL;
                if !resolved.sent.attachment_ids.is_empty() {
                    // The engine took ownership of these handles even when the
                    // text was corrected or the remaining files were reordered.
                    let mut corrected = draft;
                    corrected
                        .attachment_ids
                        .retain(|id| !resolved.sent.attachment_ids.contains(id));
                    self.save(scope, key, &corrected)?;
                }
            }
        } else {
            unclaimed = Attempt::retire(&mut attempts, index, &draft);
        }
        self.save_attempts(scope, key, &attempts)?;
        // Never retire the retry identity before the UI can install its result.
        // A failed destination read rolls back the entire settlement.
        let (draft, uncertain) =
            self.composer(scope, if keep_editor { key } else { destination })?;
        tx.commit().map_err(error)?;
        Ok(Settlement {
            matched_attempt: true,
            unclaimed,
            draft,
            uncertain,
            keep_editor,
        })
    }
}
