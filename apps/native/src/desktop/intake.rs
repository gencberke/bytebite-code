//! A file gesture belongs to the mounted composer that received it. Only an
//! actual picker, platform drop, or paste can introduce bytes into a draft.
mod files;
mod paste;
use super::conversation::{Event, ViewCx};
use super::*;
use bytebite_code_native_client::workspace_access::{LocalTarget, PreparedFiles};
use std::path::PathBuf;

pub(super) const QUIT_NOTICE: &str = "Wait for attachments to finish before quitting.";

#[derive(Default)]
enum Step {
    #[default]
    Ready,
    Choosing,
    Preparing {
        names: Vec<(String, String)>,
        send: Option<Box<Intent>>,
    },
}

struct Failed {
    name: String,
    source: Option<Source>,
    error: String,
}

#[derive(Default)]
pub(super) struct Intake {
    step: Step,
    failed: Vec<Failed>,
}

impl Intake {
    pub(super) fn busy(&self) -> bool {
        !matches!(self.step, Step::Ready)
    }
    pub(super) fn waiting(&self) -> bool {
        matches!(&self.step, Step::Preparing { send: Some(_), .. })
    }
    pub(super) fn preparing(&self) -> bool {
        matches!(&self.step, Step::Preparing { .. })
    }
    /// The files that are being prepared.
    pub(super) fn names(&self) -> &[(String, String)] {
        match &self.step {
            Step::Preparing { names, .. } => names,
            _ => &[],
        }
    }
    pub(super) fn block(&self) -> Option<&'static str> {
        (!self.failed.is_empty())
            .then_some("Retry or remove attachments that could not be prepared.")
    }

    /// Whether `fault` is what the lines of the failed files say.
    pub(super) fn explains(&self, fault: &str) -> bool {
        !self.failed.is_empty() && self.failure() == fault
    }
    fn failure(&self) -> String {
        let errors: Vec<_> = self
            .failed
            .iter()
            .map(|file| format!("{}: {}", file.name, file.error))
            .collect();
        errors.join("\n")
    }
}

enum Source {
    File(PathBuf),
    Clipboard(String, Vec<u8>),
}

impl Source {
    fn name(&self) -> String {
        match self {
            Self::File(path) => folder(&path.to_string_lossy()),
            Self::Clipboard(name, _) => name.clone(),
        }
    }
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
pub(super) struct Target {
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

impl Conversation {
    fn take_intake(&mut self, cx: &mut ViewCx) -> Step {
        if self.services.notices.read(cx).text.as_deref() == Some(QUIT_NOTICE) {
            cx.emit(Event::Settled);
        }
        self.changed(cx);
        std::mem::take(&mut self.intake.step)
    }

    pub(super) fn intake_target(&self, w: &mut Window, cx: &mut App) -> Option<Target> {
        let blocked = self.modal_blocks_input(w, cx);
        let state = self.state(cx);
        if blocked
            || self.closing(cx)
            || self.composer_read_only(cx)
            || state.covered()
            || state.popover.is_some()
            || self.pages.read(cx).is_expanded()
            || state.attachment
            || state.side_focused(w, cx)
            || !self.active_conversation(cx)
            || self.is_side(cx)
            || self.archive.is_some()
            || self.opening.is_some()
            || self.sending.is_some()
            || self.intake.busy()
            // A removed attachment may no longer have a recoverable receipt.
            // New handles are distinct. Admission still forbids reusing old ids.
            || (!self.receipts.has_files() && !self.can_change_context(cx))
            || self.media.read(cx).gallery_open()
            || self.session.is_some() && self.summary(cx).is_none_or(|s| s.archive.is_some())
        {
            return None;
        }
        Some(Target {
            key: self.key,
            session: self.session.clone(),
            epoch: self.services.model.read(cx).snapshot.epoch.clone(),
        })
    }

