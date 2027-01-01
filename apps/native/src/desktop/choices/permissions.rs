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
    fn header(&self, p: Palette) -> Option<Div> {
        (self.current.interaction_mode == InteractionMode::Plan).then(|| {
            let label = self.catalog.runtime_modes.iter()
                .find(|mode| mode.id == self.current.runtime_mode)
                .map_or(self.current.runtime_mode.as_str(), |mode| mode.label.as_str());
            caption(format!("Plan is active. {label} is saved for execution. Choose a permission mode to leave Plan."), p)
                .font_weight(FontWeight::MEDIUM)
                .line_height(px(p.ui_size + 2.))
                .px(px(8.))
                .py(px(5.))
                .flex_none()
        })
    }

    fn rows(&self) -> Vec<ChoiceRow> {
        let modes = &self.catalog.runtime_modes;
        let fixed = modes.len() == 1 && self.current.interaction_mode != InteractionMode::Plan;
        modes
            .iter()
            .map(|mode| ChoiceRow {
                id: format!("mode-{}", mode.id),
                label: mode.label.clone(),
                description: mode.description.clone(),
                icon: Some(permission_icon(mode)),
                warning: warning(mode),
                checked: (!fixed).then_some(mode.id == self.current.runtime_mode),
            })
            .collect()
    }
}

impl Conversation {
    fn permission_target(&self, cx: &App) -> Option<Target> {
        let check = self.check(cx)?;
        let catalog = check.work_mode_catalog.as_ref()?;
        if catalog.runtime_modes.is_empty() || self.archive.is_some() {
            return None;
        }
        let snapshot = &self.services.model.read(cx).snapshot;
        Some(Target {
            epoch: snapshot.epoch.clone(),
            active: self.state(cx).active,
            generation: self.generation,
            session: self.session.clone(),
            instance: check.provider_instance.clone(),
            revision: match self.session {
                None => Some(snapshot.draft.as_ref()?.work_mode_revision.clone()),
                Some(_) => None,
            },
            current: self.work_modes(cx)?,
            catalog: catalog.clone(),
        })
    }

    /// `None` when the menu no longer describes this conversation.
    fn set_permissions(
        &mut self,
        target: &Target,
        modes: WorkModes,
        cx: &mut Context<Self>,
    ) -> Option<bool> {
        if self.state(cx).covered()
            || !self.visible_conversation(cx)
            || self.permission_target(cx).as_ref() != Some(target)
        {
            return None;
        }
        Some(self.services.submissions.send(
            Purpose::WorkSettings,
            Command::ConfigureWorkModes {
                command_id: id(),
                session_id: target.session.clone(),
                expected_provider_instance: target.instance.clone(),
                expected_draft_revision: target.revision.clone(),
                modes,
            },
            cx,
        ))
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
        let target = self.tab(key, cx).and_then(|tab| tab.permission_target(cx));
        let saved = window.use_keyed_state(format!("permissions-target-{key}"), cx, |_, _| {
            target.clone()
        });
        if saved.read(cx) != &target {
            return note("Work settings changed. Open permissions again.");
        }
        let Some(target) = target else {
            return note("This provider has no permission controls.");
        };
        choice_menu(
            "Permissions",
            target.header(p),
            target.rows(),
            p,
            window,
            cx,
            move |this, index, _, cx| this.choose_permissions(key, &target, index, cx),
        )
    }

    fn choose_permissions(&mut self, key: TabId, target: &Target, index: usize, cx: &mut Cx) {
        let modes = WorkModes {
            runtime_mode: target.catalog.runtime_modes[index].id.clone(),
            interaction_mode: InteractionMode::Default,
        };
        self.apply_permissions(key, target, modes, cx);
    }

    fn apply_permissions(&mut self, key: TabId, target: &Target, modes: WorkModes, cx: &mut Cx) {
        let sent = self
            .tabs
            .get(&key)
            .and_then(|view| view.update(cx, |tab, cx| tab.set_permissions(target, modes, cx)));
        if sent.is_none() {
            self.notices.show(
                "Work settings changed. Choose permissions again.".into(),
                cx,
            );
        } else if sent == Some(true) && target.session.is_none() {
            // Switching accounts would replace the user's chosen permissions
            // with the other provider's defaults.
            self.launch.update(cx, |launch, _| launch.provider.picked());
        }
        cx.notify();
    }
}
