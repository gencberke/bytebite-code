//! The launch tab owns a review until its project, provider profiles or epoch
//! change. Local history reads are serialized even across dialog remounts.
use super::*;
use bytebite_code_native::external::{Action as Input, Choice, Dialog, Effect, Source};

const HISTORY_WAIT: Duration = Duration::from_secs(18);
static HISTORY: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

/// Only a live panel can authorize a write. A blocked filesystem call may
/// outlive the panel or its deadline, so keep the permit in the worker and
/// the only strong reference to the approval in this future.
pub(super) async fn update_history<T: Send + 'static>(
    current: impl FnOnce() -> bool,
    write: impl FnOnce(&dyn Fn() -> bool) -> Result<T, String> + Send + 'static,
    unconfirmed: &'static str,
) -> Result<T, String> {
    let deadline = tokio::time::Instant::now() + HISTORY_WAIT;
    let permit = tokio::time::timeout_at(deadline, HISTORY.lock())
        .await
        .map_err(|_| "Another history check is running. Nothing was changed.")?;
    if !current() {
        return Err("The history target changed. Review the project again.".into());
    }
    let approval = Arc::new(());
    let active = Arc::downgrade(&approval);
    let job = tokio::task::spawn_blocking(move || {
        let _permit = permit;
        write(&|| active.strong_count() == 0 || tokio::time::Instant::now() >= deadline)
    });
    tokio::time::timeout_at(deadline, job)
        .await
        .map_err(|_| unconfirmed)?
        .map_err(|_| unconfirmed)?
}

#[derive(Clone, PartialEq)]
struct Target {
    key: TabId,
    epoch: String,
    project: String,
    root: String,
    sources: Vec<Source>,
}

pub(super) struct Import {
    target: Target,
    dialog: Dialog,
    generation: Uuid,
    job: Option<Task<()>>,
    opening: Option<(Choice, String)>,
}

impl Desktop {
    #[cfg(feature = "driver")]
    pub(super) fn import_state(&self) -> Option<(usize, bool, bool)> {
        self.external.as_ref().map(|v| v.dialog.observed())
    }

    pub(super) fn importing(&self) -> bool {
        self.external
            .as_ref()
            .is_some_and(|state| state.dialog.busy())
    }

    fn take_import(&mut self, cx: &mut App) -> Option<Import> {
        let import = self.external.take()?;
        self.window_state
            .update(cx, |state, _| state.importing = false);
        Some(import)
    }
    pub(super) fn disconnect_import(&mut self, cx: &mut App) {
        let Some(import) = self.take_import(cx) else {
            return;
        };
        if import.opening.is_some() {
            self.notices.show(
                "Session imported. Open it from the original project once reconnected.".into(),
                cx,
            );
        } else if import.dialog.busy() {
            self.notices.show(
                "Import unconfirmed. Check the original project before trying again.".into(),
                cx,
            );
        }
    }

    pub(super) fn dismiss_import(&mut self, cx: &mut Cx) -> bool {
        if self.importing() {
            return false;
        }
        if self.take_import(cx).is_some() {
            cx.notify();
        }
        true
    }

    fn import_target(&self, key: TabId, cx: &App) -> Option<Target> {
        let snapshot = &self.model.read(cx).snapshot;
        let draft = snapshot.draft.as_ref()?;
        let tab = self.tab(key, cx)?;
        if !self.submissions.read(cx).online
            || self.closing()
            || self.model.read(cx).storage_unavailable()
            || self.state(cx).on_remote_tab()
            || self.state(cx).settings
            || self.state(cx).library
            || self.search.is_some()
            || self.state(cx).onboarding()
            || tab.session.is_some()
            || tab.archive.is_some()
            || tab.sending.is_some()
            || tab.uncertain
            || self
                .submissions
                .read(cx)
                .configuration
                .blocked(None)
                .is_some()
            || !self.state(cx).visible_tabs(&self.tabs).any(|k| k == key)
        {
            return None;
        }
        let project = draft.project_id.as_ref()?;
        let folder = snapshot
            .projects
            .iter()
            .find(|p| &p.id == project && p.root == draft.workspace)?;
        let mut sources = Vec::new();
        for check in &snapshot.provider_checks {
            let provider = match check.provider.as_str() {
                "Claude" => "Claude Code",
                "Codex" => "Codex",
                _ => continue,
            };
            if snapshot
                .removed_providers
                .iter()
                .any(|r| r.provider_instance == check.provider_instance)
            {
                continue;
            }
            let profile = snapshot
                .provider_profiles
                .iter()
                .find(|p| p.provider_instance == check.provider_instance);
            sources.push(Source {
                instance: check.provider_instance.clone(),
                revision: profile.map(|p| p.revision.clone()),
                label: profile.map_or_else(
                    || provider.to_string(),
                    |p| format!("{provider} · {}", p.display_name),
                ),
            });
        }
        sources.sort_by(|a, b| a.instance.cmp(&b.instance));
        (!sources.is_empty()).then(|| Target {
            key,
            epoch: snapshot.epoch.clone(),
            project: project.clone(),
            root: folder.root.clone(),
            sources,
        })
    }

