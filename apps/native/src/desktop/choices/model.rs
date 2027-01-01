//! The model and options popover of one conversation. It lives while the
//! popover is open. It opens on the effort of the model in use; the model's
//! name leads to the list (D-106). Only show an effort control for the model
//! and provider instance confirmed by the engine.
use super::*;
use bytebite_code_contracts::{HiddenModels, ModelInfo, ModelMode, hidden_models_setting_key};
use gpui_component::input::{Escape, InputState};

mod current;
mod effort;
mod list;
#[cfg(all(test, feature = "driver", target_os = "macos"))]
mod pictures;
mod providers;
use effort::{Effort, tunable};
use list::Row;
use providers::{Column, unavailable};

pub(in crate::desktop) use effort::effort_label;

/// A model as it is set: its name, its effort and the modes that are on.
pub(in crate::desktop) fn selection_label(name: &str, selection: &ModelSelection) -> String {
    let effort = selection.effort.as_deref().filter(|e| !e.is_empty());
    let mut label = name.to_owned();
    for part in effort
        .map(effort_label)
        .into_iter()
        .chain(selection.modes.iter().map(|mode| mode.label().to_owned()))
    {
        label += " · ";
        label += &part;
    }
    label
}

type Cx<'a> = Context<'a, Picker>;

/// The approved card, with room beside it for the provider column.
const WIDTH: f32 = 288.;

pub(in crate::desktop) struct Picker {
    services: Services,
    conversation: Entity<Conversation>,
    launch: Entity<workspace::Launch>,
    search: Entity<InputState>,
    _listen: Subscription,
    rows: Vec<Row>,
    /// What the rows were last made from.
    made_from: Option<list::Source>,
    /// Always on a row that takes it, if there is one.
    cursor: usize,
    /// The next rows answer something else, so the cursor starts at the first.
    restart: bool,
    list: ListState,
    column: Column,
    target: Option<Target>,
    /// The user came to the effort by choosing a model.
    chosen: bool,
    effort: Option<Effort>,
    /// How wide the button was that opened the card.
    opener: Option<Pixels>,
}

/// What the popover cannot do itself, because it leads out of it.
enum PickerEvent {
    // The chosen model has no options left to set.
    Finished,
    ManageProviders,
}

impl EventEmitter<PickerEvent> for Picker {}

/// Models from different accounts may have identical provider and model IDs.
#[derive(Clone, PartialEq, Debug)]
struct Target {
    instance: SharedString,
    model: SharedString,
}

impl Target {
    fn is(&self, instance: &str, model: &str) -> bool {
        self.instance.as_ref() == instance && self.model.as_ref() == model
    }

    fn resolve<'a>(&self, instance: &str, models: &'a [ModelInfo]) -> Option<&'a ModelInfo> {
        models.iter().find(|model| self.is(instance, &model.id))
    }

    fn settings<'a>(
        &self,
        check: &'a ProviderCheck,
        selection: &ModelSelection,
    ) -> Option<&'a ModelInfo> {
        if self.model.as_ref() != selection.model || unavailable(check).is_some() {
            return None;
        }
        self.resolve(
            &check.provider_instance,
            &check.availability.as_ref()?.models,
        )
        .filter(|model| tunable(model))
    }
}

impl Desktop {
    pub(in crate::desktop) fn open_model_picker(
        &mut self,
        key: TabId,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let conversation = self.tabs[&key].clone();
        let launch = self.launch.clone();
        let picker = cx.new(|cx| Picker::new(conversation, launch, &self.focus, window, cx));
        cx.observe(&picker, |_, _, cx| cx.notify()).detach();
        cx.subscribe_in(&picker, window, |this, _, event, window, cx| match event {
            PickerEvent::Finished => {
                if this.dismiss(cx) {
                    this.focus_editor(window, cx);
                }
            }
            PickerEvent::ManageProviders => this.show_settings(true, window, cx),
        })
        .detach();
        self.model_picker = Some(picker);
    }
}

