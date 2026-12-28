//! Resolve draft metadata and read only paths explicitly selected by the user.
use super::*;
impl Desktop {
    pub(in crate::desktop) fn restore_file_names(&self, key: TabId, cx: &mut Cx) {
        let Some(tab) = self
            .tabs
            .get(&key)
            .filter(|tab| !tab.draft.attachment_ids.is_empty())
        else {
            return;
        };
        let session = tab.session.clone();
        let files = tab.draft.attachment_ids.clone();
        let engine = self.host.engine.clone();
        let job = tokio::task::spawn_blocking(move || {
            let mut names = HashMap::new();
            for id in files {
                let label = engine
                    .draft_attachment_metadata(session.as_deref(), &id)
                    .map_or_else(
                        |_| "Unavailable attachment · remove and reattach".to_string(),
                        |meta| meta.name,
                    );
                names.insert(id, label);
            }
            (session, names)
        });
        cx.spawn(async move |this, cx| {
            let Ok((session, mut names)) = job.await else {
                return;
            };
            let _ = this.update(cx, |this, cx| {
                let Some(tab) = this.tabs.get_mut(&key).filter(|tab| tab.session == session) else {
                    return;
                };
                names.retain(|id, _| tab.draft.attachment_ids.contains(id));
                tab.file_names.extend(names);
                cx.notify();
            });
        })
        .detach();
    }

    fn removable_file(&self, key: TabId, file: &str) -> Option<&Tab> {
        if self.closing()
            || self.covered()
            || self.pages.is_expanded()
            || self.attachment_open()
            || self.popover.is_some()
            || !self.visible_conversation(key)
            || self.is_side(key)
        {
            return None;
        }
        self.tabs.get(&key).filter(|tab| {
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
        let Some(tab) = self.removable_file(key, file) else {
            return;
        };
        if !tab.uncertain {
            self.remove_chip(key, file, cx);
            return;
        }
        let target = tab.key();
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
                if this
                    .removable_file(key, &file)
                    .is_some_and(|tab| tab.uncertain && tab.key() == target && tab.draft == draft)
                {
                    this.remove_chip(key, &file, cx);
                }
            });
        })
        .detach();
    }

    fn remove_chip(&mut self, key: TabId, file: &str, cx: &mut Cx) {
        let Some(tab) = self.tabs.get_mut(&key) else {
            return;
        };
        let Some(index) = tab.draft.attachment_ids.iter().position(|id| id == file) else {
            return;
        };
        let session = tab.session.clone();
        let unresolved = tab.uncertain;
        let removed = tab.draft.attachment_ids.remove(index);
        if !self.persist(key) {
            self.tabs
                .get_mut(&key)
                .unwrap()
                .draft
                .attachment_ids
                .insert(index, removed);
        } else {
            self.tabs.get_mut(&key).unwrap().file_names.remove(&removed);
            // An unresolved command may still own this handle. Keep its
            // original ids durable until the engine confirms the outcome.
            if !unresolved {
                let engine = self.host.engine.clone();
                tokio::task::spawn_blocking(move || {
                    engine.remove_draft_attachment(session.as_deref(), &removed)
                });
            }
        }
        cx.notify();
    }
}
pub(super) fn prepare(
    engine: &bytebite_code_engine::Engine,
    session: Option<&str>,
    path: PathBuf,
) -> Result<bytebite_code_contracts::MessageAttachment, String> {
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
    engine.prepare_message_attachment_file(session, name, file)
}
