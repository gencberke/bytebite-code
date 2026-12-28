//! The first fork receipt only admits a turn. Keep the durable command and
//! the draft until the provider confirms a distinct conversation, or the
//! exact opening turn ends without binding. No event replays the message.
use super::*;
use bytebite_code_contracts::{MessageAttachment, SessionControl, SessionFork};
use bytebite_code_engine::Engine;

const UNKNOWN: &str = "Could not confirm the fork. Retry the original message to check delivery.";
const RESTORE: &str = "The fork did not connect. Retry the original message to recover its files.";

pub(super) struct Wait {
    token: String,
    wake: Sender<()>,
}

#[derive(Clone)]
struct Opening {
    session: String,
    turn: String,
    epoch: String,
    lineage: Box<SessionFork>,
    files: Vec<String>,
}

impl Opening {
    fn matches(&self, row: &SessionSummary, epoch: &str) -> bool {
        row.id == self.session && row.fork.as_ref() == Some(&self.lineage) && self.epoch == epoch
    }

    fn read(&self, control: SessionControl) -> Result<Progress, String> {
        if control.session_id != self.session || !self.matches(&control.summary, &control.epoch) {
            return Err(UNKNOWN.into());
        }
        if let Some(reference) = control.summary.provider_conversation_reference {
            if reference.is_empty() || reference == self.lineage.source_reference {
                return Err(UNKNOWN.into());
            }
            return Ok(Progress::Bound);
        }
        let turn = control
            .latest_turn
            .filter(|t| t.session_id == self.session && t.id == self.turn)
            .ok_or(UNKNOWN)?;
        if turn.status.is_active() {
            return Ok(Progress::Waiting);
        }
        let message = turn
            .user_message
            .filter(|m| {
                m.session_id == self.session
                    && m.turn_id == self.turn
                    && m.kind == ItemKind::UserMessage
                    && !m.id.is_empty()
            })
            .ok_or(UNKNOWN)?;
        Ok(Progress::Failed(message.id))
    }
}

enum Progress {
    Waiting,
    Bound,
    Failed(String),
}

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
    engine: Engine,
    session: String,
    files: Vec<(String, MessageAttachment)>,
}

impl Copies {
    fn prepare(
        engine: Engine,
        session: String,
        item: &str,
        files: Vec<String>,
    ) -> Result<Self, String> {
        let mut copies = Self {
            engine,
            session,
            files: Vec::new(),
        };
        for source in files {
            let file = copies
                .engine
                .prepare_saved_attachment(&copies.session, item, &source)
                .map_err(|_| RESTORE)?;
            copies.files.push((source, file));
        }
        Ok(copies)
    }

    fn transfer(&mut self, tab: &mut Tab, draft: Draft) {
        self.files.retain(|(old, file)| {
            tab.file_names.remove(old);
            if draft.attachment_ids.contains(&file.id) {
                tab.file_names.insert(file.id.clone(), file.name.clone());
                false
            } else {
                true
            }
        });
        tab.draft = draft;
    }
}

impl Drop for Copies {
    fn drop(&mut self) {
        if self.files.is_empty() {
            return;
        }
        let engine = self.engine.clone();
        let session = self.session.clone();
        let files = std::mem::take(&mut self.files);
        let cleanup = move || {
            for (_, file) in files {
                let _ = engine.remove_draft_attachment(Some(&session), &file.id);
            }
        };
        if let Ok(runtime) = tokio::runtime::Handle::try_current() {
            runtime.spawn_blocking(cleanup);
        } else {
            cleanup();
        }
    }
}

async fn confirm(
    engine: Engine,
    opening: Opening,
    wake: Receiver<()>,
) -> Result<Option<Copies>, String> {
    // Notifications only invalidate a read. Only a fresh, scoped control may
    // decide failure, even if a newer snapshot lists another settled turn.
    let deadline = tokio::time::Instant::now() + Duration::from_secs(60);
    let item = loop {
        let reader = engine.clone();
        let session = opening.session.clone();
        let read = tokio::task::spawn_blocking(move || reader.read_session_control(&session));
        let control = tokio::time::timeout_at(deadline, read)
            .await
            .map_err(|_| UNKNOWN)?
            .map_err(|_| UNKNOWN)?
            .map_err(|_| UNKNOWN)?;
        match opening.read(control)? {
            Progress::Bound => return Ok(None),
            Progress::Failed(item) => break item,
            Progress::Waiting => {
                tokio::time::timeout_at(deadline, wake.recv())
                    .await
                    .map_err(|_| UNKNOWN)?
                    .map_err(|_| UNKNOWN)?;
            }
        }
    };
    let copy = tokio::task::spawn_blocking(move || {
        Copies::prepare(engine, opening.session, &item, opening.files).map(Some)
    });
    tokio::time::timeout(Duration::from_secs(60), copy)
        .await
        .map_err(|_| RESTORE)?
        .map_err(|_| RESTORE)?
}

