//! Only the host can resolve the launch template's provider home or an opaque
//! history revision. Neither is a local provider or filesystem capability.
use super::*;
use crate::external::{Action, Choice, Dialog, Effect, Source};
use bytebite_code_contracts::{ExternalSessions, SessionSummary};

#[derive(Clone, PartialEq, Eq)]
struct Target {
    key: DraftKey,
    visit: String,
    revision: String,
    selection: Option<String>,
    project: String,
    folder: String,
    provider: String,
    source: Source,
}

pub(super) struct Import {
    target: Target,
    dialog: Dialog,
    generation: Uuid,
    job: Option<Task<()>>,
    pub(super) opening: Option<String>,
}

fn allowed(key: &DraftKey) -> bool {
    key.starting
        && [Scope::Read, Scope::Operate, Scope::Import]
            .into_iter()
            .all(|scope| key.peer.permits(scope))
}

impl Target {
    fn matches(&self, row: &SessionSummary) -> bool {
        row.archive.is_none()
            && row.side_chat_parent_id.is_none()
            && row.workspace == self.folder
            && row.project_id.as_ref() == Some(&self.project)
            && row.provider == self.provider
            && row.provider_instance == self.source.instance
    }

    fn current(&self, view: &SessionView) -> bool {
        view.control.session_id == self.key.session
            && view.control.epoch == self.key.epoch
            && view.control.summary.id == self.key.session
            && self.matches(&view.control.summary)
            && view.revision == self.revision
            && view
                .template
                .as_ref()
                .is_some_and(|t| t.provider == self.provider && t.folder == self.folder)
    }

    fn call(&self, choice: Option<Choice>) -> Option<Call> {
        if !allowed(&self.key) {
            return None;
        }
        let session_id = self.key.session.clone();
        let revision = self.revision.clone();
        Some(match choice {
            None => Call::ImportPreview {
                session_id,
                revision,
            },
            Some(c) if c.instance == self.source.instance && !c.revision.is_empty() => {
                Call::ImportSession {
                    session_id,
                    revision,
                    source_revision: c.revision,
                }
            }
            _ => return None,
        })
    }

    fn receipt(&self, current: Option<&Self>, result: Option<Reply>) -> Option<String> {
        match result {
            Some(Reply::Imported { session_id })
                if current == Some(self)
                    && !session_id.trim().is_empty()
                    && session_id != self.key.session =>
            {
                Some(session_id)
            }
            _ => None,
        }
    }

    async fn request(self, remote: Remote, choice: Option<Choice>) -> Option<Reply> {
        let call = self.call(choice)?;
        let peer = &self.key.peer;
        remote.cursor(peer).await.ok()?;
        let view = remote
            .control(peer, &self.key.session, &self.key.epoch)
            .await
            .ok()?;
        if !self.current(&view) {
            return None;
        }
        remote.cursor(peer).await.ok()?;
        let reply = remote.agent(peer, call).await.ok()?;
        remote.cursor(peer).await.ok()?;
        Some(reply)
    }
}

fn preview(reply: Option<Reply>) -> Result<ExternalSessions, String> {
    if let Some(Reply::ImportPreview { sessions }) = reply {
        let mut seen = std::collections::HashSet::new();
        if sessions.entries.iter().all(|e| {
            !e.revision.trim().is_empty()
                && e.conversation_id == e.revision
                && seen.insert(e.revision.as_str())
        }) {
            return Ok(sessions);
        }
    }
    Err("Could not load conversations from the host.".into())
}

impl PeerView {
    pub(super) fn import_busy(&self) -> bool {
        self.import
            .as_ref()
            .is_some_and(|state| state.dialog.busy())
    }

    fn import_target(&self) -> Option<Target> {
        if !self.starting || self.disconnected || self.archived || self.upload.is_some() {
            return None;
        }
        let composer = self.composer.as_ref()?;
        let key = &composer.key;
        let snapshot = self.snapshot.as_ref()?;
        let view = self.session.as_ref()?;
        let row = &view.control.summary;
        let project = row.project_id.as_ref()?;
        let selection = composer.draft.template_revision.as_deref();
        if !allowed(key)
            || key.peer != self.peer
            || key.epoch != snapshot.epoch
            || self.selected.as_ref() != Some(&key.session)
            || view.revision.is_empty()
            || row.provider_instance.is_empty()
            || project.is_empty()
            || row.workspace.is_empty()
            || composer.draft.pending.is_some()
            || composer.picking.is_some()
            || composer.loading_profiles.is_some()
            || composer.model_review.is_some()
            || !snapshot
                .projects
                .iter()
                .any(|p| p.id == *project && p.root == row.workspace)
        {
            return None;
        }
        // The import RPC targets only the source profile, never an alternate harness.
        if selection.is_some_and(|r| r != view.revision) {
            let choice = crate::remote::Choice::read(selection)?;
            if choice.harness.is_some()
                || choice.revision != view.revision
                || choice.selection.provider != row.provider
                || view.catalogs.target(&choice).is_none()
            {
                return None;
            }
        }
        let label = match row.provider.as_str() {
            "Claude" => "Claude Code",
            "Codex" => "Codex",
            _ => return None,
        };
        let target = Target {
            key: key.clone(),
            visit: self.visit.clone(),
            revision: view.revision.clone(),
            selection: composer.draft.template_revision.clone(),
            project: project.clone(),
            folder: row.workspace.clone(),
            provider: row.provider.clone(),
            source: Source {
                instance: row.provider_instance.clone(),
                label: label.into(),
                revision: None,
            },
        };
        (target.current(view)
            && snapshot
                .sessions
                .iter()
                .any(|s| s.id == key.session && target.matches(s)))
        .then_some(target)
    }

