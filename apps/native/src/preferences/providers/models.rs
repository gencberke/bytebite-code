//! Which models of one provider the app offers, on a page of their own inside
//! Providers (D-106). What is hidden is saved, so new models show by themselves.
use super::*;
use bytebite_code_contracts::{HiddenModels, ModelInfo, hidden_models_setting_key};
use gpui::accesskit::Toggled;
use gpui_component::input::{Escape, Input, InputEvent};
use std::{
    cell::{Cell, RefCell},
    collections::HashMap,
    ops::Range,
};

/// With more models than this, their sources start folded.
const FOLD_FROM: usize = 80;
const NARROWEST: f32 = 192.;
const GAP: f32 = 16.;
const ROW: f32 = 28.;
const HEADER: f32 = 40.;
/// Lines beyond both edges, so that Tab always finds the next one.
const OVERDRAW: f32 = 400.;

#[derive(Clone, Copy, PartialEq)]
enum Listed {
    All,
    Shown,
    Hidden,
}

/// The page while it is open.
pub(in crate::preferences) struct ModelsPage {
    instance: String,
    search: Entity<InputState>,
    _typing: Subscription,
    listed: Listed,
    /// Sources the user opened or folded, by name.
    opened: HashMap<String, bool>,
    pub(in crate::preferences) scroll: ScrollHandle,
    /// Where the lines begin in what the page scrolls.
    top: Rc<Cell<f32>>,
    /// The checkboxes that were drawn, by model.
    boxes: RefCell<HashMap<String, FocusHandle>>,
}

impl ModelsPage {
    pub(in crate::preferences) fn is_for(&self, check: &ProviderCheck) -> bool {
        self.instance == check.provider_instance
    }
}

/// The models a provider last listed.
fn listing(check: &ProviderCheck) -> &[ModelInfo] {
    match &check.availability {
        Some(now) if !now.models.is_empty() => &now.models,
        _ => check
            .last_successful_catalog
            .as_ref()
            .map_or(&[], |last| &last.models),
    }
}

/// The name under its source's heading, which already names the source.
fn short(model: &ModelInfo) -> &str {
    let source = model.source.as_deref().unwrap_or_default();
    model
        .label
        .strip_prefix(source)
        .and_then(|rest| rest.strip_prefix('/'))
        .unwrap_or(&model.label)
}

fn count(shown: usize, total: usize) -> String {
    match total {
        1 if shown == 1 => "1 model".into(),
        _ if shown == total => format!("All {total} models"),
        _ => format!("{shown} of {total} models"),
    }
}

/// One line of the page, of a height known before it is drawn.
#[derive(Clone, PartialEq, Debug)]
enum Line {
    /// The source and the models that it lists now.
    Source {
        name: String,
        ids: Range<usize>,
    },
    Models(Range<usize>),
    /// The room below a source.
    End {
        open: bool,
    },
}

impl Line {
    fn height(&self) -> f32 {
        match self {
            Self::Source { .. } => HEADER,
            Self::Models(_) => ROW,
            Self::End { open: true } => 12.,
            Self::End { open: false } => 8.,
        }
    }
}

/// The listed models in the order of their sources, and the lines they take.
fn lay_out(
    models: &[ModelInfo],
    lists: impl Fn(&ModelInfo) -> bool,
    open: impl Fn(&str) -> bool,
    columns: usize,
) -> (Vec<&ModelInfo>, Vec<Line>) {
    let mut sources: Vec<(&str, Vec<&ModelInfo>)> = vec![];
    let mut places = HashMap::new();
    for model in models.iter().filter(|model| lists(model)) {
        let name = model.source.as_deref().unwrap_or_default();
        let at = *places.entry(name).or_insert_with(|| {
            sources.push((name, vec![]));
            sources.len() - 1
        });
        sources[at].1.push(model);
    }
    let (mut listed, mut lines) = (vec![], vec![]);
    for (name, mut models) in sources {
        let ids = listed.len()..listed.len() + models.len();
        listed.append(&mut models);
        lines.push(Line::Source {
            name: name.to_owned(),
            ids: ids.clone(),
        });
        // A provider with one source has no heading to fold it with.
        let open = name.is_empty() || open(name);
        if open {
            let rows = ids.clone().step_by(columns);
            lines.extend(rows.map(|from| Line::Models(from..(from + columns).min(ids.end))));
        }
        lines.push(Line::End { open });
    }
    (listed, lines)
}

