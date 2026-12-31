//! The first fork receipt only admits a turn. Keep the durable command and
//! the draft until the provider confirms a distinct conversation, or the
//! exact opening turn ends without binding. No event replays the message.
use super::*;
use bytebite_code_native_client::delivery::fork::{Confirmation, RESTORE, Restoration, UNKNOWN};
use conversation::{Event, ViewCx};

pub(in crate::desktop) struct Wait {
    token: String,
    wake: Sender<()>,
}

impl Desktop {
    pub(super) fn sync_fork_reads(&mut self, cx: &mut App) {
        for entity in self.tabs.values() {
            let tab = entity.read(cx);
            if let Some(view) = &tab.conversation.inherited
                && !tab.summary(cx).is_some_and(|row| {
                    view.matches(row, &self.model.read(cx).snapshot.epoch)
                        && view.visible(self.model.read(cx))
                })
            {
                entity.as_mut(cx).conversation.inherited = None;
            }
        }
        for view in self.tabs.values() {
            view.update(cx, |tab, cx| tab.wake_fork_wait(cx));
        }
    }
}

impl Conversation {
    fn wake_fork_wait(&mut self, cx: &App) {
        let Some(wait) = &self.fork_wait else {
            return;
        };
        if self.sending.as_ref() != Some(&wait.token) {
            self.fork_wait = None;
            return;
        }
        if self.summary(cx).is_none_or(|s| {
            !s.latest_turn_status.is_active() || s.provider_conversation_reference.is_some()
        }) || self.services.model.read(cx).storage_unavailable()
        {
            let _ = wait.wake.try_send(());
        }
    }

    pub(in crate::desktop) fn wait_for_fork(
        &mut self,
        token: &str,
        proof: CommandOutcome,
        window: &mut Window,
        cx: &mut ViewCx,
    ) -> Result<(), String> {
        if self.fork_wait.is_some() {
            return Ok(());
        }
        let editor = self.editor.clone();
        let binding = self.composers.bind_fork(&editor, proof)?;
        let opening = binding.opening().clone();
        let (wake, events) = async_channel::bounded(1);
        let token = token.to_owned();
        self.fork_wait = Some(Wait {
            token: token.clone(),
            wake,
        });
        let job = tokio::spawn(binding.wait(events));
        cx.spawn_in(window, async move |this, cx| {
            let result = job.await.unwrap_or_else(|_| Err(UNKNOWN.into()));
            let _ = this.update(cx, |this, cx| {
                if this
                    .fork_wait
                    .as_ref()
                    .is_none_or(|wait| wait.token != token)
                {
                    return;
                }
                this.fork_wait = None;
                if this.sending.as_ref() != Some(&token) || !this.editor.same_editor(&editor) {
                    return;
                }
                let model = this.services.model.read(cx);
                let known = this.services.submissions.read(cx).online
                    && !model.storage_unavailable()
                    && this
                        .summary(cx)
                        .is_some_and(|s| opening.matches(s, &model.snapshot.epoch));
                let resolved = match result {
                    _ if !known => Err(UNKNOWN.into()),
                    Ok(Confirmation::Bound(proof)) => Ok(proof),
                    Ok(Confirmation::Failed(failed)) => match this.recover_opening(failed, cx) {
                        Ok(()) => return,
                        Err(error) => Err(error),
                    },
                    Err(error) => Err(error),
                };
                this.proof = Some(resolved);
                cx.emit(Event::ForkBound);
            });
        })
        .detach();
        self.changed(cx);
        Ok(())
    }

    fn recover_opening(&mut self, failed: Restoration, cx: &mut ViewCx) -> Result<(), String> {
        if !self.persist(cx) {
            return Err(RESTORE.into());
        }
        let restored = self.composers.recover_fork(&self.editor, failed)?;
        for old in restored.originals {
            self.draft_files.remove(&old);
        }
        self.draft_files
            .extend(restored.files.into_iter().map(edits::DraftFile::prepared));
        self.draft = restored.draft;
        self.sending = None;
        self.set_uncertain(restored.uncertain);
        self.fail(
            "This message did not connect to the fork. Review the draft before sending again.",
            cx,
        );
        Ok(())
    }
}
