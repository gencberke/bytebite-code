//! The list's grouping is an engine preference. Filters contain device and
//! project identities, so they stay on the computer displaying the list.
use super::*;
use activity::ActivityFilters;

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub(super) enum Field {
    Computer,
    Status,
    Project,
    Provider,
    Read,
    Worktree,
    Date,
}

const FIELDS: [(Field, &str, &str); 7] = [
    (Field::Computer, "Computer", "desktop"),
    (Field::Status, "Status", "circle-dashed"),
    (Field::Project, "Project", "folder"),
    (Field::Provider, "Provider", "code-square-slash"),
    (Field::Read, "Read status", "mail"),
    (Field::Worktree, "Worktree", "branch"),
    (Field::Date, "Last activity", "clock"),
];

/// An option keeps the room of its check while it is off.
fn chosen_mark(on: bool, p: Palette) -> Svg {
    mark("check", 14., p.muted).when(!on, |check| check.opacity(0.))
}

fn menu_label(text: &'static str, p: Palette) -> Div {
    caption(text, p)
        .font_weight(FontWeight::MEDIUM)
        .px_2()
        .pt(px(6.))
        .pb(px(4.))
}

impl Field {
    fn values(self, f: &ActivityFilters) -> &[String] {
        match self {
            Self::Computer => &f.environment,
            Self::Status => &f.status,
            Self::Project => &f.project,
            Self::Provider => &f.provider,
            Self::Read => &f.read,
            Self::Worktree => &f.worktree,
            Self::Date => &f.date,
        }
    }

    fn toggle(self, f: &mut ActivityFilters, value: &str) {
        let values = match self {
            Self::Computer => &mut f.environment,
            Self::Status => &mut f.status,
            Self::Project => &mut f.project,
            Self::Provider => &mut f.provider,
            Self::Read => &mut f.read,
            Self::Worktree => &mut f.worktree,
            Self::Date => &mut f.date,
        };
        if values.iter().any(|v| v == value) {
            values.retain(|v| v != value);
        } else {
            if self == Self::Date {
                values.clear();
            }
            values.push(value.into());
        }
    }

    fn options(self, model: &Model, computers: &computers::Computers) -> Vec<(String, String)> {
        let fixed: &[(&str, &str)] = match self {
            Self::Computer => {
                return computers
                    .inputs(model)
                    .enumerate()
                    .map(|(i, (id, _, _))| {
                        let label = computers
                            .source(i)
                            .map(|c| c.label.as_str())
                            .or(computers.local_label.as_deref())
                            .unwrap_or("This computer");
                        (id.to_owned(), label.to_owned())
                    })
                    .collect();
            }
            Self::Status => &[
                ("attention", "Needs you"),
                ("working", "Working"),
                ("done", "Done"),
                ("failed", "Failed"),
                ("idle", "Idle"),
            ],
            Self::Read => &[("unread", "Unread"), ("read", "Read")],
            Self::Worktree => &[("linked", "Worktree"), ("plain", "No worktree")],
            Self::Date => &[
                ("today", "Today"),
                ("week", "Last 7 days"),
                ("month", "Last 30 days"),
            ],
            Self::Project => {
                let mut items = Vec::new();
                for (i, (id, snapshot, _)) in computers.inputs(model).enumerate() {
                    let label = computers
                        .source(i)
                        .map_or("This computer", |c| c.label.as_str());
                    for project in &snapshot.projects {
                        let name = if computers.items.is_empty() {
                            project.name.clone()
                        } else {
                            format!("{} · {label}", project.name)
                        };
                        items.push((json!([id, project.id]).to_string(), name));
                    }
                }
                items.push(("none".into(), "Without a project".into()));
                return items;
            }
            Self::Provider => {
                let providers: std::collections::BTreeSet<_> = computers
                    .inputs(model)
                    .flat_map(|(_, snapshot, _)| &snapshot.sessions)
                    .map(|s| s.provider.as_str())
                    .collect();
                return providers
                    .into_iter()
                    .map(|id| (id.to_owned(), provider_label(id).to_owned()))
                    .collect();
            }
        };
        fixed.iter().map(|&(k, v)| (k.into(), v.into())).collect()
    }
}