/// The lines to draw for a part of the page, and the room before and after them.
fn in_sight(lines: &[Line], from: f32, to: f32) -> (Range<usize>, f32, f32) {
    let (mut first, mut last) = (lines.len(), lines.len());
    let (mut before, mut after, mut y) = (0., 0., 0.);
    for (at, line) in lines.iter().enumerate() {
        let end = y + line.height();
        if end < from {
            before = end;
        } else if y > to {
            last = last.min(at);
            after += line.height();
        } else {
            first = first.min(at);
        }
        y = end;
    }
    (first.min(last)..last, before, after)
}

impl Preferences {
    /// What is hidden of a provider, with a change that is still being saved.
    fn hidden_models(&self, instance: &str) -> HiddenModels {
        let value = self.editing_value(&hidden_models_setting_key(instance));
        serde::Deserialize::deserialize(value).unwrap_or_default()
    }

    fn shown_models(&self, check: &ProviderCheck) -> (usize, usize) {
        let models = listing(check);
        let hidden = self.hidden_models(&check.provider_instance);
        let shown = models.iter().filter(|model| !hidden.hides(model)).count();
        (shown, models.len())
    }

    fn show_model_ids(
        &mut self,
        instance: &str,
        ids: &[String],
        shown: bool,
        cx: &mut Context<Self>,
    ) {
        let Some(check) = self.checks.iter().find(|c| c.provider_instance == instance) else {
            return;
        };
        let mut hidden = self.hidden_models(instance);
        hidden.set_shown(listing(check), ids.iter().map(String::as_str), shown);
        self.send(
            Command::SaveSetting {
                command_id: id(),
                setting: hidden.setting(instance),
            },
            cx,
        );
    }

    /// Leads from a provider's row to its models.
    pub(super) fn models_link(&self, check: &ProviderCheck, cx: &Context<Self>) -> Option<Div> {
        let (shown, total) = self.shown_models(check);
        if total == 0 {
            return None;
        }
        let stale = check.availability.is_none() || check.checking || check.error.is_some();
        let mut text = count(shown, total);
        if stale {
            text += " · Last known";
        }
        let instance = check.provider_instance.clone();
        let p = Palette::current(cx);
        let link = self
            .pressable(
                format!("models-{instance}"),
                format!("{}, {text}", provider_name(&check.provider)),
                cx,
                move |this, window, cx| this.open_models(&instance, window, cx),
            )
            .h(px(24.))
            .px(px(8.))
            .gap(px(4.))
            .rounded(px(8.))
            .hover(move |el| el.bg(p.hover))
            .child(text)
            .child(
                crate::preferences::dialog::glyph("chevron-right-md")
                    .size(px(14.))
                    .text_color(p.muted),
            );
        Some(self.note("", cx).flex().ml(px(-8.)).mt(px(4.)).child(link))
    }

    fn pressable(
        &self,
        key: impl Into<SharedString>,
        label: impl Into<SharedString>,
        cx: &Context<Self>,
        handler: impl Fn(&mut Self, &mut Window, &mut Context<Self>) + 'static,
    ) -> Stateful<Div> {
        let p = Palette::current(cx);
        div()
            .id(key.into())
            .role(Role::Button)
            .aria_label(label.into())
            .tab_index(0)
            .flex()
            .items_center()
            .min_w_0()
            .cursor_pointer()
            .focus_visible(move |el| el.shadow(p.focus_ring()))
            .on_click(cx.listener(move |this, _, window, cx| handler(this, window, cx)))
    }

    pub fn open_models(&mut self, instance: &str, window: &mut Window, cx: &mut Context<Self>) {
        let search = cx.new(|cx| InputState::new(window, cx).placeholder("Find a model"));
        let typing = cx.subscribe(&search, |this, _, event: &InputEvent, cx| {
            if matches!(event, InputEvent::Change) {
                this.models_to_top();
                cx.notify();
            }
        });
        search.update(cx, |input, cx| input.focus(window, cx));
        self.models = Some(ModelsPage {
            instance: instance.into(),
            search,
            _typing: typing,
            listed: Listed::All,
            opened: HashMap::new(),
            scroll: ScrollHandle::new(),
            top: Rc::default(),
            boxes: RefCell::default(),
        });
        cx.notify();
    }

