//! Durable local edits and delivery. An editor is issued when its draft opens.
//! New sends go through the journal before the ordinary lane. Looking up an
//! earlier send never enters admission, even when its receipt has expired.
use crate::{
    connection::{CommandOutcome, Model},
    dispatch::{Dispatch, Evidence, Receipts},
    drafts::{self, DraftStore, LOCAL, Outgoing},
};
use bytebite_code_contracts::{Command, CommandReceipt, QueuedMessage, SessionSummary, Snapshot};
use bytebite_code_engine::{Engine, LocalSessions, LocalTarget};
pub use drafts::{Action, Draft, Mode, ReceiptHints, ReviewComment, Shortcuts};
use std::sync::Arc;

mod follow_up;
pub use follow_up::{Destination, DraftFile};
pub mod fork;
#[cfg(test)]
mod tests;

const UNKNOWN: &str =
    "Could not verify the message receipt. Check the session before sending again.";
const BUSY: &str = "The engine is busy or disconnected. Try again.";

/// Only the presentation of the queue changes. Admission, recovery and Resume
/// must still see every durable entry, including a delivery awaiting a receipt.
pub fn tray_messages<'a>(
    session: &'a SessionSummary,
    snapshot: Option<&'a Snapshot>,
) -> impl Iterator<Item = &'a QueuedMessage> {
    session.queue.entries.iter().filter(move |message| {
        (session.queue.paused || message.background_task_id.is_none())
            && message.delegated_task_ids.is_none()
            && message.child_request_id.is_none()
            && message.child_request.is_none()
            && !message.sender_session_id.as_ref().is_some_and(|sender| {
                snapshot
                    .and_then(|s| s.sessions.iter().find(|row| &row.id == sender))
                    .and_then(|row| row.delegated_by.as_ref())
                    .is_some_and(|link| link.parent_session_id == session.id)
            })
    })
}

pub type LocalMessages = (Composers, Receipts);

pub struct Submitted {
    pub token: String,
    pub checking: bool,
}

pub struct Composers {
    pub(crate) store: DraftStore,
    pub(crate) engine: Engine,
    sessions: LocalSessions,
    dispatch: Dispatch,
    owner: Arc<()>,
}

#[derive(Clone)]
pub struct Editor {
    owner: Arc<()>,
    key: String,
    session: Option<String>,
    side: bool,
    loaded: bool,
    checked_through: Option<CheckPosition>,
}

impl Editor {
    pub(crate) fn key(&self) -> &str {
        &self.key
    }
    pub fn session(&self) -> Option<&str> {
        self.session.as_deref()
    }
    pub fn has_earlier_checks(&self) -> bool {
        self.checked_through.is_some()
    }
    pub fn loaded(&self) -> bool {
        self.loaded
    }
    pub fn same_editor(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.owner, &other.owner)
            && self.key == other.key
            && self.side == other.side
            && self.loaded == other.loaded
    }
}

pub struct Opened {
    pub editor: Editor,
    pub draft: Draft,
    pub uncertain: bool,
}

pub struct Delivered {
    /// Exact window-local Side input, recovered before its journal row is retired.
    pub side_sent: Option<Draft>,
    pub receipt: CommandReceipt,
    pub next: Opened,
    pub keep_editor: bool,
    pub unavailable: bool,
}

// Only the prefix of plain misses can be skipped. A new request or a
// newly prioritised attachment conflict moves the head of that prefix.
#[derive(Clone, PartialEq)]
struct CheckPosition {
    head: String,
    through: String,
    count: usize,
}

struct Scan {
    editor: Editor,
    next: Option<CheckPosition>,
}

pub struct PendingRead {
    editor: Editor,
    token: String,
    journal: drafts::PendingJournal,
    dispatch: Dispatch,
}

pub struct PendingProof {
    scan: Scan,
    outcome: Evidence,
}

impl PendingRead {
    pub fn token(&self) -> &str {
        &self.token
    }
    fn page(
        editor: Editor,
        journal: drafts::PendingJournal,
    ) -> Result<(Scan, Vec<Command>), String> {
        const PAGE: usize = 16;
        let commands = journal.commands(editor.key())?;
        let start = editor
            .checked_through
            .as_ref()
            .filter(|position| {
                position.count < commands.len()
                    && commands[0].id() == position.head
                    && commands[position.count - 1].id() == position.through
            })
            .map_or(0, |position| position.count);
        let end = start + PAGE;
        let next = (end < commands.len()).then(|| CheckPosition {
            head: commands[0].id().to_owned(),
            through: commands[end - 1].id().to_owned(),
            count: end,
        });
        let page = commands.into_iter().skip(start).take(PAGE).collect();
        Ok((Scan { editor, next }, page))
    }

