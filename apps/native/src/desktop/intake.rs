//! A file gesture belongs to the mounted composer that received it. Only an
//! actual picker, platform drop, or paste can introduce bytes into a draft.
mod files;
mod paste;
use super::delivery::Mode;
use super::*;
use bytebite_code_contracts::MessageAttachment;
use gpui_component::WindowExt;
use std::path::PathBuf;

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
    mode: Mode,
    turn: Option<String>,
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

// Keep a refused gesture refused until that drag exits, even if a dialog
// closes or a different session becomes visible before the drop.
pub(super) struct Drag(Option<Target>);

impl Desktop {
    fn intake_target(&self, key: TabId, w: &mut Window, cx: &mut App) -> Option<Target> {
        let tab = self.tabs.get(&key)?;
        if self.closing
            || self.covered()
            || self.popover.is_some()
            || self.pages.is_expanded()
            || self.attachment_open()
            || w.has_active_dialog(cx)
            || !self.active_conversation(key)
            || self.is_side(key)
            || self.side_focused(w, cx)
            || self.editing_queue(key)
            || tab.archive.is_some()
            || tab.opening.is_some()
            || tab.sending.is_some()
            || tab.intake.busy()
            || tab.uncertain
            || tab.media.read(cx).gallery_open()
            || tab.session.is_some() && self.summary(key).is_none_or(|s| s.archive.is_some())
        {
            return None;
        }
        Some(Target {
            key,
            session: tab.session.clone(),
            epoch: self.model.snapshot.epoch.clone(),
        })
    }

    pub(super) fn begin_file_drag(&mut self, w: &mut Window, cx: &mut Cx) {
        if self.file_drag.is_none() {
            let target = self.intake_target(self.active, w, cx);
            self.file_drag = Some(Drag(target));
            cx.notify();
        } else {
            self.sync_file_drag(w, cx);
        }
    }

    pub(super) fn sync_file_drag(&mut self, w: &mut Window, cx: &mut Cx) {
        if !cx.has_active_drag() {
            self.file_drag = None;
        } else if let Some(Drag(Some(previous))) = self.file_drag.as_ref()
            && self.intake_target(self.active, w, cx).as_ref() != Some(previous)
        {
            self.file_drag = Some(Drag(None));
            cx.notify();
        }
    }

    pub(super) fn cancel_file_drag(&mut self, cx: &mut Cx) {
        if self.file_drag.take().is_some() {
            cx.notify();
        }
    }

    pub(super) fn file_drag_over(&self, key: TabId) -> bool {
        matches!(&self.file_drag,Some(Drag(Some(target))) if target.key==key)
    }

    pub(super) fn drop_files(&mut self, files: &ExternalPaths, w: &mut Window, cx: &mut Cx) {
        let Some(Drag(Some(target))) = self.file_drag.take() else {
            return;
        };
        if self.intake_target(self.active, w, cx).as_ref() == Some(&target) {
            self.prepare_files(
                target,
                files
                    .paths()
                    .iter()
                    .take(101)
                    .cloned()
                    .map(Source::File)
                    .collect(),
                w,
                cx,
            );
        }
        cx.stop_propagation();
        cx.notify();
    }

