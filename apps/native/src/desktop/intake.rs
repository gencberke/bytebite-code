//! A file gesture belongs to the mounted composer that received it. Only an
//! actual picker, platform drop, or paste can introduce bytes into a draft.
mod files;
mod paste;
use super::*;
use bytebite_code_native_client::workspace_access::{LocalTarget, PreparedFiles};
use std::path::PathBuf;

pub(super) const QUIT_NOTICE: &str = "Wait for attachments to finish before quitting.";

#[derive(Default)]
pub(super) enum Intake {
    #[default]
    Ready,
    Choosing,
    Preparing(Option<Box<Intent>>),
}

impl Intake {
    pub(super) fn busy(&self) -> bool {
        !matches!(self, Self::Ready)
    }
    pub(super) fn waiting(&self) -> bool {
        matches!(self, Self::Preparing(Some(_)))
    }
    pub(super) fn preparing(&self) -> bool {
        matches!(self, Self::Preparing(_))
    }
}

enum Source {
    File(PathBuf),
    Clipboard(String, Vec<u8>),
}

/// An Enter while files are preparing cannot authorize a different message,
/// a new Turn or a later change of model, permissions or launch target.
#[derive(PartialEq)]
pub(super) struct Intent {
    draft: Draft,
    alternate: bool,
    action: edits::Action,
    turn: Option<(String, TurnStatus)>,
    queue: Option<LocalTarget>,
    last_started: Option<f64>,
    generation: u64,
    workspace: Option<String>,
    selection: Option<ModelSelection>,
    modes: Option<WorkModes>,
    provider: Option<String>,
    revision: Option<String>,
    branch: Option<SwitchBranchRequest>,
}

#[derive(PartialEq)]
struct Target {
    key: TabId,
    epoch: String,
    session: Option<String>,
}

#[derive(PartialEq)]
enum Destination {
    Local(Target),
    // The peer composer is replaced whenever its draft key changes.
    Peer { editor: EntityId, revision: String },
}

// Keep a refused gesture refused until that drag exits, even if a dialog
// closes or a different session becomes visible before the drop.
pub(super) struct Drag {
    target: Option<Destination>,
    paths: Vec<PathBuf>,
}

impl Desktop {
    fn take_intake(&mut self, key: TabId, cx: &mut App) -> Option<Intake> {
        let previous = std::mem::take(&mut self.tabs.get(&key).map(|view| view.as_mut(cx))?.intake);
        if self.notices.read(cx).text.as_deref() == Some(QUIT_NOTICE)
            && !self
                .tabs
                .values()
                .map(|view| view.read(cx))
                .any(|tab| tab.intake.busy())
        {
            self.notices.clear(cx);
        }
        Some(previous)
    }

    fn intake_target(&self, key: TabId, w: &mut Window, cx: &mut App) -> Option<Target> {
        let blocked = self.modal_blocks_input(w, cx);
        let tab = self.tab(key, cx)?;
        if self.closing()
            || self.tab(key, cx).is_none_or(|t| t.composer_read_only(cx))
            || self.state(cx).covered()
            || self.state(cx).popover.is_some()
            || self.pages.is_expanded()
||blocked
            || self.attachment_open(cx)
            || !self.active_conversation(key, cx)
            || self.tab(key, cx).is_some_and(|t| t.is_side(cx))
            || self.side_focused(w, cx)
            || self.tab(key, cx).is_some_and(|t| t.editing_queue())
            || tab.archive.is_some()
            || tab.opening.is_some()
            || tab.sending.is_some()
            || tab.intake.busy()
            // A removed attachment may no longer have a recoverable receipt.
            // New handles are distinct. Admission still forbids reusing old ids.
            || (!tab.receipts.has_files() && !self.tabs[&key].read(cx).can_change_context(cx))
            || tab.media.read(cx).gallery_open()
            || tab.session.is_some() && self.summary(key, cx).is_none_or(|s| s.archive.is_some())
        {
            return None;
        }
        Some(Target {
            key,
            session: tab.session.clone(),
            epoch: self.model.read(cx).snapshot.epoch.clone(),
        })
    }

