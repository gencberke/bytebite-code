use super::*;
use bytebite_code_contracts::{
    ModelInfo, PermissionLevel, TITLE_MODEL_SETTING_KEY as TITLE, TitleModelSelection as Selection,
};

fn available_models(check: &ProviderCheck) -> &[ModelInfo] {
    match check.availability.as_ref() {
        Some(catalog)
            if !check.checking
                && check.error.is_none()
                && check.capabilities.title_generation == Some(true)
                && check
                    .catalog_revision
                    .as_deref()
                    .is_some_and(|s| !s.is_empty())
                && catalog.compatibility.refusal().is_none()
                && catalog.title_unavailable_reason.is_none() =>
        {
            &catalog.models
        }
        _ => &[],
    }
}

fn choice(check: &ProviderCheck, model: &ModelInfo) -> Selection {
    Selection {
        provider_instance: check.provider_instance.clone(),
        model: model.id.clone(),
        effort: (!model.efforts.is_empty()).then(|| model.default_effort.clone()),
    }
}

fn current_model<'a>(checks: &'a [ProviderCheck], saved: &Selection) -> Option<&'a ModelInfo> {
    let check = checks
        .iter()
        .find(|c| c.provider_instance == saved.provider_instance)?;
    available_models(check).iter().find(|m| m.id == saved.model)
}

fn effort_label(effort: &str) -> String {
    if effort == "xhigh" {
        return "Extra high".into();
    }
    let mut chars = effort.chars();
    chars.next().map_or_else(String::new, |first| {
        format!("{}{}", first.to_uppercase(), chars.as_str())
    })
}

impl Preferences {
    pub(in crate::preferences) fn permission_detail(
        &self,
        description: &str,
        selected: &str,
        saved: Option<&str>,
        full_access_possible: bool,
    ) -> Div {
        let level = match selected {
            "read-only" => Some(PermissionLevel::ReadOnly),
            "approval-required" => Some(PermissionLevel::ApprovalRequired),
            "auto" => Some(PermissionLevel::Auto),
            "full-access" => Some(PermissionLevel::FullAccess),
            _ => None,
        };
        let mut lines = column().gap_1().child(self.note(description.to_owned()));
        if let Some(saved) = saved {
            lines = lines.child(self.note(format!("Last confirmed: {saved}.")));
        }
        let modes = ["Codex", "Claude", "Antigravity", "OpenCode"]
            .into_iter()
            .filter_map(|provider| {
                let catalog = self
                    .checks
                    .iter()
                    .filter(|c| c.provider == provider)
                    .find_map(|c| c.work_mode_catalog.as_ref())?;
                let modes = &catalog.runtime_modes;
                let selected = level
                    .and_then(|level| {
                        modes.iter().find(|m| m.level == level).or_else(|| {
                            modes
                                .iter()
                                .find(|m| m.level == PermissionLevel::ApprovalRequired)
                        })
                    })
                    .or_else(|| {
                        modes
                            .iter()
                            .find(|m| m.id == catalog.default_modes.runtime_mode)
                    })?;
                Some(format!("{provider}: {}", selected.label))
            })
            .collect::<Vec<_>>();
        if !modes.is_empty() {
            let modes = modes.join(" · ");
            lines = lines.child(self.note(if saved.is_some() {
                format!("Preview: {modes}")
            } else {
                modes
            }));
        }
        if level == Some(PermissionLevel::FullAccess) || full_access_possible {
            lines = lines.child(self.note("With Full access, agents edit files and run commands without asking first. Use it only for workspaces you trust.").text_color(self.palette.warning));
        }
        lines
    }

    fn title_name(&self, check: &ProviderCheck, model: &str) -> String {
        let name = self
            .profiles
            .iter()
            .find(|p| p.provider_instance == check.provider_instance)
            .map_or("Default", |profile| profile.display_name.as_str());
        format!("{} · {name} · {model}", check.provider)
    }

    fn save_title(&mut self, selected: Selection, revision: Option<&str>, cx: &mut Context<Self>) {
        let current = self.checks.iter().any(|c| {
            c.provider_instance == selected.provider_instance
                && c.catalog_revision.as_deref() == revision
        }) && current_model(&self.checks, &selected).is_some_and(|model| {
            selected
                .effort
                .as_ref()
                .is_none_or(|e| model.efforts.contains(e))
        });
        if !current {
            self.notice =
                Some("The title model changed. Choose an available model and effort.".into());
            cx.notify();
            return;
        }
        self.save(TITLE, json!(selected), cx);
    }

