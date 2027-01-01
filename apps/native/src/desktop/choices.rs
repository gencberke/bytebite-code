//! The composer submits engine revisions captured by the visible controls.
//! Never carry a workspace or a provider choice into an unrelated session.
pub(super) mod accounts;
pub(super) mod model;
pub(super) mod permissions;
pub(super) mod workspace;
use super::*;
use bytebite_code_contracts::ProviderCheck;

impl Desktop {
    pub(super) fn check_accounts_on_focus(&mut self, cx: &App) {
        let snapshot = &self.model.read(cx).snapshot;
        if !self.submissions.read(cx).online
            || self.closing()
            || self.model.read(cx).storage_unavailable()
            || snapshot.runtime_recovery_error.is_some()
            || self.submissions.read(cx).configuration.changing_draft()
        {
            return;
        }
        for provider_instance in self.focus_checks.due(Instant::now(), snapshot) {
            // These checks are passive. Do not queue retries or replace a user's
            // notice if the ordinary lane is already full.
            if !self.submissions.read(cx).passive(
                Purpose::Other,
                Command::RecheckProvider {
                    command_id: id(),
                    provider_instance,
                },
            ) {
                break;
            }
        }
    }

    pub(super) fn resume_initial_provider(&self, cx: &mut Cx) {
        if !self.launch.read(cx).provider.deferred {
            return;
        }
        // Closing one menu can open another or apply a manual choice in the
        // same event. Observe only the resulting surface and draft.
        let desktop = cx.weak_entity();
        cx.defer(move |cx| {
            let _ = desktop.update(cx, |this, cx| {
                if this.launch.read(cx).provider.deferred
                    && !this.state(cx).covered()
                    && this.state(cx).popover.is_none()
                {
                    this.sync_initial_provider(cx);
                }
            });
        });
    }

    pub(super) fn sync_initial_provider(&self, cx: &mut App) {
        let clean = self.tab(self.state(cx).active, cx).is_some_and(|tab| {
            tab.session.is_none()
                && !tab.uncertain
                && tab.sending.is_none()
                && !tab.intake.busy()
                && !tab.saving.pending()
                && tab.pending_branch.is_none()
                && tab.empty_composer(cx)
        });
        self.launch
            .update(cx, |launch, cx| launch.sync_provider(clean, cx));
    }

    // Window surfaces ask about the tab they act on.
    pub(super) fn summary<'a>(&self, key: TabId, cx: &'a App) -> Option<&'a SessionSummary> {
        self.tab(key, cx)?.summary(cx)
    }

    pub(super) fn check<'a>(&self, key: TabId, cx: &'a App) -> Option<&'a ProviderCheck> {
        self.tab(key, cx)?.check(cx)
    }
}

impl workspace::Launch {
    fn sync_provider(&mut self, clean: bool, cx: &mut Context<Self>) {
        let Services {
            model,
            window_state,
            submissions,
            ..
        } = self.services.clone();
        let snapshot = &model.read(cx).snapshot;
        if let Some(draft) = &snapshot.draft
            && self.pinned(draft)
        {
            self.provider.picked();
        }
        // Observe account removal and readiness even while a draft is
        // protected or covered. Only a clean, visible new-session tab can
        // change, and passive admission stays quiet on rejection.
        let state = window_state.read(cx);
        self.provider.deferred = state.covered() || state.popover.is_some();
        let sub = submissions.read(cx);
        let can_select = sub.online
            && !sub.closing()
            && !model.read(cx).storage_unavailable()
            && snapshot.runtime_recovery_error.is_none()
            && sub.configuration.blocked(None).is_none()
            && !self.provider.deferred
            && clean;
        let Some(selection) = self.provider.observe(can_select, snapshot) else {
            return;
        };
        let token = id();
        let command = Command::SelectProvider {
            command_id: token.clone(),
            provider_instance: selection.provider_instance.clone(),
        };
        if submissions.update(cx, |sub, _| sub.initial_provider(command)) {
            self.provider.submitted(token, selection);
            cx.notify();
        } else {
            self.provider.deferred = true;
        }
    }