    pub async fn wait(self, limit: std::time::Duration) -> Result<PendingProof, String> {
        // A cancelled or late decode has no dispatch handle. Only the
        // caller that is still waiting can submit a bounded page.
        let started = tokio::time::Instant::now();
        let decode = tokio::task::spawn_blocking(move || Self::page(self.editor, self.journal));
        let (scan, page) = tokio::time::timeout(limit, decode)
            .await
            .map_err(|_| UNKNOWN)?
            .map_err(|_| UNKNOWN)??;
        let remaining = limit
            .checked_sub(started.elapsed())
            .filter(|duration| !duration.is_zero())
            .ok_or(UNKNOWN)?;
        let outcome = self.dispatch.check_pending(page)?.wait(remaining).await?;
        Ok(PendingProof { scan, outcome })
    }
}

// One short-lived result per delivery check.
#[allow(clippy::large_enum_variant)]
pub enum CheckStatus {
    Received(CommandOutcome),
    Unclaimed { remaining: bool },
}

impl Composers {
    pub(crate) fn new(engine: Engine, store: DraftStore) -> LocalMessages {
        let (dispatch, results) = Dispatch::start(engine.clone());
        (
            Self {
                store,
                sessions: engine.local_sessions(),
                engine,
                dispatch,
                owner: Arc::new(()),
            },
            results,
        )
    }

    pub fn actions(&self) -> Dispatch {
        self.dispatch.clone()
    }

    fn editor(&self, session: Option<&str>, side: bool) -> Editor {
        let key = session
            .map(drafts::session_key)
            .unwrap_or_else(|| drafts::draft_key("new"));
        Editor {
            owner: self.owner.clone(),
            key,
            session: session.map(str::to_owned),
            side,
            loaded: true,
            checked_through: None,
        }
    }

    pub(crate) fn verify(&self, editor: &Editor) -> Result<(), String> {
        if !editor.loaded {
            return Err("Open the saved draft before editing this message.".into());
        }
        if !Arc::ptr_eq(&self.owner, &editor.owner) {
            return Err("The editor is no longer available.".into());
        }
        if let Some(id) = editor.session()
            && self
                .sessions
                .known(id)
                .is_none_or(|row| row.side != editor.side)
        {
            return Err("The editor is no longer available.".into());
        }
        Ok(())
    }

    /// A failed composer read must not hide control of a running Turn.
    /// This handle grants no editing or delivery until the real row is read.
    pub fn active_controls(&self, id: &str, model: &Model) -> Option<Opened> {
        let row = self.sessions.known(id)?;
        if row.archived
            || !row.active
            || row.side != model.session(id)?.side_chat_parent_id.is_some()
        {
            return None;
        }
        let mut editor = self.editor(Some(id), row.side);
        editor.loaded = false;
        Some(Opened {
            editor,
            draft: Draft::default(),
            uncertain: false,
        })
    }

    pub fn open_editor(&self, session: Option<&str>, model: &Model) -> Result<Opened, String> {
        let side = if let Some(id) = session {
            let row = self.sessions.known(id).ok_or("Session not found.")?;
            // Missing active rows are normal for archived Sessions and late events.
            // The displayed role can veto a mismatch but cannot grant a role.
            let displayed_side = model
                .session(id)
                .is_some_and(|s| s.side_chat_parent_id.is_some());
            if row.side != displayed_side {
                return Err("The session changed. Reopen it before editing.".into());
            }
            row.side
        } else {
            false
        };
        let editor = self.editor(session, side);
        let (mut draft, uncertain) = self.store.composer(LOCAL, editor.key())?;
        if side && !uncertain {
            draft = Draft::default();
        }
        Ok(Opened {
            editor,
            draft,
            uncertain,
        })
    }