    pub(super) fn pick_attachments(&mut self, key: TabId, window: &mut Window, cx: &mut Cx) {
        let Some(target) = self.intake_target(key, window, cx) else {
            return;
        };
        let picker = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: true,
            prompt: Some("Attach".into()),
        });
        self.tabs.get_mut(&key).unwrap().intake = Intake::Choosing;
        cx.notify();
        cx.spawn_in(window, async move |this, cx| {
            let selection = picker.await;
            let _ = this.update_in(cx, |this, w, cx| {
                let Some(tab) = this.tabs.get_mut(&key) else {
                    return;
                };
                tab.intake = Intake::Ready;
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
                        this.tabs.get_mut(&key).unwrap().fault =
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
        let tab = self.tabs.get_mut(&key).unwrap();
        if sources.len() + tab.draft.attachment_ids.len() > 100 {
            tab.fault = Some("Attach up to 100 files per message.".into());
            cx.notify();
            return;
        }
        tab.intake = Intake::Preparing(None);
        let engine = self.host.engine.clone();
        let session = target.session.clone();
        let job = tokio::task::spawn_blocking(move || {
            let mut ready = vec![];
            let mut errors = vec![];
            for file in sources {
                let result = match file {
                    Source::File(path) => files::prepare(&engine, session.as_deref(), path),
                    Source::Clipboard(name, bytes) => {
                        engine.prepare_message_attachment(session.as_deref(), &name, bytes)
                    }
                };
                match result {
                    Ok(item) => ready.push(item),
                    Err(message) => errors.push(message),
                }
            }
            (ready, errors)
        });
        cx.spawn_in(window, async move |this, cx| {
            let (files, errors) = job.await.unwrap_or_else(|_| {
                (
                    vec![],
                    vec!["Could not finish preparing attachments.".into()],
                )
            });
            let _ = this.update_in(cx, |this, w, cx| {
                this.finish_intake(target, files, errors, w, cx)
            });
        })
        .detach();
        cx.notify();
    }

    fn file_intent(&self, key: TabId, alternate: bool) -> Intent {
        let tab = &self.tabs[&key];
        Intent {
            alternate,
            mode: self.mode(key, alternate),
            draft: tab.draft.clone(),
            turn: tab.active_turn().map(|turn| turn.id.clone()),
            selection: self.selection(key).cloned(),
            modes: self.work_modes(key),
            provider: self
                .check(key)
                .map(|provider| provider.provider_instance.clone()),
            revision: if tab.session.is_some() {
                None
            } else {
                self.model
                    .snapshot
                    .draft
                    .as_ref()
                    .map(|d| d.work_mode_revision.clone())
            },
            branch: tab.pending_branch.clone(),
        }
    }

    pub(super) fn wait_for_intake(&mut self, key: TabId, alternate: bool, cx: &mut Cx) {
        if !matches!(&self.tabs[&key].intake, Intake::Preparing(None)) {
            return;
        }
        let intended = self.file_intent(key, alternate);
        self.tabs.get_mut(&key).unwrap().intake = Intake::Preparing(Some(Box::new(intended)));
        cx.notify();
    }

    pub(super) fn cancel_file_send(&mut self, key: TabId, cx: &mut Cx) {
        if let Some(tab) = self.tabs.get_mut(&key)
            && let Intake::Preparing(waiting) = &mut tab.intake
        {
            *waiting = None;
            cx.notify();
        }
    }

    fn finish_intake(
        &mut self,
        target: Target,
        files: Vec<MessageAttachment>,
        errors: Vec<String>,
        w: &mut Window,
        cx: &mut Cx,
    ) {
        let key = target.key;
        let waiting = self
            .tabs
            .get_mut(&key)
            .map(|tab| std::mem::take(&mut tab.intake));
        cx.notify();
        if !matches!(waiting, Some(Intake::Preparing(_)))
            || self.model.snapshot.epoch != target.epoch
            || self
                .tabs
                .get(&key)
                .is_none_or(|tab| tab.session != target.session || tab.archive.is_some())
        {
            let engine = self.host.engine.clone();
            tokio::task::spawn_blocking(move || {
                for file in files {
                    let _ = engine.remove_draft_attachment(target.session.as_deref(), &file.id);
                }
            });
            return;
        }
        let request = match waiting {
            Some(Intake::Preparing(request)) => request,
            _ => None,
        };
        let unchanged = request.as_deref().is_some_and(|intent| {
            self.online
                && self.intake_target(key, w, cx).as_ref() == Some(&target)
                && self.file_intent(key, intent.alternate) == *intent
        });
        let tab = self.tabs.get_mut(&key).unwrap();
        for file in files {
            tab.file_names.insert(file.id.clone(), file.name);
            tab.draft.attachment_ids.push(file.id);
        }
        tab.fault = (!errors.is_empty()).then(|| errors.join("\n"));
        if !self.persist(key) {
            return;
        }
        if errors.is_empty()
            && let Some(intent) = request
        {
            if unchanged && self.mode(key, intent.alternate) == intent.mode {
                self.submit(key, intent.alternate, w, cx);
            } else {
                self.tabs.get_mut(&key).unwrap().fault = Some(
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
