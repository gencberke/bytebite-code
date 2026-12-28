//! The launch tab owns a review until its project, provider profiles or epoch
//! change. Local history reads are serialized even across dialog remounts.
use super::*;
use bytebite_code_native::external::{Action as Input, Choice, Dialog, Effect, Source};

static HISTORY: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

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

    pub(super) fn dismiss_import(&mut self, cx: &mut Cx) -> bool {
        if self.importing() {
            return false;
        }
        if self.external.take().is_some() {
            cx.notify();
        }
        true
    }

    fn import_target(&self, key: TabId) -> Option<Target> {
        let snapshot = &self.model.snapshot;
        let draft = snapshot.draft.as_ref()?;
        let tab = self.tabs.get(&key)?;
        if !self.online
            || self.closing()
            || self.storage_unavailable()
            || self.peer.is_some()
            || self.settings
            || self.library
            || self.search.is_some()
            || self.onboarding()
            || tab.session.is_some()
            || tab.archive.is_some()
            || tab.sending.is_some()
            || tab.uncertain
            || self.configuration.blocked(None).is_some()
            || !self.visible_tabs().any(|k| k == key)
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
        let shown = self.import_target(key)?;
        let p = self.palette;
        Some(
            button(
                format!("import-session-{key}"),
                "Import session",
                p,
                cx,
                move |this, w, cx| {
                    if this.external.is_some()
                        || this.import_target(key).as_ref() != Some(&shown)
                        || !this.dismiss(cx)
                    {
                        return;
                    }
                    if this.active != key {
                        this.activate(key, w, cx);
                    }
                    if this.import_target(key).as_ref() != Some(&shown) {
                        return;
                    }
                    this.suggestions.update(cx, |v, cx| v.hide(cx));
                    this.pages.cover();
                    let focus = cx.focus_handle();
                    focus.focus(w, cx);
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
        if self.external.take().is_some() {
            self.sync_surface(w, cx);
            self.focus_editor(w, cx);
        }
    }

    fn current_import(&self, generation: Uuid) -> bool {
        self.external.as_ref().is_some_and(|state| {
            state.generation == generation
                && state.target.key == self.active
                && self.import_target(state.target.key).as_ref() == Some(&state.target)
        })
    }

    fn scan_import(&mut self, w: &mut Window, cx: &mut Cx) {
        let Some(state) = self.external.as_mut() else {
            return;
        };
        let generation = Uuid::new_v4();
        state.generation = generation;
        let engine = self.host.engine.clone();
        let target = state.target.clone();
        state.job = Some(cx.spawn_in(w, async move |this, cx| {
            for source in target.sources {
                let permit = HISTORY.lock().await;
                if !this
                    .update(cx, |s, _| s.current_import(generation))
                    .unwrap_or(false)
                {
                    return;
                }
                let engine = engine.clone();
                let project = target.project.clone();
                let instance = source.instance.clone();
                let result = tokio::task::spawn_blocking(move || {
                    let _permit = permit;
                    engine.preview_external_sessions(&project, &instance)
                })
                .await
                .unwrap_or_else(|_| Err("History unavailable".into()));
                if !this
                    .update(cx, |s, cx| {
                        if !s.current_import(generation) {
                            return false;
                        }
                        if let Some(state) = &mut s.external {
                            state.dialog.append(&source, result);
                        }
                        cx.notify();
                        true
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
        if !self.current_import(generation) {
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
                let engine = self.host.engine.clone();
                let project = state.target.project.clone();
                state.job = Some(cx.spawn_in(w, async move |this, cx| {
                    // The scan deadline cannot interrupt a blocked filesystem call.
                    // Stop waiting without claiming failure or dispatching a retry.
                    let reviewed = choice.clone();
                    let read = async {
                        let permit = HISTORY.lock().await;
                        if !this.update(cx, |s, _| s.current_import(generation)).unwrap_or(false) {
                            return Err("The import target changed. Review the project again.".into());
                        }
                        tokio::task::spawn_blocking(move || {
                            let _permit = permit;
                            engine.import_external_session(&project, &reviewed.instance, &reviewed.revision)
                        })
                        .await
                        .unwrap_or_else(|_| Err("Could not confirm the import. Check the project before trying again.".into()))
                    };
                    let result = tokio::time::timeout(Duration::from_secs(18), read).await
                        .unwrap_or_else(|_| Err("Import unconfirmed. Check the original project before trying again.".into()));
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
                            s.notice = Some("Session imported. Open it from the project when the session list refreshes.".into());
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
        if !self.current_import(state.generation) {
            let message = if state.dialog.busy() {
                "Import destination changed. Check the original project before trying again."
            } else {
                "Project or profiles changed. Reopen Import session to review the current history."
            };
            self.notice = Some(message.into());
            self.end_import(w, cx);
            cx.notify();
            return;
        }
        let Some((choice, id)) = &state.opening else {
            return;
        };
        let Some(session) = self.model.session(id) else {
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
            self.external = None;
            self.open(Some(id), true, w, cx);
        } else {
            self.notice =
                Some("The imported session changed. Check the project before opening it.".into());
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
                .render(self.palette, w, cx, move |this, input, w, cx| {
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
