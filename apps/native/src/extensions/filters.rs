//! Build project and account choices only when their menu opens.
use super::render::{button, row};
use super::*;
use gpui::{Anchor, AnyElement, Div, FontWeight, div, px};
use gpui_component::{
    Icon, Sizable,
    button::Button,
    menu::{DropdownMenu, PopupMenuItem},
};

impl Extensions {
    fn filter_menu<T: Clone + PartialEq + 'static>(
        &self,
        title: &'static str,
        current: String,
        selected: Option<T>,
        options: impl Fn(&Self) -> Vec<(Option<T>, String)> + 'static,
        choose: fn(&mut LibraryFilter, Option<T>),
        cx: &Context<Self>,
    ) -> AnyElement {
        let p = Palette::current(cx);
        let weak = cx.weak_entity();
        let generation = self.generation;
        Button::new(title)
            .small()
            .h(px(28.))
            .max_w_full()
            .w(px(148.))
            .px_2()
            .rounded(px(8.))
            .bg(if selected.is_some() { p.hover } else { p.panel })
            .border_color(p.input)
            .text_color(p.foreground)
            .accessibility_label(format!("{title}: {current}"))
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
                        Icon::empty()
                            .path("icons/chevron-down-md.svg")
                            .size(px(16.))
                            .text_color(p.muted),
                    ),
            )
            .dropdown_menu_with_anchor(Anchor::TopLeft, move |mut menu, _, cx| {
                menu = menu.min_w(px(192.)).max_h(px(320.)).scrollable(true);
                let Ok(choices) = weak.read_with(cx, |view, _| options(view)) else {
                    return menu;
                };
                for (value, label) in choices {
                    let active = value == selected;
                    let weak = weak.clone();
                    menu = menu.item(PopupMenuItem::new(label).checked(active).on_click(
                        move |_, _, cx| {
                            if active {
                                return;
                            }
                            let _ = weak.update(cx, |view, cx| {
                                if view.visible
                                    && view.tab == Tab::Installed
                                    && view.generation == generation
                                    && view.detail.is_none()
                                    && view.setup.is_none()
                                    && view.review.is_none()
                                {
                                    choose(&mut view.filter, value.clone());
                                    view.page = 0;
                                    cx.notify();
                                }
                            });
                        },
                    ));
                }
                menu
            })
            .into_any_element()
    }

    pub(super) fn filters(&self, cx: &Context<Self>) -> Div {
        let project = match self.filter.project.as_deref() {
            None => "All projects",
            Some("") => "Profile defaults",
            Some(id) => self
                .scope
                .projects
                .iter()
                .find(|p| p.id == id)
                .map_or(id, |p| p.name.as_str()),
        };
        let harness = self
            .filter
            .harness
            .as_deref()
            .map(|id| self.profile(id))
            .unwrap_or_else(|| "All harnesses".to_owned());
        let kind = self
            .filter
            .kind
            .map(|kind| format!("{}s", library::kind_name(kind)))
            .unwrap_or_else(|| "All types".to_owned());
        let mut bar = row()
            .child(self.filter_menu(
                "Project",
                project.to_owned(),
                self.filter.project.clone(),
                |view| {
                    let mut options = vec![
                        (None, "All projects".into()),
                        (Some(String::new()), "Profile defaults".into()),
                    ];
                    options.extend(
                        view.scope
                            .projects
                            .iter()
                            .map(|p| (Some(p.id.clone()), p.name.clone())),
                    );
                    options
                },
                |filter, value| filter.project = value,
                cx,
            ))
            .child(self.filter_menu(
                "Harness",
                harness,
                self.filter.harness.clone(),
                |view| {
                    let profiles = view
                        .inventory
                        .files
                        .iter()
                        .flat_map(|file| file.instances.iter())
                        .chain(view.scope.profiles.iter().map(|p| &p.provider_instance))
                        .chain(view.filter.harness.iter())
                        .collect::<BTreeSet<_>>();
                    let mut options = vec![(None, "All harnesses".into())];
                    options.extend(
                        profiles
                            .into_iter()
                            .map(|id| (Some(id.clone()), view.profile(id))),
                    );
                    options
                },
                |filter, value| filter.harness = value,
                cx,
            ))
            .child(self.filter_menu(
                "Type",
                kind,
                self.filter.kind,
                |_| {
                    let mut options = vec![(None, "All types".into())];
                    options.extend(
                        [
                            ExtensionKind::Plugin,
                            ExtensionKind::McpServer,
                            ExtensionKind::Skill,
                        ]
                        .map(|kind| (Some(kind), format!("{}s", library::kind_name(kind)))),
                    );
                    options
                },
                |filter, value| filter.kind = value,
                cx,
            ));
        if self.filter != LibraryFilter::default()
            || !self.installed_search.read(cx).value().is_empty()
        {
            bar = bar.child(button(
                "clear-installed",
                "Clear filters",
                cx,
                |view, window, cx| {
                    view.filter = LibraryFilter::default();
                    view.opening = None;
                    view.page = 0;
                    view.installed_search
                        .update(cx, |input, cx| input.set_value("", window, cx));
                    view.change_page(window, cx);
                },
            ));
        }
        bar
    }
}
