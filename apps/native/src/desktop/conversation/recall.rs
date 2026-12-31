//! Up needs an empty draft. Edit stopped message keeps the current Skills
//! and review comments. Neither action restores sent Skills or sends work.
use super::*;
pub(in crate::desktop) use bytebite_code_native_client::workspace_access::retry::Recall;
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

impl Conversation {
    pub(super) fn recall_candidate(&self, via: Recall, cx: &App) -> Option<&HistoryItem> {
        let row = self.summary(cx)?;
        let control = &self.history.as_ref()?.control;
        let input = self.input.read(cx);
        if !self.services.submissions.read(cx).online
            || self.closing(cx)
            || !via.accepts(row)
            || self.is_side(cx)
            || self.composer_read_only(cx)
            || self.state(cx).checkout
            || self.archive.is_some()
            || self.opening.is_some()
            || self.pending_branch.is_some()
            || self.sending.is_some()
            || self.uncertain
            || self.intake.busy()
            || self.conversation.queue.busy()
            || input.is_composing()
            || input.text().len() != 0
            || !self.draft.text.is_empty()
            || !self.draft.attachment_ids.is_empty()
            || (via == Recall::Up
                && (!self.draft.skills.is_empty() || !self.draft.comments.is_empty()))
            || self.session.as_ref() != Some(&row.id)
            || !branches::matches_control(
                control,
                row,
                &self.services.model.read(cx).snapshot.epoch,
                None,
            )
        {
            return None;
        }
        sent::original(control).filter(|item| {
            !self.conversation.retry.blocks_recall(&item.turn_id)
                && (!item.text.preview.is_empty()
                    || item.attachments.as_ref().is_some_and(|v| !v.is_empty()))
                && !review_comments(&item.text.preview)
        })
    }

    fn recall_source(&self, via: Recall, w: &mut Window, cx: &mut App) -> Option<&HistoryItem> {
        if !self.active_conversation(cx)
            || self.pages.read(cx).is_expanded()
            || self.page_covered(w, cx)
            || !self.input.focus_handle(cx).is_focused(w)
        {
            return None;
        }
        self.recall_candidate(via, cx)
    }

    pub(in crate::desktop) fn recall(
        &mut self,
        via: Recall,
        w: &mut Window,
        cx: &mut ViewCx,
    ) -> bool {
        let Some(item) = self.recall_source(via, w, cx).cloned() else {
            return false;
        };
        let generation = self.generation;
        if self
            .conversation
            .recall
            .as_ref()
            .is_some_and(|r| r.generation == generation && r.source.as_ref() == &item)
        {
            return true;
        }
        let source = Arc::new(item);
        self.cancel_recall();
        cx.emit(Event::Edited);
        let item = source.clone();
        let epoch = self.services.model.read(cx).snapshot.epoch.clone();
        let engine = self.workspace.clone();
        if item.text.complete && item.attachments.as_ref().is_none_or(Vec::is_empty) {
            self.install_recall(via.prepare(engine, &epoch, &item, || false), w, cx);
            return true;
        }
        let read_epoch = epoch.clone();
        let read = source.clone();
        let job = sent::CopyJob::start(
            w,
            cx,
            move |cancelled| via.prepare(engine, &read_epoch, &read, cancelled),
            move |this: &mut Self, result, w, cx| {
                this.cancel_recall();
                this.changed(cx);
                if this.generation == generation
                    && this.services.model.read(cx).snapshot.epoch == epoch
                    && this.recall_source(via, w, cx) == Some(item.as_ref())
                {
                    this.install_recall(result, w, cx);
                } else if this.active_conversation(cx) && this.draft == Draft::default() {
                    this.services.notices.show(
                        "The session changed. Review the latest message before trying again."
                            .into(),
                        cx,
                    );
                }
            },
        );
        self.conversation.recall = Some(Copying {
            generation,
            source,
            _job: job,
        });
        self.changed(cx);
        true
    }

    fn install_recall(
        &mut self,
        result: Result<Prepared, String>,
        w: &mut Window,
        cx: &mut ViewCx,
    ) {
        self.changed(cx);
        let mut copies = match result {
            Ok(copies) => copies,
            Err(error) => {
                self.services.notices.show(error, cx);
                return;
            }
        };
        if review_comments(&copies.text) {
            self.services.notices.show(
                "A message with review comments cannot be edited again.".into(),
                cx,
            );
            return;
        }
        let draft = Draft {
            text: std::mem::take(&mut copies.text),
            attachment_ids: copies
                .files
                .metadata()
                .iter()
                .map(|f| f.id.clone())
                .collect(),
            // Only local chips survive. Never import the sent Skill selection.
            skills: self.draft.skills.clone(),
            comments: self.draft.comments.clone(),
        };
        // Transfer every handle together, only after the draft is durable.
        if let Err(error) = self.composers.edit(&self.editor, &draft) {
            self.services
                .notices
                .show(format!("Draft could not be saved. {error}"), cx);
            return;
        }
        self.draft_files.extend(
            copies
                .files
                .adopt()
                .into_iter()
                .map(edits::DraftFile::prepared),
        );
        self.saving = Default::default();
        self.set_draft(draft, w, cx);
    }

    /// Show another draft with the cursor at its end.
    pub(super) fn set_draft(&mut self, draft: Draft, w: &mut Window, cx: &mut ViewCx) {
        self.draft = draft;
        let visible = navigation::editor_text(&self.draft.text);
        let end = visible.len();
        self.input.update(cx, |input, cx| {
            input.set_value(visible, w, cx);
            input.set_selected_range(end..end, cx);
        });
    }
}
