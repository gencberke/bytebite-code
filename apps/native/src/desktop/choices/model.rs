//! The model and options popover of one conversation. It lives while the
//! popover is open. Only show an effort control for the model and provider
//! instance confirmed by the engine.
use super::*;
use bytebite_code_contracts::ModelInfo;
use gpui_component::input::{Escape, Input, InputState, MoveDown, MoveUp};

mod effort;
mod providers;
use effort::Effort;
use providers::unavailable;

pub(in crate::desktop) use effort::effort_label;

type Cx<'a> = Context<'a, Picker>;

pub(in crate::desktop) struct Picker {
    services: Services,
    conversation: Entity<Conversation>,
    search: Entity<InputState>,
    _listen: Subscription,
    cursor: usize,
    scroll: ScrollHandle,
    preview: Option<String>,
    target: Option<Target>,
    effort: Option<Effort>,
}

/// What the popover cannot do itself, because it leads out of it.
enum PickerEvent {
    // The chosen model has no options left to set.
    Finished,
    // An explicit provider choice ends the automatic one.
    ProviderPicked,
    ManageProviders,
}

impl EventEmitter<PickerEvent> for Picker {}

fn matches_model(model: &ModelInfo, query: &str) -> bool {
    let name = format!("{} {}", model.label, model.id).to_lowercase();
    query.split_whitespace().all(|word| name.contains(word))
}

fn navigate(current: usize, count: usize, previous: bool) -> usize {
    if count == 0 {
        return 0;
    }
    let current = current.min(count - 1);
    if previous {
        (current + count - 1) % count
    } else {
        (current + 1) % count
    }
}

/// Models from different accounts may have identical provider and model IDs.
#[derive(Clone)]
struct Target {
    instance: String,
    model: String,
}

