//! First fork admission cannot clear an editor until a distinct provider
//! conversation is bound. Only the engine can prove the opening failed.
use super::{CommandOutcome, Composers, Draft, Editor, LOCAL};
use crate::workspace_access::{LocalWorkspace, PreparedFiles};
use async_channel::Receiver;
use bytebite_code_contracts::{AttachedMessageTarget, Command, MessageAttachment};
use bytebite_code_engine::{Engine, LocalForkOpening, LocalForkProgress};
use std::time::Duration;

pub const UNKNOWN: &str =
    "Could not confirm the fork. Retry the original message to check delivery.";
pub const RESTORE: &str =
    "The fork did not connect. Retry the original message to recover its files.";

// The command, not the mutable draft or the current selection, owns the files.
fn submitted(command: &Command, session: &str) -> Result<Vec<String>, String> {
    match command {
        Command::SendMessage { session_id, .. } if session_id == session => Ok(Vec::new()),
        Command::SubmitAttachedMessage {
            target: AttachedMessageTarget::Session { session_id },
            attachment_ids,
            ..
        } if session_id == session => Ok(attachment_ids.clone()),
        _ => Err(UNKNOWN.into()),
    }
}

// Copies belong to this guard until the client journal atomically replaces
// the old ids. Dropped windows, late jobs and partially copied sets roll back.
struct Copies {
    originals: Vec<String>,
    files: PreparedFiles,
}

impl Copies {
    fn prepare(
        workspace: LocalWorkspace,
        session: String,
        item: &str,
        originals: Vec<String>,
    ) -> Result<Self, String> {
        let mut files = workspace.prepare_files(Some(&session));
        for source in &originals {
            files.copy_saved(item, source).map_err(|_| RESTORE)?;
        }
        Ok(Self { originals, files })
    }
}

async fn confirm(
    engine: Engine,
    opening: LocalForkOpening,
    files: Vec<String>,
    wake: Receiver<()>,
) -> Result<Option<Copies>, String> {
    // Notifications wake a fresh engine read for this exact opening.
    let deadline = tokio::time::Instant::now() + Duration::from_secs(60);
    let item = loop {
        let reader = engine.clone();
        let target = opening.clone();
        let read = tokio::task::spawn_blocking(move || reader.local_fork_progress(&target));
        let progress = tokio::time::timeout_at(deadline, read)
            .await
            .map_err(|_| UNKNOWN)?
            .map_err(|_| UNKNOWN)?
            .map_err(|_| UNKNOWN)?;
        match progress {
            LocalForkProgress::Bound => return Ok(None),
            LocalForkProgress::Failed { item } => break item,
            LocalForkProgress::Waiting => {
                tokio::time::timeout_at(deadline, wake.recv())
                    .await
                    .map_err(|_| UNKNOWN)?
                    .map_err(|_| UNKNOWN)?;
            }
        }
    };
    let copy = tokio::task::spawn_blocking(move || {
        Copies::prepare(
            LocalWorkspace::new(engine),
            opening.session().to_owned(),
            &item,
            files,
        )
        .map(Some)
    });
    tokio::time::timeout(Duration::from_secs(60), copy)
        .await
        .map_err(|_| RESTORE)?
        .map_err(|_| RESTORE)?
}

pub struct Binding {
    engine: Engine,
    editor: Editor,
    outcome: CommandOutcome,
    opening: LocalForkOpening,
    files: Vec<String>,
}

pub enum Confirmation {
    Bound(CommandOutcome),
    Failed(Restoration),
}

pub struct Restoration {
    editor: Editor,
    token: String,
    copies: Copies,
}

pub struct Restored {
    pub draft: Draft,
    pub originals: Vec<String>,
    pub files: Vec<MessageAttachment>,
    pub uncertain: bool,
}

impl Binding {
    pub fn opening(&self) -> &LocalForkOpening {
        &self.opening
    }

    pub async fn wait(self, events: Receiver<()>) -> Result<Confirmation, String> {
        match confirm(self.engine, self.opening, self.files, events).await? {
            None => Ok(Confirmation::Bound(self.outcome)),
            Some(copies) => Ok(Confirmation::Failed(Restoration {
                editor: self.editor,
                token: self.outcome.receipt.command_id,
                copies,
            })),
        }
    }
}

