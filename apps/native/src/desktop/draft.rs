//! One conversation owns its draft: the visible text, the saved record behind
//! it and the files it names. The window only hears that something changed.
use super::conversation::{Event, ViewCx};
use super::navigation::{edited_text, editor_text};
use super::*;

pub(super) const SAVE_FAILURE: &str = "Could not save draft changes. ";

/// A completed debounce timer does not imply a successful write.
#[derive(Default)]
pub(super) enum DraftSave {
    #[default]
    Saved,
    Scheduled {
        _timer: Task<()>,
    },
    Failed,
}

impl DraftSave {
    pub(super) fn pending(&self) -> bool {
        !matches!(self, Self::Saved)
    }
}

impl Conversation {
    /// The window repaints its frame and every visible conversation.
    pub(super) fn changed(&self, cx: &mut ViewCx) {
        cx.emit(Event::Changed);
    }

    pub(super) fn fail(&mut self, message: impl Into<String>, cx: &mut ViewCx) {
        self.fault = Some(message.into());
        self.changed(cx);
    }

    pub(super) fn input_event(
        &mut self,
        input: &Entity<TextareaState>,
        event: &InputEvent,
        window: &mut Window,
        cx: &mut ViewCx,
    ) {
        if self.archive.is_some() || !self.editor.loaded() {
            return;
        }
        if matches!(event, InputEvent::Blur | InputEvent::Change) && self.recalling() {
            self.cancel_recall();
            self.changed(cx);
        }
        match event {
            InputEvent::Change => {
                let value = input.read(cx).text().to_string();
                if editor_text(&self.draft.text) == value {
                    return;
                }
                self.draft.text = edited_text(&self.draft.text, value.clone());
                let visible = editor_text(&self.draft.text);
                if visible != value {
                    input.update(cx, |editor, cx| editor.set_value(visible, window, cx));
                }
                if !self.is_side(cx) {
                    self.schedule_save(cx);
                }
                cx.emit(Event::Typed);
            }
            InputEvent::PressEnter {
                secondary,
                shift: false,
            } => cx.emit(Event::Enter(*secondary && !self.is_side(cx))),
            InputEvent::Blur => cx.emit(Event::Blurred),
            InputEvent::Focus => cx.emit(Event::Focused),
            _ => {}
        }
    }

    fn schedule_save(&mut self, cx: &mut ViewCx) {
        let timer = cx.spawn(async move |this, cx| {
            cx.background_executor()
                .timer(Duration::from_millis(110))
                .await;
            let _ = this.update(cx, |this, cx| {
                let warned = this.save_warned(cx);
                if !this.persist(cx) || warned {
                    this.changed(cx);
                }
                if this.session.is_none()
                    && this.draft == Draft::default()
                    && !this.saving.pending()
                {
                    cx.emit(Event::Emptied);
                }
            });
        });
        self.saving = DraftSave::Scheduled { _timer: timer };
    }

    fn save_warned(&self, cx: &App) -> bool {
        let notice = &self.services.notices.read(cx).text;
        notice.as_ref().is_some_and(|s| s.starts_with(SAVE_FAILURE))
    }

    pub(super) fn persist(&mut self, cx: &mut ViewCx) -> bool {
        if self.is_side(cx) || self.archive.is_some() {
            return true;
        }
        // A controls-only tab has no edit to flush. In particular a late
        // first receipt must merge against the stored destination, not this
        // placeholder. The client also rejects writes through this handle.
        if !self.editor.loaded() {
            return !self.saving.pending() && self.draft == Draft::default();
        }
        if let Err(error) = self.composers.edit(&self.editor, &self.draft) {
            self.saving = DraftSave::Failed;
            self.services
                .notices
                .show(format!("{SAVE_FAILURE}{error}"), cx);
            return false;
        }
        self.saving = DraftSave::Saved;
        if self.save_warned(cx) {
            cx.emit(Event::Settled);
        }
        true
    }

    pub(super) fn reopen_draft(&mut self, window: &mut Window, cx: &mut ViewCx) {
        if self.editor.loaded() || self.archive.is_some() {
            return;
        }
        let model = self.services.model.read(cx);
        let state = match self.composers.open_editor(self.session.as_deref(), model) {
            Ok(state) => state,
            Err(error) => {
                self.services
                    .notices
                    .show(format!("Could not open the saved draft. {error}"), cx);
                return;
            }
        };
        self.editor = state.editor;
        self.draft = state.draft;
        self.set_uncertain(state.uncertain);
        let text = editor_text(&self.draft.text);
        self.input
            .update(cx, |input, cx| input.set_value(text, window, cx));
        self.restore_draft_files(cx);
        self.changed(cx);
    }

    /// Resolve the names of saved attachments without opening their files.
    pub(super) fn restore_draft_files(&self, cx: &mut ViewCx) {
        if self.draft.attachment_ids.is_empty() {
            return;
        }
        let session = self.session.clone();
        let files = self.draft.attachment_ids.clone();
        let engine = self.workspace.clone();
        let job = tokio::task::spawn_blocking(move || {
            let mut names = HashMap::new();
            for id in files {
                let label = engine
                    .draft_attachment_metadata(session.as_deref(), &id)
                    .ok()
                    .map(|meta| edits::DraftFile::prepared(meta).1);
                names.insert(id, label);
            }
            (session, names)
        });
        cx.spawn(async move |this, cx| {
            let Ok((session, mut names)) = job.await else {
                return;
            };
            let _ = this.update(cx, |this, cx| {
                if this.session != session {
                    return;
                }
                names.retain(|id, _| this.draft.attachment_ids.contains(id));
                // An accepted delivery can already own the missing handle.
                // Reattaching it before checking could repeat paid work.
                let unavailable = if this.uncertain {
                    "Attachment unavailable · check delivery"
                } else {
                    "Unavailable attachment · remove and reattach"
                };
                this.draft_files.extend(names.into_iter().map(|(id, name)| {
                    let file = name
                        .unwrap_or_else(|| edits::DraftFile::unavailable(unavailable.to_owned()));
                    (id, file)
                }));
                this.changed(cx);
            });
        })
        .detach();
    }
}

impl Desktop {
    pub(super) fn flush_drafts(&mut self, cx: &mut App) -> bool {
        let mut saved = true;
        for key in self.state(cx).layout.keys() {
            // Try every modified tab even if another write failed.
            if let Some(view) = self.tabs.get(&key)
                && view.read(cx).saving.pending()
            {
                saved &= view.update(cx, |tab, cx| tab.persist(cx));
            }
        }
        saved
    }

    // One notice can cover several tabs. It clears when the last one settles.
    pub(super) fn settle_draft_notices(&mut self, cx: &mut App) {
        let Some(text) = &self.notices.read(cx).text else {
            return;
        };
        let mut tabs = self.tabs.values().map(|view| view.read(cx));
        let open = if text.starts_with(SAVE_FAILURE) {
            tabs.any(|tab| tab.saving.pending())
        } else if text == intake::QUIT_NOTICE {
            tabs.any(|tab| tab.intake.busy())
        } else {
            return;
        };
        if !open {
            self.notices.clear(cx);
        }
    }
}
