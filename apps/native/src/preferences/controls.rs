use super::*;
use gpui_component::{
    Icon,
    menu::{DropdownMenu, PopupMenuItem},
};

pub(super) fn column() -> Div {
    div().flex().flex_col().flex_shrink_0().min_w_0().gap_6()
}

pub(super) fn actions() -> Div {
    div().flex().flex_wrap().items_center().gap_2()
}

pub(super) fn button(
    key: impl Into<ElementId>,
    label: impl Into<SharedString>,
    cx: &Context<Preferences>,
    handler: impl Fn(&mut Preferences, &mut Window, &mut Context<Preferences>) + 'static,
) -> Button {
    let label = label.into();
    Button::new(key)
        .small()
        .h(px(28.))
        .px_3()
        .rounded(px(8.))
        .accessibility_label(label.clone())
        .child(
            div()
                .line_height(px(20.))
                .font_weight(FontWeight::MEDIUM)
                .child(label),
        )
        .on_click(cx.listener(move |this, _, window, cx| handler(this, window, cx)))
}

impl Preferences {
    pub(super) fn note(&self, text: impl Into<SharedString>, cx: &App) -> Div {
        div()
            .text_size(px((Palette::current(cx).ui_size - 2.).max(10.)))
            .line_height(px(Palette::current(cx).ui_size + 2.))
            .font_weight(FontWeight::NORMAL)
            .text_color(Palette::current(cx).muted)
            .child(text.into())
    }

    pub(super) fn heading(&self, text: &'static str, cx: &App) -> Div {
        div()
            .text_size(px(Palette::current(cx).ui_size + 6.))
            .line_height(px(Palette::current(cx).ui_size + 14.))
            .font_weight(FontWeight::MEDIUM)
            .child(text)
    }

    pub(super) fn error(&self, text: impl Into<SharedString>, cx: &App) -> Div {
        self.note(text, cx).text_color(Palette::current(cx).danger)
    }

    pub(super) fn card(&self, cx: &App) -> Div {
        div()
            .flex()
            .flex_col()
            .flex_shrink_0()
            .min_w_0()
            .py_1()
            .rounded(px(12.))
            .bg(Palette::current(cx).code)
    }

    pub(super) fn section(&self, title: &'static str, contents: impl IntoElement, cx: &App) -> Div {
        self.described_section(title, "", contents, cx)
    }