    pub(super) fn choose_folder(&mut self, project: bool, window: &Window, cx: &mut Context<Self>) {
        let prompt = cx.prompt_for_paths(PathPromptOptions {
            directories: true,
            files: false,
            multiple: false,
            prompt: Some(
                if project {
                    "Add project"
                } else {
                    "Choose folder"
                }
                .into(),
            ),
        });
        cx.spawn_in(window, async move |this, cx| {
            let result = prompt.await;
            let _ = this.update_in(cx, |this, _, cx| {
                match result {
                    Ok(Ok(Some(paths))) => {
                        if let Some(path) = paths.first().and_then(|p| p.to_str()) {
                            let recovery = this.services.model.read(cx);
                            let recovery = recovery.snapshot.runtime_recovery_error.clone();
                            if let Some(reason) = recovery.filter(|_| project) {
                                // Sending it would only be refused, and would
                                // leave New session waiting for another choice.
                                this.services.notices.show(reason, cx);
                            } else if project {
                                this.services.submissions.send(
                                    Purpose::WorkSettings,
                                    Command::AddProject {
                                        command_id: id(),
                                        folder: path.into(),
                                    },
                                    cx,
                                );
                            } else {
                                this.configure_workspace(path.into(), None, cx);
                            }
                        }
                    }
                    Ok(Ok(None)) => {}
                    _ => this
                        .services
                        .notices
                        .show("Could not open the folder picker.".into(), cx),
                }
                cx.notify();
            });
        })
        .detach();
    }
}

#[derive(Default)]
pub(super) struct Environment {
    generation: u64,
    devices: Option<Result<Vec<crate::remote::Device>, String>>,
}

impl Environment {
    pub(super) fn dismiss(&mut self) {
        self.generation += 1;
        self.devices = None;
    }
}

impl Desktop {
    pub(super) fn environments(&mut self, window: &mut Window, cx: &mut Cx) {
        self.toggle(Popover::Environment, window, cx);
        if self.state(cx).popover != Some(Popover::Environment) {
            return;
        }
        let remote = self.remote.clone();
        let generation = self.environment.generation;
        let reading = tokio::spawn(async move { remote.status().await.map(|s| s.devices()) });
        cx.spawn(async move |this, cx| {
            let result = reading.await.map_err(|e| e.to_string()).and_then(|r| r);
            let _ = this.update(cx, |this, cx| {
                if this.state(cx).popover == Some(Popover::Environment)
                    && this.environment.generation == generation
                {
                    this.environment.devices = Some(result);
                    cx.notify();
                }
            });
        })
        .detach();
    }

    pub(super) fn environment_menu(&self, p: Palette, cx: &Cx) -> Div {
        let mut list = column()
            .id("environment-list")
            .role(Role::Group)
            .aria_label("Choose environment")
            .max_h(px(310.))
            .overflow_y_scroll()
            .child(
                caption("Environment", p)
                    .px_2()
                    .py(px(6.))
                    .line_height(px(16.))
                    .flex_none(),
            )
            .child(
                menu_item(
                    "current-environment",
                    "This computer",
                    "desktop",
                    p,
                    cx,
                    |this, w, cx| this.focus_editor(w, cx),
                )
                .h(px(28.))
                .child(mark("check-lg", 16., p.muted)),
            );
        match &self.environment.devices {
            None => list = list.child(caption("Loading computers…", p).p(px(8.))),
            Some(Err(_)) => {
                list = list.child(
                    caption("Could not load computers.", p)
                        .text_color(p.danger)
                        .p(px(8.)),
                )
            }
            Some(Ok(devices)) => {
                for device in devices {
                    if let Some(peer) = device.peer.clone() {
                        let name = device.label.clone();
                        list = list.child(
                            menu_item(
                                format!("machine-{}", device.id),
                                name.clone(),
                                "desktop",
                                p,
                                cx,
                                move |this, w, cx| {
                                    this.open_peer(peer.clone(), name.clone(), w, cx)
                                },
                            )
                            .h(px(28.)),
                        );
                    } else if device.binding.is_some() {
                        // Only outgoing grants belong here. A binding without a live
                        // peer can be displayed, but cannot be used to open a session.
                        list = list.child(
                            row()
                                .gap_2()
                                .px_2()
                                .h(px(28.))
                                .flex_none()
                                .text_color(p.muted)
                                .child(mark("desktop", 16., p.muted))
                                .child(fill().truncate().child(device.label.clone()))
                                .child(caption(
                                    if device.accepting {
                                        "Unavailable"
                                    } else {
                                        "Offline"
                                    },
                                    p,
                                )),
                        );
                    }
                }
            }
        }
        panel(p)
            .w(px(288.))
            .p(px(4.))
            .gap_0()
            .font_weight(FontWeight::NORMAL)
            .child(
                list.child(separator(p).my(px(4.))).child(
                    menu_item(
                        "manage-environments",
                        "Devices…",
                        "settings",
                        p,
                        cx,
                        |this, w, cx| {
                            this.show_settings(false, w, cx);
                            if this.state(cx).settings {
                                this.preferences.update(cx, |view, cx| view.open_remote(cx));
                            }
                        },
                    )
                    .h(px(28.)),
                ),
            )
    }
}

