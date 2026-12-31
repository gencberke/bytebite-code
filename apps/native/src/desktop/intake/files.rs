//! Resolve draft metadata and read only paths explicitly selected by the user.
use super::*;
impl Conversation {
    fn can_remove_file(&self, file: &str, cx: &App) -> bool {
        let state = self.state(cx);
        !self.closing(cx)
            && !state.covered()
            && !self.pages.read(cx).is_expanded()
            && !state.attachment
            && state.popover.is_none()
            && self.visible_conversation(cx)
            && !self.is_side(cx)
            && self.sending.is_none()
            && !self.intake.busy()
            && self.archive.is_none()
            && self.draft.attachment_ids.iter().any(|id| id == file)
    }

    pub(in crate::desktop) fn detach_file(&mut self, file: &str, w: &mut Window, cx: &mut ViewCx) {
        if !self.can_remove_file(file, cx) {
            return;
        }
        if !self.uncertain {
            self.remove_chip(file, cx);
            return;
        }
        let target = self.editor.clone();
        let draft = self.draft.clone();
        let file = file.to_owned();
        let answer = w.prompt(
            PromptLevel::Warning,
            "Remove this attachment from the draft?",
            Some("The earlier delivery is unconfirmed. Removing the attachment won’t cancel or resend that message."),
            &[PromptButton::cancel("Keep"), PromptButton::new("Remove from draft")],
            cx,
        );
        cx.spawn_in(w, async move |this, cx| {
            if answer.await != Ok(1) {
                return;
            }
            let _ = this.update_in(cx, |this, _, cx| {
                if this.can_remove_file(&file, cx)
                    && this.uncertain
                    && this.editor.same_editor(&target)
                    && this.draft == draft
                {
                    this.remove_chip(&file, cx);
                }
            });
        })
        .detach();
    }

    fn remove_chip(&mut self, file: &str, cx: &mut ViewCx) {
        self.changed(cx);
        if self.saving.pending() && !self.persist(cx) {
            return;
        }
        let files = &self.draft.attachment_ids;
        let Some(index) = files.iter().position(|id| id == file) else {
            return;
        };
        match self
            .composers
            .remove_local_chip(&self.editor, &self.draft, index)
        {
            Ok(draft) => {
                self.draft = draft;
                self.draft_files.remove(file);
            }
            Err(error) => self
                .services
                .notices
                .show(format!("Could not save draft changes. {error}"), cx),
        }
    }
}

pub(super) fn prepare(ready: &mut PreparedFiles, path: PathBuf) -> Result<(), String> {
    let name = path
        .file_name()
        .and_then(|s| s.to_str())
        .ok_or("Invalid attachment name.")?;
    let mut options = std::fs::OpenOptions::new();
    options.read(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.custom_flags(libc::O_NONBLOCK);
    }
    let file = options
        .open(&path)
        .map_err(|_| "The selected attachment could not be opened.")?;
    ready.file(name, file)
}
