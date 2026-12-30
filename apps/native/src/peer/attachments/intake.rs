use super::*;
use std::path::PathBuf;

enum Local {
    Path(PathBuf),
    Image(String, Vec<u8>),
}

fn load(
    files: Vec<Local>,
    count: usize,
    mut remaining: usize,
) -> Result<Vec<Attachment>, &'static str> {
    if files.len() + count > 100 {
        return Err(TOO_LARGE);
    }
    let mut staged = Vec::with_capacity(files.len());
    for file in files {
        let (name, bytes) = match file {
            Local::Path(path) => files::message_bytes(path, remaining.min(PER_FILE) as u64)
                .map_err(
                    |_| "Choose a regular file within the message limits. Links are not supported.",
                )?,
            Local::Image(name, bytes) => (name, bytes),
        };
        validate(&name, bytes.len())?;
        remaining = remaining.checked_sub(bytes.len()).ok_or(TOO_LARGE)?;
        staged.push(Attachment {
            name,
            bytes: Arc::new(bytes),
        });
    }
    Ok(staged)
}

impl PeerView {
    /// The window owns the platform drag. A peer can receive it only
    /// while its exact accepting editor and host revision remain mounted.
    pub fn file_destination(&self) -> Option<(EntityId, String)> {
        let c = self.composer.as_ref()?;
        let revision = &self.session.as_ref()?.revision;
        c.drop_area.get()?;
        self.intake_allowed(&c.key, revision)
            .then(|| (c.input.entity_id(), revision.clone()))
    }

    pub fn drop_files(&mut self, at: Point<Pixels>, paths: Vec<PathBuf>, cx: &mut Context<Self>) {
        let Some(c) = &self.composer else { return };
        if !c.drop_area.get().is_some_and(|bounds| bounds.contains(&at)) {
            return;
        }
        let Some((_, revision)) = self.file_destination() else {
            return;
        };
        let key = c.key.clone();
        self.prepare_attachments(
            key,
            revision,
            async move { Ok(paths.into_iter().map(Local::Path).collect()) },
            cx,
        );
    }

    fn intake_allowed(&self, key: &DraftKey, revision: &str) -> bool {
        self.can_act()
            && self.peer.manage()
            && self
                .session
                .as_ref()
                .is_some_and(|s| s.revision == revision && (!key.starting || s.template.is_some()))
            && self.composer.as_ref().is_some_and(|c| {
                c.key == *key
                    && c.draft.pending.is_none()
                    && c.picking.is_none()
                    && c.loading_profiles.is_none()
                    && self.session.as_ref().is_some_and(|s| {
                        s.files_allowed(key.starting, c.draft.template_revision.as_deref())
                    })
            })
    }

    fn store_attachments(&mut self, cx: &mut Context<Self>) {
        let Some(c) = self.composer.as_mut() else {
            return;
        };
        c.draft.attachment_set = (!c.attachments.is_empty()).then(|| Uuid::new_v4().to_string());
        c.draft.sync_revision(
            c.key.starting,
            self.session.as_ref().map(|s| s.revision.as_str()),
        );
        c.unsaved = self.remote.edit_composer(&c.key, &c.draft).err();
        cx.notify();
    }

    fn prepare_attachments(
        &mut self,
        key: DraftKey,
        revision: String,
        select: impl Future<Output = Result<Vec<Local>, &'static str>> + 'static,
        cx: &mut Context<Self>,
    ) {
        if !self.intake_allowed(&key, &revision) {
            return;
        }
        let Some(c) = self.composer.as_mut() else {
            return;
        };
        let count = c.attachments.len();
        let (parked, bytes) = self.retained.usage();
        let parked = parked + self.parked_files.0;
        let bytes = bytes + self.parked_files.1;
        let remaining = TOTAL - c.attachments.iter().map(|a| a.bytes.len()).sum::<usize>();
        self.notice = None;
        c.picking = Some(cx.spawn(async move |this, cx| {
            let result = match select.await {
                Ok(batch) => tokio::task::spawn_blocking(move || {
                    let files = load(batch, count, remaining)?;
                    let added = files.iter().map(|file| file.bytes.len()).sum::<usize>();
                    if parked + count + files.len() > 200
                        || bytes + (TOTAL - remaining) + added > 2 * TOTAL
                    {
                        return Err("Draft attachment storage is full. Send or remove files in another draft first.");
                    }
                    Ok(files)
                })
                    .await
                    .unwrap_or(Err("Could not read the files.")),
                Err(e) => Err(e),
            };
            let _ = this.update(cx, |this, cx| {
                let Some(c) = this.composer.as_mut().filter(|c| c.key == key) else {
                    return;
                };
                c.picking = None;
                cx.notify();
                if !this.intake_allowed(&key, &revision) {
                    this.notice = Some("The session changed. Select the attachments again.".into());
                    return;
                }
                match result {
                    Ok(batch) if !batch.is_empty() => {
                        if let Some(c) = &mut this.composer {
                            c.attachments.extend(batch);
                        }
                        this.store_attachments(cx);
                    }
                    Ok(_) => {}
                    Err(e) => this.notice = Some(e.into()),
                }
            });
        }));
        cx.notify();
    }