    pub fn edit(&self, editor: &Editor, draft: &Draft) -> Result<(), String> {
        self.verify(editor)?;
        if editor.side {
            return Ok(());
        }
        self.store.save(LOCAL, editor.key(), draft)
    }

    /// Only the local engine can distinguish a missing Session from an archive
    /// or a transiently unreadable history. A snapshot omits all three.
    pub fn confirmed_missing(&self, id: &str) -> Result<bool, String> {
        self.sessions.confirmed(id).map(|row| row.is_none())
    }

    pub fn confirmed_archived(&self, id: &str) -> bool {
        matches!(self.sessions.confirmed(id), Ok(Some(row)) if row.archived)
    }

    pub fn removals_through(&self, model: &Model) -> Vec<String> {
        self.sessions
            .removals_through(&model.snapshot.epoch, model.snapshot.sequence)
    }

    pub fn session_removed(&self, id: &str) -> Result<(), String> {
        if self.confirmed_missing(id)? {
            self.store.discard_session(LOCAL, id)?;
            self.sessions.acknowledge_removal(id);
        }
        Ok(())
    }

    /// Skip flushing an already-open destination that has since disappeared.
    /// Settlement checks again after the flush.
    pub fn first_destination_available(&self, outcome: &CommandOutcome) -> Result<bool, String> {
        let id = outcome.receipt().session_id.as_deref().ok_or(UNKNOWN)?;
        Ok(!outcome.destination_unavailable
            && self
                .sessions
                .confirmed(id)?
                .is_some_and(|row| !row.archived && !row.side))
    }

    pub fn earlier_message(
        &self,
        editor: &Editor,
        mode: Mode,
        latest: Option<&str>,
    ) -> Result<Option<Command>, String> {
        self.verify(editor)?;
        Ok(self
            .store
            .retry_local(editor.key(), mode, latest)?
            .map(|o| o.command))
    }

    pub fn has_pending(&self, editor: &Editor) -> bool {
        self.verify(editor)
            .and_then(|_| self.store.composer(LOCAL, editor.key()))
            .map_or(true, |(_, pending)| pending)
    }

    pub fn receipt_hints(&self, editor: &Editor) -> Result<ReceiptHints, String> {
        self.verify(editor)?;
        self.store.receipt_hints(editor.key())
    }

    /// A check is independent of a particular send. A unique token lets
    /// the window ignore late results after a different request starts.
    /// Bound work on the shared dispatch lane, not the number of distinct
    /// drafts a user may send. A lost result never frees a journal entry.
    pub fn check_pending(&self, editor: &Editor) -> Result<PendingRead, String> {
        self.verify(editor)?;
        Ok(PendingRead {
            editor: editor.clone(),
            token: crate::dispatch::delivery_id(),
            journal: self.store.pending_journal(editor.key())?,
            dispatch: self.dispatch.clone(),
        })
    }

    /// Only the engine can prove a handle was never claimed or fence a
    /// Side chat request. An interrupted check cannot retire an ID.
    pub fn finish_check(
        &self,
        editor: &mut Editor,
        checked: PendingProof,
    ) -> Result<CheckStatus, String> {
        self.verify(editor)?;
        if !editor.same_editor(&checked.scan.editor)
            || editor.checked_through != checked.scan.editor.checked_through
        {
            return Err(UNKNOWN.into());
        }
        // A hit can be the first item on a page. An error, timeout or
        // abandoned read yields no proof, so the same page stays eligible.
        editor.checked_through = None;
        match checked.outcome {
            Evidence::Missing => {
                editor.checked_through = checked.scan.next;
                Err("No receipt found in this check. Delivery is still unconfirmed.".into())
            }
            Evidence::Received(receipt) => Ok(CheckStatus::Received(receipt)),
            Evidence::UnclaimedFiles(token) => {
                let (remaining, retired) = self.store.release_unclaimed(editor.key(), &token)?;
                self.release_retired(editor, retired);
                Ok(CheckStatus::Unclaimed { remaining })
            }
        }
    }

    pub fn check_earlier(
        &self,
        editor: &Editor,
        mode: Mode,
        latest: Option<&str>,
        token: &str,
    ) -> Result<Submitted, String> {
        let original = self
            .earlier_message(editor, mode, latest)?
            .filter(|c| c.id() == token)
            .ok_or("The pending message changed. Check the draft again.")?;
        if !self.dispatch.check_message(original) {
            return Err(BUSY.into());
        }
        Ok(Submitted {
            token: token.to_owned(),
            checking: true,
        })
    }