impl Conversation {
    pub(super) fn summary<'a>(&self, cx: &'a App) -> Option<&'a SessionSummary> {
        self.services
            .model
            .read(cx)
            .session(self.session.as_deref()?)
    }

    pub(super) fn is_side(&self, cx: &App) -> bool {
        self.summary(cx)
            .is_some_and(|s| s.side_chat_parent_id.is_some())
    }

    pub(super) fn check<'a>(&self, cx: &'a App) -> Option<&'a ProviderCheck> {
        let model = self.services.model.read(cx);
        model.check(match &self.session {
            Some(_) => &self.summary(cx)?.provider_instance,
            None => &model.snapshot.draft.as_ref()?.provider_instance,
        })
    }

    pub(super) fn selection<'a>(&self, cx: &'a App) -> Option<&'a ModelSelection> {
        if self.session.is_some() {
            let s = self.summary(cx)?;
            return Some(
                s.next_model_selection
                    .as_ref()
                    .unwrap_or(&s.latest_model_selection),
            );
        }
        let draft = self.services.model.read(cx).snapshot.draft.as_ref()?;
        draft.selection.as_ref()
    }

    /// `instance` moves a draft to another provider with the model. A started
    /// Session keeps its own.
    fn selection_command(
        &self,
        selection: ModelSelection,
        instance: Option<&str>,
        cx: &App,
    ) -> Option<Command> {
        if let Some(session_id) = self.session.clone() {
            let check = self.check(cx)?;
            Some(Command::ConfigureSessionModel {
                command_id: id(),
                session_id,
                expected_provider_instance: check.provider_instance.clone(),
                expected_catalog_revision: check.catalog_revision.clone()?,
                model_selection: selection,
            })
        } else {
            let d = self.services.model.read(cx).snapshot.draft.as_ref()?;
            Some(Command::Configure {
                command_id: id(),
                workspace: d.workspace.clone(),
                project_id: d.project_id.clone(),
                model: Some(selection.model),
                effort: selection.effort,
                modes: selection.modes,
                provider_instance: instance.map(str::to_owned),
            })
        }
    }

    pub(super) fn work_modes(&self, cx: &App) -> Option<WorkModes> {
        if let Some(s) = self.summary(cx) {
            s.next_work_modes.clone().or_else(|| {
                let turn = self.history.as_ref()?.control.latest_turn.as_ref()?;
                turn.work_modes.clone()
            })
        } else {
            let draft = self.services.model.read(cx).snapshot.draft.as_ref();
            draft.and_then(|d| d.work_modes.clone())
        }
        .or_else(|| {
            let catalog = self.check(cx)?.work_mode_catalog.as_ref()?;
            Some(catalog.default_modes.clone())
        })
    }
}