    pub(in crate::preferences) fn title_settings(&self, cx: &Context<Self>) -> Div {
        let saved = serde_json::from_value::<Selection>(self.value(TITLE).clone())
            .ok()
            .filter(|s| !s.provider_instance.trim().is_empty() && !s.model.trim().is_empty());
        let check = saved.as_ref().and_then(|s| {
            self.checks
                .iter()
                .find(|c| c.provider_instance == s.provider_instance)
        });
        let selected = saved.as_ref().and_then(|s| current_model(&self.checks, s));
        let busy = self.general_state.saving(TITLE);
        let mut models = vec![(None, "No title model".to_owned(), !busy)];
        let mut active = None;
        let mut notice = "New sessions use their first message as a title.".to_string();
        if let Some(saved) = &saved {
            if selected.is_none() {
                let label = check.map_or_else(
                    || format!("{} · {}", saved.provider_instance, saved.model),
                    |c| self.title_name(c, &saved.model),
                );
                active = Some((saved.clone(), None));
                models.push((active.clone(), format!("Unavailable · {label}"), false));
            }
            let reason = check
                .and_then(|c| c.availability.as_ref())
                .and_then(|a| a.title_unavailable_reason.as_deref());
            notice = if let Some(reason) = reason {
                format!("{reason} {notice}")
            } else if selected.is_none_or(|m| {
                saved
                    .effort
                    .as_ref()
                    .is_some_and(|e| !m.efforts.contains(e))
            }) {
                format!("The selected model or effort is unavailable. {notice}")
            } else {
                "If this model is unavailable, the first message supplies the title. Manual titles are preserved.".into()
            };
        }
        for check in &self.checks {
            for model in available_models(check) {
                let next = choice(check, model);
                let value = Some((next.clone(), check.catalog_revision.clone()));
                if saved.as_ref().is_some_and(|s| {
                    s.provider_instance == next.provider_instance && s.model == next.model
                }) {
                    active = value.clone();
                }
                models.push((value, self.title_name(check, &model.label), !busy));
            }
        }
        let picker = self.select_control(
            "Title model",
            224.,
            active,
            models,
            cx,
            |this, selected, cx| {
                if let Some((choice, revision)) = selected {
                    this.save_title(choice, revision.as_deref(), cx);
                } else {
                    this.send(
                        Command::ClearSetting {
                            command_id: id(),
                            key: TITLE.into(),
                        },
                        cx,
                    );
                }
            },
        );
        let mut card = self.card().child(self.row(
            "Title model",
            "Names sessions. Your conversations keep their own model.",
            picker,
        ));
        if let (Some(model), Some(saved), Some(check)) = (selected, saved, check)
            && !model.efforts.is_empty()
        {
            let selected = saved
                .effort
                .clone()
                .unwrap_or_else(|| model.default_effort.clone());
            let revision = check.catalog_revision.clone();
            let mut efforts = model
                .efforts
                .iter()
                .map(|e| (e.clone(), effort_label(e), !busy))
                .collect::<Vec<_>>();
            if !model.efforts.contains(&selected) {
                efforts.insert(
                    0,
                    (
                        selected.clone(),
                        format!("{} (unavailable)", effort_label(&selected)),
                        false,
                    ),
                );
            }
            let effort = self.select_control(
                "Title reasoning effort",
                224.,
                selected,
                efforts,
                cx,
                move |this, effort, cx| {
                    if serde_json::from_value::<Selection>(this.value(TITLE).clone())
                        .ok()
                        .as_ref()
                        == Some(&saved)
                    {
                        this.save_title(
                            Selection {
                                effort: Some(effort),
                                ..saved.clone()
                            },
                            revision.as_deref(),
                            cx,
                        );
                    }
                },
            );
            card = card.child(self.row("Title reasoning effort", "", effort));
        }
        self.section(
            "Session titles",
            card.child(self.note(notice).px_4().py_2()),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[::core::prelude::v1::test]
    fn a_stale_catalog_never_redirects_titles_to_another_accounts_matching_model() {
        let mut check:ProviderCheck=serde_json::from_value(json!({
            "providerInstance":"work","provider":"Codex","catalogRevision":"rev",
            "capabilities":bytebite_code_contracts::ProviderCapabilities{title_generation:Some(true),..Default::default()},
            "checkRequired":true,"checking":false,"availability":{
                "executable":"codex","version":"1","models":[{"id":"m","label":"M","efforts":[],"defaultEffort":"","isDefault":true}]
            }
        })).unwrap();
        let selection = choice(&check, &available_models(&check)[0]);
        assert_eq!(selection.effort, None);
        let mut other = check.clone();
        other.provider_instance = "personal".into();
        check.checking = true;
        assert!(current_model(&[check.clone(), other], &selection).is_none());
        check.checking = false;
        check
            .availability
            .as_mut()
            .unwrap()
            .title_unavailable_reason = Some("Sign in".into());
        assert!(available_models(&check).is_empty());
    }
}
