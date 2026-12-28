//! The list's grouping is an engine preference. Filters contain device and
//! project identities, so they stay on the computer displaying the list.
use super::*;
use activity::ActivityFilters;
use std::{
    fs,
    io::{self, Write},
    path::Path,
};

const FILE: &str = "activity-filters.json";

fn restore(profile: &Path) -> ActivityFilters {
    let path = profile.join(FILE);
    if fs::symlink_metadata(&path).is_ok_and(|m| m.is_file() && m.len() <= 1024 * 1024)
        && let Ok(raw) = fs::read_to_string(path)
    {
        return ActivityFilters::from_storage_json(&raw);
    }
    ActivityFilters::default()
}

fn persist(profile: &Path, f: &ActivityFilters) -> io::Result<()> {
    let bytes = json!({"filters":{"status":f.status,"project":f.project,"provider":f.provider,
        "worktree":f.worktree,"read":f.read,"date":f.date,"environment":f.environment}})
    .to_string();
    if bytes.len() > 1024 * 1024 {
        return Err(io::Error::other("Filter settings are too large."));
    }
    let temp = profile.join(format!(".activity-{}.tmp", id()));
    let mut options = fs::OpenOptions::new();
    options.create_new(true).write(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let mut file = options.open(&temp)?;
    let result = (|| {
        file.write_all(bytes.as_bytes())?;
        file.sync_all()?;
        drop(file);
        fs::rename(&temp, profile.join(FILE))
    })();
    if result.is_err() {
        let _ = fs::remove_file(temp);
    }
    result
}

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
    (Field::Status, "Status", "circle"),
    (Field::Project, "Project", "folder"),
    (Field::Provider, "Provider", "square-terminal"),
    (Field::Read, "Read status", "mail"),
    (Field::Worktree, "Worktree", "git-branch"),
    (Field::Date, "Last activity", "clock"),
];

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
                for (i, (id, snapshot)) in computers.inputs(model).enumerate() {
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
                    .flat_map(|(_, snapshot)| &snapshot.sessions)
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
        profile: &Path,
    ) -> Vec<activity::Group<activity::ActivityRow<'a>>> {
        if !self.loaded {
            self.filters = restore(profile);
            self.loaded = true;
        }
        let now = chrono::Utc::now().timestamp_millis();
        self.hidden = 0;
        self.empty = false;
        if active {
            let opened = selected
                .filter(|id| self.opened.as_deref() == Some(*id))
                .map(|id| ("local", id));
            let (groups, hidden) = activity::merged(
                self.computers.inputs(model),
                activity::sidebar_grouping(&model.settings),
                now,
                &self.filters,
                opened,
            );
            self.hidden = hidden;
            self.empty = groups.is_empty() && !self.filters.is_empty();
            return groups;
        }
        let snapshot = &model.snapshot;
        let index: HashMap<_, _> = snapshot
            .sessions
            .iter()
            .enumerate()
            .map(|(i, s)| (s.id.as_str(), i))
            .collect();
        let background: HashSet<_> = snapshot.background_task_sessions.iter().flatten().collect();
        activity::groups(snapshot, &model.settings, false, now)
            .into_iter()
            .map(|g| activity::Group {
                id: g.id,
                title: g.title,
                project_id: g.project_id,
                sessions: g
                    .sessions
                    .into_iter()
                    .filter_map(|id| {
                        let &i = index.get(id.as_str())?;
                        Some(activity::ActivityRow {
                            source: 0,
                            index: i,
                            session: &snapshot.sessions[i],
                            background: background.contains(&id),
                        })
                    })
                    .collect(),
            })
            .collect()
    }
}

impl Desktop {
    fn apply_filters(&mut self, cx: &mut Cx) {
        let state = &mut self.sidebar_state;
        state.opened = None;
        if persist(&self.host.directory, &state.filters).is_err() {
            self.notice = Some(
                "Filters changed for this window, but could not be saved on this computer.".into(),
            );
        }
        self.collapsed.retain(|key| !key.starts_with("activity:"));
        self.rebuild_sidebar();
        cx.notify();
    }

