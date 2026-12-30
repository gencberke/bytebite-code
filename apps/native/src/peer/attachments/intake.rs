use super::*;
use std::path::PathBuf;

enum Local {
    Path(PathBuf),
    Image(String, Vec<u8>),
}

fn load(files: Vec<Local>, room: Room) -> Result<Vec<Attachment>, &'static str> {
    // Every admitted file must be nonempty.
    room.check(files.len(), files.len())?;
    let mut added = 0;
    let limit = (TOTAL - room.message.bytes).min(2 * TOTAL - room.window.bytes);
    let mut staged = Vec::with_capacity(files.len());
    for file in files {
        let (name, bytes) = match file {
            Local::Path(path) => {
                let remaining = (limit - added).min(PER_FILE);
                files::message_bytes(path, remaining as u64).map_err(|_| {
                    "Choose a regular file within the remaining attachment limits. Links are not supported."
                })?
            }
            Local::Image(name, bytes) => (name, bytes),
        };
        validate(&name, bytes.len())?;
        added += bytes.len();
        room.check(staged.len() + 1, added)?;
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
        if let Err(error) = c.attachments.room().check(1, 1) {
            self.notice = Some(error.into());
            cx.notify();
            return;
        }
        self.notice = None;
        let pick = Uuid::new_v4();
        let task = cx.spawn(async move |this, cx| {
            let result = match select.await {
                Ok(batch) => {
                    // A second reader may have adopted files while the picker was open.
                    let Ok(Some(room)) = this.update(cx, |this, _| {
                        let c = this.composer.as_ref()?;
                        (c.picking.as_ref()?.0 == pick).then(|| c.attachments.room())
                    }) else {
                        return;
                    };
                    tokio::task::spawn_blocking(move || load(batch, room))
                        .await
                        .unwrap_or(Err("Could not read the files."))
                }
                Err(e) => Err(e),
            };
            let _ = this.update(cx, |this, cx| {
                let Some(c) = this
                    .composer
                    .as_mut()
                    .filter(|c| c.picking.as_ref().is_some_and(|(id, _)| *id == pick))
                else {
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
                        let Some(c) = &mut this.composer else {
                            return;
                        };
                        match c.attachments.adopt(batch) {
                            Ok(()) => this.store_attachments(cx),
                            Err(error) => this.notice = Some(error.into()),
                        }
                    }
                    Ok(_) => {}
                    Err(e) => this.notice = Some(e.into()),
                }
            });
        });
        c.picking = Some((pick, task));
        cx.notify();
    }

    fn removal_button(c: &actions::Composer, index: Option<usize>, cx: &Context<Self>) -> Button {
        // GPUI carries a press across redraws by element ID. A fresh editor
        // or batch must not inherit the press, even at the same row index.
        let editor = c.input.entity_id();
        let batch = c.draft.attachment_set.clone();
        let (action, label) = match index {
            Some(i) => (format!("remove-attachment-{i}"), "Remove"),
            None => ("clear-missing".into(), "Remove missing attachments"),
        };
        Button::new(format!(
            "{action}-{editor}-{}",
            batch.as_deref().unwrap_or_default()
        ))
        .small()
        .label(label)
        .on_click(cx.listener(move |this, _, _, cx| {
            let Some(c) = this.composer.as_mut() else {
                return;
            };
            if this.sending
                || c.input.entity_id() != editor
                || batch.is_none()
                || c.draft.attachment_set != batch
                || c.draft.pending.is_some()
                || c.picking.is_some()
            {
                return;
            }
            match index {
                Some(i) if i < c.attachments.len() => {
                    c.attachments.remove(i);
                }
                None if c.attachments.is_empty() => {}
                _ => return,
            }
            this.store_attachments(cx);
        }))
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
                if !item.entries().iter().any(|entry| {
                    matches!(
                        entry,
                        ClipboardEntry::Image(_) | ClipboardEntry::ExternalPaths(_)
                    )
                }) {
                    return false;
                }
                let Ok(Some(room)) = weak.update(cx, |this, _| {
                    this.composer
                        .as_ref()
                        .filter(|c| c.key == target)
                        .map(|c| c.attachments.room())
                }) else {
                    return true;
                };
                let mut batch = Vec::new();
                let mut total = 0usize;
                for entry in item.entries() {
                    match entry {
                        ClipboardEntry::ExternalPaths(paths) => {
                            if let Err(error) = room.check(batch.len() + paths.paths().len(), total)
                            {
                                let _ = weak.update(cx, |this, cx| {
                                    this.notice = Some(error.into());
                                    cx.notify();
                                });
                                return true;
                            }
                            batch.extend(paths.paths().iter().cloned().map(Local::Path))
                        }
                        ClipboardEntry::Image(image) => {
                            total = total.saturating_add(image.bytes.len());
                            // Do not duplicate a large clipboard image that cannot fit.
                            let space = if image.bytes.len() > PER_FILE {
                                Err(TOO_LARGE)
                            } else {
                                room.check(batch.len() + 1, total)
                            };
                            if let Err(error) = space {
                                let _ = weak.update(cx, |this, cx| {
                                    this.notice = Some(error.into());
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
                        let visible = bounds.intersect(&w.content_mask().bounds);
                        area.set((!visible.is_empty()).then_some(visible));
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
        if let Some((id, _)) = &c.picking {
            let pick = *id;
            return panel.child(
                Button::new(format!("cancel-file-pick-{pick}"))
                    .small()
                    .label("Cancel adding files")
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if let Some(c) = &mut this.composer
                            && c.picking.as_ref().is_some_and(|(id, _)| *id == pick)
                        {
                            c.picking = None;
                            cx.notify();
                        }
                    })),
            );
        }
        if c.draft.attachment_set.is_some() && c.attachments.is_empty() {
            panel = panel.child(self.note(
                "Files are no longer attached. Select them again or remove them before sending.",
            ))
                .child(Self::removal_button(c, None, cx));
        }
        if !c.attachments.is_empty() {
            let mut list = div()
                .id("private-attachments")
                .max_h(px(124.))
                .overflow_y_scroll();
            for (index, file) in c.attachments.iter().enumerate() {
                list = list.child(
                    div()
                        .flex()
                        .gap_2()
                        .items_center()
                        .child(div().flex_1().min_w_0().truncate().child(file.name.clone()))
                        .child(self.note(format!("{} bytes", file.bytes.len())))
                        .child(Self::removal_button(c, Some(index), cx)),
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
                        Button::new(("attach-private", c.input.entity_id()))
                            .small()
                            .label("Attach files")
                            .disabled(!enabled)
                            .on_click(cx.listener(move |this, _, _, cx| {
                                if !this.intake_allowed(&key, &revision) {
                                    return;
                                }
                                if let Some(c) = &this.composer
                                    && let Err(error) = c.attachments.room().check(1, 1)
                                {
                                    this.notice = Some(error.into());
                                    cx.notify();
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
    use ::core::prelude::v1::test;
    #[cfg(feature = "driver")]
    #[gpui::test]
    fn a_press_cannot_remove_the_file_that_replaced_its_target(cx: &mut TestAppContext) {
        struct Row(Entity<PeerView>);
        impl Render for Row {
            fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
                self.0.update(cx, |view, cx| {
                    let c = view.composer.as_ref().unwrap();
                    div().child(PeerView::removal_button(c, Some(0), cx))
                })
            }
        }
        cx.update(gpui_component::init);
        Remote::with_local_account(|remote| {
            let mut status =
                retention::tests::status("account", "host", "grant", &["read", "operate"]);
            status.client.origin = Some("server".into());
            remote.test_reader_directory(&status.client);
            let peer = status.devices().pop().unwrap().peer.unwrap();
            let key = DraftKey {
                peer: peer.clone(),
                epoch: "store".into(),
                session: "s".into(),
                starting: false,
            };
            let (row, cx) = cx.add_window_view(|window, cx| {
                Row(cx.new(|cx| {
                    let mut view = PeerView::new(
                        remote.clone(),
                        peer,
                        "Remote".into(),
                        Palette::new(false, false),
                        Retained::default(),
                        WindowBudget::default(),
                        cx,
                    );
                    view.lease = None;
                    view.ensure_composer(&key, window, cx).unwrap();
                    view
                }))
            });
            let replace = |name: &str, cx: &mut VisualTestContext| {
                cx.update(|_, cx| {
                    row.update(cx, |row, cx| {
                        row.0.update(cx, |view, cx| {
                            let files = &mut view.composer.as_mut().unwrap().attachments;
                            files.clear();
                            files
                                .adopt(vec![Attachment {
                                    name: name.into(),
                                    bytes: Arc::new(vec![1]),
                                }])
                                .unwrap();
                            view.store_attachments(cx);
                        });
                        cx.notify();
                    })
                });
                cx.run_until_parked();
                remote.composer_draft(&key).unwrap().attachment_set.unwrap()
            };
            replace("first.txt", cx);
            let at = point(px(10.), px(10.));
            cx.simulate_mouse_down(at, MouseButton::Left, Modifiers::default());
            let second = replace("second.txt", cx);
            cx.simulate_mouse_up(at, MouseButton::Left, Modifiers::default());
            assert_eq!(
                remote.composer_draft(&key).unwrap().attachment_set,
                Some(second)
            );
            cx.simulate_click(at, Modifiers::default());
            assert!(
                remote
                    .composer_draft(&key)
                    .unwrap()
                    .attachment_set
                    .is_none()
            );
        });
    }

    #[test]
    fn another_reader_filling_the_window_rejects_the_whole_staged_batch() {
        let budget = WindowBudget::default();
        let mut first = budget.empty();
        let mut second = budget.empty();
        let mut parked = budget.empty();
        let file = Attachment {
            name: "part.txt".into(),
            bytes: Arc::new(vec![1]),
        };
        parked.adopt(vec![file.clone(); 100]).unwrap();
        first.adopt(vec![file.clone(); 98]).unwrap();
        let pair = || {
            vec![
                Local::Image("a.png".into(), vec![2]),
                Local::Image("b.png".into(), vec![3]),
            ]
        };
        let selected = load(pair(), second.room()).unwrap();
        first.adopt(vec![file.clone()]).unwrap();
        assert_eq!(second.adopt(selected), Err(FULL));
        assert!(second.is_empty());
        assert!(load(pair(), second.room()).is_err());
        first.remove(0);
        second.adopt(load(pair(), second.room()).unwrap()).unwrap();
        assert_eq!(second.len(), 2);
        assert_eq!(second.adopt(vec![file.clone()]), Err(FULL));
        let mut independent = WindowBudget::default().empty();
        independent.adopt(vec![file]).unwrap();
    }

    #[test]
    fn byte_limit_counts_draft_owners_and_releases_space_while_upload_holds_bytes() {
        // Reuse a single allocation to exercise both exact byte boundaries.
        let part = Attachment {
            name: "part.txt".into(),
            bytes: Arc::new(vec![1; TOTAL / 80]),
        };
        let budget = WindowBudget::default();
        let mut left = budget.empty();
        let mut right = budget.empty();
        let mut parked = budget.empty();
        left.adopt(vec![part.clone(); 80]).unwrap();
        let upload = left.to_vec();
        assert_eq!(left.adopt(vec![part.clone()]), Err(TOO_LARGE));
        parked.adopt(vec![part.clone(); 79]).unwrap();
        assert_eq!(right.adopt(vec![part.clone(); 2]), Err(FULL));
        right.adopt(vec![part.clone()]).unwrap();
        drop(left);
        right.adopt(vec![part.clone(); 79]).unwrap();
        parked.clear();
        let mut next = budget.empty();
        next.adopt(vec![part; 80]).unwrap();
        assert_eq!(upload[0].bytes[0], 1);
    }

    #[test]
    fn local_intake_captures_only_selected_bytes_and_enforces_remaining_budget() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("file.txt");
        std::fs::write(&path, b"old").unwrap();
        let room = |count: usize, remaining: usize| Room {
            message: Usage {
                count,
                bytes: TOTAL - remaining,
            },
            window: Usage::default(),
        };
        assert!(load(vec![Local::Path(path.clone())], room(0, 2)).is_err());
        assert!(load(vec![Local::Path(path.clone())], room(100, 3)).is_err());
        let files = load(vec![Local::Path(path.clone())], room(99, 3)).unwrap();
        std::fs::write(path, b"new").unwrap();
        assert_eq!(files[0].name, "file.txt");
        assert_eq!(files[0].bytes.as_slice(), b"old");
    }
}