impl State {
    #[cfg(feature = "driver")]
    pub(in crate::desktop) fn driver_idle_only(&self) -> bool {
        self.filters.status == ["idle"]
            && self.filters.environment.is_empty()
            && self.filter_count() == 1
    }

    #[cfg(feature = "driver")]
    pub(in crate::desktop) fn driver_kept(&self, session: &str) -> bool {
        self.opened.as_deref() == Some(session)
    }

    pub(super) fn filter_count(&self) -> usize {
        FIELDS
            .iter()
            .filter(|(field, _, _)| !field.values(&self.filters).is_empty())
            .count()
    }

    pub(super) fn grouped<'a>(
        &'a mut self,
        model: &'a Model,
        active: bool,
        selected: Option<&str>,
    ) -> Vec<computers::Section<'a>> {
        self.hidden = 0;
        self.empty = false;
        if active {
            let opened = selected
                .filter(|id| self.opened.as_deref() == Some(*id))
                .map(|id| ("local", id));
            let (groups, hidden, refresh) = activity::merged_with_checkouts(
                self.computers.inputs(model),
                self.grouping(model),
                chrono::Utc::now().timestamp_millis(),
                &self.filters,
                opened,
                &self.checkouts.values,
            );
            // A tab opened outside Activity becomes sticky only after it
            // actually matched these filters. A peer can have the same ID.
            if opened.is_none()
                && !self.filters.is_empty()
                && let Some(id) = selected
                && groups
                    .iter()
                    .flat_map(|group| &group.sessions)
                    .any(|row| row.source == 0 && row.session.id == id)
            {
                self.opened = Some(id.to_owned());
            }
            self.refresh = refresh;
            self.hidden = hidden;
            self.empty = groups.is_empty() && !self.filters.is_empty();
            return vec![computers::Section {
                owner: None,
                groups,
            }];
        }
        let sections = self
            .computers
            .project_sections(&model.snapshot, self.preference(model));
        self.project_lines.clear();
        for group in &sections[0].groups {
            if group.sessions.len() < 2
                || !group.project_id.as_deref().is_some_and(|id| {
                    activity::ProjectSort::read(self.preference(model), id)
                        == activity::ProjectSort::Activity
                })
            {
                continue;
            }
            for row in &group.sessions {
                let s = row.session;
                if (s.latest_turn_status.is_active() && s.latest_turn_started_at_ms.is_none())
                    || (!s.latest_turn_status.is_active() && kept(s, row.background))
                {
                    self.project_lines.push((row.index, s.last_activity_at_ms));
                }
            }
        }
        self.project_order.clear();
        for (source, section) in sections.iter().enumerate() {
            self.project_order.extend(
                section
                    .groups
                    .iter()
                    .flat_map(|g| &g.sessions)
                    .map(|item| (source, item.index)),
            );
        }
        sections
    }
}

impl Sidebar {
    fn apply_filters(&mut self, cx: &mut Cx) {
        let state = &mut self.sidebar_state;
        state.opened = None;
        if self
            .host
            .device_preferences()
            .save_filters(&state.filters)
            .is_err()
        {
            self.services.notices.show(
                "Filters changed for this window, but could not be saved on this computer.".into(),
                cx,
            );
        }
        self.collapsed.retain(|key| !key.starts_with("activity:"));
        if !self.activity && !state.filters.is_empty() {
            self.sidebar_setting(true, None, cx);
        } else {
            self.rebuild_sidebar(cx);
        }
        cx.notify();
    }

