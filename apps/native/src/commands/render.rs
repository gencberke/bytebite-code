use super::*;
use crate::tooltip::Tooltip;
use bytebite_code_contracts::{ProviderCommandKind, ProviderCommandSource};
use gpui::{
    AnyElement, Div, FontWeight, MouseButton, Role, SharedString, div, px, relative, size, svg,
};
use gpui_component::v_virtual_list;
use std::ops::Range;

const PADDING: f32 = 4.;
const TALLEST: f32 = 288.;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Line {
    Heading(&'static str),
    Choice(usize),
}

/// Each kind of choice under its own heading. The choices come sorted by kind.
pub(super) fn lines(items: &[Choice]) -> Vec<Line> {
    let mut lines = Vec::with_capacity(items.len() + 2);
    let mut last = None;
    for (index, item) in items.iter().enumerate() {
        let heading = match item {
            Choice::File { .. } => Some("Workspace"),
            Choice::Entry(entry) if entry.kind == ProviderCommandKind::Skill => Some("Skills"),
            Choice::Entry(_) => Some("Commands"),
            Choice::Retry => None,
        };
        if heading != last {
            lines.extend(heading.map(Line::Heading));
            last = heading;
        }
        lines.push(Line::Choice(index));
    }
    lines
}

pub(super) fn line_of(lines: &[Line], choice: usize) -> usize {
    let found = lines.iter().position(|line| *line == Line::Choice(choice));
    found.unwrap_or(0)
}

fn described(item: &Choice) -> bool {
    match item {
        Choice::Entry(entry) => entry.description.as_ref().is_some_and(|d| !d.is_empty()),
        Choice::File { path, .. } => path.contains('/'),
        Choice::Retry => false,
    }
}

fn keycap(key: &'static str, p: Palette) -> Div {
    div()
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .h(px(20.))
        .min_w(px(20.))
        .px(px(4.))
        .rounded(px(4.))
        .border_1()
        .border_color(p.border)
        .bg(p.code)
        .font_weight(FontWeight::MEDIUM)
        .child(key)
}

impl Commands {
    fn small(&self) -> f32 {
        (self.palette.ui_size - 2.).max(10.)
    }

    pub(super) fn lay_out(&mut self) {
        self.lines = lines(&self.choices.items);
        let (name, note) = (self.palette.code_size * 4. / 3., self.small() * 4. / 3.);
        let height = |line: &Line| match line {
            Line::Heading(_) => 10. + note,
            Line::Choice(index) if described(&self.choices.items[*index]) => 12. + name + note,
            Line::Choice(_) => (8. + name).max(28.),
        };
        let sizes = self.lines.iter().map(|line| size(px(0.), px(height(line))));
        self.sizes = Rc::new(sizes.collect());
    }

    fn heading(&self, title: &'static str) -> AnyElement {
        div()
            .w_full()
            .px(px(8.))
            .pt(px(6.))
            .pb(px(4.))
            .text_size(px(self.small()))
            .line_height(relative(4. / 3.))
            .font_weight(FontWeight::MEDIUM)
            .text_color(self.palette.muted)
            .child(title)
            .into_any_element()
    }

    fn row(
        &self,
        index: usize,
        item: &Choice,
        mono: SharedString,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let p = self.palette;
        let active = self.choices.active == Some(index) && !self.manage_focus;
        let revision = self.revision;
        let (icon, name, description, scope) = match item {
            Choice::Entry(entry) => {
                let skill = entry.kind == ProviderCommandKind::Skill;
                let icon = if skill {
                    "tools-skills"
                } else {
                    "code-square-slash"
                };
                let scope = match entry.source {
                    ProviderCommandSource::BuiltIn | ProviderCommandSource::Provider => None,
                    ProviderCommandSource::System => Some("System"),
                    ProviderCommandSource::User => Some("User"),
                    ProviderCommandSource::Project => Some("Project"),
                    ProviderCommandSource::Plugin => Some(
                        entry
                            .plugin
                            .as_deref()
                            .and_then(|name| name.split('@').next())
                            .unwrap_or("Plugin"),
                    ),
                };
                (
                    icon,
                    format!("/{}", entry.name),
                    entry.description.clone().unwrap_or_default(),
                    scope.unwrap_or_default().to_owned(),
                )
            }
            Choice::File { path, folder } => {
                let (parent, name) = path.split_at(path.rfind('/').map_or(0, |at| at + 1));
                (
                    if *folder { "folder" } else { "file-document" },
                    name.into(),
                    parent.into(),
                    String::new(),
                )
            }
            Choice::Retry => (
                "arrow-rotate-cw",
                "Retry".into(),
                String::new(),
                String::new(),
            ),
        };
        let retry = matches!(item, Choice::Retry);
        let mut line = div()
            .id(("composer-option", index))
            .role(Role::ListBoxOption)
            .aria_selected(active)
            .size_full()
            .min_w_0()
            .flex()
            .map(|line| {
                if retry {
                    line.items_center()
                } else {
                    line.items_start()
                }
            })
            .gap(px(8.))
            .px(px(8.))
            .py(px(if described(item) { 6. } else { 4. }))
            .rounded(px(8.))
            .when(active, |line| line.bg(p.hover))
            .on_mouse_down(MouseButton::Left, |_, window, _| window.prevent_default())
            .on_mouse_move(cx.listener(move |view, _, _, cx| {
                if view.revision == revision
                    && (view.choices.active != Some(index) || view.manage_focus)
                {
                    view.choices.active = Some(index);
                    view.choices.lost = false;
                    view.manage_focus = false;
                    cx.notify();
                }
            }))
            .on_click(cx.listener(move |view, _, window, cx| {
                if view.revision == revision {
                    view.choose(index, window, cx);
                }
            }));
        if let Choice::File { path, folder } = item {
            let path = path.clone();
            line = line
                .aria_label(path.clone())
                .aria_description(if *folder { "Folder" } else { "File" })
                .tooltip(move |window, cx| Tooltip::new(path.clone()).build(window, cx));
        }
        let small = self.small();
        let mut label = div().flex_1().min_w_0().flex().flex_col();
        label = if retry {
            label.child(name)
        } else {
            label.child(
                div()
                    .truncate()
                    .font_family(mono)
                    .font_weight(FontWeight::MEDIUM)
                    .text_size(px(p.code_size))
                    .line_height(relative(4. / 3.))
                    .child(name),
            )
        };
        if !description.is_empty() {
            label = label.child(
                div()
                    .truncate()
                    .text_size(px(small))
                    .line_height(relative(4. / 3.))
                    .text_color(p.muted)
                    .child(description),
            );
        }
        line.child(
            svg()
                .path(format!("icons/{icon}.svg"))
                .size(px(14.))
                .when(!retry, |icon| icon.mt(px(2.)))
                .flex_none()
                .text_color(p.muted),
        )
        .child(label)
        .when(!scope.is_empty(), |line| {
            line.child(
                div()
                    .max_w(relative(1. / 3.))
                    .flex_none()
                    .truncate()
                    .pt(px(2.))
                    .text_size(px(small))
                    .line_height(relative(4. / 3.))
                    .text_color(p.muted)
                    .child(scope),
            )
        })
        .into_any_element()
    }

    fn footer(&self, cx: &mut Context<Self>) -> Div {
        let p = self.palette;
        let revision = self.revision;
        let choosing = self.choices.items.iter().any(|i| *i != Choice::Retry);
        let keys = div().flex().items_center().gap(px(6.));
        let keys = if choosing {
            keys.child(keycap("↑", p))
                .child(keycap("↓", p))
                .child("Move")
                .child(keycap("Enter", p))
                .child("Select")
        } else {
            keys.child(keycap("Tab", p)).child("Manage")
        };
        div()
            .flex()
            .flex_wrap()
            .items_center()
            .justify_between()
            .gap(px(8.))
            .px(px(12.))
            .py(px(8.))
            .border_t_1()
            .border_color(p.border)
            .text_size(px(self.small()))
            .line_height(relative(4. / 3.))
            .text_color(p.muted)
            .child(keys.child(keycap("Esc", p)).child("Close"))
            .child(
                div()
                    .id("manage-extensions")
                    .role(Role::Button)
                    .flex()
                    .items_center()
                    .cursor_default()
                    .h(px(24.))
                    .rounded(px(8.))
                    .px(px(8.))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(p.foreground)
                    .when(self.manage_focus, |item| item.shadow(p.focus_ring()))
                    .hover(move |item| item.bg(p.hover))
                    .on_mouse_down(MouseButton::Left, |_, window, _| window.prevent_default())
                    .on_click(cx.listener(move |view, _, _, cx| {
                        if view.revision == revision {
                            view.manage(cx);
                        }
                    }))
                    .child("Manage extensions"),
            )
    }
}

impl Render for Commands {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if !self.is_open() {
            return div().h(px(0.)).into_any_element();
        }
        let p = self.palette;
        let files = self.token.as_ref().is_some_and(|token| token.files);
        let mut menu = div()
            .id("composer-commands")
            .role(Role::ListBox)
            .aria_label(if files {
                "Workspace files and folders"
            } else {
                "Commands and Skills"
            })
            .w_full()
            .min_w_0()
            .flex()
            .flex_col()
            .overflow_hidden()
            .occlude()
            .bg(p.popover)
            .border_1()
            .border_color(p.border)
            .rounded(px(12.))
            .shadow(p.floating_shadow())
            .text_color(p.foreground)
            .text_size(px(p.ui_size));
        let only_retry = matches!(self.choices.items.as_slice(), [Choice::Retry]);
        let status = self.status.clone().map(|status| {
            div()
                .px(px(12.))
                .pt(px(6.))
                .when(!only_retry, |line| line.pb(px(6.)))
                .text_size(px(self.small()))
                .line_height(relative(4. / 3.))
                .text_color(p.muted)
                .child(status)
        });
        let list = (!self.lines.is_empty()).then(|| {
            let height: f32 = self.sizes.iter().map(|size| size.height.as_f32()).sum();
            let list = v_virtual_list(
                cx.entity(),
                "composer-options",
                self.sizes.clone(),
                |view, range: Range<usize>, _, cx| {
                    let mono = crate::scene::mono_font_family(cx);
                    range
                        .filter_map(|line| {
                            Some(match *view.lines.get(line)? {
                                Line::Heading(title) => view.heading(title),
                                Line::Choice(index) => {
                                    let item = view.choices.items.get(index)?;
                                    view.row(index, item, mono.clone(), cx)
                                }
                            })
                        })
                        .collect::<Vec<_>>()
                },
            )
            .track_scroll(&self.scroll);
            div()
                .w_full()
                .p(px(PADDING))
                .h(px((height + PADDING * 2.).min(TALLEST)))
                .child(list)
        });
        // With nothing but Retry in the list, the reason reads before it.
        menu = if only_retry {
            menu.children(status).children(list)
        } else {
            menu.children(list).children(status)
        };
        if !files {
            menu = menu.child(self.footer(cx));
            let hinted = self.choices.active.and_then(|i| self.choices.items.get(i));
            if let Some(Choice::Entry(entry)) = hinted
                && let Some(hint) = entry.argument_hint.as_deref().filter(|h| !h.is_empty())
            {
                menu = menu.child(
                    div()
                        .px(px(12.))
                        .py(px(6.))
                        .border_t_1()
                        .border_color(p.border)
                        .font_family(crate::scene::mono_font_family(cx))
                        .text_size(px(self.small()))
                        .line_height(relative(4. / 3.))
                        .text_color(p.muted)
                        .truncate()
                        .child(format!("/{} {hint}", entry.name)),
                );
            }
        }
        menu.into_any_element()
    }
}
