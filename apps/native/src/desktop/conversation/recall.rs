//! Up needs an empty draft. Edit stopped message keeps the current Skills
//! and review comments. Neither action restores sent Skills or sends work.
use super::*;
use crate::history::MessageCopy;
use sent::Prepared;
use stopped::review_comments;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Recall {
    Up,
    Stopped,
}

impl Recall {
    fn accepts(self, row: &SessionSummary) -> bool {
        self == Self::Up
            || (row.latest_turn_status == TurnStatus::Interrupted
                && row.queue.entries.is_empty()
                && !row.queue.paused)
    }
}

pub(super) struct Copying {
    generation: u64,
    source: Arc<HistoryItem>,
    _job: sent::CopyJob,
}

impl Tab {
    pub(in crate::desktop) fn recalling(&self) -> bool {
        self.conversation.recall.is_some()
    }

    pub(in crate::desktop) fn cancel_recall(&mut self) {
        self.conversation.recall = None;
    }
}

impl Desktop {
    pub(super) fn recall_candidate(
        &self,
        key: TabId,
        via: Recall,
        cx: &Cx,
    ) -> Option<&HistoryItem> {
        let tab = self.tabs.get(&key)?;
        let row = self.summary(key)?;
        let control = &tab.history.as_ref()?.control;
        if !self.online
            || self.closing()
            || !via.accepts(row)
            || self.is_side(key)
            || self.composer_read_only(key)
            || self.checkout.is_some()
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
            || !branches::matches_control(control, row, &self.model.snapshot.epoch, None)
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

    fn recall_source(
        &self,
        key: TabId,
        via: Recall,
        w: &mut Window,
        cx: &mut Cx,
    ) -> Option<&HistoryItem> {
        if !self.active_conversation(key)
            || self.pages.is_expanded()
            || self.pages_covered(w, cx)
            || !self.tabs.get(&key)?.input.focus_handle(cx).is_focused(w)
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
        let Some(item) = self.recall_source(key, via, w, cx) else {
            return false;
        };
        let tab = &self.tabs[&key];
        let generation = tab.generation;
        if tab
            .conversation
            .recall
            .as_ref()
            .is_some_and(|r| r.generation == generation && r.source.as_ref() == item)
        {
            return true;
        }
        let source = Arc::new(item.clone());
        self.tabs.get_mut(&key).unwrap().cancel_recall();
        self.edit_in_place(key);
        let item = source.clone();
        let epoch = self.model.snapshot.epoch.clone();
        let engine = self.host.workspace.clone();
        if item.text.complete && item.attachments.as_ref().is_none_or(Vec::is_empty) {
            self.install_recall(
                key,
                Prepared::copy_message(engine, &epoch, &item, MessageCopy::Draft, || false),
                w,
                cx,
            );
            return true;
        }
        let read_epoch = epoch.clone();
        let read = source.clone();
        let job = sent::CopyJob::start(
            w,
            cx,
            move |cancelled| {
                let prepared = Prepared::copy_message(
                    engine.clone(),
                    &read_epoch,
                    &read,
                    MessageCopy::Draft,
                    cancelled,
                )?;
                if cancelled() {
                    return Err("Message copy cancelled.".into());
                }
                let current = engine
                    .read_session_activity(&read.session_id)
                    .map_err(|e| e.message)?;
                if current.epoch != read_epoch
                    || current.summary.archive.is_some()
                    || !via.accepts(&current.summary)
                    || !sent::original(&current).is_some_and(|latest| {
                        latest.id == read.id
                            && latest.turn_id == read.turn_id
                            && latest.text.text_ref == read.text.text_ref
                            && latest.attachments == read.attachments
                    })
                {
                    return Err("The latest message changed. Try again.".into());
                }
                Ok(prepared)
            },
            move |this, result, w, cx| {
                let Some(tab) = this.tabs.get_mut(&key) else {
                    return;
                };
                tab.cancel_recall();
                cx.notify();
                if tab.generation == generation
                    && this.model.snapshot.epoch == epoch
                    && this.recall_source(key, via, w, cx) == Some(item.as_ref())
                {
                    this.install_recall(key, result, w, cx);
                } else if this.active_conversation(key) && this.tabs[&key].draft == Draft::default()
                {
                    this.notice = Some(
                        "The session changed. Review the latest message before trying again."
                            .into(),
                    );
                }
            },
        );
        self.tabs.get_mut(&key).unwrap().conversation.recall = Some(Copying {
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
                self.notice = Some(error);
                return;
            }
        };
        if review_comments(&copies.text) {
            self.notice = Some("A message with review comments cannot be edited again.".into());
            return;
        }
        let tab = self.tabs.get_mut(&key).unwrap();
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
            self.notice = Some(format!("Draft could not be saved. {error}"));
            return;
        }
        tab.file_names
            .extend(copies.files.adopt().into_iter().map(|f| (f.id, f.name)));
        tab.saving = Default::default();
        tab.draft = draft;
        let visible = navigation::editor_text(&tab.draft.text);
        let end = visible.len();
        tab.input.update(cx, |editor, cx| {
            editor.set_value(visible, w, cx);
            editor.set_selected_range(end..end, cx);
        });
    }
}