    /// Returns to the list of providers.
    pub(in crate::preferences) fn close_models(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        if self.models.take().is_none() {
            return false;
        }
        window.focus(&self.focus, cx);
        cx.notify();
        true
    }

    /// Other models are listed, so an old place means nothing.
    fn models_to_top(&mut self) {
        if let Some(page) = &mut self.models {
            // What the user folded was another list.
            page.opened.clear();
            let y = page.scroll.offset().y.max(-px(page.top.get()));
            page.scroll.set_offset(point(px(0.), y));
        }
    }

    fn models_open(&self, page: &ModelsPage, source: &str, total: usize, query: &str) -> bool {
        // A search or a filter leaves few enough to lay out.
        let opens = !query.is_empty() || page.listed == Listed::Shown || total < FOLD_FROM;
        *page.opened.get(source).unwrap_or(&opens)
    }

    /// The page of the provider whose models are open.
    pub(super) fn models_page(&self, cx: &Context<Self>) -> Option<Div> {
        let page = self.models.as_ref()?;
        let check = self
            .checks
            .iter()
            .find(|check| check.provider_instance == page.instance)?;
        let p = Palette::current(cx);
        let models = listing(check);
        let hidden = self.hidden_models(&page.instance);
        let query = page.search.read(cx).value().trim().to_lowercase();
        let columns = ((self.content_width() - 32. + GAP) / (NARROWEST + GAP)).max(1.) as usize;
        let lists = |model: &ModelInfo| {
            let listed = match page.listed {
                Listed::All => true,
                Listed::Shown => !hidden.hides(model),
                Listed::Hidden => hidden.hides(model),
            };
            listed && (query.is_empty() || model.label.to_lowercase().contains(&query))
        };
        let open = |source: &str| self.models_open(page, source, models.len(), &query);
        let (listed, lines) = lay_out(models, lists, open, columns);

        let profile = self
            .profiles
            .iter()
            .find(|profile| profile.provider_instance == page.instance);
        let name = self.instance_label(check, profile);
        let (shown, total) = self.shown_models(check);
        let header = div()
            .flex()
            .items_center()
            .gap_2()
            .child(
                self.pressable(
                    "models-back",
                    "Back to providers",
                    cx,
                    |this, window, cx| {
                        this.close_models(window, cx);
                    },
                )
                .size(px(28.))
                .justify_center()
                .rounded(px(8.))
                .hover(move |el| el.bg(p.hover))
                .tooltip(|window, cx| {
                    crate::tooltip::Tooltip::new("Back to providers").build(window, cx)
                })
                .child(
                    crate::preferences::dialog::glyph("chevron-left-md")
                        .size(px(16.))
                        .text_color(p.muted),
                ),
            )
            .child(self.provider_tile(&check.provider, cx))
            .child(
                div()
                    .min_w_0()
                    .truncate()
                    .font_weight(FontWeight::MEDIUM)
                    .child(name.clone()),
            )
            .child(
                self.note(format!("{shown} of {total} models shown"), cx)
                    .flex_shrink_0(),
            );
        let field = div()
            .flex()
            .flex_1()
            .min_w(px(NARROWEST))
            .items_center()
            .h(px(32.))
            .gap(px(6.))
            .px(px(12.))
            .rounded(px(8.))
            .bg(p.code)
            .capture_action(cx.listener(|this, _: &Escape, window, cx| {
                let composing = this
                    .models
                    .as_ref()
                    .is_some_and(|page| page.search.read(cx).is_composing());
                if !composing && this.close_models(window, cx) {
                    cx.stop_propagation();
                }
            }))
            .child(
                crate::preferences::dialog::glyph("search")
                    .size(px(14.))
                    .flex_shrink_0()
                    .text_color(p.muted),
            )
            .child(
                div().flex_1().min_w_0().child(
                    Input::new(&page.search)
                        .aria_label(format!("Find a {name} model"))
                        .appearance(false)
                        .px_0()
                        .bordered(false)
                        .focus_bordered(false)
                        .w_full()
                        .text_size(px(p.ui_size))
                        .text_color(p.foreground),
                ),
            );
        let tools = div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap_2()
            .child(field)
            .child(self.models_filter(page.listed, cx));
        let mut card = self.card(cx);
        if lines.is_empty() {
            card = card.child(self.note("No model matches.", cx).px_4().py_3());
        } else {
            card = card.child(self.model_lines(page, &hidden, &listed, &lines, cx));
        }
        let mut section = div()
            .flex()
            .flex_col()
            .gap_3()
            .child(header)
            .child(tools)
            .child(card);
        if check.availability.is_none() || check.checking || check.error.is_some() {
            section = section.child(
                self.note("These are the models of the last successful check.", cx)
                    .px_4(),
            );
        }
        Some(section.child(self.note(
            "A hidden model leaves the model picker, and agents cannot start sessions with it. Sessions that already use it keep working. New models show by themselves.",
            cx,
        ).px_4()))
    }