    pub(super) fn import_button(&self, cx: &Context<Self>) -> Option<Button> {
        let shown = self.import_target()?;
        Some(
            Button::new("remote-import")
                .small()
                .label("Import session")
                .disabled(!self.can_act() || self.import.is_some())
                .on_click(cx.listener(move |this, _, w, cx| {
                    if this.import.is_some()
                        || !this.can_act()
                        || this.import_target().as_ref() != Some(&shown)
                    {
                        return;
                    }
                    let focus = cx.focus_handle();
                    focus.focus(w, cx);
                    this.import = Some(Import {
                        target: shown.clone(),
                        dialog: Dialog::new(
                            shown.folder.clone(),
                            vec![shown.source.clone()],
                            focus,
                        )
                        .on_host(this.label.clone()),
                        generation: Uuid::new_v4(),
                        job: None,
                        opening: None,
                    });
                    this.request_import(None, cx);
                })),
        )
    }

    fn request_import(&mut self, choice: Option<Choice>, cx: &mut Context<Self>) {
        let Some(state) = &mut self.import else {
            return;
        };
        let generation = Uuid::new_v4();
        state.generation = generation;
        let remote = self.remote.clone();
        let target = state.target.clone();
        let submitting = choice.is_some();
        if submitting {
            self.sending = true;
        }
        state.job = Some(cx.spawn(async move |this, cx| {
            let result = owned_read(target.request(remote, choice))
                .await
                .ok()
                .flatten();
            let _ = this.update(cx, |s, cx| {
                let current = s.import_target();
                let Some(state) = s.import.as_mut().filter(|i| i.generation == generation) else {
                    return;
                };
                if submitting {
                    s.sending = false;
                    state.opening = state.target.receipt(current.as_ref(), result);
                    if state.opening.is_none() {
                        state.dialog.fail(
                            "Import could not be confirmed. Check the host before trying again."
                                .into(),
                        );
                    }
                    // No automatic retry, even after a lost reply. Reconcile with
                    // a fresh overview, never a change hint from before commit.
                    s.reload(None, cx);
                } else {
                    state.dialog.append(&state.target.source, preview(result));
                    s.sync_import(cx);
                }
                cx.notify();
            });
        }));
        cx.notify();
    }

    pub(super) fn sync_import(&mut self, cx: &mut Context<Self>) {
        let Some(state) = &self.import else { return };
        if self.import_target().as_ref() != Some(&state.target) {
            self.notice = Some(
                "Import target changed. Check the original host and project before trying again."
                    .into(),
            );
            self.import = None;
            return;
        }
        let Some(id) = &state.opening else { return };
        // Remote history intentionally omits external_origin. Bind the host's
        // receipt to a live row in the reviewed project before navigating.
        let valid = self.snapshot.as_ref().is_some_and(|s| {
            s.sessions
                .iter()
                .any(|row| row.id == *id && state.target.matches(row))
        });
        let id = id.clone();
        self.import = None;
        if valid {
            self.select(id, cx);
        } else {
            self.notice = Some("Session imported. Open it from the host’s session list.".into());
        }
    }

    fn import_action(
        &mut self,
        generation: Uuid,
        action: Action,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self
            .import
            .as_ref()
            .is_some_and(|i| i.generation == generation && !i.dialog.busy())
        {
            return;
        }
        if matches!(action, Action::Confirm(_) | Action::Refresh) && !self.can_act() {
            return;
        }
        self.sync_import(cx);
        let Some(state) = &mut self.import else {
            cx.notify();
            return;
        };
        let focus = !matches!(action, Action::Choose(_));
        let Some(effect) = state.dialog.apply(action) else {
            return;
        };
        if focus {
            state.dialog.focus.focus(w, cx);
        }
        match effect {
            Effect::Close => {
                self.import = None;
                if let Some(c) = &self.composer {
                    c.input.update(cx, |field, cx| field.focus(w, cx));
                }
            }
            Effect::Refresh => self.request_import(None, cx),
            Effect::Import(choice) => self.request_import(Some(choice), cx),
            Effect::Redraw => {}
        }
        cx.notify();
    }

    pub(super) fn import_overlay(&self, w: &Window, cx: &Context<Self>) -> Option<AnyElement> {
        let state = self.import.as_ref()?;
        let generation = state.generation;
        Some(
            state
                .dialog
                .render(self.palette, w, cx, move |this, action, w, cx| {
                    this.import_action(generation, action, w, cx)
                }),
        )
    }

    pub(super) fn import_key(
        &mut self,
        event: &KeyDownEvent,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(state) = &self.import
            && let Some(action) = state.dialog.key(event, w, cx)
        {
            self.import_action(state.generation, action, w, cx);
        }
    }
}

#[cfg(test)]
mod tests;