    fn drop_destination(&self, w: &mut Window, cx: &mut Cx) -> Option<Destination> {
        if let Some(peer) = self.focused_peer(cx) {
            if self.closing() || self.state(cx).switching_peer || self.modal_blocks_input(w, cx) {
                return None;
            }
            let (editor, revision) = peer.read(cx).file_destination()?;
            return Some(Destination::Peer { editor, revision });
        }
        if self.state(cx).on_remote_tab() {
            return None;
        }
        if self.state(cx).layout.split()
            && !self
                .state(cx)
                .layout
                .pane(self.state(cx).active)?
                .body
                .bounds()
                .contains(&w.mouse_position())
        {
            return None;
        }
        self.intake_target(self.state(cx).active, w, cx)
            .map(Destination::Local)
    }

    pub(super) fn begin_file_drag(
        &mut self,
        files: &DragMoveEvent<ExternalPaths>,
        w: &mut Window,
        cx: &mut Cx,
    ) {
        if self.file_drag.is_none() {
            let target = self.drop_destination(w, cx);
            self.file_drag = Some(Drag {
                target,
                paths: files.drag(cx).paths().iter().take(101).cloned().collect(),
            });
            cx.notify();
        } else {
            self.sync_file_drag(w, cx);
        }
    }

    pub(super) fn sync_file_drag(&mut self, w: &mut Window, cx: &mut Cx) {
        if !cx.has_active_drag() {
            self.file_drag = None;
        } else if let Some(Drag {
            target: Some(previous),
            ..
        }) = self.file_drag.as_ref()
            && self.drop_destination(w, cx).as_ref() != Some(previous)
        {
            self.file_drag = Some(Drag {
                target: None,
                paths: Vec::new(),
            });
            cx.notify();
        }
    }

    pub(super) fn file_drag_over(&self, key: TabId) -> bool {
        matches!(&self.file_drag,Some(Drag{target:Some(Destination::Local(target)),..}) if target.key==key)
    }

    // GPUI converts FileDrop::Submit to left mouse-up without switching out
    // of keyboard modality. Its hover-based on_drop can therefore skip a
    // drop immediately after typing. Listen for that release in capture,
    // restricted to a real ExternalPaths gesture inside this window.
    pub(super) fn file_drop_listener(&self, cx: &Cx) -> impl IntoElement + use<> {
        let weak = cx.weak_entity();
        canvas(
            |_, _, _| (),
            move |_, _, w, _| {
                let cancel = weak.clone();
                w.on_mouse_event(move |e: &FileDropEvent, phase, _, cx| {
                    if phase == DispatchPhase::Capture
                        && matches!(e, FileDropEvent::Exited | FileDropEvent::Ended)
                    {
                        let _ = cancel.update(cx, |s, cx| {
                            if s.file_drag.take().is_some() {
                                cx.notify();
                            }
                        });
                    }
                });
                w.on_mouse_event(move |e: &MouseUpEvent, phase, w, cx| {
                    if phase != DispatchPhase::Capture
                        || e.button != MouseButton::Left
                        || !cx.has_active_drag()
                    {
                        return;
                    }
                    let _ = weak.update(cx, |s, cx| {
                        let Some(drag) = s.file_drag.take() else {
                            return;
                        };
                        cx.stop_active_drag(w);
                        cx.stop_propagation();
                        cx.notify();
                        if let Some(target) = drag.target
                            && Bounds::new(Point::default(), w.viewport_size())
                                .contains(&e.position)
                            && s.drop_destination(w, cx).as_ref() == Some(&target)
                        {
                            match target {
                                Destination::Local(target) => s.prepare_files(
                                    target,
                                    drag.paths.into_iter().map(Source::File).collect(),
                                    w,
                                    cx,
                                ),
                                Destination::Peer { .. } => {
                                    if let Some(view) = s.focused_peer(cx) {
                                        view.update(cx, |v, cx| {
                                            v.drop_files(e.position, drag.paths, cx)
                                        });
                                    }
                                }
                            }
                        }
                    });
                });
            },
        )
        .absolute()
        .size_full()
    }

