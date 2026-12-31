//! Keep the picker scoped to its tab. Only show an effort control for the
//! model and provider instance confirmed by the engine.
use super::*;
use bytebite_code_contracts::ModelInfo;
use gpui_component::input::{Input, InputState, MoveDown, MoveUp};

mod effort;
mod providers;
use effort::Effort;
use providers::unavailable;

pub(in crate::desktop) use effort::effort_label;

pub(in crate::desktop) struct Picker {
    search: Entity<InputState>,
    _listen: Subscription,
    cursor: usize,
    scroll: ScrollHandle,
    preview: Option<String>,
    target: Option<Target>,
    effort: Option<Effort>,
}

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

impl Picker {
    fn new(key: TabId, window: &mut Window, cx: &mut Cx) -> Self {
        let search = cx.new(|cx| InputState::new(window, cx).placeholder("Search models"));
        let listen = cx.subscribe_in(
            &search,
            window,
            move |this, input, event: &InputEvent, w, cx| {
                if this.state(cx).popover != Some(Popover::Model(key)) {
                    return;
                }
                let Some(picker) = this.model_picker.as_mut().filter(|p| &p.search == input) else {
                    return;
                };
                match event {
                    InputEvent::Change => {
                        picker.cursor = 0;
                        picker.scroll.scroll_to_item(0);
                        cx.notify();
                    }
                    InputEvent::PressEnter { shift: false, .. } => {
                        let index = picker.cursor;
                        if let Some(check) = this.check(key, cx)
                            && let Some(picker) = this.model_picker.as_ref()
                            && let Some(model) = picker.results(check, cx).get(index)
                        {
                            let target = Target {
                                instance: check.provider_instance.clone(),
                                model: model.id.clone(),
                            };
                            this.pick_model(key, &target, w, cx);
                        }
                    }
                    _ => {}
                }
            },
        );
        Self {
            search,
            _listen: listen,
            cursor: 0,
            scroll: ScrollHandle::new(),
            preview: None,
            target: None,
            effort: None,
        }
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

    fn results<'a>(&self, check: &'a ProviderCheck, cx: &Cx) -> Vec<&'a ModelInfo> {
        let query = self.search.read(cx).value().to_lowercase();
        check
            .availability
            .iter()
            .flat_map(|a| &a.models)
            .filter(|m| matches_model(m, &query))
            .collect()
    }
}

impl Desktop {
    pub(in crate::desktop) fn sync_model_picker(&mut self, window: &mut Window, cx: &mut Cx) {
        let Some(Popover::Model(key)) = self.state(cx).popover else {
            return;
        };
        let mut picker = self.model_picker.take().unwrap_or_else(|| {
            let mut picker = Picker::new(key, window, cx);
            let searchable = self.check(key, cx).filter(|check| {
                unavailable(check).is_none()
                    && self.tab(key, cx).is_some_and(|tab| {
                        tab.session.is_none()
                            || (check.catalog_revision.is_some()
                                && self.summary(key, cx).is_none_or(|s| s.archive.is_none()))
                    })
            });
            if let (Some(check), Some(selection)) =
                (searchable, self.tab(key, cx).and_then(|t| t.selection(cx)))
                && check.availability.as_ref().is_some_and(|a| {
                    a.models
                        .iter()
                        .any(|model| model.id == selection.model && model.efforts.len() > 1)
                })
            {
                picker.target = Some(Target {
                    instance: check.provider_instance.clone(),
                    model: selection.model.clone(),
                });
            } else if searchable.is_some() {
                picker
                    .search
                    .update(cx, |input, cx| input.focus(window, cx));
            } else {
                // A notice has no search field. Keep Escape on the rendered
                // desktop while the user inspects an unavailable account.
                self.focus.focus(window, cx);
            }
            picker
        });
        if let Some(instance) = &picker.preview
            && self
                .model
                .read(cx)
                .check(instance)
                .is_none_or(|check| unavailable(check).is_none())
        {
            picker.show_models(window, cx);
        }
        if let (Some(target), Some(check), Some(selection)) = (
            &picker.target,
            self.check(key, cx),
            self.tab(key, cx).and_then(|t| t.selection(cx)),
        ) && let Some(model) = target.settings(check, selection)
        {
            Effort::sync(
                &mut picker.effort,
                key,
                &model.clone(),
                &selection.clone(),
                window,
                cx,
            );
        } else if picker.effort.is_some() {
            picker.show_models(window, cx);
        }
        self.model_picker = Some(picker);
    }