    /// Accept the visible proposal only if its text, files and target still
    /// match the stored edit. Client-generated IDs never come from a screen.
    pub fn send(
        &self,
        editor: &Editor,
        draft: &Draft,
        mut proposal: Command,
        alternate: bool,
        observed: Option<LocalTarget>,
        latest: Option<&str>,
    ) -> Result<Submitted, String> {
        self.verify(editor)?;
        if observed.as_ref() == Some(&LocalTarget::receipt_only()) {
            return Err("Check the current session before sending.".into());
        }
        let id = match &mut proposal {
            Command::StartSession { command_id, .. }
            | Command::SendMessage { command_id, .. }
            | Command::SteerTurn { command_id, .. }
            | Command::QueueMessage { command_id, .. }
            | Command::SubmitAttachedMessage { command_id, .. } => command_id,
            _ => return Err("Expected a message.".into()),
        };
        *id = crate::dispatch::delivery_id();
        let Outgoing {
            command,
            observed,
            admission,
        } = self.store.prepare_local(
            editor.key(),
            proposal,
            alternate,
            Some(if editor.side {
                drafts::Edit::Side(draft)
            } else {
                drafts::Edit::Stored(draft, latest)
            }),
            observed,
        )?;
        let token = command.id().to_owned();
        let queued = if admission.is_some() {
            self.dispatch.submit_message(command, observed)
        } else {
            self.dispatch.check_message(command)
        };
        if !queued {
            self.store.not_dispatched(editor.key(), &token, admission)?;
            return Err(BUSY.into());
        }
        Ok(Submitted {
            token,
            checking: admission.is_none(),
        })
    }

    /// Called after flushing any newer visible edits. The proof is consumed
    /// here. It cannot be cloned or constructed from a presentation receipt.
    pub fn received(&self, editor: &Editor, outcome: CommandOutcome) -> Result<Delivered, String> {
        self.verify(editor)?;
        if outcome.awaiting_fork() || outcome.message_key.as_deref() != Some(editor.key()) {
            return Err(UNKNOWN.into());
        }
        let first = editor.session.is_none();
        let unavailable =
            first && outcome.receipt().accepted && !self.first_destination_available(&outcome)?;
        let receipt = outcome.receipt;
        let mut side_sent = None;
        let result = if editor.side {
            side_sent = Some(self.store.settle_side(editor.key(), &receipt)?);
            drafts::Settlement {
                matched_attempt: true,
                unclaimed: vec![],
                draft: Draft::default(),
                uncertain: false,
                keep_editor: false,
            }
        } else if unavailable {
            self.store.settle_unavailable(editor.key(), &receipt)?
        } else {
            self.store.settle(LOCAL, editor.key(), &receipt)?
        };
        // More than one lookup can produce a genuine outcome for the same
        // token. Only the first settlement can authorize an editor handoff.
        if !result.matched_attempt {
            return Err("This delivery is no longer pending in this editor.".into());
        }
        self.release_retired(editor, result.unclaimed);
        let next = if first && receipt.accepted && !result.keep_editor {
            self.editor(receipt.session_id.as_deref(), false)
        } else {
            editor.clone()
        };
        Ok(Delivered {
            side_sent,
            receipt,
            next: Opened {
                editor: next,
                draft: result.draft,
                uncertain: result.uncertain,
            },
            keep_editor: result.keep_editor,
            unavailable,
        })
    }

    #[cfg(feature = "driver")]
    pub fn pending_messages(&self, editor: &Editor) -> Result<Vec<Command>, String> {
        self.verify(editor)?;
        self.store.pending(LOCAL, editor.key())
    }

    /// A removed Session can no longer issue an editor. Inspect only its local journal.
    #[cfg(feature = "driver")]
    pub fn removed_composer_empty(&self, session: &str) -> Result<bool, String> {
        Ok(self.store.composer(LOCAL, &drafts::session_key(session))? == (Draft::default(), false))
    }

    #[cfg(feature = "driver")]
    pub fn saved_edit(&self, editor: &Editor) -> Result<(Draft, bool), String> {
        self.verify(editor)?;
        self.store.composer(LOCAL, editor.key())
    }
}