    fn models_filter(&self, listed: Listed, cx: &Context<Self>) -> Stateful<Div> {
        let p = Palette::current(cx);
        let choices = [
            (Listed::All, "All"),
            (Listed::Shown, "Shown"),
            (Listed::Hidden, "Hidden"),
        ];
        div()
            .id("models-listed")
            .role(Role::RadioGroup)
            .aria_label("Models listed")
            .flex()
            .flex_shrink_0()
            .gap(px(2.))
            .p(px(2.))
            .rounded(px(8.))
            .bg(p.code)
            .children(choices.map(|(choice, label)| {
                let on = choice == listed;
                self.pressable(
                    format!("models-listed-{label}"),
                    label,
                    cx,
                    move |this, _, cx| {
                        if let Some(page) = &mut this.models {
                            page.listed = choice;
                        }
                        this.models_to_top();
                        cx.notify();
                    },
                )
                .role(Role::RadioButton)
                .aria_toggled(if on { Toggled::True } else { Toggled::False })
                .h(px(24.))
                .px(px(12.))
                .rounded(px(6.))
                .border_1()
                .border_color(if on { p.border } else { transparent_black() })
                .when(on, |el| {
                    el.bg(if p.dark { p.pressed } else { p.panel }).shadow_xs()
                })
                .child(
                    self.note(label, cx)
                        .font_weight(FontWeight::MEDIUM)
                        .when(on, |text| text.text_color(p.foreground)),
                )
            }))
    }

    /// Only the lines near what the page shows, in the room that all take.
    fn model_lines(
        &self,
        page: &ModelsPage,
        hidden: &HiddenModels,
        listed: &[&ModelInfo],
        lines: &[Line],
        cx: &Context<Self>,
    ) -> Stateful<Div> {
        let (offset, view) = (-page.scroll.offset().y, page.scroll.bounds().size.height);
        let from = f32::from(offset) - page.top.get();
        // Before the first drawing the page does not know its height.
        let view = f32::from(view).max(600.);
        let (drawn, before, after) = in_sight(lines, from - OVERDRAW, from + view + OVERDRAW);
        let (top, scroll) = (page.top.clone(), page.scroll.clone());
        let weak = cx.weak_entity();
        let measure = canvas(
            |_, _, _| (),
            move |area, _, window, cx| {
                let next = f32::from(area.top() - scroll.bounds().top() - scroll.offset().y);
                if (next - top.get()).abs() > 0.5 {
                    top.set(next);
                    window.defer(cx, move |_, cx| {
                        let _ = weak.update(cx, |_, cx| cx.notify());
                    });
                }
            },
        )
        .absolute()
        .size_full();
        let steps: Vec<(f32, Vec<String>)> = {
            let mut y = before;
            lines[drawn.clone()]
                .iter()
                .map(|line| {
                    let at = y;
                    y += line.height();
                    let ids = match line {
                        Line::Models(ids) => {
                            listed[ids.clone()].iter().map(|m| m.id.clone()).collect()
                        }
                        _ => vec![],
                    };
                    (at, ids)
                })
                .collect()
        };
        div()
            .id("model-lines")
            .relative()
            .flex()
            .flex_col()
            // Tab can lead past the edge of the page.
            .capture_key_down(cx.listener(move |_, event: &KeyDownEvent, window, cx| {
                if event.keystroke.key == "tab" {
                    let steps = steps.clone();
                    cx.defer_in(window, move |this, window, _| {
                        this.reveal_model(&steps, window);
                    });
                }
            }))
            .child(measure)
            .child(div().h(px(before)).flex_shrink_0())
            .children(
                lines[drawn]
                    .iter()
                    .map(|line| self.model_line(page, hidden, listed, line, cx)),
            )
            .child(div().h(px(after)).flex_shrink_0())
    }