    pub(in crate::desktop) fn activity_menu(&self, p: Palette, cx: &Cx) -> Div {
        let state = &self.sidebar_state;
        let mut menu = panel(p)
            .w(px(240.))
            .gap_0()
            .p(px(4.))
            .child(menu_label("View", p));
        for (active, label) in [(false, "Projects"), (true, "Activity")] {
            let checked = self.activity == active;
            menu = menu.child(
                action(format!("view-{label}"), label, p, cx, move |this, w, cx| {
                    this.run_menu(
                        std::rc::Rc::new(move |this, _, cx| {
                            if this.activity != active {
                                this.sidebar_setting(active, None, cx);
                            }
                        }),
                        w,
                        cx,
                    );
                })
                .when_some(
                    state.view_first.as_ref().filter(|_| !active),
                    |el, focus| el.track_focus(focus),
                )
                .role(Role::MenuItemRadio)
                .aria_toggled(checked.into())
                .px_2()
                .gap_2()
                .h(px(28.))
                .w_full()
                .on_hover(cx.listener(|this, over: &bool, _, cx| {
                    if *over {
                        this.open_filter(None, cx);
                    }
                }))
                .child(chosen_mark(checked, p))
                .child(label),
            );
        }
        menu = menu
            .child(separator(p))
            .child(menu_label("Filter activity", p));
        for (field, label, glyph) in FIELDS {
            if field == Field::Computer
                && state.computers.items.is_empty()
                && state.filters.environment.is_empty()
            {
                continue;
            }
            let open = state.filter == Some(field);
            let options = state
                .filter_options
                .get(&field)
                .map_or(&[][..], Vec::as_slice);
            let chosen: Option<SharedString> = match field.values(&state.filters) {
                [] => None,
                [one] => Some(
                    options
                        .iter()
                        .find(|(id, _)| id.as_ref() == one.as_str())
                        .map_or_else(|| "Unavailable".into(), |(_, label)| label.clone()),
                ),
                many => Some(many.len().to_string().into()),
            };
            menu = menu.child(
                action(
                    format!("field-{label}"),
                    label,
                    p,
                    cx,
                    move |this, w, cx| {
                        this.open_filter(Some(field), cx);
                        if w.last_input_was_keyboard() {
                            this.focus_submenu(w, cx);
                        }
                    },
                )
                .on_key_down(cx.listener(move |this, event: &KeyDownEvent, w, cx| {
                    if event.keystroke.key == "right" && !event.keystroke.modifiers.modified() {
                        this.open_filter(Some(field), cx);
                        this.focus_submenu(w, cx);
                        cx.stop_propagation();
                        w.prevent_default();
                    }
                }))
                .aria_expanded(open)
                .relative()
                .px_2()
                .gap_2()
                .h(px(28.))
                .w_full()
                .when(open, |row| row.bg(p.hover))
                .on_hover(cx.listener(move |this, over: &bool, _, cx| {
                    if *over {
                        this.open_filter(Some(field), cx);
                    }
                }))
                .child(mark(glyph, 16., p.muted))
                .child(div().flex_1().child(label))
                .children(chosen.map(|text| caption(text, p).max_w(px(96.)).truncate()))
                .child(mark("chevron-right", 16., p.muted))
                .when(open, |row| {
                    row.child(
                        div().absolute().left(px(234.)).top(px(-5.)).child(
                            deferred(
                                anchored()
                                    .snap_to_window_with_margin(px(8.))
                                    .child(self.filter_values(field, options, p, cx)),
                            )
                            .priority(2),
                        ),
                    )
                }),
            );
        }
        if state.filter_count() > 0 {
            menu = menu.child(menu_item(
                "clear-activity-filters",
                "Clear filters",
                "x",
                p,
                cx,
                |this, _, cx| {
                    this.sidebar_state.filters = ActivityFilters::default();
                    this.apply_filters(cx);
                },
            ));
        }
        menu = menu
            .child(separator(p))
            .child(menu_label("Group activity by", p));
        let grouping = self.sidebar_state.grouping(self.services.model.read(cx));
        for (attention, label, enabled) in [
            (true, "Attention", grouping.attention),
            (false, "Last activity", grouping.last_activity),
        ] {
            menu = menu.child(
                action(
                    format!("group-{label}"),
                    label,
                    p,
                    cx,
                    move |this, _, cx| {
                        let mut next = this.sidebar_state.grouping(this.services.model.read(cx));
                        if attention {
                            next.attention = !enabled;
                        } else {
                            next.last_activity = !enabled;
                        }
                        this.sidebar_setting(true, Some(next), cx);
                    },
                )
                .px_2()
                .gap_2()
                .h(px(28.))
                .w_full()
                .on_hover(cx.listener(|this, over: &bool, _, cx| {
                    if *over {
                        this.open_filter(None, cx);
                    }
                }))
                .role(Role::CheckBox)
                .aria_toggled(enabled.into())
                .child(chosen_mark(enabled, p))
                .child(label),
            );
        }
        menu
    }

