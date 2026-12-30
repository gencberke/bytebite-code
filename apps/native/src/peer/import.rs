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
    project_label: String,
    folder: String,
    provider: String,
    source: Source,
}

pub(super) struct Import {
    target: Target,
    phase: Phase,
    generation: Uuid,
    job: Option<Task<()>>,
}

// An acknowledgement is not an in-flight command. Drop the review and
// all of its conversation titles before starting the overview read.
enum Phase {
    Review(Box<Dialog>),
    Confirmed { session: String, open_once: bool },
}

impl Import {
    pub(super) fn receipt_id(&self) -> Option<&str> {
        match &self.phase {
            Phase::Confirmed { session, .. } => Some(session),
            Phase::Review(_) => None,
        }
    }

    pub(super) fn awaiting_overview(&self) -> bool {
        matches!(
            &self.phase,
            Phase::Confirmed {
                open_once: true,
                ..
            }
        )
    }

    pub(super) fn interrupt(&mut self) {
        if let Phase::Confirmed { open_once, .. } = &mut self.phase {
            *open_once = false;
        }
    }

    fn destination(&mut self, current: Option<&Target>) -> Option<String> {
        let Phase::Confirmed { session, open_once } = &mut self.phase else {
            return None;
        };
        (std::mem::take(open_once) && Some(&self.target) == current).then(|| session.clone())
    }
}

// One exchange can take 40 seconds. Bound the entire chain, including
// status serialization, rather than relying on individual RPC deadlines.
pub(super) const IMPORT_DEADLINE: Duration = Duration::from_secs(90);

async fn bounded(
    duration: Duration,
    request: impl Future<Output = Option<Reply>> + Send + 'static,
) -> Option<Reply> {
    owned_read(async move { tokio::time::timeout(duration, request).await.ok().flatten() })
        .await
        .ok()
        .flatten()
}

fn display_name(value: &str) -> Option<&str> {
    (value.len() <= 1024
        && !value.trim().is_empty()
        && !value.contains(['/', '\\'])
        && !value.chars().any(|c| {
            c.is_control() || matches!(c, '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}')
        }))
    .then_some(value.trim())
}

