//! The composer submits engine revisions captured by the visible controls.
//! Never carry a workspace or a provider choice into an unrelated session.
pub(super) mod configuration;
pub(super) mod model;
pub(super) mod workspace;
use super::*;
use bytebite_code_contracts::{InteractionMode, ProviderCheck};

impl Desktop {
    pub(super) fn summary(&self, key: TabId) -> Option<&SessionSummary> {
        self.model.session(self.tabs.get(&key)?.session.as_deref()?)
    }

    pub(super) fn check(&self, key: TabId) -> Option<&ProviderCheck> {
        let instance = match self.tabs.get(&key)?.session.as_ref() {
            Some(session) => &self.model.session(session)?.provider_instance,
            None => &self.model.snapshot.draft.as_ref()?.provider_instance,
        };
        self.model.check(instance)
    }

    pub(super) fn selection(&self, key: TabId) -> Option<&ModelSelection> {
        match self.tabs.get(&key)?.session.as_ref() {
            Some(session) => {
                let s = self.model.session(session)?;
                Some(
                    s.next_model_selection
                        .as_ref()
                        .unwrap_or(&s.latest_model_selection),
                )
            }
            None => self.model.snapshot.draft.as_ref()?.selection.as_ref(),
        }
    }

    pub(super) fn work_modes(&self, key: TabId) -> Option<WorkModes> {
        if let Some(s) = self.summary(key) {
            s.next_work_modes.clone().or_else(|| {
                self.tabs[&key]
                    .history
                    .as_ref()?
                    .control
                    .latest_turn
                    .as_ref()?
                    .work_modes
                    .clone()
            })
        } else {
            self.model
                .snapshot
                .draft
                .as_ref()
                .and_then(|d| d.work_modes.clone())
        }
        .or_else(|| {
            self.check(key)?
                .work_mode_catalog
                .as_ref()
                .map(|m| m.default_modes.clone())
        })
    }

    pub(super) fn choose_folder(&mut self, project: bool, window: &Window, cx: &mut Cx) {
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
                            if project {
                                this.send(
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
                    _ => this.notice = Some("Could not open the folder picker.".into()),
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn selection_command(&self, key: TabId, selection: ModelSelection) -> Option<Command> {
        if let Some(session_id) = self.tabs[&key].session.clone() {
            let check = self.check(key)?;
            Some(Command::ConfigureSessionModel {
                command_id: id(),
                session_id,
                expected_provider_instance: check.provider_instance.clone(),
                expected_catalog_revision: check.catalog_revision.clone()?,
                model_selection: selection,
            })
        } else {
            let d = self.model.snapshot.draft.as_ref()?;
            Some(Command::Configure {
                command_id: id(),
                workspace: d.workspace.clone(),
                project_id: d.project_id.clone(),
                model: Some(selection.model),
                effort: selection.effort,
            })
        }
    }

    pub(super) fn permission_picker(&self, key: TabId, p: Palette, cx: &Cx) -> Div {
        let mut list = panel(p)
            .w(px(288.))
            .child(caption("Permissions", p).p(px(6.)));
        let Some(check) = self.check(key) else {
            return list.child(caption("Choose a provider first.", p));
        };
        let Some(catalog) = &check.work_mode_catalog else {
            return list.child(caption("This provider has no permission controls.", p));
        };
        let current = self
            .work_modes(key)
            .unwrap_or_else(|| catalog.default_modes.clone());
        let command = |modes: WorkModes| {
            let session_id = self.tabs[&key].session.clone();
            let revision = if session_id.is_none() {
                self.model
                    .snapshot
                    .draft
                    .as_ref()
                    .map(|d| d.work_mode_revision.clone())
            } else {
                None
            };
            Command::ConfigureWorkModes {
                command_id: id(),
                session_id,
                expected_provider_instance: check.provider_instance.clone(),
                expected_draft_revision: revision,
                modes,
            }
        };
        for mode in &catalog.runtime_modes {
            let cmd = command(WorkModes {
                runtime_mode: mode.id.clone(),
                interaction_mode: current.interaction_mode,
            });
            let active = current.runtime_mode == mode.id;
            let warning = mode.warning && !active;
            let detail = mode.description.clone();
            list = list.child(
                menu_item(
                    format!("mode-{}", mode.id),
                    mode.label.clone(),
                    if active {
                        "check"
                    } else if mode.warning {
                        "triangle-alert"
                    } else {
                        "shield"
                    },
                    p,
                    cx,
                    move |this, window, cx| {
                        if warning {
                            let prompt = window.prompt(
                                PromptLevel::Warning,
                                "Allow this permission level?",
                                Some(&detail),
                                &[PromptButton::cancel("Cancel"), PromptButton::new("Allow")],
                                cx,
                            );
                            let cmd = cmd.clone();
                            cx.spawn_in(window, async move |this, cx| {
                                if prompt.await == Ok(1) {
                                    let _ = this.update_in(cx, |this, _, cx| this.send(cmd, cx));
                                }
                            })
                            .detach();
                        } else {
                            this.send(cmd.clone(), cx);
                        }
                    },
                )
                .when(active, |el| el.bg(p.selected)),
            );
        }
        if catalog.supports_plan {
            let plan = current.interaction_mode == InteractionMode::Plan;
            let cmd = command(WorkModes {
                interaction_mode: if plan {
                    InteractionMode::Default
                } else {
                    InteractionMode::Plan
                },
                ..current
            });
            list = list.child(separator(p)).child(menu_item(
                "toggle-plan",
                "Plan mode",
                if plan { "check" } else { "list-checks" },
                p,
                cx,
                move |this, _, cx| {
                    this.send(cmd.clone(), cx);
                },
            ));
        }
        list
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
        if self.popover != Some(Popover::Environment) {
            return;
        }
        let remote = self.remote.clone();
        let generation = self.environment.generation;
        let reading = tokio::spawn(async move { remote.status().await.map(|s| s.devices()) });
        cx.spawn(async move |this, cx| {
            let result = reading.await.map_err(|e| e.to_string()).and_then(|r| r);
            let _ = this.update(cx, |this, cx| {
                if this.popover == Some(Popover::Environment)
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
                            if this.settings {
                                this.preferences.update(cx, |view, cx| view.open_remote(cx));
                            }
                        },
                    )
                    .h(px(28.)),
                ),
            )
    }
}
