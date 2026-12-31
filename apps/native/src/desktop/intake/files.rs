//! Resolve draft metadata and read only paths explicitly selected by the user.
use super::*;
impl Desktop {
    pub(in crate::desktop) fn restore_draft_files(&self, key: TabId, cx: &mut Cx) {
        let Some(tab) = self
            .tab(key, cx)
            .filter(|tab| !tab.draft.attachment_ids.is_empty())
        else {
            return;
        };
        let session = tab.session.clone();
        let files = tab.draft.attachment_ids.clone();
        let engine = self.host.workspace.clone();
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
                let Some(view) = this
                    .tabs
                    .get(&key)
                    .filter(|v| v.read(cx).session == session)
                else {
                    return;
                };
                view.update(cx, |tab, _| {
                    names.retain(|id, _| tab.draft.attachment_ids.contains(id));
                    // An accepted delivery can already own the missing handle.
                    // Reattaching it before checking could repeat paid work.
                    let unavailable = if tab.uncertain {
                        "Attachment unavailable · check delivery"
                    } else {
                        "Unavailable attachment · remove and reattach"
                    };
                    tab.draft_files.extend(names.into_iter().map(|(id, name)| {
                        (
                            id,
                            name.unwrap_or_else(|| {
                                edits::DraftFile::unavailable(unavailable.to_owned())
                            }),
                        )
                    }));
                });

                cx.notify();
            });
        })
        .detach();
    }

    fn removable_file<'a>(&self, key: TabId, file: &str, cx: &'a App) -> Option<&'a Conversation> {
        if self.closing()
            || self.state(cx).covered()
            || self.pages.is_expanded()
            || self.attachment_open(cx)
            || self.state(cx).popover.is_some()
            || !self.visible_conversation(key, cx)
            || self.tab(key, cx).is_some_and(|t| t.is_side(cx))
        {
            return None;
        }
        self.tab(key, cx).filter(|tab| {
            tab.sending.is_none()
                && !tab.intake.busy()
                && tab.archive.is_none()
                && tab.draft.attachment_ids.iter().any(|id| id == file)
        })
    }

    pub(in crate::desktop) fn detach_file(
        &mut self,
        key: TabId,
        file: &str,
        w: &mut Window,
        cx: &mut Cx,
    ) {
        let Some(tab) = self.removable_file(key, file, cx) else {
            return;
        };
        if !tab.uncertain {
            self.remove_chip(key, file, cx);
            return;
        }
        let target = tab.editor.clone();
        let draft = tab.draft.clone();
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
                if this.removable_file(key, &file, cx).is_some_and(|tab| {
                    tab.uncertain && tab.editor.same_editor(&target) && tab.draft == draft
                }) {
                    this.remove_chip(key, &file, cx);
                }
            });
        })
        .detach();
    }

    fn remove_chip(&mut self, key: TabId, file: &str, cx: &mut Cx) {
        if self.tab(key, cx).is_some_and(|tab| tab.saving.pending()) && !self.persist(key, cx) {
            cx.notify();
            return;
        }
        let Some(view) = self.tabs.get(&key) else {
            return;
        };
        view.update(cx, |tab, cx| {
            let Some(index) = tab.draft.attachment_ids.iter().position(|id| id == file) else {
                return;
            };
            match self
                .composers
                .remove_local_chip(&tab.editor, &tab.draft, index)
            {
                Ok(draft) => {
                    tab.draft = draft;
                    tab.draft_files.remove(file);
                }
                Err(error) => self
                    .notices
                    .show(format!("Could not save draft changes. {error}"), cx),
            }
        });

        cx.notify();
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