    pub(in crate::peer) fn attachment_panel(&self, mut panel: Div, cx: &Context<Self>) -> Div {
        let (Some(c), Some(view)) = (&self.composer, &self.session) else {
            return panel;
        };
        let key = c.key.clone();
        let revision = view.revision.clone();
        let supports_files = view.files_allowed(key.starting, c.draft.template_revision.as_deref());
        let enabled = self.intake_allowed(&key, &revision);
        let locked = self.sending || c.draft.pending.is_some();
        let mut input = Textarea::new(&c.input).disabled(locked);
        if enabled {
            let weak = cx.weak_entity();
            let (target, rev) = (key.clone(), revision.clone());
            input = input.on_paste(move |item, _, cx| {
                let mut batch = Vec::new();
                let mut total = 0usize;
                for entry in item.entries() {
                    match entry {
                        ClipboardEntry::ExternalPaths(paths) => {
                            batch.extend(paths.paths().iter().cloned().map(Local::Path))
                        }
                        ClipboardEntry::Image(image) => {
                            total = total.saturating_add(image.bytes.len());
                            if total > TOTAL || image.bytes.len() > PER_FILE {
                                let _ = weak.update(cx, |this, cx| {
                                    this.notice = Some(TOO_LARGE.into());
                                    cx.notify();
                                });
                                return true;
                            }
                            batch.push(Local::Image(
                                format!("pasted-{}.{}", batch.len() + 1, image.format.extension()),
                                image.bytes.clone(),
                            ));
                        }
                        ClipboardEntry::String(_) => {}
                    }
                }
                if batch.is_empty() {
                    return false;
                }
                let _ = weak.update(cx, |this, cx| {
                    this.prepare_attachments(
                        target.clone(),
                        rev.clone(),
                        async move { Ok(batch) },
                        cx,
                    )
                });
                true
            });
            let area = c.drop_area.clone();
            panel = panel.relative().child(
                canvas(
                    |_, _, _| (),
                    move |bounds, _, w, _| {
                        area.set(Some(bounds.intersect(&w.content_mask().bounds)));
                    },
                )
                .absolute()
                .top_0()
                .left_0()
                .size_full(),
            );
        }
        panel = panel.child(input);
        if locked {
            return panel;
        }
        if c.picking.is_some() {
            return panel.child(
                Button::new("cancel-file-pick")
                    .small()
                    .label("Cancel adding files")
                    .on_click(cx.listener(|this, _, _, cx| {
                        if let Some(c) = &mut this.composer {
                            c.picking = None;
                            cx.notify();
                        }
                    })),
            );
        }
        if c.draft.attachment_set.is_some() && c.attachments.is_empty() {
            panel=panel.child(self.note("Files are no longer attached. Select them again or remove them before sending."))
                .child(Button::new("clear-missing").small().label("Remove missing attachments").on_click(cx.listener(|this,_,_,cx|{
                    if this.composer.as_ref().is_some_and(|c|c.attachments.is_empty() && c.draft.pending.is_none()){this.store_attachments(cx);}
                })));
        }
        if !c.attachments.is_empty() {
            let mut list = div()
                .id("private-attachments")
                .max_h(px(124.))
                .overflow_y_scroll();
            for (index, file) in c.attachments.iter().enumerate() {
                let token = c.draft.attachment_set.clone();
                list = list.child(
                    div()
                        .flex()
                        .gap_2()
                        .items_center()
                        .child(div().flex_1().min_w_0().truncate().child(file.name.clone()))
                        .child(self.note(format!("{} bytes", file.bytes.len())))
                        .child(
                            Button::new(format!("remove-attachment-{index}"))
                                .small()
                                .label("Remove")
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    if let Some(c) = this.composer.as_mut().filter(|c| {
                                        c.draft.attachment_set == token
                                            && c.draft.pending.is_none()
                                            && c.picking.is_none()
                                            && index < c.attachments.len()
                                    }) {
                                        c.attachments.remove(index);
                                        this.store_attachments(cx);
                                    }
                                })),
                        ),
                );
            }
            if !key.starting {
                panel = panel.child(
                    self.note(format!("Private message to {}", self.label))
                        .truncate(),
                );
            }
            panel = panel.child(list);
            if !supports_files {
                panel = panel.child(
                    self.note("This provider cannot receive attachments. Remove them or refresh."),
                );
            }
        }
        if self.peer.manage() && supports_files && (!key.starting || view.template.is_some()) {
            panel = panel.child(
                div()
                    .flex()
                    .gap_2()
                    .items_center()
                    .child(
                        Button::new("attach-private")
                            .small()
                            .label("Attach files")
                            .disabled(!enabled)
                            .on_click(cx.listener(move |this, _, _, cx| {
                                if !this.intake_allowed(&key, &revision) {
                                    return;
                                }
                                let pick = cx.prompt_for_paths(PathPromptOptions {
                                    files: true,
                                    directories: false,
                                    multiple: true,
                                    prompt: Some("Attach to message".into()),
                                });
                                this.prepare_attachments(
                                    key.clone(),
                                    revision.clone(),
                                    async move {
                                        match pick.await {
                                            Ok(Ok(paths)) => Ok(paths
                                                .unwrap_or_default()
                                                .into_iter()
                                                .map(Local::Path)
                                                .collect()),
                                            _ => Err("Could not select files."),
                                        }
                                    },
                                    cx,
                                );
                            })),
                    )
                    .child(self.note("Drop or paste files here. Files stay local until sent.")),
            );
        }
        panel
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[::core::prelude::v1::test]
    fn local_intake_captures_only_selected_bytes_and_enforces_remaining_budget() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("file.txt");
        std::fs::write(&path, b"old").unwrap();
        assert!(load(vec![Local::Path(path.clone())], 0, 2).is_err());
        assert!(load(vec![Local::Path(path.clone())], 100, 3).is_err());
        let files = load(vec![Local::Path(path.clone())], 99, 3).unwrap();
        std::fs::write(path, b"new").unwrap();
        assert_eq!(files[0].name, "file.txt");
        assert_eq!(files[0].bytes.as_slice(), b"old");
    }
}
