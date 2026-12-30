//! Choices apply only to the first message of this new session.
use super::*;
use crate::remote::Choice;

impl PeerView {
    pub(super) fn load_profiles(&mut self, cx: &mut Context<Self>) {
        let (Some(view), Some(c)) = (&self.session, &mut self.composer) else {
            return;
        };
        if !c.key.starting
            || !self.peer.profiles()
            || view.template.is_none()
            || view.catalogs.expanded
            || c.loading_profiles.is_some()
            || c.draft.pending.is_some()
            || self.disconnected
            || self.archived
        {
            return;
        }
        let key = c.key.clone();
        let revision = view.revision.clone();
        let provider = view.control.summary.provider.clone();
        let remote = self.remote.clone();
        c.loading_profiles = Some(cx.spawn(async move |this, cx| {
            let target = key.clone();
            let rev = revision.clone();
            let result = owned_read(async move {
                remote
                    .catalogs(&target.peer, &target.session, &provider, &rev, true)
                    .await
            })
            .await;
            let _ = this.update(cx, |this, cx| {
                let Some(c) = this.composer.as_mut().filter(|c| c.key == key) else {
                    return;
                };
                c.loading_profiles = None;
                cx.notify();
                let Some(view) = this.session.as_mut().filter(|s| {
                    s.revision == revision
                        && s.control.epoch == key.epoch
                        && s.control.session_id == key.session
                }) else {
                    return;
                };
                if let Ok(projection) = result
                    && projection.expanded
                {
                    view.catalogs = projection;
                } else {
                    this.notice =
                        Some("Profiles unavailable. Refresh this session to try again.".into());
                }
            });
        }));
    }

    fn choose(
        &mut self,
        key: &DraftKey,
        revision: &str,
        choice: Option<Choice>,
        cx: &mut Context<Self>,
    ) {
        if !self.can_act()
            || !self.peer.manage()
            || self.draft_key().as_ref() != Some(key)
            || !key.starting
        {
            return;
        }
        let Some(view) = self
            .session
            .as_ref()
            .filter(|s| s.revision == revision && s.template.is_some())
        else {
            return;
        };
        if choice
            .as_ref()
            .is_some_and(|c| view.catalogs.target(c).is_none())
        {
            return;
        }
        let Some(c) = self.composer.as_mut().filter(|c| {
            &c.key == key
                && c.picking.is_none()
                && c.loading_profiles.is_none()
                && c.draft.pending.is_none()
        }) else {
            return;
        };
        c.draft.template_revision =
            Some(choice.map_or_else(|| revision.to_string(), |v| v.encode()));
        c.draft.sync_revision(true, Some(revision));
        c.unsaved = self.remote.edit_composer(key, &c.draft).err();
        cx.notify();
    }

    pub(super) fn launch_panel(
        &self,
        mut panel: Div,
        view: &SessionView,
        c: &actions::Composer,
        cx: &Context<Self>,
    ) -> Div {
        let Some(template) = &view.template else {
            return panel;
        };
        let review = c.draft.template_revision.as_deref();
        let chosen = Choice::read(review);
        let current = view.catalogs.source();
        let target = match &chosen {
            Some(value) => view.catalogs.target(value),
            None => current,
        };
        let selected = chosen
            .as_ref()
            .map(|v| &v.selection)
            .unwrap_or_else(|| view.next_selection());
        let profile = target.and_then(|t| {
            view.catalogs.profiles.iter().find(|p| {
                p.catalog
                    .as_ref()
                    .is_some_and(|cat| cat.revision == t.revision)
            })
        });
        let name = profile.map_or(selected.provider.as_str(), |p| p.name.as_str());
        let model = &selected.model;
        let effort = selected.effort.as_deref().unwrap_or("Default effort");
        panel = panel.child(self.note(format!(
            "New session in {} · {name} · {model} · {effort}",
            template.folder
        )));
        if let Some(permission) = target.and_then(|t| t.permission.as_ref()) {
            let mut access = self.note(format!("Host access · {}", permission.label));
            if permission.warning {
                access = access.text_color(self.palette.warning);
            }
            panel = panel.child(access);
        } else if chosen.as_ref().is_none_or(|value| value.harness.is_none()) {
            panel = panel.child(self.note(format!("Host access · {}", template.mode)));
        }
        if c.draft.pending.is_some() || !self.peer.manage() {
            return panel;
        }
        if c.loading_profiles.is_some() {
            return panel.child(self.note("Loading host profiles…"));
        }
        if current.is_none() && chosen.is_none() {
            return panel.child(self.note("Only the host template is available."));
        }
        let key = c.key.clone();
        let disabled = !self.can_act() || c.picking.is_some();
        panel = panel.child(
            Button::new("launch-options")
                .small()
                .ghost()
                .label(if c.options_open {
                    "Done"
                } else {
                    "Profile, model and effort"
                })
                .disabled(disabled)
                .on_click(cx.listener(move |this, _, _, cx| {
                    if let Some(c) = this
                        .composer
                        .as_mut()
                        .filter(|c| c.key == key && c.draft.pending.is_none())
                    {
                        c.options_open = !c.options_open;
                        if c.options_open {
                            this.load_profiles(cx);
                        }
                        cx.notify();
                    }
                })),
        );
        if !c.options_open {
            return panel;
        }
        let mut list = div()
            .id("launch-list")
            .max_h(px(150.))
            .overflow_y_scroll()
            .flex()
            .flex_col()
            .gap_1();
        let option =
            |id: String, title: String, value: Option<Choice>, active: bool, available: bool| {
                let key = c.key.clone();
                let revision = view.revision.clone();
                Button::new(id)
                    .small()
                    .ghost()
                    .label(title)
                    .selected(active)
                    .disabled(disabled || !available)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.choose(&key, &revision, value.clone(), cx)
                    }))
            };
        let source_name = view
            .catalogs
            .profiles
            .iter()
            .find(|p| p.current)
            .map_or(template.provider.as_str(), |p| p.name.as_str());
        list = list.child(option(
            "host-default".into(),
            format!("Use host template · {source_name} · {}", template.model),
            None,
            chosen.is_none(),
            true,
        ));
        for (i, p) in view.catalogs.profiles.iter().enumerate() {
            if p.current {
                continue;
            }
            let value = p.catalog.as_ref().map(|cat| Choice {
                revision: view.revision.clone(),
                harness: Some(cat.revision.clone()),
                selection: cat.selection.clone(),
            });
            let enabled = value
                .as_ref()
                .is_some_and(|v| view.catalogs.target(v).is_some());
            let name = if p.name == p.provider {
                p.name.clone()
            } else {
                format!("{} · {}", p.name, p.provider)
            };
            let label = if enabled {
                name
            } else {
                format!("{name} · Unavailable on host")
            };
            list = list.child(option(
                format!("profile-{i}"),
                label,
                value,
                profile.is_some_and(|current| current == p),
                enabled,
            ));
        }
        let Some(cat) = target.filter(|t| t.editable) else {
            return panel.child(list.child(
                self.note("Select an available profile or review the provider on the host."),
            ));
        };

        let choice = |selection| {
            Some(Choice {
                revision: view.revision.clone(),
                harness: chosen.as_ref().and_then(|v| v.harness.clone()),
                selection,
            })
        };
        panel.child(
            self.model_options(list, cat, selected, |id, title, value, active| {
                option(id, title, choice(value), active, true)
            }),
        )
    }
}