    fn reveal_model(&self, steps: &[(f32, Vec<String>)], window: &Window) {
        let Some(page) = &self.models else {
            return;
        };
        let boxes = page.boxes.borrow();
        let focused = steps.iter().find(|(_, ids)| {
            ids.iter()
                .any(|id| boxes.get(id).is_some_and(|mark| mark.is_focused(window)))
        });
        let Some((at, _)) = focused else {
            return;
        };
        let (at, height) = (
            page.top.get() + at,
            f32::from(page.scroll.bounds().size.height),
        );
        let top = -f32::from(page.scroll.offset().y);
        let next = top.clamp((at + ROW + 8. - height).min(at - 8.), at - 8.);
        if next != top {
            page.scroll.set_offset(point(px(0.), px(-next.max(0.))));
        }
    }

    fn model_line(
        &self,
        page: &ModelsPage,
        hidden: &HiddenModels,
        listed: &[&ModelInfo],
        line: &Line,
        cx: &Context<Self>,
    ) -> AnyElement {
        let p = Palette::current(cx);
        let bar = div().flex().flex_shrink_0().h(px(line.height())).px_4();
        match line {
            Line::End { .. } => bar.into_any_element(),
            Line::Source { name, ids } => {
                let models = &listed[ids.clone()];
                // It acts on what is listed, never on models that a search or
                // a filter left out.
                let everything = models.iter().all(|model| !hidden.hides(model));
                let all: Vec<_> = models.iter().map(|model| model.id.clone()).collect();
                let instance = page.instance.clone();
                let label = if everything { "Hide all" } else { "Show all" };
                let spoken = if name.is_empty() {
                    label.to_owned()
                } else {
                    format!("{label}, {name}")
                };
                let act = self
                    .pressable(
                        format!("show-models-{name}"),
                        spoken,
                        cx,
                        move |this, _, cx| this.show_model_ids(&instance, &all, !everything, cx),
                    )
                    .ml_auto()
                    .flex_shrink_0()
                    .h(px(24.))
                    .px(px(8.))
                    .rounded(px(8.))
                    .hover(move |el| el.bg(p.hover))
                    .child(
                        self.note(label, cx)
                            .text_color(p.foreground)
                            .font_weight(FontWeight::MEDIUM),
                    );
                bar.items_center()
                    .gap_2()
                    .pt(px(8.))
                    .when(!name.is_empty(), |bar| {
                        bar.children(self.source_heading(page, hidden, name, cx))
                    })
                    .child(act)
                    .into_any_element()
            }
            Line::Models(ids) => {
                let columns = ((self.content_width() - 32. + GAP) / (NARROWEST + GAP)).max(1.);
                let empty = columns as usize - ids.len();
                bar.gap(px(GAP))
                    .children(
                        listed[ids.clone()]
                            .iter()
                            .map(|model| self.model_box(page, model, !hidden.hides(model), cx)),
                    )
                    .children((0..empty).map(|_| div().flex_1()))
                    .into_any_element()
            }
        }
    }

    fn source_heading(
        &self,
        page: &ModelsPage,
        hidden: &HiddenModels,
        name: &str,
        cx: &Context<Self>,
    ) -> Option<Div> {
        let p = Palette::current(cx);
        let check = self
            .checks
            .iter()
            .find(|check| check.provider_instance == page.instance)?;
        let models = listing(check);
        let own = || {
            models
                .iter()
                .filter(|model| model.source.as_deref() == Some(name))
        };
        let (shown, total) = (
            own().filter(|model| !hidden.hides(model)).count(),
            own().count(),
        );
        let query = page.search.read(cx).value().trim().to_lowercase();
        let open = self.models_open(page, name, models.len(), &query);
        let key = name.to_owned();
        let fold = self
            .pressable(
                format!("source-{name}"),
                name.to_owned(),
                cx,
                move |this, _, cx| {
                    if let Some(page) = &mut this.models {
                        page.opened.insert(key.clone(), !open);
                    }
                    cx.notify();
                },
            )
            .aria_expanded(open)
            .h(px(24.))
            .ml(px(-8.))
            .px(px(8.))
            .gap(px(6.))
            .rounded(px(8.))
            .hover(move |el| el.bg(p.hover))
            .font_weight(FontWeight::MEDIUM)
            .child(
                crate::preferences::dialog::glyph(if open {
                    "chevron-down-md"
                } else {
                    "chevron-right-md"
                })
                .size(px(14.))
                .flex_shrink_0()
                .text_color(p.muted),
            )
            .child(div().min_w_0().truncate().child(name.to_owned()));
        Some(
            div()
                .flex()
                .min_w_0()
                .items_center()
                .gap_2()
                .child(fold)
                .child(self.note(format!("{shown} of {total}"), cx).flex_shrink_0()),
        )
    }