impl Composers {
    pub fn bind_fork(
        &self,
        editor: &Editor,
        mut outcome: CommandOutcome,
    ) -> Result<Binding, String> {
        self.verify(editor)?;
        let receipt = outcome.receipt();
        let session = editor.session().ok_or(UNKNOWN)?;
        if outcome.message_key.as_deref() != Some(editor.key())
            || !receipt.accepted
            || receipt.session_id.as_deref() != Some(session)
        {
            return Err(UNKNOWN.into());
        }
        let command = self
            .store
            .pending(LOCAL, editor.key())?
            .into_iter()
            .find(|op| op.id() == receipt.command_id)
            .ok_or(UNKNOWN)?;
        let files = submitted(&command, session)?;
        Ok(Binding {
            engine: self.engine.clone(),
            editor: editor.clone(),
            opening: outcome.fork.take().ok_or(UNKNOWN)?,
            outcome,
            files,
        })
    }

    pub fn recover_fork(&self, editor: &Editor, failed: Restoration) -> Result<Restored, String> {
        self.verify(editor)?;
        if !failed.editor.same_editor(editor) {
            return Err(UNKNOWN.into());
        }
        let Copies { originals, files } = failed.copies;
        let replacements: Vec<_> = originals
            .iter()
            .zip(files.metadata())
            .map(|(old, new)| (old.clone(), new.id.clone()))
            .collect();
        let draft = self
            .store
            .restore_failed_fork(editor.key(), &failed.token, &replacements)?;
        let files = files.adopt_saved(&draft);
        Ok(Restored {
            draft,
            originals,
            files,
            uncertain: self.has_pending(editor),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::{AttachedMessageTarget, Command, Draft, LOCAL, submitted};
    use crate::drafts::{self, DraftStore};

    #[test]
    fn unconfirmed_fork_survives_reopen_until_every_file_can_be_restored() {
        let dir = tempfile::tempdir().unwrap();
        let key = drafts::session_key("fork");
        let mut draft = Draft {
            text: "Continue".into(),
            attachment_ids: vec!["a".into(), "b".into()],
            ..Draft::default()
        };
        let original = Command::SubmitAttachedMessage {
            command_id: "opening".into(),
            target: AttachedMessageTarget::Session {
                session_id: "fork".into(),
            },
            attachment_ids: draft.attachment_ids.clone(),
            skills: None,
            text: draft.text.clone(),
        };
        {
            let store = DraftStore::open(dir.path()).unwrap();
            store.save(LOCAL, &key, &draft).unwrap();
            store.prepare(LOCAL, &key, original.clone()).unwrap();
            draft.text.push_str(" with the edits I made meanwhile");
            store.save(LOCAL, &key, &draft).unwrap();
        }
        let store = DraftStore::open(dir.path()).unwrap();
        let replay = store.retry(LOCAL, &key, false).unwrap().unwrap();
        assert_eq!(replay, original);
        assert!(submitted(&replay, "parent").is_err());
        assert_eq!(submitted(&replay, "fork").unwrap(), draft.attachment_ids);
        let mut files = vec![("a".into(), "new-a".into())];
        assert!(
            store
                .restore_failed_fork(&key, replay.id(), &files)
                .is_err()
        );
        assert_eq!(store.load(LOCAL, &key).unwrap(), draft);
        assert_eq!(store.retry(LOCAL, &key, false).unwrap().unwrap(), original);
        files.push(("b".into(), "new-b".into()));
        let restored = store
            .restore_failed_fork(&key, replay.id(), &files)
            .unwrap();
        assert_eq!(restored.text, draft.text);
        assert_eq!(restored.attachment_ids, ["new-a", "new-b"]);
        assert!(store.pending(LOCAL, &key).unwrap().is_empty());
        assert!(
            store
                .restore_failed_fork(&key, replay.id(), &files)
                .is_err()
        );
        assert_eq!(store.load(LOCAL, &key).unwrap(), restored);
    }
}