impl Picker {
    fn new(
        conversation: Entity<Conversation>,
        launch: Entity<workspace::Launch>,
        desktop: &FocusHandle,
        window: &mut Window,
        cx: &mut Cx,
    ) -> Self {
        let search = cx.new(|cx| InputState::new(window, cx).placeholder("Search models"));
        let listen = cx.subscribe_in(&search, window, |this, _, event: &InputEvent, _, cx| {
            let key = this.conversation.read(cx).key;
            if this.services.window_state.read(cx).popover != Some(Popover::Model(key)) {
                return;
            }
            match event {
                InputEvent::Change => {
                    this.restart = true;
                    cx.notify();
                }
                InputEvent::PressEnter { shift: false, .. } => this.pick_row(this.cursor, cx),
                _ => {}
            }
        });
        let column = Column::new(window, cx);
        let mut picker = Self {
            services: conversation.read(cx).services.clone(),
            conversation,
            launch,
            search,
            _listen: listen,
            rows: vec![],
            made_from: None,
            cursor: 0,
            restart: false,
            list: ListState::new(0, ListAlignment::Top, list::OVERDRAW),
            column,
            target: None,
            chosen: false,
            effort: None,
            opener: None,
        };
        let usable = picker
            .check(cx)
            .filter(|check| unavailable(check).is_none() && picker.refusal(cx).is_none());
        if let (Some(check), Some(selection)) = (usable, picker.selection(cx)) {
            let target = Target {
                instance: check.provider_instance.clone().into(),
                model: selection.model.clone().into(),
            };
            picker.target = target
                .settings(check, selection)
                .is_some()
                .then_some(target);
        }
        if picker.target.is_none() {
            if picker.refusal(cx).is_none() {
                let search = picker.search.clone();
                search.update(cx, |input, cx| input.focus(window, cx));
            } else {
                // A notice has no search field. Keep Escape on the rendered
                // desktop while the user reads it.
                desktop.focus(window, cx);
            }
            picker.open_list(cx);
        }
        picker
    }

    /// Where the card stands. Its button names the choice, so each one moves the button's left
    /// edge. The right edge stays, and the card keeps its distance from that.
    pub(in crate::desktop) fn stand(&mut self, button: Bounds<Pixels>) -> Bounds<Pixels> {
        let width = *self.opener.get_or_insert(button.size.width);
        Bounds::from_corners(
            point(button.right() - width, button.top()),
            button.bottom_right(),
        )
    }