    pub(in crate::desktop) fn close_filter(&mut self, cx: &mut Cx) -> bool {
        if std::mem::take(&mut self.sidebar_state.sorting) {
            cx.notify();
            return true;
        }
        let open = self.sidebar_state.filter.is_some();
        self.open_filter(None, cx);
        open
    }

    pub(super) fn focus_submenu(&self, w: &mut Window, cx: &mut Cx) {
        if let Some(parent) = w.focused(cx) {
            let first = cx.focus_handle();
            first.focus(w, cx);
            self.services
                .window_state
                .update(cx, |s, _| s.filter_focus = Some((parent, first)));
            cx.notify();
        }
    }

    // Read a field's inventory when entering it. In particular, unrelated
    // paints must never walk all Sessions to sort the available providers.
    fn prepare_field(&mut self, field: Field, cx: &App) {
        let state = &mut self.sidebar_state;
        let mut options = field.options(self.services.model.read(cx), &state.computers);
        for key in field.values(&state.filters) {
            if !options.iter().any(|(id, _)| id == key) {
                options.push((key.clone(), "Unavailable".into()));
            }
        }
        state.filter_options.insert(
            field,
            options
                .into_iter()
                .map(|(k, v)| (k.into(), v.into()))
                .collect(),
        );
    }

    pub(in crate::desktop) fn prepare_filter_labels(&mut self, cx: &App) {
        for (field, ..) in FIELDS {
            if field.values(&self.sidebar_state.filters).len() == 1 {
                self.prepare_field(field, cx);
            }
        }
    }

    fn open_filter(&mut self, field: Option<Field>, cx: &mut Cx) {
        if self.sidebar_state.filter != field {
            if let Some(field) = field {
                self.prepare_field(field, cx);
            }
            self.sidebar_state.filter = field;
            cx.notify();
        }
    }

