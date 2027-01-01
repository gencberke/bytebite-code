//! The list's grouping is an engine preference. Filters contain device and
//! project identities, so they stay on the computer displaying the list.
use super::*;
use activity::ActivityFilters;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Field {
    Status,
    Project,
    Provider,
    Read,
    Worktree,
    Date,
}

const FIELDS: [(Field, &str, &str); 6] = [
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
        self.computers.project_sections(&model.snapshot)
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
        self.rebuild_sidebar(cx);
        cx.notify();
    }

    pub(in crate::desktop) fn activity_menu(&self, p: Palette, cx: &Cx) -> Div {
        if self
            .state(cx)
            .menu_trigger
            .as_ref()
            .is_some_and(|id| id.as_ref() == "activity-computers")
        {
            return self.computer_menu(p, cx);
        }
        let state = &self.sidebar_state;
        let mut menu = panel(p).w(px(240.)).gap_0().p(px(4.));
        menu = menu.child(menu_label("Filter", p));
        for (field, label, glyph) in FIELDS {
            let options = field.options(self.services.model.read(cx), &state.computers);
            let chosen = match field.values(&state.filters) {
                [] => None,
                [one] => Some(
                    options
                        .iter()
                        .find(|(id, _)| id == one)
                        .map_or_else(|| "Unavailable".into(), |(_, label)| label.to_string()),
                ),
                many => Some(many.len().to_string()),
            };
            let open = state.filter == Some(field);
            menu =
                menu.child(
                    action(
                        format!("field-{label}"),
                        label,
                        p,
                        cx,
                        move |this, _, cx| this.open_filter(Some(field), cx),
                    )
                    .on_key_down(cx.listener(move |this, event: &KeyDownEvent, w, cx| {
                        if event.keystroke.key == "right"
                            && !event.keystroke.modifiers.modified()
                            && let Some(parent) = w.focused(cx)
                        {
                            this.open_filter(Some(field), cx);
                            let first = cx.focus_handle();
                            first.focus(w, cx);
                            this.services
                                .window_state
                                .update(cx, |s, _| s.filter_focus = Some((parent, first)));
                            cx.stop_propagation();
                            cx.notify();
                        }
                    }))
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
                                deferred(self.filter_values(field, options, p, cx)).priority(2),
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
                    let environment = std::mem::take(&mut this.sidebar_state.filters.environment);
                    this.sidebar_state.filters = ActivityFilters {
                        environment,
                        ..Default::default()
                    };
                    this.apply_filters(cx);
                },
            ));
        }
        menu = menu.child(separator(p)).child(menu_label("Group by", p));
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
                .child(chosen_mark(enabled, p))
                .child(label),
            );
        }
        menu
    }

    pub(in crate::desktop) fn close_filter(&mut self, cx: &mut Cx) -> bool {
        let open = self.sidebar_state.filter.is_some();
        self.open_filter(None, cx);
        open
    }

    fn open_filter(&mut self, field: Option<Field>, cx: &mut Cx) {
        if self.sidebar_state.filter != field {
            self.sidebar_state.filter = field;
            cx.notify();
        }
    }

    /// The values of one filter, beside its row.
    fn filter_values(
        &self,
        field: Field,
        mut options: Vec<(String, String)>,
        p: Palette,
        cx: &Cx,
    ) -> Stateful<Div> {
        let selected = field.values(&self.sidebar_state.filters);
        for key in selected {
            if !options.iter().any(|(id, _)| id == key) {
                options.push((key.clone(), "Unavailable".into()));
            }
        }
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
        for (i, (value, label)) in options.into_iter().enumerate() {
            let checked = selected.contains(&value);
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
                .child(chosen_mark(checked, p))
                .child(div().flex_1().truncate().child(label)),
            );
        }
        items
    }

    pub(super) fn computer_filter(&self, p: Palette, cx: &Cx) -> Option<Stateful<Div>> {
        let state = &self.sidebar_state;
        let chosen = &state.filters.environment;
        let items = &state.computers.items;
        if items.is_empty() && chosen.is_empty() {
            return None;
        }
        let only = items
            .iter()
            .find(|c| chosen.len() == 1 && c.peer.activity_id() == chosen[0]);
        let label = match chosen.as_slice() {
            [] => "All computers".into(),
            [id] if id == "local" => "This computer".into(),
            [_] => only.map_or_else(|| "Unavailable computer".into(), |c| c.label.clone()),
            ids => format!("{} computers", ids.len()),
        };
        let glyph = if only.is_some_and(|c| c.laptop) {
            "laptop"
        } else {
            "desktop"
        };
        Some(
            menu_action(
                "activity-computers",
                format!("Computers, {label}"),
                p,
                cx,
                |this, w, cx| this.toggle(Popover::Activity, w, cx),
            )
            .h(px(24.))
            .min_w(px(24.))
            .px(px(4.))
            .gap(px(4.))
            .child(mark(glyph, 15., p.muted))
            .when(!chosen.is_empty(), |d| {
                d.flex_1()
                    .bg(p.selected)
                    .child(caption(label, p).truncate())
            }),
        )
    }

    fn computer_menu(&self, p: Palette, cx: &Cx) -> Div {
        let state = &self.sidebar_state;
        let chosen = &state.filters.environment;
        let mut menu = panel(p)
            .w(px(224.))
            .child(
                action("all-computers", "All computers", p, cx, |this, _, cx| {
                    this.sidebar_state.filters.environment.clear();
                    this.apply_filters(cx);
                    cx.emit(SidebarEvent::Dismiss);
                })
                .px_2()
                .w_full()
                .child(chosen_mark(chosen.is_empty(), p))
                .child("All computers"),
            )
            .child(separator(p));
        for (i, (id, _, _)) in state
            .computers
            .inputs(self.services.model.read(cx))
            .enumerate()
        {
            let item = state.computers.source(i);
            let label = item
                .map_or("This computer", |c| c.label.as_str())
                .to_owned();
            let glyph = if item.is_some_and(|c| c.laptop) {
                "laptop"
            } else {
                "desktop"
            };
            let id = id.to_owned();
            let selected = chosen.contains(&id);
            menu = menu.child(
                action(
                    format!("activity-computer-{i}"),
                    label.clone(),
                    p,
                    cx,
                    move |this, _, cx| {
                        let selected = &mut this.sidebar_state.filters.environment;
                        if selected.contains(&id) {
                            selected.retain(|v| v != &id);
                        } else {
                            selected.push(id.clone());
                        }
                        this.apply_filters(cx);
                    },
                )
                .px_2()
                .w_full()
                .child(chosen_mark(selected, p))
                .child(mark(glyph, 14., p.muted))
                .child(div().flex_1().truncate().child(label)),
            );
        }
        menu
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
    use super::{ActivityFilters, Field};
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