    pub(super) fn pick_attachments(&mut self, key: TabId, window: &mut Window, cx: &mut Cx) {
        let Some(target) = self.intake_target(key, window, cx) else {
            return;
        };
        self.edit_in_place(key, cx);
        let picker = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: true,
            prompt: Some("Attach".into()),
        });
        self.tabs[&key].as_mut(cx).intake = Intake::Choosing;
        cx.notify();
        cx.spawn_in(window, async move |this, cx| {
            let selection = picker.await;
            let _ = this.update_in(cx, |this, w, cx| {
                if this.take_intake(key, cx).is_none() {
                    return;
                }
                cx.notify();
                if this.intake_target(key, w, cx).as_ref() != Some(&target) {
                    return;
                }
                match selection {
                    Ok(Ok(Some(files))) => this.prepare_files(
                        target,
                        files.into_iter().map(Source::File).collect(),
                        w,
                        cx,
                    ),
                    Ok(Ok(None)) => {}
                    _ => {
                        this.tabs[&key].as_mut(cx).fault =
                            Some("Could not open the file picker.".into())
                    }
                }
            });
        })
        .detach();
    }

    fn prepare_files(
        &mut self,
        target: Target,
        sources: Vec<Source>,
        window: &mut Window,
        cx: &mut Cx,
    ) {
        let key = target.key;
        if sources.is_empty() || self.intake_target(key, window, cx).as_ref() != Some(&target) {
            return;
        }
        self.edit_in_place(key, cx);
        let tab = self.tabs[&key].read(cx);
        if sources.len() + tab.draft.attachment_ids.len() > 100 {
            self.tabs[&key].update(cx, |tab, _| {
                tab.fault = Some("Attach up to 100 files per message.".into());
            });
            cx.notify();
            return;
        }
        self.tabs[&key].update(cx, |tab, _| {
            tab.fault = None;
            tab.intake = Intake::Preparing(None);
        });

        let workspace = self.host.workspace.clone();
        let mut ready = workspace.prepare_files(target.session.as_deref());
        let job = tokio::task::spawn_blocking(move || {
            let mut errors = vec![];
            for file in sources {
                let result = match file {
                    Source::File(path) => files::prepare(&mut ready, path),
                    Source::Clipboard(name, bytes) => ready.clipboard(&name, bytes),
                };
                if let Err(message) = result {
                    errors.push(message);
                }
            }
            (ready, errors)
        });
        cx.spawn_in(window, async move |this, cx| {
            let (files, errors) = job.await.unwrap_or_else(|_| {
                (
                    workspace.prepare_files(target.session.as_deref()),
                    vec!["Could not finish preparing attachments.".into()],
                )
            });
            #[cfg(feature = "driver")]
            let _permit = super::acceptance::INTAKE.acquire().await;
            let _ = this.update_in(cx, |this, w, cx| {
                this.finish_intake(target, files, errors, w, cx)
            });
        })
        .detach();
        cx.notify();
    }

    fn file_intent(&self, key: TabId, alternate: bool, cx: &App) -> Intent {
        let tab = self.tabs[&key].read(cx);
        let (action, alternate) = self.tabs[&key].read(cx).delivery_keys(cx).select(alternate);
        Intent {
            alternate,
            action,
            draft: tab.draft.clone(),
            // A second client may have completed a whole Turn while bytes
            // were being decoded. Both endpoints can be idle in that case.
            turn: tab
                .control()
                .and_then(|c| c.latest_turn.as_ref())
                .map(|t| (t.id.clone(), t.status.clone())),
            // Even within the same Turn a removal, edit or pause invalidates
            // the queue seen on Enter. Reuse the model's cached observation.
            queue: tab
                .session
                .as_deref()
                .and_then(|id| self.model.read(cx).queue_target(id))
                .cloned(),
            last_started: self
                .summary(key, cx)
                .and_then(|s| s.latest_turn_started_at_ms),
            generation: tab.generation,
            workspace: self
                .summary(key, cx)
                .map(|s| s.workspace.clone())
                .or_else(|| {
                    self.model.read(cx).snapshot.draft.as_ref().map(|d| {
                        d.launch_workspace
                            .clone()
                            .unwrap_or_else(|| d.workspace.clone())
                    })
                }),
            selection: self.tab(key, cx).and_then(|t| t.selection(cx)).cloned(),
            modes: self.tab(key, cx).and_then(|t| t.work_modes(cx)),
            provider: self
                .check(key, cx)
                .map(|provider| provider.provider_instance.clone()),
            revision: if tab.session.is_some() {
                None
            } else {
                self.model
                    .read(cx)
                    .snapshot
                    .draft
                    .as_ref()
                    .map(|d| d.work_mode_revision.clone())
            },
            branch: tab.pending_branch.clone(),
        }
    }

    pub(super) fn wait_for_intake(&mut self, key: TabId, alternate: bool, cx: &mut Cx) {
        if !matches!(&self.tabs[&key].read(cx).intake, Intake::Preparing(None)) {
            return;
        }
        let intended = self.file_intent(key, alternate, cx);
        self.tabs[&key].as_mut(cx).intake = Intake::Preparing(Some(Box::new(intended)));
        cx.notify();
    }

    // Existing sessions can change the checkout in place without changing
    // their id or workspace string. Another tab may address that same checkout
    // through an alias. Never carry a queued Enter across an explicit switch.
    pub(super) fn before_checkout(&mut self, cx: &mut Cx) {
        for view in self.tabs.values() {
            let mut tab = view.as_mut(cx);
            if let Intake::Preparing(waiting) = &mut tab.intake
                && waiting.take().is_some()
            {
                tab.fault = Some(
                    "Send canceled. Review the branch and attachments before sending again.".into(),
                );
                drop(tab);
                cx.notify();
            }
        }
    }

    pub(super) fn cancel_file_send(&mut self, key: TabId, cx: &mut Cx) {
        if let Some(view) = self.tabs.get(&key)
            && let mut tab = view.as_mut(cx)
            && let Intake::Preparing(waiting) = &mut tab.intake
        {
            *waiting = None;
            drop(tab);
            cx.notify();
        }
    }

    fn finish_intake(
        &mut self,
        target: Target,
        files: PreparedFiles,
        errors: Vec<String>,
        w: &mut Window,
        cx: &mut Cx,
    ) {
        let key = target.key;
        let waiting = self.take_intake(key, cx);
        cx.notify();
        if !matches!(waiting, Some(Intake::Preparing(_)))
            || self.model.read(cx).snapshot.epoch != target.epoch
            || self
                .tab(key, cx)
                .is_none_or(|tab| tab.session != target.session || tab.archive.is_some())
        {
            return;
        }
        let request = match waiting {
            Some(Intake::Preparing(request)) => request,
            _ => None,
        };
        let unchanged = request.as_deref().is_some_and(|intent| {
            self.submissions.read(cx).online
                && self.intake_target(key, w, cx).as_ref() == Some(&target)
                && self.file_intent(key, intent.alternate, cx) == *intent
        });
        self.tabs[&key].update(cx, |tab, _| {
            for file in files.adopt() {
                let (id, file) = edits::DraftFile::prepared(file);
                tab.draft_files.insert(id.clone(), file);
                tab.draft.attachment_ids.push(id);
            }
            if !errors.is_empty() {
                tab.fault = Some(errors.join("\n"));
            }
        });
        if !self.persist(key, cx) {
            return;
        }
        if errors.is_empty()
            && let Some(intent) = request
        {
            if unchanged
                && self.tabs[&key]
                    .read(cx)
                    .delivery_keys(cx)
                    .select(intent.alternate)
                    == (intent.action, intent.alternate)
            {
                self.submit(key, intent.alternate, w, cx);
            } else {
                self.tabs[&key].as_mut(cx).fault = Some(
                    "The draft or its destination changed. Review the attachments and send again."
                        .into(),
                );
            }
        }
        if self.intake_target(key, w, cx).is_some() {
            self.focus_editor(w, cx);
        }
    }
}