    fn model_box(
        &self,
        page: &ModelsPage,
        model: &ModelInfo,
        shown: bool,
        cx: &Context<Self>,
    ) -> Stateful<Div> {
        let p = Palette::current(cx);
        let (instance, key) = (page.instance.clone(), model.id.clone());
        let focus = page
            .boxes
            .borrow_mut()
            .entry(model.id.clone())
            .or_insert_with(|| cx.focus_handle().tab_stop(true))
            .clone();
        let name = short(model).to_owned();
        let full = SharedString::from(name.clone());
        let tick = div()
            .flex()
            .flex_none()
            .items_center()
            .justify_center()
            .size(px(16.))
            .rounded(px(4.))
            .border_1()
            .map(|el| {
                if shown {
                    el.border_color(p.accent).bg(p.accent).child(
                        crate::preferences::dialog::glyph("check-lg")
                            .size(px(14.))
                            .text_color(p.accent_text),
                    )
                } else {
                    el.border_color(p.input)
                        .when(p.dark, |el| el.bg(p.input.opacity(0.3)))
                }
            });
        self.pressable(
            format!("show-model-{key}"),
            model.label.clone(),
            cx,
            move |this, _, cx| {
                this.show_model_ids(&instance, std::slice::from_ref(&key), !shown, cx)
            },
        )
        .track_focus(&focus)
        .role(Role::CheckBox)
        .aria_toggled(if shown { Toggled::True } else { Toggled::False })
        .flex_1()
        .gap_2()
        .rounded(px(4.))
        .child(tick)
        .child(
            div()
                .min_w_0()
                .truncate()
                .when(!shown, |el| el.text_color(p.muted))
                .child(name),
        )
        .tooltip(move |window, cx| crate::tooltip::Tooltip::new(full.clone()).build(window, cx))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    // The gpui glob otherwise shadows the standard test attribute.
    use ::core::prelude::v1::test;

    fn model(source: &str, name: &str) -> ModelInfo {
        ModelInfo {
            id: format!("{source}/{name}"),
            label: format!("{source}/{name}"),
            efforts: vec![],
            default_effort: String::new(),
            is_default: false,
            modes: vec![],
            source: Some(source.into()),
        }
    }

    #[test]
    fn a_source_offers_only_what_it_lists_and_thousands_draw_a_screen() {
        let mut models: Vec<_> = (0..3000)
            .map(|n| model("router", &format!("glm-{n}")))
            .collect();
        models.insert(1, model("go", "kimi"));
        let (listed, lines) = lay_out(&models, |m| m.label.contains("glm-29"), |_| true, 3);
        // 29, 290 to 299 and 2900 to 2999.
        assert_eq!(listed.len(), 111);
        let source = Line::Source {
            name: "router".into(),
            ids: 0..111,
        };
        assert_eq!(lines[0], source);
        assert_eq!(short(listed[0]), "glm-29");

        let (_, lines) = lay_out(&models, |_| true, |source| source == "router", 3);
        let height: f32 = lines.iter().map(Line::height).sum();
        let (drawn, before, after) = in_sight(&lines, 9000., 10_000.);
        assert!((30..40).contains(&drawn.len()), "{drawn:?}");
        let shown: f32 = lines[drawn].iter().map(Line::height).sum();
        assert_eq!(before + shown + after, height);
        // The folded source keeps its heading and its button.
        assert_eq!(lines[lines.len() - 1], Line::End { open: false });
        assert!(matches!(&lines[lines.len() - 2], Line::Source { ids, .. } if ids.len() == 1));
    }
}