fn profile_label(provider: &str, name: Option<&str>) -> Option<String> {
    let label = match provider {
        "Claude" => "Claude Code",
        "Codex" => "Codex",
        _ => return None,
    };
    Some(
        match name
            .and_then(display_name)
            .filter(|n| *n != provider && *n != label)
        {
            Some(name) => format!("{label} · {name}"),
            None => format!("{label} · Source session profile"),
        },
    )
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
        let reply = remote.import_request(&self.key, call).await.ok()?;
        // Do not turn an acknowledged import into an ambiguous failure if
        // the next lease check fails. Revalidate before reading the new row.
        if !matches!(reply, Reply::Imported { .. }) {
            remote.cursor(peer).await.ok()?;
        }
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
            .is_some_and(|state| matches!(&state.phase, Phase::Review(dialog) if dialog.busy()))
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
            // Remote history projects only the provider name in this field.
            || row.provider_instance != row.provider
            || project.is_empty()
            || display_name(&row.workspace).is_none()
            || composer.draft.pending.is_some()
            || composer.picking.is_some()
            || composer.loading_profiles.is_some()
            || composer.model_review.is_some()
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
        let project_row = snapshot
            .projects
            .iter()
            .find(|p| p.id == *project && p.root == row.workspace)?;
        let project_label = match display_name(&project_row.name) {
            Some(name) if name != row.workspace => format!("{name} · {}", row.workspace),
            _ => row.workspace.clone(),
        };
        let profile = view.catalogs.profiles.iter().find(|p| {
            view.catalogs.expanded
                && p.current
                && p.provider == row.provider
                && p.catalog
                    .as_ref()
                    .is_some_and(|c| c.session_id == key.session && c.revision == view.revision)
        });
        let label = profile_label(&row.provider, profile.map(|p| p.name.as_str()))?;
        let target = Target {
            key: key.clone(),
            visit: self.visit.clone(),
            revision: view.revision.clone(),
            selection: composer.draft.template_revision.clone(),
            project: project.clone(),
            project_label,
            folder: row.workspace.clone(),
            provider: row.provider.clone(),
            source: Source {
                instance: row.provider_instance.clone(),
                label,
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
                        phase: Phase::Review(Box::new(
                            Dialog::new(
                                shown.project_label.clone(),
                                vec![shown.source.clone()],
                                focus,
                            )
                            .on_host(
                                display_name(&this.label)
                                    .unwrap_or("Remote computer")
                                    .to_owned(),
                            ),
                        )),
                        generation: Uuid::new_v4(),
                        job: None,
                    });
                    this.request_import(None, cx);
                })),
        )
    }

    fn request_import(&mut self, choice: Option<Choice>, cx: &mut Context<Self>) {
        let Some(state) = self.import.as_mut().filter(
            |s| matches!(&s.phase, Phase::Review(dialog) if dialog.busy() == choice.is_some()),
        ) else {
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
            let result = bounded(IMPORT_DEADLINE, target.request(remote, choice)).await;
            let _ = this.update(cx, |s, cx| {
                let current = s.import_target();
                let Some(state) = s.import.as_mut().filter(|i| i.generation == generation) else {
                    return;
                };
                let Phase::Review(dialog) = &mut state.phase else {
                    return;
                };
                if submitting {
                    s.sending = false;
                    if let Some(session) = state.target.receipt(current.as_ref(), result) {
                        state.phase = Phase::Confirmed {
                            session,
                            open_once: true,
                        };
                    } else {
                        dialog.fail(
                            "Import could not be confirmed. Check the host before trying again."
                                .into(),
                        );
                    }
                    // No automatic retry, even after a lost reply. Reconcile with
                    // a fresh overview, never a change hint from before commit.
                    s.reload(None, cx);
                } else {
                    dialog.append(&state.target.source, preview(result));
                    s.sync_import(cx);
                }
                cx.notify();
            });
        }));
        cx.notify();
    }

    // A transport outage can interrupt verification, but cannot undo a
    // confirmed import. Never carry a live review or a pending jump across it.
    pub(super) fn take_confirmation(&mut self) -> Option<Import> {
        self.import.as_ref()?.receipt_id()?;
        let mut state = self.import.take()?;
        state.interrupt();
        Some(state)
    }

    pub(super) fn sync_import(&mut self, cx: &mut Context<Self>) {
        if self.import.is_none() {
            return;
        }
        let current = self.import_target();
        let Some(state) = &mut self.import else {
            return;
        };
        if let Some(session) = state.receipt_id() {
            // Keep the confirmation until the imported session itself
            // opens, including if the second history read disconnects.
            if self.session.as_ref().is_some_and(|s| {
                s.control.session_id == session
                    && s.control.epoch == state.target.key.epoch
                    && state.target.matches(&s.control.summary)
            }) && self
                .page
                .as_ref()
                .is_some_and(|p| p.session_id == session && p.epoch == state.target.key.epoch)
            {
                self.import = None;
                return;
            }
            // Remote history omits external_origin. Only the first fresh
            // overview of this visit can authorize automatic navigation.
            let Some(id) = state.destination(current.as_ref()) else {
                return;
            };
            if self.snapshot.as_ref().is_some_and(|s| {
                s.sessions
                    .iter()
                    .any(|row| row.id == id && state.target.matches(row))
            }) && self.can_act()
                && self.search.is_none()
                && self.deliveries.is_none()
            {
                let confirmation = self.import.take();
                self.select(id, cx);
                self.import = confirmation;
            }
        } else if current.as_ref() != Some(&state.target) {
            if self.import_busy() {
                self.sending = false;
            }
            self.notice = Some(
                "Import target changed. Check the original host and project before trying again."
                    .into(),
            );
            self.import = None;
        }
    }

    pub(super) fn import_confirmation(&self, cx: &Context<Self>) -> Option<Div> {
        let state = self.import.as_ref()?;
        state.receipt_id()?;
        let generation = state.generation;
        Some(
            div()
                .flex()
                .items_center()
                .gap_2()
                .px_4()
                .py_2()
                .child(
                    self.note("Import confirmed. Check the host’s session list if the session doesn’t open.")
                        .flex_1(),
                )
                .child(
                    Button::new("dismiss-import-receipt")
                        .small()
                        .ghost()
                        .label("Dismiss")
                        .on_click(cx.listener(move |this, _, _, cx| {
                            if this.import.as_ref().is_some_and(|i| {
                                i.generation == generation && i.receipt_id().is_some()
                            }) {
                                this.import = None;
                                cx.notify();
                            }
                        })),
                ),
        )
    }

    /// Consume Close Tab while the review owns focus, including menu actions.
    pub fn dismiss_import(&mut self, w: &mut Window, cx: &mut Context<Self>) -> bool {
        let Some(state) = &self.import else {
            return false;
        };
        if state.receipt_id().is_some() {
            return false;
        }
        self.import_action(state.generation, Action::Close, w, cx);
        true
    }

    fn import_action(
        &mut self,
        generation: Uuid,
        action: Action,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.import.as_ref().is_some_and(|i| {
            i.generation == generation && matches!(&i.phase, Phase::Review(d) if !d.busy())
        }) {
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
        let Phase::Review(dialog) = &mut state.phase else {
            return;
        };
        let Some(effect) = dialog.apply(action) else {
            return;
        };
        if focus {
            dialog.focus.focus(w, cx);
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
        let Phase::Review(dialog) = &state.phase else {
            return None;
        };
        Some(
            dialog.render(self.palette, w, cx, move |this, action, w, cx| {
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
        if let Some(state) = &mut self.import {
            state.interrupt();
        }
        if let Some(state) = &self.import
            && let Phase::Review(dialog) = &state.phase
            && let Some(action) = dialog.key(event, w, cx)
        {
            self.import_action(state.generation, action, w, cx);
        }
    }
}

#[cfg(test)]
mod tests;