    pub(super) fn import_trigger(&self, key: TabId, cx: &Cx) -> Option<Stateful<Div>> {
        let shown = self.import_target(key, cx)?;
        let p = Palette::current(cx);
        Some(
            button(
                format!("import-session-{key}"),
                "Import session",
                p,
                cx,
                move |this, w, cx| {
                    if this.external.is_some()
                        || this.import_target(key, cx).as_ref() != Some(&shown)
                        || !this.dismiss(cx)
                    {
                        return;
                    }
                    if this.state(cx).active != key {
                        this.activate(key, w, cx);
                    }
                    if this.import_target(key, cx).as_ref() != Some(&shown) {
                        return;
                    }
                    this.suggestions.update(cx, |v, cx| v.hide(cx));
                    this.pages.cover();
                    let focus = cx.focus_handle();
                    focus.focus(w, cx);
                    this.window_state
                        .update(cx, |state, _| state.importing = true);
                    this.external = Some(Import {
                        target: shown.clone(),
                        dialog: Dialog::new(shown.root.clone(), shown.sources.clone(), focus),
                        generation: Uuid::new_v4(),
                        job: None,
                        opening: None,
                    });
                    this.sync_surface(w, cx);
                    this.scan_import(w, cx);
                },
            )
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .h(px(24.))
            .text_size(px(p.ui_size - 2.))
            .font_weight(FontWeight::MEDIUM),
        )
    }

    pub(super) fn end_import(&mut self, w: &mut Window, cx: &mut Cx) {
        if self.take_import(cx).is_some() {
            self.sync_surface(w, cx);
            self.focus_editor(w, cx);
        }
    }

    fn current_import(&self, generation: Uuid, cx: &App) -> bool {
        self.external.as_ref().is_some_and(|state| {
            state.generation == generation
                && state.target.key == self.state(cx).active
                && self.import_target(state.target.key, cx).as_ref() == Some(&state.target)
        })
    }

    fn scan_import(&mut self, w: &mut Window, cx: &mut Cx) {
        let Some(state) = self.external.as_mut() else {
            return;
        };
        let generation = Uuid::new_v4();
        state.generation = generation;
        let engine = self.host.workspace.clone();
        let target = state.target.clone();
        state.job = Some(cx.spawn_in(w, async move |this, cx| {
            for source in target.sources {
                let read = async {
                    // Keep the permit in the worker even if the dialog times out or closes.
                    let permit = HISTORY.lock().await;
                    if !this
                        .update(cx, |s, cx| s.current_import(generation, cx))
                        .unwrap_or(false)
                    {
                        return Err("Import destination changed.".into());
                    }
                    let engine = engine.clone();
                    let project = target.project.clone();
                    let instance = source.instance.clone();
                    tokio::task::spawn_blocking(move || {
                        let _permit = permit;
                        engine.preview_external_sessions(&project, &instance)
                    })
                    .await
                    .unwrap_or_else(|_| Err("History unavailable".into()))
                };
                let result = tokio::time::timeout(HISTORY_WAIT, read).await;
                if !this
                    .update_in(cx, |s, w, cx| {
                        if !s.current_import(generation, cx) {
                            s.sync_import(w, cx);
                            return false;
                        }
                        let Some(state) = &mut s.external else {
                            return false;
                        };
                        match result {
                            Ok(result) => state.dialog.append(&source, result),
                            Err(_) => state.dialog.timed_out(&source),
                        }
                        cx.notify();
                        state.dialog.next_source().is_some()
                    })
                    .unwrap_or(false)
                {
                    return;
                }
            }
        }));
        cx.notify();
    }