    fn check<'a>(&self, cx: &'a App) -> Option<&'a ProviderCheck> {
        self.conversation.read(cx).check(cx)
    }

    fn selection<'a>(&self, cx: &'a App) -> Option<&'a ModelSelection> {
        self.conversation.read(cx).selection(cx)
    }

    /// A started Session keeps its provider (D-6).
    fn locked(&self, cx: &App) -> bool {
        self.conversation.read(cx).session.is_some()
    }

    /// Why a started Session cannot change its model now.
    fn refusal(&self, cx: &App) -> Option<String> {
        let tab = self.conversation.read(cx);
        tab.session.as_ref()?;
        let Some(check) = tab.check(cx) else {
            return Some("No models available yet.".into());
        };
        if let Some(reason) = unavailable(check) {
            return Some(reason.to_owned());
        }
        if tab.summary(cx).is_some_and(|s| s.archive.is_some()) {
            return Some("Restore this session to change its model.".into());
        }
        check
            .catalog_revision
            .is_none()
            .then(|| "Check provider availability before changing models.".into())
    }

    fn show_models(&mut self, window: &mut Window, cx: &mut Cx) {
        self.target = None;
        self.effort = None;
        self.chosen = false;
        self.search.update(cx, |input, cx| {
            input.set_value("", window, cx);
            input.focus(window, cx);
        });
        self.open_list(cx);
        cx.notify();
    }

    /// Runs while the popover is drawn, not on each change. A message receipt
    /// can bind the Session before its summary arrives, and a recheck can
    /// settle between two frames. Following every step would close the effort
    /// control and move focus for a state that is never on screen.
    fn sync(&mut self, window: &mut Window, cx: &mut Cx) {
        if let (Some(target), Some(check), Some(selection)) =
            (&self.target, self.check(cx), self.selection(cx))
            && let Some(model) = target.settings(check, selection)
        {
            let (model, selection) = (model.clone(), selection.clone());
            let chosen = self.chosen;
            let sending = {
                let configuration = &self.services.submissions.read(cx).configuration;
                configuration.sending(self.conversation.read(cx).session.as_deref())
            };
            Effort::sync(
                &mut self.effort,
                &model,
                &selection,
                chosen,
                sending,
                window,
                cx,
            );
        } else if self.effort.is_some() {
            self.show_models(window, cx);
        }
        if self.effort.is_some() {
            self.column.put_away();
        } else {
            self.sync_rows(cx);
        }
    }

    fn pick_model(&mut self, target: &Target, cx: &mut Cx) {
        if self.effort.is_some() {
            return;
        }
        let Some(check) = self.services.model.read(cx).check(&target.instance) else {
            return;
        };
        if unavailable(check).is_some() {
            return;
        }
        let Some(model) = check
            .availability
            .as_ref()
            .and_then(|a| target.resolve(&check.provider_instance, &a.models))
        else {
            return;
        };
        let settings = tunable(model);
        let provider = check.provider.clone();
        let tab = self.conversation.read(cx);
        let drafting = tab.session.is_none();
        let current = tab
            .check(cx)
            .is_some_and(|c| target.instance.as_ref() == c.provider_instance);
        if !current && !drafting {
            return;
        }
        let configuration = &self.services.submissions.read(cx).configuration;
        if drafting && configuration.retry_provider() {
            // The place or the provider chosen before did not take. It is
            // tried again with this provider, and then a model can follow.
            self.launch.update(cx, |launch, _| launch.provider.picked());
            self.services.submissions.send(
                Purpose::WorkSettings,
                Command::SelectProvider {
                    command_id: id(),
                    provider_instance: target.instance.to_string(),
                },
                cx,
            );
            return;
        }
        let used = tab
            .selection(cx)
            .is_some_and(|s| s.model == target.model.as_ref());
        let blocked = configuration.blocked(tab.session.as_deref()).is_some();
        let sent = if !current || !used || blocked {
            // A model change without an effort restores the model's own last
            // effort. Every mode spends more, so none follows to another model.
            let selection = ModelSelection {
                provider,
                model: target.model.to_string(),
                effort: None,
                modes: vec![],
            };
            let instance = (!current).then_some(target.instance.as_ref());
            let command = tab.selection_command(selection, instance, cx);
            command.is_some_and(|command| {
                self.services
                    .submissions
                    .send(Purpose::WorkSettings, command, cx)
            })
        } else {
            true
        };
        if !sent {
            return;
        }
        if drafting {
            // An explicit choice ends the automatic one.
            self.launch.update(cx, |launch, _| launch.provider.picked());
        }
        if settings {
            self.target = Some(target.clone());
            self.chosen = true;
            cx.notify();
        } else {
            cx.emit(PickerEvent::Finished);
        }
    }

    /// The window owns Escape, which can also end text composition or a
    /// repeated press, and the default of the draft's project.
    pub(in crate::desktop) fn contents(
        &mut self,
        project_default: Option<Div>,
        escape: impl Fn(&Escape, &mut Window, &mut App) + 'static,
        p: Palette,
        window: &mut Window,
        cx: &mut Cx,
    ) -> Div {
        self.sync(window, cx);
        let locked = self.locked(cx);
        let mut content = column();
        let refusal = self.refusal(cx);
        let mut filter = None;
        if let Some(reason) = refusal {
            if let Some(check) = self.check(cx) {
                content = content.child(self.instance_label(check, cx));
            }
            content = content.p(px(12.)).gap(px(4.)).child(caption(reason, p));
        } else if let (Some(effort), Some(check)) = (&self.effort, self.check(cx)) {
            let on = self.selection(cx).map_or(vec![], |s| s.modes.clone());
            content = content.child(effort.panel(check, &on, p, window, cx));
        } else {
            filter = self.provider_filter(p, cx);
            content = content.child(self.model_list(escape, p, cx));
            if locked {
                content = content.child(
                    row()
                        .gap(px(6.))
                        .border_t_1()
                        .border_color(p.border)
                        .px(px(12.))
                        .py(px(8.))
                        .child(mark("lock", 12., p.muted))
                        .child(caption("Other providers need a new session.", p)),
                );
            }
        }
        if !locked {
            content = content.children(project_default);
        }
        // The column comes from behind the card, so the card cannot clip.
        div().relative().children(filter).child(
            panel(p)
                .relative()
                .w(px(WIDTH))
                .p_0()
                .gap_0()
                .child(content.overflow_hidden().rounded(px(11.))),
        )
    }
}

#[cfg(test)]
pub(super) mod tests {
    use super::{ModelInfo, ProviderCheck, Target};
    use serde_json::{Value, json};

    pub(in crate::desktop::choices) fn check(instance: &str, models: Value) -> ProviderCheck {
        serde_json::from_value(json!({
            "providerInstance":instance, "provider":"codex", "checkRequired":true,
            "checking":false, "error":null, "lastSuccessfulCatalog":null,
            "catalogRevision":"1", "capabilities":{
                "continuation":true, "interrupt":true, "approvals":true, "steering":true,
                "questions":true, "rollback":true, "fork":true, "attachments":true
            },
            "availability":{
                "executable":"codex", "version":"1", "models":models,
                "compatibility":{"status":"supported"}
            }
        }))
        .unwrap()
    }

    #[::core::prelude::v1::test]
    fn a_rendered_choice_survives_reordering_but_never_crosses_accounts() {
        let target = Target {
            instance: "work".into(),
            model: "large".into(),
        };
        let model = |id: &str| ModelInfo {
            id: id.into(),
            label: id.into(),
            efforts: vec![],
            default_effort: String::new(),
            is_default: false,
            modes: vec![],
            source: None,
        };
        let catalog = [model("small"), model("large")];
        assert_eq!(target.resolve("work", &catalog), Some(&catalog[1]));
        assert!(target.resolve("personal", &catalog).is_none());
        assert!(target.resolve("work", &catalog[..1]).is_none());
    }
}