    pub(in crate::desktop) fn activity_menu(&self, p: Palette, cx: &Cx) -> Div {
        if self
            .menu_trigger
            .as_ref()
            .is_some_and(|id| id.as_ref() == "activity-computers")
        {
            return self.computer_menu(p, cx);
        }
        let state = &self.sidebar_state;
        let mut menu = panel(p).w(px(268.)).max_h(px(430.));
        if let Some(field) = state.filter {
            let title = FIELDS
                .iter()
                .find(|f| f.0 == field)
                .map_or("Filter", |v| v.1);
            menu = menu
                .child(
                    action(
                        "back-to-filters",
                        "Back to filters",
                        p,
                        cx,
                        |this, _, cx| {
                            this.sidebar_state.filter = None;
                            cx.notify();
                        },
                    )
                    .px_2()
                    .child(mark("arrow-left", 15., p.muted))
                    .child(title),
                )
                .child(separator(p));
            let mut items = column()
                .id("filter-values")
                .max_h(px(344.))
                .overflow_y_scroll();
            let selected = field.values(&state.filters);
            let mut options = field.options(&self.model, &state.computers);
            for key in selected {
                if !options.iter().any(|(id, _)| id == key) {
                    options.push((key.clone(), "Unavailable".into()));
                }
            }
            if options.is_empty() {
                items = items.child(caption("No options available", p).px_2());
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
                    .px_2()
                    .w_full()
                    .child(mark(if checked { "check" } else { "circle" }, 14., p.muted))
                    .child(div().flex_1().truncate().child(label)),
                );
            }
            return menu.child(items);
        }
        menu = menu.child(caption("Filter", p).px_2().py_1());
        for (field, label, glyph) in FIELDS {
            let count = field.values(&state.filters).len();
            menu = menu.child(
                action(
                    format!("field-{label}"),
                    label,
                    p,
                    cx,
                    move |this, _, cx| {
                        this.sidebar_state.filter = Some(field);
                        cx.notify();
                    },
                )
                .px_2()
                .w_full()
                .child(mark(glyph, 15., p.muted))
                .child(div().flex_1().child(label))
                .when(count > 0, |d| d.child(caption(count.to_string(), p)))
                .child(mark("chevron-right", 14., p.muted)),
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
        menu = menu
            .child(separator(p))
            .child(caption("Group by", p).px_2().py_1());
        let grouping = activity::sidebar_grouping(&self.model.settings);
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
                        let mut next = activity::sidebar_grouping(&this.model.settings);
                        if attention {
                            next.attention = !enabled;
                        } else {
                            next.last_activity = !enabled;
                        }
                        this.sidebar_setting(true, Some(next), cx);
                    },
                )
                .px_2()
                .w_full()
                .child(mark(if enabled { "check" } else { "circle" }, 14., p.muted))
                .child(label),
            );
        }
        menu.child(separator(p)).child(menu_item(
            "refresh-computers",
            "Refresh computers",
            "rotate-cw",
            p,
            cx,
            |this, _, cx| {
                this.sync_activity_computers(false, cx);
                cx.notify();
            },
        ))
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
                    this.dismiss(cx);
                })
                .px_2()
                .w_full()
                .child(mark(
                    if chosen.is_empty() { "check" } else { "circle" },
                    14.,
                    p.muted,
                ))
                .child("All computers"),
            )
            .child(separator(p));
        for (i, (id, _)) in state.computers.inputs(&self.model).enumerate() {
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
                .child(mark(
                    if selected { "check" } else { "circle" },
                    14.,
                    p.muted,
                ))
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
    use super::{ActivityFilters, Field, persist, restore};
    #[test]
    fn local_filter_replacement_preserves_multiple_selections_but_only_one_period() {
        let dir = tempfile::tempdir().unwrap();
        let mut f = ActivityFilters::default();
        Field::Status.toggle(&mut f, "working");
        Field::Date.toggle(&mut f, "today");
        persist(dir.path(), &f).unwrap();
        Field::Status.toggle(&mut f, "attention");
        Field::Date.toggle(&mut f, "week");
        persist(dir.path(), &f).unwrap();
        let saved = restore(dir.path());
        assert_eq!(saved.status, ["working", "attention"]);
        assert_eq!(saved.date, ["week"]);
        assert!(restore(tempfile::tempdir().unwrap().path()).is_empty());
    }
}
