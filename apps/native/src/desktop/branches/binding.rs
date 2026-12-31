//! The first fork receipt only admits a turn. Keep the durable command and
//! the draft until the provider confirms a distinct conversation, or the
//! exact opening turn ends without binding. No event replays the message.
use super::*;
use bytebite_code_native_client::delivery::fork::{Confirmation, RESTORE, Restoration, UNKNOWN};

pub(super) struct Wait {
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

        self.branches.waits.retain(|key, wait| {
            let Some(tab) = self
                .tabs
                .get(key)
                .map(|v| v.read(cx))
                .filter(|tab| tab.sending.as_ref() == Some(&wait.token))
            else {
                return false;
            };
            let session = tab
                .session
                .as_deref()
                .and_then(|id| self.model.read(cx).session(id));
            if session.is_none_or(|s| {
                !s.latest_turn_status.is_active() || s.provider_conversation_reference.is_some()
            }) || self
                .model
                .read(cx)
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
        proof: CommandOutcome,
        window: &mut Window,
        cx: &mut Cx,
    ) {
        if self.branches.waits.contains_key(&key) {
            return;
        }
        let editor = self.tabs[&key].read(cx).editor.clone();
        let binding = match self.composers.bind_fork(&editor, proof) {
            Ok(binding) => binding,
            Err(error) => {
                self.finish_delivery(key, token, Err(error), window, cx);
                return;
            }
        };
        let opening = binding.opening().clone();
        let (wake, events) = async_channel::bounded(1);
        let token = token.to_owned();
        self.branches.waits.insert(
            key,
            Wait {
                token: token.clone(),
                wake,
            },
        );
        let job = tokio::spawn(binding.wait(events));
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
                if this.tab(key, cx).is_none_or(|tab| {
                    tab.sending.as_ref() != Some(&token) || !tab.editor.same_editor(&editor)
                }) {
                    return;
                }
                let outcome = if !this.submissions.read(cx).online
                    || this
                        .model
                        .read(cx)
                        .snapshot
                        .storage
                        .as_ref()
                        .is_some_and(|s| s.error.is_some())
                    || this
                        .summary(key, cx)
                        .is_none_or(|s| !opening.matches(s, &this.model.read(cx).snapshot.epoch))
                {
                    Err(UNKNOWN.into())
                } else {
                    result
                };
                let resolved = match outcome {
                    Ok(Confirmation::Bound(proof)) => Ok(proof),
                    Ok(Confirmation::Failed(failed)) => match this.recover_opening(key, failed, cx)
                    {
                        Ok(()) => return,
                        Err(error) => Err(error),
                    },
                    Err(error) => Err(error),
                };
                this.finish_delivery(key, &token, resolved, window, cx);
            });
        })
        .detach();
        cx.notify();
    }

    fn recover_opening(
        &mut self,
        key: TabId,
        failed: Restoration,
        cx: &mut Cx,
    ) -> Result<(), String> {
        if !self.tabs[&key].update(cx, |tab, cx| tab.persist(cx)) {
            return Err(RESTORE.into());
        }
        let tab = self.tabs[&key].read(cx);
        let restored = self.composers.recover_fork(&tab.editor, failed)?;
        self.tabs[&key].update(cx, |tab, _| {
            for old in restored.originals {
                tab.draft_files.remove(&old);
            }
            tab.draft_files
                .extend(restored.files.into_iter().map(edits::DraftFile::prepared));
            tab.draft = restored.draft;
            tab.sending = None;
            tab.set_uncertain(restored.uncertain);
            tab.fault = Some(
                "This message did not connect to the fork. Review the draft before sending again."
                    .into(),
            );
        });

        cx.notify();
        Ok(())
    }
}