    fn pick_model(&mut self, key: TabId, target: &Target, window: &mut Window, cx: &mut Cx) {
        let (Some(check), Some(picker)) = (self.check(key, cx), self.model_picker.as_ref()) else {
            return;
        };
        if unavailable(check).is_some() || picker.preview.is_some() || picker.effort.is_some() {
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
        if !self
            .tab(key, cx)
            .and_then(|t| t.selection(cx))
            .is_some_and(|s| s.model == model.id)
            || self
                .submissions
                .read(cx)
                .configuration
                .blocked(self.tabs[&key].read(cx).session.as_deref())
                .is_some()
        {
            // A model change without an effort restores the model's own last effort.
            let selection = ModelSelection {
                provider: check.provider.clone(),
                model: model.id.clone(),
                effort: None,
            };
            let Some(command) = self.selection_command(key, selection, cx) else {
                return;
            };
            if !self.submissions.send(Purpose::WorkSettings, command, cx) {
                return;
            }
        }
        if settings {
            if let Some(picker) = self.model_picker.as_mut() {
                picker.target = Some(target.clone());
            }
            cx.notify();
        } else if self.dismiss(cx) {
            self.focus_editor(window, cx);
        }
    }

    fn move_model(&mut self, count: usize, previous: bool, cx: &mut Cx) {
        if let Some(picker) = self.model_picker.as_mut()
            && !picker.search.read(cx).is_composing()
        {
            picker.cursor = navigate(picker.cursor, count, previous);
            picker.scroll.scroll_to_item(if picker.cursor == 0 {
                0
            } else {
                picker.cursor + 1
            });
            cx.stop_propagation();
            cx.notify();
        }
    }

    fn model_list(
        &self,
        key: TabId,
        picker: &Picker,
        check: &ProviderCheck,
        p: Palette,
        cx: &Cx,
    ) -> Div {
        let models = picker.results(check, cx);
        let count = models.len();
        let mut list = column()
            .id("model-list")
            .max_h(px(300.))
            .overflow_y_scroll()
            .track_scroll(&picker.scroll)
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
        let selected = self.tab(key, cx).and_then(|t| t.selection(cx));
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
                    move |this, w, cx| this.pick_model(key, &target, w, cx),
                )
                .px(px(8.))
                .w_full()
                .gap(px(8.))
                .rounded(px(8.))
                .when(index == picker.cursor.min(count.saturating_sub(1)), |el| {
                    el.bg(p.hover)
                })
                .on_mouse_move(cx.listener(move |this, _, _, cx| {
                    if let Some(picker) = this.model_picker.as_mut()
                        && picker.cursor != index
                    {
                        picker.cursor = index;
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
            .capture_action(cx.listener(Self::dismiss_picker))
            .on_action(|_: &gpui_component::input::Enter, _, cx| cx.stop_propagation())
            .child(mark("search", 16., p.muted))
            .child(
                div().flex_1().min_w_0().child(
                    Input::new(&picker.search)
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

    pub(in crate::desktop) fn model_picker(&self, key: TabId, p: Palette, cx: &Cx) -> Div {
        let panel = panel(p)
            .w(px(368.))
            .p_0()
            .gap_0()
            .flex_row()
            .overflow_hidden();
        let Some(picker) = &self.model_picker else {
            return panel;
        };
        let locked = self.tabs[&key].read(cx).session.is_some();
        let mut content = column().flex_1();
        let preview = picker
            .preview
            .as_deref()
            .and_then(|id| self.model.read(cx).check(id));
        if let Some(check) = preview.or_else(|| self.check(key, cx)) {
            if let Some(reason) = unavailable(check) {
                content = content
                    .p(px(12.))
                    .gap(px(4.))
                    .child(self.instance_label(check, cx))
                    .child(caption(reason.to_owned(), p));
            } else if self.summary(key, cx).is_some_and(|s| s.archive.is_some()) {
                content = content
                    .child(caption("Restore this session to change its model.", p).p(px(12.)));
            } else if locked && check.catalog_revision.is_none() {
                content = content.child(
                    caption("Check provider availability before changing models.", p).p(px(12.)),
                );
            } else if let Some(effort) = &picker.effort {
                content = content.child(effort.panel(key, check, p, cx));
            } else {
                content = content.child(self.model_list(key, picker, check, p, cx));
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
            content = content.children(self.project_default(p, cx));
        }
        panel
            .child(self.instance_rail(key, locked, p, cx))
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