    /// The values of one filter, beside its row.
    fn filter_values(
        &self,
        field: Field,
        options: &[(SharedString, SharedString)],
        p: Palette,
        cx: &Cx,
    ) -> Stateful<Div> {
        let selected = field.values(&self.sidebar_state.filters);
        let mut items = panel(p)
            .id("filter-values")
            .w(px(208.))
            .gap_0()
            .p(px(4.))
            .max_h(px(344.))
            .overflow_y_scroll()
            .occlude()
            .on_key_down(|event, _, cx| {
                if event.keystroke.key == "right" {
                    cx.stop_propagation();
                }
            })
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation());
        let first = self.state(cx).filter_focus.as_ref().map(|(_, first)| first);
        if options.is_empty() {
            items = items
                .when_some(first, |el, focus| el.track_focus(focus))
                .child(caption("No options available", p).px_2());
        }
        for (i, (value, label)) in options.iter().cloned().enumerate() {
            let checked = selected.iter().any(|id| id.as_str() == value.as_ref());
            items = items.child(
                action(
                    format!("filter-choice-{i}"),
                    label.clone(),
                    p,
                    cx,
                    move |this, _, cx| {
                        field.toggle(&mut this.sidebar_state.filters, &value);
                        this.apply_filters(cx);
                    },
                )
                .when_some(first.filter(|_| i == 0), |el, focus| el.track_focus(focus))
                .px_2()
                .gap_2()
                .h(px(28.))
                .flex_shrink_0()
                .w_full()
                .role(Role::CheckBox)
                .aria_toggled(checked.into())
                .child(chosen_mark(checked, p))
                .child(div().flex_1().truncate().child(label)),
            );
        }
        items
    }

    pub(super) fn view_button(&mut self, head: &Head, p: Palette, cx: &Cx) -> Stateful<Div> {
        let bounds = std::rc::Rc::new(std::cell::Cell::new(Bounds::default()));
        let pointer = bounds.clone();
        let keyboard = bounds.clone();
        let hint = if head.activity {
            "Show projects"
        } else {
            "Show activity"
        };
        action("sidebar-Activity", "Activity view", p, cx, |this, _, cx| {
            cx.emit(SidebarEvent::Activity(!this.activity));
        })
        .track_focus(
            self.sidebar_state
                .view_focus
                .get_or_insert_with(|| cx.focus_handle()),
        )
        .aria_toggled(head.activity.into())
        .relative()
        .justify_center()
        .w(px(28.))
        .when(head.activity, |el| el.bg(p.selected))
        .child(mark("list-filter", 16., p.sidebar_secondary))
        .when(head.filters > 0, |el| {
            let count = head.filters;
            el.w_auto()
                .gap(px(4.))
                .px(px(6.))
                .aria_description(format!(
                    "{count} {}",
                    if count == 1 { "filter" } else { "filters" }
                ))
                .child(caption(count.to_string(), p).text_color(p.sidebar_secondary))
        })
        .tooltip(move |w, cx| {
            bytebite_code_native::tooltip::Tooltip::element(move |_, _| {
                column()
                    .child(hint)
                    .child(div().opacity(0.7).child("Right-click for options"))
            })
            .build(w, cx)
        })
        .on_mouse_down(
            MouseButton::Right,
            cx.listener(move |_, _, _, cx| {
                cx.stop_propagation();
                cx.emit(SidebarEvent::ActivityOptions(pointer.get()));
            }),
        )
        .on_key_down(cx.listener(move |this, event: &KeyDownEvent, w, cx| {
            if event.keystroke.key == "down"
                && !event.keystroke.modifiers.modified()
                && this.state(cx).popover.is_none()
            {
                cx.stop_propagation();
                w.prevent_default();
                if !event.is_held {
                    cx.emit(SidebarEvent::ActivityOptions(keyboard.get()));
                }
            }
        }))
        .child(
            canvas(|_, _, _| (), move |area, _, _, _| bounds.set(area))
                .absolute()
                .inset_0()
                .size_full(),
        )
    }

    pub(super) fn activity_notice(&self, p: Palette, cx: &Cx) -> Div {
        let hidden = self.sidebar_state.hidden;
        let mut note = if self.sidebar_state.empty {
            "No matching sessions. ".to_owned()
        } else {
            String::new()
        };
        if hidden > 0 {
            note.push_str(&if hidden == 1 {
                "1 hidden session needs you".into()
            } else {
                format!("{hidden} hidden sessions need you")
            });
        }
        row()
            .px_2()
            .py_1()
            .flex_shrink_0()
            .child(caption(note, p).flex_1())
            .child(button(
                "show-all-activity",
                if hidden > 0 { "Show" } else { "Clear filters" },
                p,
                cx,
                |this, _, cx| {
                    this.sidebar_state.filters = ActivityFilters::default();
                    this.apply_filters(cx);
                },
            ))
    }
}

#[cfg(test)]
mod tests {
    use super::{ActivityFilters, Field, State};

    #[test]
    fn computer_counts_as_one_filter_even_with_multiple_devices() {
        let mut state = State::new(ActivityFilters::default());
        Field::Computer.toggle(&mut state.filters, "local");
        Field::Computer.toggle(&mut state.filters, "laptop");
        Field::Status.toggle(&mut state.filters, "working");
        assert_eq!(state.filter_count(), 2);
        Field::Status.toggle(&mut state.filters, "working");
        assert_eq!(state.filter_count(), 1);
        assert_eq!(state.filters.environment, ["local", "laptop"]);
    }
    use bytebite_code_native_client::device_preferences::DevicePreferences;
    #[test]
    fn local_filter_replacement_preserves_multiple_selections_but_only_one_period() {
        let (preferences, _directory) = DevicePreferences::temporary();
        let mut f = ActivityFilters::default();
        Field::Status.toggle(&mut f, "working");
        Field::Date.toggle(&mut f, "today");
        preferences.save_filters(&f).unwrap();
        Field::Status.toggle(&mut f, "attention");
        Field::Date.toggle(&mut f, "week");
        preferences.save_filters(&f).unwrap();
        let saved = preferences.filters();
        assert_eq!(saved.status, ["working", "attention"]);
        assert_eq!(saved.date, ["week"]);
        assert!(DevicePreferences::temporary().0.filters().is_empty());
    }
}
