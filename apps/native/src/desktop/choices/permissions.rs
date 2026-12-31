//! Both the open menu and any system prompt belong to one work-mode snapshot.
use super::*;
use crate::desktop::menus::choice_row::{ChoiceRow, choice_menu, choice_panel};
use bytebite_code_contracts::{InteractionMode, PermissionLevel, WorkModeCatalog, WorkModeInfo};

pub(in crate::desktop) fn permission_icon(mode: &WorkModeInfo) -> &'static str {
    match mode.level {
        _ if mode.warning => "exclamation-mark-circle",
        PermissionLevel::ReadOnly => "eye",
        PermissionLevel::Auto => "shield-check",
        PermissionLevel::FullAccess => "exclamation-mark-circle",
        PermissionLevel::ApprovalRequired => "hand-raised",
    }
}

pub(in crate::desktop) fn warning(mode: &WorkModeInfo) -> bool {
    mode.warning || mode.level == PermissionLevel::FullAccess
}

/// A saved Plan keeps the last execution policy, even Full access. Selecting
/// that same policy leaves Plan and can therefore require fresh consent.
fn approved_modes(current: &WorkModes, mode: &WorkModeInfo, confirmed: bool) -> Option<WorkModes> {
    let next = WorkModes {
        runtime_mode: mode.id.clone(),
        interaction_mode: InteractionMode::Default,
    };
    (confirmed || !warning(mode) || &next == current).then_some(next)
}

#[derive(Clone, PartialEq)]
struct Target {
    epoch: String,
    active: TabId,
    generation: u64,
    session: Option<String>,
    instance: String,
    revision: Option<String>,
    current: WorkModes,
    catalog: WorkModeCatalog,
}

impl Target {
    fn read(desktop: &Desktop, key: TabId, cx: &App) -> Option<Self> {
        let tab = desktop.tab(key, cx)?;
        let check = desktop.check(key, cx)?;
        let catalog = check.work_mode_catalog.as_ref()?;
        if catalog.runtime_modes.is_empty() || tab.archive.is_some() {
            return None;
        }
        Some(Self {
            epoch: desktop.model.read(cx).snapshot.epoch.clone(),
            active: desktop.state(cx).active,
            generation: tab.generation,
            session: tab.session.clone(),
            instance: check.provider_instance.clone(),
            revision: match tab.session {
                None => Some(
                    desktop
                        .model
                        .read(cx)
                        .snapshot
                        .draft
                        .as_ref()?
                        .work_mode_revision
                        .clone(),
                ),
                Some(_) => None,
            },
            current: desktop.tab(key, cx).and_then(|t| t.work_modes(cx))?,
            catalog: catalog.clone(),
        })
    }

    fn apply(&self, desktop: &mut Desktop, key: TabId, modes: WorkModes, cx: &mut Cx) {
        if desktop.state(cx).covered()
            || !desktop.visible_conversation(key, cx)
            || Self::read(desktop, key, cx).as_ref() != Some(self)
        {
            desktop.notices.show(
                "Work settings changed. Choose permissions again.".into(),
                cx,
            );
            cx.notify();
            return;
        }
        let sent = desktop.submissions.send(
            Purpose::WorkSettings,
            Command::ConfigureWorkModes {
                command_id: id(),
                session_id: self.session.clone(),
                expected_provider_instance: self.instance.clone(),
                expected_draft_revision: self.revision.clone(),
                modes,
            },
            cx,
        );
        if sent && self.session.is_none() {
            // Switching accounts would replace the user's chosen permissions
            // with the other provider's defaults.
            desktop.initial_provider.picked();
        }
    }

    fn select(
        &self,
        desktop: &mut Desktop,
        key: TabId,
        index: usize,
        window: &mut Window,
        cx: &mut Cx,
    ) {
        let mode = &self.catalog.runtime_modes[index];
        if let Some(modes) = approved_modes(&self.current, mode, false) {
            self.apply(desktop, key, modes, cx);
            return;
        }
        if self.session.is_none() {
            desktop.initial_provider.confirming_permissions = true;
        }
        let prompt = window.prompt(
            PromptLevel::Warning,
            &format!("Allow {}?", mode.label),
            Some(&mode.description),
            &[PromptButton::cancel("Cancel"), PromptButton::new("Allow")],
            cx,
        );
        let target = self.clone();
        cx.spawn_in(window, async move |this, cx| {
            let allowed = prompt.await == Ok(1);
            let _ = this.update_in(cx, |desktop, _, cx| {
                if target.session.is_none() {
                    desktop.initial_provider.confirming_permissions = false;
                    desktop.resume_initial_provider(cx);
                }
                if allowed
                    && let Some(modes) =
                        approved_modes(&target.current, &target.catalog.runtime_modes[index], true)
                {
                    target.apply(desktop, key, modes, cx);
                }
            });
        })
        .detach();
    }
}

impl Desktop {
    pub(in crate::desktop) fn permission_picker(
        &self,
        key: TabId,
        p: Palette,
        window: &mut Window,
        cx: &mut Cx,
    ) -> Div {
        let note = |text| choice_panel(p).child(caption(text, p).p(px(8.)));
        let target = Target::read(self, key, cx);
        let saved = window.use_keyed_state(format!("permissions-target-{key}"), cx, |_, _| {
            target.clone()
        });
        if saved.read(cx) != &target {
            return note("Work settings changed. Open permissions again.");
        }
        let Some(target) = target else {
            return note("This provider has no permission controls.");
        };
        let plan = target.current.interaction_mode == InteractionMode::Plan;
        let modes = &target.catalog.runtime_modes;
        let fixed = modes.len() == 1 && !plan;
        let header = plan.then(|| {
            let label = modes.iter()
                .find(|mode| mode.id == target.current.runtime_mode)
                .map_or(target.current.runtime_mode.as_str(), |mode| mode.label.as_str());
            caption(format!("Plan is active. {label} is saved for execution. Choose a permission mode to leave Plan."), p)
                .font_weight(FontWeight::MEDIUM)
                .line_height(px(p.ui_size + 2.))
                .px(px(8.))
                .py(px(5.))
                .flex_none()
        });
        let rows = modes
            .iter()
            .map(|mode| ChoiceRow {
                id: format!("mode-{}", mode.id),
                label: mode.label.clone(),
                description: mode.description.clone(),
                icon: Some(permission_icon(mode)),
                warning: warning(mode),
                checked: (!fixed).then_some(mode.id == target.current.runtime_mode),
            })
            .collect();
        choice_menu(
            "Permissions",
            header,
            rows,
            p,
            window,
            cx,
            move |this, index, w, cx| target.select(this, key, index, w, cx),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::{InteractionMode, PermissionLevel, WorkModes, approved_modes};

    #[test]
    fn leaving_plan_for_the_retained_full_access_policy_requires_confirmation() {
        let full = PermissionLevel::FullAccess.mode();
        let plan = WorkModes {
            runtime_mode: full.id.clone(),
            interaction_mode: InteractionMode::Plan,
        };
        assert_eq!(approved_modes(&plan, &full, false), None);
        assert_eq!(
            approved_modes(&plan, &full, true),
            Some(WorkModes {
                runtime_mode: full.id,
                interaction_mode: InteractionMode::Default,
            })
        );
        let read = PermissionLevel::ReadOnly.mode();
        assert_eq!(
            approved_modes(&plan, &read, false),
            Some(WorkModes {
                runtime_mode: read.id,
                interaction_mode: InteractionMode::Default,
            })
        );
    }
}