    fn import_action(&mut self, generation: Uuid, input: Input, w: &mut Window, cx: &mut Cx) {
        if !self.current_import(generation, cx) {
            self.sync_import(w, cx);
            return;
        }
        let Some(state) = self.external.as_mut() else {
            return;
        };
        let focus = !matches!(input, Input::Choose(_));
        let Some(effect) = state.dialog.apply(input) else {
            return;
        };
        if focus {
            state.dialog.focus.focus(w, cx);
        }
        match effect {
            Effect::Close => self.end_import(w, cx),
            Effect::Refresh => self.scan_import(w, cx),
            Effect::Redraw => {}
            Effect::Import(choice) => {
                let generation = Uuid::new_v4();
                state.generation = generation;
                let engine = self.host.workspace.clone();
                let project = state.target.project.clone();
                state.job = Some(cx.spawn_in(w, async move |this, cx| {
                    let reviewed = choice.clone();
                    let result = update_history(
                        || this.update(cx, |s, cx| s.current_import(generation, cx)).unwrap_or(false),
                        move |cancelled| engine.import_external_session_until_cancelled(
                            &project, &reviewed.instance, &reviewed.revision, cancelled,
                        ),
                        "Import unconfirmed. Check the original project before trying again.",
                    ).await;
                    let waiting = this.update_in(cx, |s, w, cx| {
                        let Some(state) = s.external.as_mut().filter(|v| v.generation == generation) else {
                            return false;
                        };
                        match result {
                            Ok(id) => state.opening = Some((choice, id)),
                            Err(error) => state.dialog.fail(error),
                        }
                        s.sync_import(w, cx);
                        cx.notify();
                        s.external.as_ref().is_some_and(|v| v.opening.is_some())
                    });
                    // The receipt and the window's event stream travel separately.
                    // Never synthesize a session or repeat the import.
                    if !waiting.unwrap_or(false) {
                        return;
                    }
                    cx.background_executor().timer(Duration::from_secs(8)).await;
                    let _ = this.update_in(cx, |s, w, cx| {
                        if s.external.as_ref().is_some_and(|v| v.generation == generation && v.opening.is_some()) {
                            s.notices.show("Session imported. Open it from the project when the session list refreshes.".into(), cx);
                            s.end_import(w, cx);
                            cx.notify();
                        }
                    });
                }));
            }
        }
        cx.notify();
    }

    pub(super) fn sync_import(&mut self, w: &mut Window, cx: &mut Cx) {
        let Some(state) = &self.external else {
            return;
        };
        if !self.current_import(state.generation, cx) {
            let message = if state.opening.is_some() {
                "Session imported. Open it from the original project."
            } else if state.dialog.busy() {
                "Import destination changed. Check the original project before trying again."
            } else {
                "Project or profiles changed. Reopen Import session to review the current history."
            };
            self.notices.show(message.into(), cx);
            self.end_import(w, cx);
            cx.notify();
            return;
        }
        let Some((choice, id)) = &state.opening else {
            return;
        };
        let Some(session) = self.model.read(cx).session(id) else {
            return;
        };
        let matches = session.workspace == state.target.root
            && session.archive.is_none()
            && session.side_chat_parent_id.is_none()
            && session.project_id.as_ref() == Some(&state.target.project)
            && session.provider_instance == choice.instance
            && session
                .external_origin
                .as_ref()
                .is_some_and(|origin| origin.revision == choice.revision);
        let id = id.clone();
        if matches {
            self.take_import(cx);
            self.open(Some(id), true, w, cx);
        } else {
            self.notices.show(
                "The imported session changed. Check the project before opening it.".into(),
                cx,
            );
            self.end_import(w, cx);
        }
        cx.notify();
    }

    pub(super) fn import_overlay(&self, w: &Window, cx: &Cx) -> Option<AnyElement> {
        let state = self.external.as_ref()?;
        let generation = state.generation;
        Some(
            state
                .dialog
                .render(Palette::current(cx), w, cx, move |this, input, w, cx| {
                    this.import_action(generation, input, w, cx)
                }),
        )
    }

    pub(super) fn import_key(&mut self, event: &KeyDownEvent, w: &mut Window, cx: &mut Cx) -> bool {
        let Some(state) = &self.external else {
            return false;
        };
        if let Some(input) = state.dialog.key(event, w, cx) {
            self.import_action(state.generation, input, w, cx);
        }
        true
    }
}
