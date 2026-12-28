use super::*;
use bytebite_code_contracts::{ProviderCommandKind, ProviderCommandSource};
use gpui::{AnyElement, FontWeight, MouseButton, Role, div, px, uniform_list};
use gpui_component::{Icon, IconName, tooltip::Tooltip};
use std::ops::Range;

impl Commands {
    fn row_height(&self) -> f32 {
        (self.palette.ui_size * 2. + 18.).max(42.)
    }

    fn row(&self, index: usize, item: &Choice, cx: &mut Context<Self>) -> AnyElement {
        let p = self.palette;
        let active = self.choices.active == Some(index) && !self.manage_focus;
        let revision = self.revision;
        let (icon, name, description, scope) = match item {
            Choice::Entry(entry) => {
                let skill = entry.kind == ProviderCommandKind::Skill;
                let icon = if skill {
                    IconName::BookOpen
                } else {
                    IconName::SquareTerminal
                };
                let source = match entry.source {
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
                let mut scope = if skill { "Skill" } else { "Command" }.to_owned();
                if let Some(source) = source {
                    scope.push_str(" · ");
                    scope.push_str(source);
                }
                (
                    icon,
                    format!("/{}", entry.name),
                    entry.description.clone().unwrap_or_default(),
                    scope,
                )
            }
            Choice::File { path, folder } => {
                let (parent, name) = path.rsplit_once('/').unwrap_or(("", path));
                (
                    if *folder {
                        IconName::Folder
                    } else {
                        IconName::FileText
                    },
                    name.into(),
                    parent.into(),
                    String::new(),
                )
            }
            Choice::Retry => (
                IconName::RefreshCw,
                "Retry".into(),
                String::new(),
                String::new(),
            ),
        };
        let mut line = div()
            .id(("composer-option", index))
            .role(Role::ListBoxOption)
            .aria_selected(active)
            .h(px(self.row_height()))
            .w_full()
            .min_w_0()
            .flex()
            .items_center()
            .gap_2()
            .px_2()
            .rounded_md()
            .cursor_pointer()
            .when(active, |line| line.bg(p.selected))
            .hover(move |line| line.bg(p.hover))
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
        let mut label = div()
            .flex_1()
            .min_w_0()
            .flex()
            .flex_col()
            .child(div().truncate().font_weight(FontWeight::MEDIUM).child(name));
        if !description.is_empty() {
            label = label.child(
                div()
                    .truncate()
                    .text_size(px(p.ui_size - 1.))
                    .text_color(p.muted)
                    .child(description),
            );
        }
        line.child(Icon::new(icon).size(px(15.)).text_color(p.muted))
            .child(label)
            .when(!scope.is_empty(), |line| {
                line.child(
                    div()
                        .max_w(px(185.))
                        .truncate()
                        .text_size(px(p.ui_size - 1.))
                        .text_color(p.muted)
                        .child(scope),
                )
            })
            .into_any_element()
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
            .flex_none()
            .flex()
            .flex_col()
            .gap_1()
            .p_1()
            .mb_2()
            .overflow_hidden()
            .bg(p.panel)
            .border_1()
            .border_color(p.border)
            .rounded_lg()
            .shadow_md()
            .text_color(p.foreground)
            .text_size(px(p.ui_size));
        if let Some(status) = &self.status {
            menu = menu.child(
                div()
                    .px_2()
                    .py_1()
                    .text_color(p.muted)
                    .child(status.clone()),
            );
        }
        let count = self.choices.items.len();
        if count > 0 {
            let list = uniform_list(
                "composer-options",
                count,
                cx.processor(|view, range: Range<usize>, _, cx| {
                    range
                        .filter_map(|index| {
                            view.choices
                                .items
                                .get(index)
                                .map(|item| view.row(index, item, cx))
                        })
                        .collect::<Vec<_>>()
                }),
            )
            .track_scroll(&self.scroll)
            .w_full()
            .h(px((count.min(6) as f32 * self.row_height()).min(288.)));
            menu = menu.child(list);
        }
        if !files {
            let hint = self
                .choices
                .active
                .and_then(|i| self.choices.items.get(i))
                .and_then(|entry| match entry {
                    Choice::Entry(e) => e.argument_hint.as_deref(),
                    _ => None,
                });
            if let Some(hint) = hint.filter(|s| !s.is_empty()) {
                menu = menu.child(
                    div()
                        .px_2()
                        .text_color(p.muted)
                        .truncate()
                        .child(hint.to_owned()),
                );
            }
            let revision = self.revision;
            let help = if self.choices.active.is_some() {
                "↑ ↓ Move   Enter Select   Esc Close"
            } else {
                "Tab Manage   Esc Close"
            };
            menu = menu.child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .px_2()
                    .pt_1()
                    .border_t_1()
                    .border_color(p.border)
                    .text_size(px(p.ui_size - 1.))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .text_color(p.muted)
                            .child(help),
                    )
                    .child(
                        div()
                            .id("manage-extensions")
                            .role(Role::Button)
                            .cursor_pointer()
                            .rounded_md()
                            .px_2()
                            .py_1()
                            .when(self.manage_focus, |item| item.bg(p.selected))
                            .hover(move |item| item.bg(p.hover))
                            .on_mouse_down(MouseButton::Left, |_, window, _| {
                                window.prevent_default()
                            })
                            .on_click(cx.listener(move |view, _, _, cx| {
                                if view.revision == revision {
                                    view.manage(cx);
                                }
                            }))
                            .child("Manage extensions"),
                    ),
            );
        }
        menu.into_any_element()
    }
}