    pub(super) fn pick_attachments(&mut self, window: &mut Window, cx: &mut ViewCx) {
        let Some(target) = self.intake_target(window, cx) else {
            return;
        };
        cx.emit(Event::Edited);
        let picker = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: true,
            prompt: Some("Attach".into()),
        });
        self.intake.step = Step::Choosing;
        self.changed(cx);
        cx.spawn_in(window, async move |this, cx| {
            let selection = picker.await;
            let _ = this.update_in(cx, |this, w, cx| {
                this.take_intake(cx);
                if this.intake_target(w, cx).as_ref() != Some(&target) {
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
                    _ => this.fail("Could not open the file picker.", cx),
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
        cx: &mut ViewCx,
    ) {
        if sources.is_empty() || self.intake_target(window, cx).as_ref() != Some(&target) {
            return;
        }
        cx.emit(Event::Edited);
        if sources.len() + self.draft.attachment_ids.len() + self.intake.failed.len() > 100 {
            self.fail("Attach up to 100 files per message.", cx);
            return;
        }
        self.fault = None;
        let names: Vec<_> = sources.iter().map(|source| (id(), source.name())).collect();
        self.intake.step = Step::Preparing {
            names: names.clone(),
            send: None,
        };
        self.changed(cx);

        let workspace = self.workspace.clone();
        let session = target.session.clone();
        let job = tokio::task::spawn_blocking(move || {
            sources
                .into_iter()
                .zip(names)
                .map(|(source, (id, name))| {
                    // Each removed tile can release its own prepared handle.
                    let mut ready = workspace.prepare_files(session.as_deref());
                    let result = match &source {
                        Source::File(path) => files::prepare(&mut ready, path.clone()),
                        Source::Clipboard(name, bytes) => ready.clipboard(name, bytes.clone()),
                    };
                    (
                        id,
                        result.map(|_| ready).map_err(|error| Failed {
                            name,
                            source: Some(source),
                            error,
                        }),
                    )
                })
                .collect::<Vec<_>>()
        });
        cx.spawn_in(window, async move |this, cx| {
            let files = job.await.ok();
            #[cfg(feature = "driver")]
            let _permit = super::acceptance::INTAKE.acquire().await;
            let _ = this.update_in(cx, |this, w, cx| this.finish_intake(target, files, w, cx));
        })
        .detach();
    }

    fn file_intent(&self, alternate: bool, cx: &App) -> Intent {
        let (action, alternate) = self.delivery_keys(cx).select(alternate);
        let model = self.services.model.read(cx);
        let row = self.summary(cx);
        let draft = model.snapshot.draft.as_ref();
        Intent {
            alternate,
            action,
            draft: self.draft.clone(),
            // A second client may have completed a whole Turn while bytes
            // were being decoded. Both endpoints can be idle in that case.
            turn: self
                .control()
                .and_then(|c| c.latest_turn.as_ref())
                .map(|t| (t.id.clone(), t.status)),
            // Even within the same Turn a removal, edit or pause invalidates
            // the queue seen on Enter. Reuse the model's cached observation.
            queue: self
                .session
                .as_deref()
                .and_then(|id| model.queue_target(id))
                .cloned(),
            last_started: row.and_then(|s| s.latest_turn_started_at_ms),
            generation: self.generation,
            workspace: row.map(|s| s.workspace.clone()).or_else(|| {
                draft.map(|d| {
                    d.launch_workspace
                        .clone()
                        .unwrap_or_else(|| d.workspace.clone())
                })
            }),
            selection: self.selection(cx).cloned(),
            modes: self.work_modes(cx),
            provider: self.check(cx).map(|p| p.provider_instance.clone()),
            revision: draft
                .filter(|_| self.session.is_none())
                .map(|d| d.work_mode_revision.clone()),
            branch: self.pending_branch.clone(),
        }
    }

    pub(super) fn wait_for_intake(&mut self, alternate: bool, cx: &mut ViewCx) {
        if !self.intake.preparing() || self.intake.waiting() {
            return;
        }
        let intended = self.file_intent(alternate, cx);
        if let Step::Preparing { send, .. } = &mut self.intake.step {
            *send = Some(Box::new(intended));
            self.changed(cx);
        }
    }

    pub(super) fn cancel_file_send(&mut self, cx: &mut ViewCx) {
        if let Step::Preparing { send, .. } = &mut self.intake.step {
            *send = None;
            self.changed(cx);
        }
    }

    fn retry_file(&mut self, index: usize, window: &mut Window, cx: &mut ViewCx) {
        let Some(target) = self.intake_target(window, cx) else {
            return;
        };
        if self.draft.attachment_ids.len() >= 100 {
            self.fail("Attach up to 100 files per message.", cx);
            return;
        }
        if let Some(source) = self
            .intake
            .failed
            .get_mut(index)
            .and_then(|f| f.source.take())
        {
            self.intake.failed.remove(index);
            self.prepare_files(target, vec![source], window, cx);
        }
    }

    pub(super) fn remove_preparing(&mut self, id: &str, cx: &mut ViewCx) {
        if let Step::Preparing { names, send } = &mut self.intake.step
            && let Some(index) = names.iter().position(|(key, _)| key == id)
        {
            names.remove(index);
            *send = None;
            App::notify(cx, self.foot.entity_id());
            if self.session.is_none() {
                cx.notify();
            }
        }
    }

    /// The files on their way, and those that could not be read.
    pub(super) fn intake_feedback(&self, p: Palette, cx: &ViewCx) -> Option<AnyElement> {
        let names = self.intake.names();
        let failed = self.intake.block().is_some();
        if names.is_empty() && !failed {
            return None;
        }
        let key = self.key;
        let mut lines = column()
            .id(format!("attachment-feedback-{key}"))
            .role(Role::Status)
            .gap(px(6.))
            .px(px(8.))
            .py(px(4.));
        if !names.is_empty() {
            let what = match names {
                [(_, name)] => name.clone(),
                names => format!("{} attachments", names.len()),
            };
            lines = lines.child(
                row().gap(px(8.)).child(mark("clock", 14., p.muted)).child(
                    caption(format!("Preparing {what}…"), p)
                        .min_w_0()
                        .truncate(),
                ),
            );
        }
        if failed {
            for (index, file) in self.intake.failed.iter().enumerate() {
                let words = format!("{}: {}", file.name, file.error);
                lines = lines.child(
                    row()
                        .gap(px(8.))
                        .child(mark("exclamation-mark-circle", 14., p.danger))
                        .child(caption(words, p).text_color(p.danger).flex_1().min_w_0())
                        .when(file.source.is_some() && !self.intake.busy(), |line| {
                            line.child(
                                button(
                                    format!("retry-attachment-{key}-{index}"),
                                    "Retry",
                                    p,
                                    cx,
                                    move |this, w, cx| this.retry_file(index, w, cx),
                                )
                                .aria_label(format!("Retry {}", file.name))
                                .h(px(24.))
                                .border_1()
                                .border_color(p.border)
                                .text_size(px((p.ui_size - 2.).max(10.))),
                            )
                        })
                        .child(
                            icon(
                                format!("dismiss-attachment-{key}-{index}"),
                                format!("Remove {}", file.name),
                                "x",
                                p,
                                cx,
                                move |this, _, cx| {
                                    if index < this.intake.failed.len() {
                                        this.intake.failed.remove(index);
                                        let left = this.intake.failure();
                                        this.fault = (!left.is_empty()).then_some(left);
                                        this.changed(cx);
                                    }
                                },
                            )
                            .size(px(20.)),
                        ),
                );
            }
        }
        Some(lines.into_any_element())
    }

    fn finish_intake(
        &mut self,
        target: Target,
        files: Option<Vec<(String, Result<PreparedFiles, Failed>)>>,
        w: &mut Window,
        cx: &mut ViewCx,
    ) {
        let Step::Preparing {
            send: request,
            names,
        } = self.take_intake(cx)
        else {
            return;
        };
        if self.services.model.read(cx).snapshot.epoch != target.epoch
            || self.session != target.session
            || self.archive.is_some()
        {
            return;
        }
        let unchanged = request.as_deref().is_some_and(|intent| {
            self.services.submissions.read(cx).online
                && self.intake_target(w, cx).as_ref() == Some(&target)
                && self.file_intent(intent.alternate, cx) == *intent
        });
        if let Some(files) = files {
            let kept: HashSet<_> = names.iter().map(|(key, _)| key).collect();
            for (key, result) in files {
                if !kept.contains(&key) {
                    continue;
                }
                match result {
                    Ok(files) => {
                        for file in files.adopt() {
                            let (id, file) = edits::DraftFile::prepared(file);
                            self.draft_files.insert(id.clone(), file);
                            self.draft.attachment_ids.push(id);
                        }
                    }
                    Err(error) => self.intake.failed.push(error),
                }
            }
        } else if !names.is_empty() {
            self.intake.failed.push(Failed {
                name: "Attachments".into(),
                source: None,
                error: "Could not finish preparing them.".into(),
            });
        }
        let failed = !self.intake.failed.is_empty();
        if failed {
            self.fault = Some(self.intake.failure());
        }
        if !self.persist(cx) {
            return;
        }
        let mut send = None;
        if let Some(intent) = request.filter(|_| !failed) {
            if unchanged
                && self.delivery_keys(cx).select(intent.alternate)
                    == (intent.action, intent.alternate)
            {
                send = Some(intent.alternate);
            } else {
                self.fault = Some(
                    "The draft or its destination changed. Review the attachments and send again."
                        .into(),
                );
            }
        }
        // Delivered before any other work can run, so the check above holds.
        cx.emit(Event::FilesReady(send));
    }
}

impl Desktop {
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
        if !self.over_active_pane(w, cx) {
            return None;
        }
        self.tabs
            .get(&self.state(cx).active)?
            .update(cx, |tab, cx| tab.intake_target(w, cx))
            .map(Destination::Local)
    }

    fn over_active_pane(&self, w: &Window, cx: &App) -> bool {
        let layout = &self.state(cx).layout;
        !layout.split()
            || layout
                .pane(self.state(cx).active)
                .is_some_and(|pane| pane.body.bounds().contains(&w.mouse_position()))
    }

    /// The composer shows a queued message, whose files are fixed.
    fn explain_edit_files(&self, w: &mut Window, cx: &mut Cx) {
        if !self.state(cx).on_remote_tab()
            && !self.state(cx).covered()
            && !self.modal_blocks_input(w, cx)
            && self.over_active_pane(w, cx)
            && let Some(view) = self.tabs.get(&self.state(cx).active)
        {
            view.update(cx, |tab, cx| tab.refuse_edit_files(cx));
        }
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
                        if drag.target.is_none() {
                            s.explain_edit_files(w, cx);
                        }
                        if let Some(target) = drag.target
                            && Bounds::new(Point::default(), w.viewport_size())
                                .contains(&e.position)
                            && s.drop_destination(w, cx).as_ref() == Some(&target)
                        {
                            match target {
                                Destination::Local(target) => {
                                    let files = drag.paths.into_iter().map(Source::File).collect();
                                    s.tabs[&target.key].update(cx, |tab, cx| {
                                        tab.prepare_files(target, files, w, cx)
                                    })
                                }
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

    // Existing sessions can change the checkout in place without changing
    // their id or workspace string. Another tab may address that same checkout
    // through an alias. Never carry a queued Enter across an explicit switch.
    pub(super) fn before_checkout(&mut self, cx: &mut Cx) {
        for view in self.tabs.values() {
            let mut tab = view.as_mut(cx);
            if let Step::Preparing { send, .. } = &mut tab.intake.step
                && send.take().is_some()
            {
                tab.fault = Some(
                    "Send canceled. Review the branch and attachments before sending again.".into(),
                );
                drop(tab);
                cx.notify();
            }
        }
    }
}

#[cfg(all(test, feature = "driver", target_os = "macos"))]
mod window {
    use super::*;
    use crate::desktop::test_window::on_a_window;

    #[::core::prelude::v1::test]
    fn an_earlier_failure_blocks_deferred_and_direct_submission() {
        on_a_window(
            "desktop::intake::window::an_earlier_failure_blocks_deferred_and_direct_submission",
            |shown| {
                shown.work(4_000_000_000_000);
                shown.act(|this, w, cx| {
                    let key = this.state(cx).active;
                    this.tabs[&key].update(cx, |tab, cx| {
                        tab.draft.text = "Keep both files".into();
                        assert!(tab.ready_to_send(w, cx));
                        let target = tab.intake_target(w, cx).unwrap();
                        tab.intake.failed.push(Failed {
                            name: "first.txt".into(),
                            source: Some(Source::Clipboard("first.txt".into(), vec![1])),
                            error: "Failed".into(),
                        });
                        tab.intake.step = Step::Preparing {
                            names: vec![("retry".into(), "second.txt".into())],
                            send: None,
                        };
                        tab.wait_for_intake(false, cx);
                        let retry = tab.workspace.prepare_files(target.session.as_deref());
                        tab.finish_intake(target, Some(vec![("retry".into(), Ok(retry))]), w, cx);
                        tab.fault = None;
                        assert!(!tab.ready_to_send(w, cx));
                        tab.intake.failed.clear();
                        assert!(tab.ready_to_send(w, cx));
                    });
                });
            },
        );
    }
}