impl Target {
    fn resolve<'a>(&self, instance: &str, models: &'a [ModelInfo]) -> Option<&'a ModelInfo> {
        if self.instance != instance {
            return None;
        }
        models.iter().find(|model| model.id == self.model)
    }

    fn settings<'a>(
        &self,
        check: &'a ProviderCheck,
        selection: &ModelSelection,
    ) -> Option<&'a ModelInfo> {
        if self.model != selection.model || unavailable(check).is_some() {
            return None;
        }
        self.resolve(
            &check.provider_instance,
            &check.availability.as_ref()?.models,
        )
        .filter(|m| m.efforts.len() > 1)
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
        let picker = cx.new(|cx| Picker::new(conversation, &self.focus, window, cx));
        cx.observe(&picker, |_, _, cx| cx.notify()).detach();
        cx.subscribe_in(&picker, window, |this, _, event, window, cx| match event {
            PickerEvent::Finished => {
                if this.dismiss(cx) {
                    this.focus_editor(window, cx);
                }
            }
            PickerEvent::ProviderPicked => {
                this.launch.update(cx, |launch, _| launch.provider.picked())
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
                    this.cursor = 0;
                    this.scroll.scroll_to_item(0);
                    cx.notify();
                }
                InputEvent::PressEnter { shift: false, .. } => {
                    if let Some(check) = this.check(cx)
                        && let Some(model) = this.results(check, cx).get(this.cursor)
                    {
                        let target = Target {
                            instance: check.provider_instance.clone(),
                            model: model.id.clone(),
                        };
                        this.pick_model(&target, cx);
                    }
                }
                _ => {}
            }
        });
        let tab = conversation.read(cx);
        let searchable = tab.check(cx).filter(|check| {
            unavailable(check).is_none()
                && (tab.session.is_none()
                    || (check.catalog_revision.is_some()
                        && tab.summary(cx).is_none_or(|s| s.archive.is_none())))
        });
        let mut target = None;
        if let (Some(check), Some(selection)) = (searchable, tab.selection(cx))
            && check.availability.as_ref().is_some_and(|a| {
                a.models
                    .iter()
                    .any(|model| model.id == selection.model && model.efforts.len() > 1)
            })
        {
            target = Some(Target {
                instance: check.provider_instance.clone(),
                model: selection.model.clone(),
            });
        } else if searchable.is_some() {
            search.update(cx, |input, cx| input.focus(window, cx));
        } else {
            // A notice has no search field. Keep Escape on the rendered
            // desktop while the user inspects an unavailable account.
            desktop.focus(window, cx);
        }
        Self {
            services: conversation.read(cx).services.clone(),
            conversation,
            search,
            _listen: listen,
            cursor: 0,
            scroll: ScrollHandle::new(),
            preview: None,
            target,
            effort: None,
        }
    }

    fn check<'a>(&self, cx: &'a App) -> Option<&'a ProviderCheck> {
        self.conversation.read(cx).check(cx)
    }

    fn selection<'a>(&self, cx: &'a App) -> Option<&'a ModelSelection> {
        self.conversation.read(cx).selection(cx)
    }

    fn show_models(&mut self, window: &mut Window, cx: &mut Cx) {
        self.target = None;
        self.effort = None;
        self.preview = None;
        self.cursor = 0;
        self.scroll.scroll_to_item(0);
        self.search.update(cx, |input, cx| {
            input.set_value("", window, cx);
            input.focus(window, cx);
        });
        cx.notify();
    }

    fn results<'a>(&self, check: &'a ProviderCheck, cx: &App) -> Vec<&'a ModelInfo> {
        let query = self.search.read(cx).value().to_lowercase();
        check
            .availability
            .iter()
            .flat_map(|a| &a.models)
            .filter(|m| matches_model(m, &query))
            .collect()
    }

    /// Runs while the popover is drawn, not on each change. A message receipt
    /// can bind the Session before its summary arrives, and a recheck can
    /// settle between two frames. Following every step would close the effort
    /// control and move focus for a state that is never on screen.
    fn sync(&mut self, window: &mut Window, cx: &mut Cx) {
        if let Some(instance) = &self.preview
            && self
                .services
                .model
                .read(cx)
                .check(instance)
                .is_none_or(|check| unavailable(check).is_none())
        {
            self.show_models(window, cx);
        }
        if let (Some(target), Some(check), Some(selection)) =
            (&self.target, self.check(cx), self.selection(cx))
            && let Some(model) = target.settings(check, selection)
        {
            let (model, selection) = (model.clone(), selection.clone());
            Effort::sync(&mut self.effort, &model, &selection, window, cx);
        } else if self.effort.is_some() {
            self.show_models(window, cx);
        }
    }

    fn pick_model(&mut self, target: &Target, cx: &mut Cx) {
        let Some(check) = self.check(cx) else {
            return;
        };
        if unavailable(check).is_some() || self.preview.is_some() || self.effort.is_some() {
            return;
        }
        let Some(model) = check
            .availability
            .as_ref()
            .and_then(|a| target.resolve(&check.provider_instance, &a.models))
        else {
            return;
        };
        let settings = model.efforts.len() > 1;
        let tab = self.conversation.read(cx);
        if !tab.selection(cx).is_some_and(|s| s.model == model.id)
            || self
                .services
                .submissions
                .read(cx)
                .configuration
                .blocked(tab.session.as_deref())
                .is_some()
        {
            // A model change without an effort restores the model's own last effort.
            let selection = ModelSelection {
                provider: check.provider.clone(),
                model: model.id.clone(),
                effort: None,
            };
            let Some(command) = tab.selection_command(selection, cx) else {
                return;
            };
            if !self
                .services
                .submissions
                .send(Purpose::WorkSettings, command, cx)
            {
                return;
            }
        }
        if settings {
            self.target = Some(target.clone());
            cx.notify();
        } else {
            cx.emit(PickerEvent::Finished);
        }
    }

    fn move_model(&mut self, count: usize, previous: bool, cx: &mut Cx) {
        if self.search.read(cx).is_composing() {
            return;
        }
        self.cursor = navigate(self.cursor, count, previous);
        self.scroll
            .scroll_to_item(if self.cursor == 0 { 0 } else { self.cursor + 1 });
        cx.stop_propagation();
        cx.notify();
    }

    fn model_list(
        &self,
        check: &ProviderCheck,
        escape: impl Fn(&Escape, &mut Window, &mut App) + 'static,
        p: Palette,
        cx: &Cx,
    ) -> Div {
        let models = self.results(check, cx);
        let count = models.len();
        let mut list = column()
            .id("model-list")
            .max_h(px(300.))
            .overflow_y_scroll()
            .track_scroll(&self.scroll)
            .p(px(4.));
        if models.is_empty() {
            let empty = if check
                .availability
                .as_ref()
                .is_some_and(|a| !a.models.is_empty())
            {
                "No model matches."
            } else {
                "No models available yet."
            };
            list = list.child(row().justify_center().h(px(64.)).child(empty));
        } else {
            list = list.child(
                caption(self.instance_label(check, cx), p)
                    .h(px(26.))
                    .pt(px(6.))
                    .px(px(8.))
                    .truncate()
                    .flex_shrink_0(),
            );
        }
        let selected = self.selection(cx);
        for (index, model) in models.into_iter().enumerate() {
            let target = Target {
                instance: check.provider_instance.clone(),
                model: model.id.clone(),
            };
            let checked = selected.is_some_and(|s| s.model == model.id);
            list = list.child(
                action(
                    format!("model-{}", model.id),
                    model.label.clone(),
                    p,
                    cx,
                    move |this, _, cx| this.pick_model(&target, cx),
                )
                .px(px(8.))
                .w_full()
                .gap(px(8.))
                .rounded(px(8.))
                .when(index == self.cursor.min(count.saturating_sub(1)), |el| {
                    el.bg(p.hover)
                })
                .on_mouse_move(cx.listener(move |this, _, _, cx| {
                    if this.cursor != index {
                        this.cursor = index;
                        cx.notify();
                    }
                }))
                .child(sidebar::provider_mark(
                    &check.provider,
                    cx.global::<Appearance>().preferences.provider_colors,
                    p,
                ))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .truncate()
                        .child(model.label.clone()),
                )
                .when(checked, |el| el.child(mark("check", 16., p.foreground))),
            );
        }
        let field = row()
            .h(px(36.))
            .px(px(12.))
            .gap(px(8.))
            .border_b_1()
            .border_color(p.border)
            .capture_action(
                cx.listener(move |this, _: &MoveUp, _, cx| this.move_model(count, true, cx)),
            )
            .capture_action(
                cx.listener(move |this, _: &MoveDown, _, cx| this.move_model(count, false, cx)),
            )
            .capture_action(escape)
            .on_action(|_: &gpui_component::input::Enter, _, cx| cx.stop_propagation())
            .child(mark("search", 16., p.muted))
            .child(
                div().flex_1().min_w_0().child(
                    Input::new(&self.search)
                        .aria_label("Search models")
                        .appearance(false)
                        .px_0()
                        .bordered(false)
                        .focus_bordered(false)
                        .w_full()
                        .text_size(px(p.ui_size))
                        .text_color(p.foreground),
                ),
            );
        column().child(field).child(list)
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
        let tab = self.conversation.read(cx);
        let locked = tab.session.is_some();
        let mut content = column().flex_1();
        let preview = self
            .preview
            .as_deref()
            .and_then(|id| self.services.model.read(cx).check(id));
        if let Some(check) = preview.or_else(|| tab.check(cx)) {
            if let Some(reason) = unavailable(check) {
                content = content
                    .p(px(12.))
                    .gap(px(4.))
                    .child(self.instance_label(check, cx))
                    .child(caption(reason.to_owned(), p));
            } else if tab.summary(cx).is_some_and(|s| s.archive.is_some()) {
                content = content
                    .child(caption("Restore this session to change its model.", p).p(px(12.)));
            } else if locked && check.catalog_revision.is_none() {
                content = content.child(
                    caption("Check provider availability before changing models.", p).p(px(12.)),
                );
            } else if let Some(effort) = &self.effort {
                content = content.child(effort.panel(check, p, cx));
            } else {
                content = content.child(self.model_list(check, escape, p, cx));
                if locked {
                    content = content.child(
                        row()
                            .gap(px(6.))
                            .border_t_1()
                            .border_color(p.border)
                            .px(px(12.))
                            .py(px(8.))
                            .child(mark("lock", 12., p.muted))
                            .child(caption("Start a new session to use another harness.", p)),
                    );
                }
            }
        } else {
            content = content.child(caption("No models available yet.", p).p(px(12.)));
        }
        if !locked && preview.is_none() {
            content = content.children(project_default);
        }
        panel(p)
            .w(px(368.))
            .p_0()
            .gap_0()
            .flex_row()
            .overflow_hidden()
            .child(self.instance_rail(locked, p, cx))
            .child(content)
    }
}

#[cfg(test)]
mod tests {
    use super::{ModelInfo, Target, matches_model, navigate};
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
        };
        let catalog = [model("small"), model("large")];
        assert_eq!(target.resolve("work", &catalog), Some(&catalog[1]));
        assert!(target.resolve("personal", &catalog).is_none());
        assert!(target.resolve("work", &catalog[..1]).is_none());
    }

    #[::core::prelude::v1::test]
    fn model_search_combines_display_name_and_provider_id() {
        let model = ModelInfo {
            id: "vendor/v5".into(),
            label: "Sonnet".into(),
            efforts: vec![],
            default_effort: String::new(),
            is_default: false,
        };
        assert!(matches_model(&model, "son v5"));
        assert!(!matches_model(&model, "son v4"));
        assert_eq!(navigate(0, 3, true), 2);
        assert_eq!(navigate(2, 3, false), 0);
        assert_eq!(navigate(3, 0, true), 0);
    }
}