    pub(super) fn described_section(
        &self,
        title: &'static str,
        detail: &str,
        contents: impl IntoElement,
        cx: &App,
    ) -> Div {
        div()
            .flex()
            .flex_col()
            .gap_2()
            .flex_shrink_0()
            .min_w_0()
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_0p5()
                    .px_4()
                    .child(div().font_weight(FontWeight::MEDIUM).child(title))
                    .when(!detail.is_empty(), |el| {
                        el.child(self.note(detail.to_string(), cx))
                    }),
            )
            .child(contents)
    }

    pub(super) fn row(
        &self,
        title: impl Into<SharedString>,
        detail: &str,
        control: impl IntoElement,
        cx: &App,
    ) -> Div {
        self.row_with_detail(
            title,
            (!detail.is_empty()).then(|| self.note(detail.to_owned(), cx)),
            control,
        )
    }

    pub(super) fn row_with_detail(
        &self,
        title: impl Into<SharedString>,
        detail: Option<Div>,
        control: impl IntoElement,
    ) -> Div {
        let title: SharedString = title.into();
        div()
            .flex()
            .flex_wrap()
            .flex_shrink_0()
            .items_center()
            .min_h(px(if self.onboarding { 48. } else { 52. }))
            .gap_x_4()
            .gap_y_2()
            .px_4()
            .py(px(if self.onboarding { 8. } else { 12. }))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .flex_basis(px(if self.onboarding { 136. } else { 176. }))
                    .flex_grow(1.)
                    .min_w_0()
                    .gap_0p5()
                    .child(title)
                    .children(detail),
            )
            .child(
                div()
                    .ml_auto()
                    .max_w_full()
                    .flex_shrink_0()
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(control),
            )
    }

    pub(super) fn toggle(
        &self,
        title: &'static str,
        detail: &str,
        checked: bool,
        cx: &Context<Self>,
        change: impl Fn(&mut Self, bool, &mut Context<Self>) + 'static,
    ) -> Div {
        self.row(
            title,
            detail,
            self.switch(title, title, checked).on_change(
                cx.listener(move |this, checked: &bool, _, cx| change(this, *checked, cx)),
            ),
            cx,
        )
    }

    /// Lists are built on open, so long model catalogs don't instantiate an
    /// element per option on every settings render.
    pub(super) fn select_control<T: PartialEq + Clone + 'static>(
        &self,
        title: &'static str,
        width: f32,
        selected: T,
        choices: Vec<(T, String, bool)>,
        cx: &Context<Self>,
        change: impl Fn(&mut Self, T, &mut Context<Self>) + Clone + 'static,
    ) -> AnyElement {
        let p = Palette::current(cx);
        let current = choices
            .iter()
            .find(|(item, _, _)| *item == selected)
            .map(|(_, name, _)| name.clone())
            .unwrap_or_else(|| {
                if title == "Preferred editor" {
                    "Choose editor".into()
                } else {
                    "Choose".into()
                }
            });
        let weak = cx.weak_entity();
        let page = self.page;
        let onboarding = self.onboarding;
        Button::new(title)
            .small()
            .w(px(width))
            .max_w_full()
            .h(px(28.))
            .px_2()
            .rounded(px(8.))
            .bg(if p.dark {
                p.foreground.opacity(0.045)
            } else {
                p.panel
            })
            .border_color(p.input)
            .text_color(p.foreground)
            .accessibility_label(format!("{title}, {current}"))
            .child(
                div()
                    .w_full()
                    .min_w_0()
                    .flex()
                    .items_center()
                    .gap_2()
                    .text_size(px(p.ui_size))
                    .line_height(px(p.ui_size + 6.))
                    .font_weight(FontWeight::NORMAL)
                    .child(div().flex_1().truncate().child(current))
                    .child(
                        Icon::new(IconName::ChevronDown)
                            .size(px(16.))
                            .text_color(p.muted),
                    ),
            )
            .dropdown_menu_with_anchor(Anchor::TopRight, move |mut menu, _, _| {
                menu = menu.min_w(px(width)).max_h(px(320.)).scrollable(true);
                for (value, label, enabled) in &choices {
                    let active = value == &selected;
                    let weak = weak.clone();
                    let value = value.clone();
                    let change = change.clone();
                    menu = menu.item(
                        PopupMenuItem::new(label.clone())
                            .checked(active)
                            .disabled(!enabled)
                            .on_click(move |_, _, cx| {
                                if active {
                                    return;
                                }
                                let _ = weak.update(cx, |this, cx| {
                                    if this.visible
                                        && this.page == page
                                        && this.onboarding == onboarding
                                    {
                                        change(this, value.clone(), cx);
                                    }
                                });
                            }),
                    );
                }
                menu
            })
            .into_any_element()
    }

    pub(super) fn choices<T: PartialEq + Clone + 'static>(
        &self,
        title: &'static str,
        detail: &str,
        selected: T,
        choices: &[(T, &'static str)],
        cx: &Context<Self>,
        change: impl Fn(&mut Self, T, &mut Context<Self>) + Clone + 'static,
    ) -> Div {
        self.row(
            title,
            detail,
            self.choice_control(title, selected, choices, cx, change),
            cx,
        )
    }

    pub(super) fn choice_control<T: PartialEq + Clone + 'static>(
        &self,
        title: &'static str,
        selected: T,
        choices: &[(T, &'static str)],
        cx: &Context<Self>,
        change: impl Fn(&mut Self, T, &mut Context<Self>) + Clone + 'static,
    ) -> AnyElement {
        if self.onboarding && self.step == onboarding::Step::Basics {
            let p = Palette::current(cx);
            let mut group = gpui_component::button::ButtonGroup::new(title)
                .small()
                .ghost()
                .disabled(self.setup_read_only)
                .p(px(2.))
                .rounded(px(8.))
                .bg(p.code);
            for (index, (value, label)) in choices.iter().enumerate() {
                let active = value == &selected;
                group = group.child(
                    Button::new((title, index))
                        .h(px(24.))
                        .px(px(12.))
                        .selected(active)
                        .toggled(active)
                        .when(active, |b| b.bg(if p.dark { p.input } else { p.panel }))
                        .accessibility_label(format!("{title}, {label}"))
                        .child(
                            self.note(*label, cx)
                                .when(active, |text| text.text_color(p.foreground)),
                        ),
                );
            }
            let options = choices.to_vec();
            return group
                .on_click(cx.listener(move |this, selection: &Vec<usize>, _, cx| {
                    if this.visible
                        && this.onboarding
                        && this.step == onboarding::Step::Basics
                        && let Some((value, _)) = selection.first().and_then(|&i| options.get(i))
                        && value != &selected
                    {
                        change(this, value.clone(), cx);
                    }
                }))
                .into_any_element();
        }
        let items = choices
            .iter()
            .map(|(value, label)| (value.clone(), label.to_string(), true))
            .collect();
        self.select_control(title, 224., selected, items, cx, change)
    }
}
