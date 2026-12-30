//! Durable local edits and delivery. An editor is issued when its draft opens.
//! New sends go through the journal before the ordinary lane. Looking up an
//! earlier send never enters admission, even when its receipt has expired.
use crate::{
    connection::{CommandOutcome, Model},
    dispatch::{DeliveryCheck, Dispatch, Receipts},
    drafts::{self, DraftStore, LOCAL, Outgoing},
};
use bytebite_code_contracts::{Command, CommandReceipt, HistoryReadErrorCode};
use bytebite_code_engine::{Engine, LocalTarget};
pub use drafts::{Action, Draft, Mode, ReceiptHints, ReviewComment, Shortcuts};
use std::sync::Arc;

pub mod fork;
#[cfg(test)]
mod tests;

const UNKNOWN: &str =
    "Could not verify the message receipt. Check the session before sending again.";
const BUSY: &str = "The engine is busy or disconnected. Try again.";

pub type LocalMessages = (Composers, Receipts);

pub struct Submitted {
    pub token: String,
    pub checking: bool,
}

pub struct Composers {
    pub(crate) store: DraftStore,
    pub(crate) engine: Engine,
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
}

impl Editor {
    pub(crate) fn key(&self) -> &str {
        &self.key
    }
    pub fn session(&self) -> Option<&str> {
        self.session.as_deref()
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
    pub receipt: CommandReceipt,
    pub next: Opened,
    pub keep_editor: bool,
    pub unavailable: bool,
}

pub struct AttachmentRead {
    editor: Editor,
    token: String,
    result: DeliveryCheck,
}

pub struct AttachmentResult {
    editor: Editor,
    token: String,
    outcome: Option<CommandOutcome>,
}

impl AttachmentRead {
    pub fn token(&self) -> &str {
        &self.token
    }
    pub async fn wait(self, limit: std::time::Duration) -> Result<AttachmentResult, String> {
        let outcome = self.result.wait(limit).await?;
        Ok(AttachmentResult {
            editor: self.editor,
            token: self.token,
            outcome,
        })
    }
}

pub enum AttachmentStatus {
    Received(CommandOutcome),
    Unclaimed { remaining: bool },
}

impl Composers {
    pub(crate) fn new(engine: Engine, store: DraftStore) -> LocalMessages {
        let (dispatch, results) = Dispatch::start(engine.clone());
        (
            Self {
                store,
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
        }
    }

    pub(crate) fn verify(&self, editor: &Editor) -> Result<(), String> {
        if !editor.loaded {
            return Err("Open the saved draft before editing this message.".into());
        }
        if !Arc::ptr_eq(&self.owner, &editor.owner) {
            return Err("The editor is no longer available.".into());
        }
        Ok(())
    }

    /// A failed composer read must not hide control of a running Turn.
    /// This handle grants no editing or delivery until the real row is read.
    pub fn active_controls(&self, id: &str, model: &Model) -> Option<Opened> {
        let row = model.session(id)?;
        if row.archive.is_some() || !row.latest_turn_status.is_active() {
            return None;
        }
        let mut editor = self.editor(Some(id), row.side_chat_parent_id.is_some());
        editor.loaded = false;
        Some(Opened {
            editor,
            draft: Draft::default(),
            uncertain: false,
        })
    }

    pub fn open_editor(&self, session: Option<&str>, model: &Model) -> Result<Opened, String> {
        let side = session
            .and_then(|id| model.session(id))
            .is_some_and(|s| s.side_chat_parent_id.is_some());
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

    /// Accept removal only after the engine confirms the Session is gone.
    /// Archive and unavailable storage do not mean deletion.
    pub fn session_removed(&self, id: &str) -> Result<(), String> {
        match self.engine.read_session_activity(id) {
            Err(error) if error.code == HistoryReadErrorCode::SessionNotFound => {
                self.store.discard_session(LOCAL, id)
            }
            Ok(_) => Ok(()),
            Err(_) => Err("Could not confirm the removed session. Its draft was kept.".into()),
        }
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

    pub fn check_files(&self, editor: &Editor) -> Result<AttachmentRead, String> {
        self.verify(editor)?;
        let command = self.store.attachment_to_check(editor.key())?;
        let token = command.id().to_owned();
        Ok(AttachmentRead {
            editor: editor.clone(),
            token,
            result: self.dispatch.check_attachment(command)?,
        })
    }

    /// The engine alone can prove that no file was claimed. A different
    /// editor, token or an interrupted check cannot retire the attempt.
    pub fn files_checked(
        &self,
        editor: &Editor,
        checked: AttachmentResult,
    ) -> Result<AttachmentStatus, String> {
        self.verify(editor)?;
        if !editor.same_editor(&checked.editor) {
            return Err(UNKNOWN.into());
        }
        match checked.outcome {
            Some(receipt) if receipt.receipt().command_id == checked.token => {
                Ok(AttachmentStatus::Received(receipt))
            }
            Some(_) => Err(UNKNOWN.into()),
            None => Ok(AttachmentStatus::Unclaimed {
                remaining: self.store.release_unclaimed(editor.key(), &checked.token)?,
            }),
        }
    }

    /// Read the most recent unresolved receipt even when the current edit
    /// has replaced all of its text. Never submit a corrected edit implicitly.
    pub fn check_latest(&self, editor: &Editor) -> Result<String, String> {
        self.verify(editor)?;
        let original = self
            .store
            .pending(LOCAL, editor.key())?
            .pop()
            .ok_or("No message delivery is pending.")?;
        let token = original.id().to_owned();
        if !self.dispatch.check_message(original) {
            return Err(BUSY.into());
        }
        Ok(token)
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
        let receipt = outcome.receipt;
        let first = editor.session.is_none();
        let unavailable = if receipt.accepted && first {
            let id = receipt.session_id.as_deref().ok_or(UNKNOWN)?;
            outcome.destination_unavailable || !self.engine.session_is_active(id)?
        } else {
            false
        };
        let result = if editor.side {
            self.store.settle_side(editor.key(), &receipt)?;
            drafts::Settlement {
                matched_attempt: true,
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
        let next = if first && receipt.accepted && !result.keep_editor {
            self.editor(receipt.session_id.as_deref(), false)
        } else {
            editor.clone()
        };
        Ok(Delivered {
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

    #[cfg(feature = "driver")]
    pub fn saved_edit(&self, editor: &Editor) -> Result<(Draft, bool), String> {
        self.verify(editor)?;
        self.store.composer(LOCAL, editor.key())
    }
}