impl Desktop {
    pub(super) fn sync_fork_reads(&mut self) {
        self.branches.inherited.retain(|key, view| {
            self.tabs
                .get(key)
                .and_then(|tab| tab.session.as_deref())
                .and_then(|id| self.model.session(id))
                .is_some_and(|row| {
                    view.matches(row, &self.model.snapshot.epoch) && view.visible(&self.model)
                })
        });
        self.branches.waits.retain(|key, wait| {
            let Some(tab) = self
                .tabs
                .get(key)
                .filter(|tab| tab.sending.as_ref() == Some(&wait.token))
            else {
                return false;
            };
            let session = tab.session.as_deref().and_then(|id| self.model.session(id));
            if session.is_none_or(|s| {
                !s.latest_turn_status.is_active() || s.provider_conversation_reference.is_some()
            }) || self
                .model
                .snapshot
                .storage
                .as_ref()
                .is_some_and(|s| s.error.is_some())
            {
                let _ = wait.wake.try_send(());
            }
            true
        });
    }

    pub(in crate::desktop) fn wait_for_fork(
        &mut self,
        key: TabId,
        token: &str,
        result: &Result<CommandReceipt, String>,
        window: &mut Window,
        cx: &mut Cx,
    ) -> bool {
        if self.branches.waits.contains_key(&key) {
            return true;
        }
        let Ok(receipt) = result else { return false };
        if !receipt.accepted || receipt.command_id != token {
            return false;
        }
        let Some(session) = self.tabs[&key].session.clone() else {
            return false;
        };
        let Some(row) = self.model.session(&session) else {
            self.finish_delivery(key, token, Err(UNKNOWN.into()), false, window, cx);
            return true;
        };
        let Some(lineage) = row.fork.clone() else {
            return false;
        };
        if row.provider_conversation_reference.is_some() {
            return false;
        }
        let target = self.tabs[&key].key();
        let opening = (|| -> Result<Opening, String> {
            if receipt.session_id.as_ref() != Some(&session) {
                return Err(UNKNOWN.into());
            }
            let turn = receipt
                .turn_id
                .clone()
                .filter(|id| !id.is_empty())
                .ok_or(UNKNOWN)?;
            let command = self
                .store
                .pending(LOCAL, &target)?
                .into_iter()
                .find(|op| op.id() == token)
                .ok_or(UNKNOWN)?;
            let files = submitted(&command, &session)?;
            Ok(Opening {
                session,
                turn,
                epoch: self.model.snapshot.epoch.clone(),
                lineage,
                files,
            })
        })();
        let opening = match opening {
            Ok(opening) => opening,
            Err(error) => {
                self.finish_delivery(key, token, Err(error), false, window, cx);
                return true;
            }
        };
        let (wake, events) = async_channel::bounded(1);
        let token = token.to_owned();
        self.branches.waits.insert(
            key,
            Wait {
                token: token.clone(),
                wake,
            },
        );
        let receipt = receipt.clone();
        let job = tokio::spawn(confirm(self.host.engine.clone(), opening.clone(), events));
        cx.spawn_in(window, async move |this, cx| {
            let result = job.await.unwrap_or_else(|_| Err(UNKNOWN.into()));
            let _ = this.update_in(cx, |this, window, cx| {
                if this
                    .branches
                    .waits
                    .get(&key)
                    .is_none_or(|wait| wait.token != token)
                {
                    return;
                }
                this.branches.waits.remove(&key);
                if this.tabs.get(&key).is_none_or(|tab| {
                    tab.sending.as_ref() != Some(&token)
                        || tab.session.as_ref() != Some(&opening.session)
                }) {
                    return;
                }
                let outcome = if !this.online
                    || this
                        .model
                        .snapshot
                        .storage
                        .as_ref()
                        .is_some_and(|s| s.error.is_some())
                    || this
                        .summary(key)
                        .is_none_or(|s| !opening.matches(s, &this.model.snapshot.epoch))
                {
                    Err(UNKNOWN.into())
                } else {
                    result
                };
                let resolved = match outcome {
                    Ok(None) => Ok(receipt),
                    Ok(Some(mut copies)) => {
                        match this.recover_opening(key, &token, &mut copies, cx) {
                            Ok(()) => return,
                            Err(error) => Err(error),
                        }
                    }
                    Err(error) => Err(error),
                };
                this.finish_delivery(key, &token, resolved, false, window, cx);
            });
        })
        .detach();
        cx.notify();
        true
    }

    fn recover_opening(
        &mut self,
        key: TabId,
        token: &str,
        copies: &mut Copies,
        cx: &mut Cx,
    ) -> Result<(), String> {
        if !self.persist(key) {
            return Err(RESTORE.into());
        }
        let target = self.tabs[&key].key();
        let replacements: Vec<_> = copies
            .files
            .iter()
            .map(|(old, new)| (old.clone(), new.id.clone()))
            .collect();
        let draft = self
            .store
            .restore_failed_fork(&target, token, &replacements)?;
        // No fallible operation between commit and transferring ownership.
        let tab = self.tabs.get_mut(&key).unwrap();
        copies.transfer(tab, draft);
        tab.sending = None;
        let uncertain = self
            .store
            .pending(LOCAL, &target)
            .map_or(true, |ops| !ops.is_empty());
        tab.set_uncertain(uncertain, &self.store);
        tab.fault = Some("The fork did not connect. Review the draft before sending again.".into());
        cx.notify();
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::{AttachedMessageTarget, Command, Draft, DraftStore, LOCAL, drafts, submitted};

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
