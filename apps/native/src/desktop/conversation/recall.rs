//! Up needs an empty draft. Edit stopped message keeps the current Skills
//! and review comments. Neither action restores sent Skills or sends work.
use super::*;
pub(super) use bytebite_code_native_client::workspace_access::retry::Recall;
use sent::Prepared;
use stopped::review_comments;

pub(super) struct Copying {
    generation: u64,
    source: Arc<HistoryItem>,
    _job: sent::CopyJob,
}

impl Conversation {
    pub(in crate::desktop) fn recalling(&self) -> bool {
        self.conversation.recall.is_some()
    }

    pub(in crate::desktop) fn cancel_recall(&mut self) {
        self.conversation.recall = None;
    }
}

impl Desktop {
    pub(super) fn recall_candidate<'a>(
        &self,
        key: TabId,
        via: Recall,
        cx: &'a Cx,
    ) -> Option<&'a HistoryItem> {
        let tab = self.tab(key, cx)?;
        let row = self.summary(key, cx)?;
        let control = &tab.history.as_ref()?.control;
        if !self.submissions.read(cx).online
            || self.closing()
            || !via.accepts(row)
            || self.tab(key, cx).is_some_and(|t| t.is_side(cx))
            || self.tab(key, cx).is_none_or(|t| t.composer_read_only(cx))
            || self.state(cx).checkout
            || tab.archive.is_some()
            || tab.opening.is_some()
            || tab.pending_branch.is_some()
            || tab.sending.is_some()
            || tab.uncertain
            || tab.intake.busy()
            || tab.conversation.queue.busy()
            || tab.input.read(cx).is_composing()
            || tab.input.read(cx).text().len() != 0
            || !tab.draft.text.is_empty()
            || !tab.draft.attachment_ids.is_empty()
            || (via == Recall::Up
                && (!tab.draft.skills.is_empty() || !tab.draft.comments.is_empty()))
            || tab.session.as_ref() != Some(&row.id)
            || !branches::matches_control(control, row, &self.model.read(cx).snapshot.epoch, None)
        {
            return None;
        }
        sent::original(control).filter(|item| {
            !tab.conversation.retry.blocks_recall(&item.turn_id)
                && (!item.text.preview.is_empty()
                    || item.attachments.as_ref().is_some_and(|v| !v.is_empty()))
                && !review_comments(&item.text.preview)
        })
    }

    fn recall_source<'a>(
        &self,
        key: TabId,
        via: Recall,
        w: &mut Window,
        cx: &'a mut Cx,
    ) -> Option<&'a HistoryItem> {
        if !self.active_conversation(key, cx)
            || self.pages.is_expanded()
            || self.pages_covered(w, cx)
            || !self.tab(key, cx)?.input.focus_handle(cx).is_focused(w)
        {
            return None;
        }
        self.recall_candidate(key, via, cx)
    }

    pub(in crate::desktop) fn recall_message(
        &mut self,
        key: TabId,
        w: &mut Window,
        cx: &mut Cx,
    ) -> bool {
        self.recall_from(key, Recall::Up, w, cx)
    }

    pub(super) fn recall_from(
        &mut self,
        key: TabId,
        via: Recall,
        w: &mut Window,
        cx: &mut Cx,
    ) -> bool {
        let Some(item) = self.recall_source(key, via, w, cx).cloned() else {
            return false;
        };
        let tab = self.tabs[&key].read(cx);
        let generation = tab.generation;
        if tab
            .conversation
            .recall
            .as_ref()
            .is_some_and(|r| r.generation == generation && r.source.as_ref() == &item)
        {
            return true;
        }
        let source = Arc::new(item.clone());
        self.tabs[&key].as_mut(cx).cancel_recall();
        self.edit_in_place(key, cx);
        let item = source.clone();
        let epoch = self.model.read(cx).snapshot.epoch.clone();
        let engine = self.host.workspace.clone();
        if item.text.complete && item.attachments.as_ref().is_none_or(Vec::is_empty) {
            self.install_recall(key, via.prepare(engine, &epoch, &item, || false), w, cx);
            return true;
        }
        let read_epoch = epoch.clone();
        let read = source.clone();
        let job = sent::CopyJob::start(
            w,
            cx,
            move |cancelled| via.prepare(engine, &read_epoch, &read, cancelled),
            move |this, result, w, cx| {
                let Some(view) = this.tabs.get(&key) else {
                    return;
                };
                view.update(cx, |tab, _| {
                    tab.cancel_recall();
                });
                cx.notify();
                let tab = view.read(cx);

                if tab.generation == generation
                    && this.model.read(cx).snapshot.epoch == epoch
                    && this.recall_source(key, via, w, cx) == Some(item.as_ref())
                {
                    this.install_recall(key, result, w, cx);
                } else if this.active_conversation(key, cx)
                    && this.tabs[&key].read(cx).draft == Draft::default()
                {
                    this.notices.show(
                        "The session changed. Review the latest message before trying again."
                            .into(),
                        cx,
                    );
                }
            },
        );
        self.tabs[&key].as_mut(cx).conversation.recall = Some(Copying {
            generation,
            source,
            _job: job,
        });
        cx.notify();
        true
    }

    fn install_recall(
        &mut self,
        key: TabId,
        result: Result<Prepared, String>,
        w: &mut Window,
        cx: &mut Cx,
    ) {
        cx.notify();
        let mut copies = match result {
            Ok(copies) => copies,
            Err(error) => {
                self.notices.show(error, cx);
                return;
            }
        };
        if review_comments(&copies.text) {
            self.notices.show(
                "A message with review comments cannot be edited again.".into(),
                cx,
            );
            return;
        }
        self.tabs[&key].update(cx, |tab, cx| {
            let draft = Draft {
                text: std::mem::take(&mut copies.text),
                attachment_ids: copies
                    .files
                    .metadata()
                    .iter()
                    .map(|f| f.id.clone())
                    .collect(),
                // Only local chips survive. Never import the sent Skill selection.
                skills: tab.draft.skills.clone(),
                comments: tab.draft.comments.clone(),
            };
            // Transfer every handle together, only after the draft is durable.
            if let Err(error) = self.composers.edit(&tab.editor, &draft) {
                self.notices
                    .show(format!("Draft could not be saved. {error}"), cx);
                return;
            }
            tab.draft_files.extend(
                copies
                    .files
                    .adopt()
                    .into_iter()
                    .map(edits::DraftFile::prepared),
            );
            tab.saving = Default::default();
            tab.draft = draft;
            let visible = navigation::editor_text(&tab.draft.text);
            let end = visible.len();
            tab.input.update(cx, |editor, cx| {
                editor.set_value(visible, w, cx);
                editor.set_selected_range(end..end, cx);
            });
        });
    }
}
