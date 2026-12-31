mod archive_actions;
mod archive_computers;
mod archive_tray;
pub(super) use archive_tray::ArchiveTarget;
mod archive_undo;
mod checkouts;
mod choices;
mod computers;
mod filters;
pub(super) use activity::Indicator;
use activity::preview as tip;
use bytebite_code_native_client::session_preview::Request as PreviewRequest;
mod peek;
pub(super) use peek::StatusPosition;
mod projects;
mod sessions;
use super::*;

/// The list has a fixed viewport. Reuse its layout and paint between scene
/// ticks, while keeping selection, engine changes and clocks on the desktop.
pub(super) struct SessionRows {
    desktop: WeakEntity<Desktop>,
    _updates: Subscription,
    #[cfg(feature = "driver")]
    pub(super) renders: u64,
}

impl SessionRows {
    pub(super) fn new(cx: &mut Cx) -> Entity<Self> {
        let desktop = cx.entity();
        cx.new(|cx| Self {
            desktop: desktop.downgrade(),
            _updates: cx.observe(&desktop, |_, _, cx| cx.notify()),
            #[cfg(feature = "driver")]
            renders: 0,
        })
    }
}

impl Render for SessionRows {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        #[cfg(feature = "driver")]
        {
            self.renders += 1;
        }
        let desktop = self.desktop.clone();
        let Ok(state) = desktop.read_with(cx, |view, _| {
            // A reused frame must retain the next deadline of its visible rows.
            view.sidebar_state.row_refresh.set(i64::MAX);
            view.sidebar_list.clone()
        }) else {
            return div().into_any_element();
        };
        list(state, move |index, window, cx| {
            desktop
                .update(cx, |view, cx| view.sidebar_row(index, window, cx))
                .unwrap_or_else(|_| div().into_any_element())
        })
        .size_full()
        .into_any_element()
    }
}

#[derive(Default)]
pub(super) struct State {
    pub(super) undo: archive_undo::Undo,
    peek: peek::Peek,
    preview: Option<tip::Preview>,
    #[cfg(feature = "driver")]
    pub(super) peek_visible: std::cell::Cell<bool>,
    checkouts: checkouts::Checkouts,
    choices: choices::Choices,
    computers: computers::Computers,
    pub(in crate::desktop) project_starts: crate::peer::ProjectStarts,
    peer_archives: Option<Vec<archive_computers::Section>>,
    pub(super) visiting_archive: bool,
    peer_restores: Vec<crate::remote::archive::Archived>,
    peer_offers: Vec<archive_actions::Offer>,
    peer_confirmations: HashMap<crate::remote::Peer, (String, Task<()>)>,
    peer_archiving: Vec<crate::remote::archive::ArchiveCandidate>,
    edit: Option<projects::Edit>,
    session_edit: Option<sessions::Edit>,
    filter: Option<filters::Field>,
    filters: activity::ActivityFilters,
    provider_colors: bool,
    opened: Option<String>,
    hidden: usize,
    pub(super) refresh: i64,
    pub(super) row_refresh: std::cell::Cell<i64>,
    empty: bool,
}

impl State {
    pub(super) fn new(filters: activity::ActivityFilters) -> Self {
        Self {
            filters,
            ..Self::default()
        }
    }

    #[cfg(feature = "driver")]
    pub(super) fn driver_preview(&self) -> Option<&tip::Preview> {
        self.preview.as_ref()
    }

    pub(super) fn dismiss(&mut self) {
        self.preview = None;
        self.edit = None;
        self.session_edit = None;
        self.filter = None;
    }
}

use activity::state::{SessionState, session_state};
use bytebite_code_contracts::{KeepAwakeState, ProviderUpdateState};
use serde_json::{Value, json};

use activity::SIDEBAR_SETTING_KEY as SIDEBAR;
const INITIAL: usize = 5;
const PAGE: usize = 25;

#[derive(PartialEq, Eq)]
pub(super) enum Row {
    Computer {
        source: usize,
    },
    Heading {
        source: usize,
        show_count: bool,
        key: String,
        title: String,
        count: usize,
        project: Option<String>,
    },
    Session {
        source: usize,
        session: String,
        index: usize,
        background: bool,
        layout: &'static str,
    },
    Page {
        key: String,
        more: usize,
        next: usize,
        less: bool,
    },
    Empty,
}

pub(super) fn activity_view(model: &Model) -> bool {
    model
        .setting(SIDEBAR)
        .is_some_and(|s| s["view"] == "activity")
}

pub(super) use bytebite_code_native::provider_mark::provider_mark;

fn kept(session: &SessionSummary, background: bool) -> bool {
    use SessionState::*;
    background
        || match session_state(session, background) {
            Idle | Done => false,
            Failed => session.unread,
            _ => true,
        }
}

// Keep the selected session and waiting work visible even below the fold.
// Paging counts only hidden rows. A page can therefore span more than 25 IDs.
fn shelf<T>(
    rows: &mut Vec<Row>,
    key: String,
    shown: usize,
    members: impl Iterator<Item = (T, bool)>,
    mut render: impl FnMut(T) -> Row,
) {
    let mut more = 0;
    let mut next = shown;
    let mut less = false;
    for (i, (row, keep)) in members.enumerate() {
        if i >= shown && more < PAGE {
            next = i + 1;
            more += usize::from(!keep);
        }
        if i < shown || keep {
            less |= i >= INITIAL && !keep;
            rows.push(render(row));
        }
    }
    if shown != usize::MAX && (more > 0 || less) {
        rows.push(Row::Page {
            key,
            more,
            next,
            less,
        });
    }
}

fn list_rows(
    sections: Vec<computers::Section<'_>>,
    activity: bool,
    layout: &'static str,
    selected: Option<(usize, &str)>,
    collapsed: &HashSet<String>,
    show_counts: &HashMap<String, usize>,
) -> Vec<Row> {
    let headings = sections.len() > 1;
    let mut rows = Vec::new();
    for (source, section) in sections.into_iter().enumerate() {
        let owner = section.owner;
        if owner.is_some() && section.groups.is_empty() {
            continue;
        }
        if headings {
            rows.push(Row::Computer { source });
        }
        for group in section.groups {
            let limited = !activity && group.id != "pinned";
            let key = if let Some(owner) = owner {
                // Peer shelves live only in this window. Never share the local
                // persisted Projects namespace, even with identical IDs.
                format!(
                    "peer:{}",
                    json!([
                        owner.peer.activity_id(),
                        owner.snapshot.epoch,
                        group.project_id.is_some(),
                        group.id
                    ])
                )
            } else if activity {
                format!("activity:{}", group.id)
            } else {
                format!("projects:{}", group.id)
            };
            rows.push(Row::Heading {
                source,
                show_count: if activity {
                    matches!(group.id.as_str(), "needs-you" | "working" | "done")
                } else {
                    group.project_id.is_none() && group.id == "pinned"
                },
                key: key.clone(),
                title: group.title,
                count: group.sessions.len(),
                project: group.project_id,
            });
            if collapsed.contains(&key) {
                continue;
            }
            let shown = if limited {
                show_counts.get(&key).copied().unwrap_or(INITIAL)
            } else {
                usize::MAX
            };
            let members = group.sessions.into_iter().map(|item| {
                let keep = limited
                    && (selected == Some((source, item.session.id.as_str()))
                        || kept(item.session, item.background));
                (item, keep)
            });
            shelf(&mut rows, key, shown, members, |item| Row::Session {
                source: if activity { item.source } else { source },
                session: item.session.id.clone(),
                index: item.index,
                background: item.background,
                layout,
            });
        }
    }
    rows
}

fn sidebar_palette(mut p: Palette) -> Palette {
    p.hover = p.foreground.opacity(if p.dark { 0.05 } else { 0.04 });
    p
}

fn adjacent<T: Clone + PartialEq>(ids: &[T], selected: Option<&T>, direction: i8) -> Option<T> {
    let last = ids.len().checked_sub(1)?;
    let current = selected.and_then(|id| ids.iter().position(|s| s == id));
    let index = match direction {
        0 => current.map_or(0, |i| (i + 1) % ids.len()),
        -1 => current.map_or(last, |i| i.saturating_sub(1)),
        1 => current.map_or(0, |i| (i + 1).min(last)),
        _ => return None,
    };
    (current != Some(index)).then(|| ids[index].clone())
}

impl Desktop {
    #[cfg(feature = "driver")]
    pub(super) fn driver_sibling_row(&self, id: &str, cx: &App) -> Option<String> {
        let owner = self.sidebar_state.computers.source(1)?;
        let epoch = &owner.snapshot.epoch;
        self.listed_peer(&owner.peer, epoch, id, cx).then(|| {
            format!(
                "remote-session-{}",
                json!([owner.peer.activity_id(), epoch, id])
            )
        })
    }

    #[cfg(feature = "driver")]
    pub(super) fn driver_project_heading(&self, label: &str) -> Option<(&str, bool)> {
        if self.activity {
            return None;
        }
        let computers = &self.sidebar_state.computers;
        let [a, b] = computers.items.as_slice() else {
            return None;
        };
        if a.label == b.label {
            return None;
        }
        self.sidebar_rows.iter().find_map(|item| {
            let Row::Heading {
                source,
                key,
                project: Some(project),
                ..
            } = item
            else {
                return None;
            };
            let owner = computers.source(*source)?;
            let [row] = owner.snapshot.sessions.as_slice() else {
                return None;
            };
            (owner.label == label
                && owner.peer.manage()
                && owner.current(&self.remote)
                && row.project_id.as_ref() == Some(project))
            .then_some((key.as_str(), row.unread))
        })
    }

    // A known new epoch rules out the old destination. A folded shelf or
    // an incomplete overview is not evidence that a Session was removed.
    pub(in crate::desktop) fn reader_history_current(
        &self,
        peer: &crate::remote::Peer,
        destination: &crate::peer::Destination,
    ) -> bool {
        self.sidebar_state
            .computers
            .items
            .iter()
            .find(|item| &item.peer == peer)
            .is_none_or(|item| destination.epoch.as_ref() == Some(&item.snapshot.epoch))
    }

    pub(in crate::desktop) fn listed_reader_title(
        &self,
        peer: &crate::remote::Peer,
        destination: &crate::peer::Destination,
    ) -> Option<&str> {
        if destination.starting || destination.archived {
            return None;
        }
        let item = self.sidebar_state.computers.items.iter().find(|item| {
            &item.peer == peer
                && Some(&item.snapshot.epoch) == destination.epoch.as_ref()
                && item.current(&self.remote)
        })?;
        let id = destination.session.as_ref()?;
        item.snapshot
            .sessions
            .iter()
            .find(|s| &s.id == id && !s.title.is_empty())
            .map(|s| s.title.as_str())
    }

    fn selected_sidebar_entry(&self, cx: &App) -> Option<(usize, &str)> {
        if let Some((peer, target)) = self.readers.selected(self.state(cx).remote) {
            if target.starting || target.archived {
                return None;
            }
            let index = self.sidebar_state.computers.items.iter().position(|c| {
                &c.peer == peer && target.epoch.as_ref() == Some(&c.snapshot.epoch)
            })?;
            return Some((index + 1, target.session.as_deref()?));
        }
        Some((
            0,
            self.tabs.get(&self.state(cx).active)?.ordinary_session()?,
        ))
    }

    pub(super) fn rebuild_sidebar(&mut self, cx: &App) {
        self.activity = self
            .sidebar_state
            .preference(self.model.read(cx))
            .is_some_and(|s| s["view"] == "activity");
        self.sidebar_state.provider_colors =
            theme::appearance_from_settings(&self.model.read(cx).settings).provider_colors;
        let layout = if self.activity {
            match self
                .sidebar_state
                .preference(self.model.read(cx))
                .and_then(|s| s["cards"]["layout"].as_str())
            {
                Some("compact") => "compact",
                Some("title") => "title",
                Some("details") => "details",
                _ => "reply",
            }
        } else {
            "compact"
        };
        let selected = self
            .selected_sidebar_entry(cx)
            .map(|(source, id)| (source, id.to_owned()));
        let selected = selected.as_ref().map(|(source, id)| (*source, id.as_str()));
        let sections = self.sidebar_state.grouped(
            self.model.read(cx),
            self.activity,
            selected.filter(|s| s.0 == 0).map(|s| s.1),
        );
        let mut rows = list_rows(
            sections,
            self.activity,
            layout,
            selected,
            &self.collapsed,
            &self.show_counts,
        );
        if self.activity && rows.is_empty() && !self.sidebar_state.empty {
            rows.push(Row::Empty);
        }
        let old = &self.sidebar_rows;
        let prefix = old.iter().zip(&rows).take_while(|(a, b)| a == b).count();
        let suffix = old[prefix..]
            .iter()
            .rev()
            .zip(rows[prefix..].iter().rev())
            .take_while(|(a, b)| a == b)
            .count();
        if old.len() != rows.len() {
            self.sidebar_list
                .splice(prefix..old.len() - suffix, rows.len() - prefix - suffix);
        } else if prefix < rows.len() - suffix {
            self.sidebar_list
                .remeasure_items(prefix..rows.len() - suffix);
        }
        self.sidebar_rows = rows;
    }

    fn unfold_session(&mut self, id: &str, window: &Window, cx: &mut Cx) {
        if let Some(session) = self.model.read(cx).session(id)
            && !self.activity
        {
            let group = if session.pinned {
                "pinned"
            } else {
                session.project_id.as_deref().unwrap_or("recents")
            };
            if self.collapsed.remove(&format!("projects:{group}")) {
                self.schedule_layout(window, cx);
            }
        }
    }

    pub(super) fn reveal_sidebar_selection(&mut self, window: &Window, cx: &mut Cx) {
        let selected = self
            .tabs
            .get(&self.state(cx).active)
            .and_then(|t| t.session.clone());
        if let Some(id) = selected.as_deref() {
            self.unfold_session(id, window, cx);
        }
        if self.activity && !self.sidebar_state.filters.is_empty() {
            self.sidebar_state.opened = selected.clone().filter(|id| {
                self.sidebar_rows
                    .iter()
                    .any(|row| matches!(row,Row::Session{source: 0,session,..} if session==id))
            });
        }
        self.rebuild_sidebar(cx);
        if let Some(id) = selected
            && let Some(i) = self
                .sidebar_rows
                .iter()
                .position(|row| matches!(row,Row::Session{source: 0,session,..} if *session==id))
        {
            self.sidebar_list.scroll_to_reveal_item(i);
        }
    }

    // The local command palette can only dispatch local Session IDs.
    pub(super) fn adjacent_session(&self, direction: i8, cx: &App) -> Option<String> {
        self.adjacent_target(direction, true, cx).map(|(_, id)| id)
    }

    pub(super) fn step_sidebar(&mut self, direction: i8, window: &mut Window, cx: &mut Cx) {
        let Some((source, session)) = self.adjacent_target(direction, false, cx) else {
            return;
        };
        if source == 0 {
            self.open(Some(session), false, window, cx);
        } else if let Some(owner) = self.sidebar_state.computers.source(source) {
            let peer = owner.peer.clone();
            let epoch = owner.snapshot.epoch.clone();
            self.open_listed_peer(&peer, &epoch, &session, window, cx);
        }
    }

    fn adjacent_target(
        &self,
        direction: i8,
        local_only: bool,
        cx: &App,
    ) -> Option<(usize, String)> {
        let selected = self.selected_sidebar_entry(cx).map(|(source, id)| {
            let session = if source == 0 {
                self.selection_target(Some(id.to_owned()), cx)
                    .unwrap_or_else(|| id.to_owned())
            } else {
                id.to_owned()
            };
            (source, session)
        });
        let now = chrono::Utc::now().timestamp_millis();
        let mut ids: Vec<(usize, String)> = if !self.activity && direction != 0 {
            self.sidebar_state
                .computers
                .inputs(self.model.read(cx))
                .enumerate()
                .take_while(|(source, _)| !local_only || *source == 0)
                .flat_map(|(source, (_, snapshot, _))| {
                    activity::groups(snapshot, &self.model.read(cx).settings, false, now)
                        .into_iter()
                        .flat_map(|group| group.sessions)
                        .map(move |id| (source, id))
                })
                .collect()
        } else if direction == 0 {
            let state = &self.sidebar_state;
            let opened = selected
                .as_ref()
                .and_then(|(source, id)| (*source == 0).then_some(id.as_str()))
                .filter(|id| self.activity && state.opened.as_deref() == Some(*id))
                .map(|id| ("local", id));
            let all = activity::ActivityFilters::default();
            activity::merged_with_checkouts(
                state.computers.inputs(self.model.read(cx)),
                activity::ActivityGrouping::default(),
                now,
                if self.activity { &state.filters } else { &all },
                opened,
                &state.checkouts.values,
            )
            .0
            .into_iter()
            .find(|g| g.id == "needs-you")
            .into_iter()
            .flat_map(|g| g.sessions)
            .map(|row| (row.source, row.session.id.clone()))
            .collect()
        } else {
            self.sidebar_rows
                .iter()
                .filter_map(|r| match r {
                    Row::Session {
                        source, session, ..
                    } => Some((*source, session.clone())),
                    _ => None,
                })
                .collect()
        };
        if local_only {
            ids.retain(|(source, _)| *source == 0);
        }
        adjacent(&ids, selected.as_ref(), direction)
    }

    pub(super) fn sidebar_setting(
        &mut self,
        activity: bool,
        grouping: Option<activity::ActivityGrouping>,
        cx: &mut Cx,
    ) {
        let mut setting = self
            .sidebar_state
            .preference(self.model.read(cx))
            .filter(|s| s.is_object())
            .cloned()
            .unwrap_or_else(|| json!({}));
        setting["view"] = json!(if activity { "activity" } else { "projects" });
        if let Some(g) = grouping {
            setting["activityGrouping"] =
                json!({"attention":g.attention,"lastActivity":g.last_activity});
        }
        let token = id();
        let command = Command::SaveSetting {
            command_id: token.clone(),
            setting: Setting {
                key: SIDEBAR.into(),
                value: setting.clone(),
            },
        };
        if self
            .submissions
            .send(Purpose::SidebarSetting { preferences: false }, command, cx)
        {
            self.sidebar_submitted(token, setting, cx);
        }
    }

    fn sidebar_row(&self, index: usize, window: &mut Window, cx: &mut Cx) -> AnyElement {
        let slot = index;
        let p = sidebar_palette(Palette::current(cx));
        match self.sidebar_rows.get(index) {
            Some(Row::Computer { source }) => {
                let (label, laptop) = match source {
                    0 => (
                        self.sidebar_state
                            .computers
                            .local_label
                            .as_deref()
                            .unwrap_or("This computer"),
                        self.sidebar_state.computers.local_laptop,
                    ),
                    _ => {
                        let Some(owner) = self.sidebar_state.computers.source(*source) else {
                            return div().into_any_element();
                        };
                        (owner.label.as_str(), owner.laptop)
                    }
                };
                column()
                    .w_full()
                    .when(index > 0, |d| {
                        d.pt(px(16.))
                            .child(separator(p).my(px(0.)))
                            .child(div().h(px(12.)))
                    })
                    .child(
                        row()
                            .h(px(24.))
                            .px(px(8.))
                            .gap(px(8.))
                            .child(mark(
                                if laptop { "laptop" } else { "desktop" },
                                16.,
                                p.muted,
                            ))
                            .child(
                                caption(label.to_owned(), p)
                                    .text_color(p.foreground)
                                    .font_weight(FontWeight::MEDIUM)
                                    .flex_1()
                                    .min_w_0()
                                    .truncate(),
                            ),
                    )
                    .into_any_element()
            }
            Some(Row::Heading {
                source,
                show_count,
                key,
                title,
                count,
                project,
            }) => {
                let collapsed = self.collapsed.contains(key);
                let show_count = *show_count;
                let first = index == 0
                    || matches!(self.sidebar_rows.get(index - 1), Some(Row::Computer { .. }));
                let top = if first { 0. } else { 16. };
                if *source != 0 && show_count {
                    // A peer's Pinned section is a plain heading, without a fold action.
                    return column()
                        .w_full()
                        .pt(px(top))
                        .pb(px(2.))
                        .child(
                            row()
                                .h(px(24.))
                                .px(px(8.))
                                .child(caption(title.clone(), p).font_weight(FontWeight::MEDIUM))
                                .child(fill())
                                .child(caption(count.to_string(), p)),
                        )
                        .into_any_element();
                }
                let glyph = match (project.is_some(), collapsed) {
                    (true, true) => "folder",
                    (true, false) => "folder-open",
                    (false, true) => "chevron-right",
                    (false, false) => "chevron-down",
                };
                let group = key.clone();
                let verb = if collapsed { "Expand" } else { "Collapse" };
                let label = if show_count && *count > 0 {
                    format!("{verb} {title}, {count}")
                } else {
                    format!("{verb} {title}")
                };
                let mut header = row()
                    .group("project-row")
                    .w_full()
                    .h(px(24.))
                    .pr(px(8.))
                    .rounded(px(8.))
                    .hover(move |d| d.bg(p.hover))
                    .child(
                        action(
                            format!("fold-{key}"),
                            label,
                            p,
                            cx,
                            move |this, window, cx| {
                                if !this.collapsed.remove(&group) {
                                    this.collapsed.insert(group.clone());
                                }
                                if group.starts_with("projects:") {
                                    this.schedule_layout(window, cx);
                                }
                                this.rebuild_sidebar(cx);
                                cx.notify();
                            },
                        )
                        .flex_1()
                        .h(px(24.))
                        .pl(px(8.))
                        .gap(px(4.))
                        .min_w_0()
                        .when(project.is_some(), |d| d.child(mark(glyph, 14., p.muted)))
                        .child(
                            caption(title.clone(), p)
                                .font_weight(FontWeight::MEDIUM)
                                .truncate(),
                        )
                        .when(project.is_none(), |d| {
                            d.child(
                                div()
                                    .when(!collapsed, |d| {
                                        d.opacity(0.).group_hover("project-row", |s| s.opacity(1.))
                                    })
                                    .child(mark(glyph, 14., p.muted)),
                            )
                        })
                        .when(show_count && *count > 0, |d| {
                            d.child(fill()).child(caption(count.to_string(), p))
                        }),
                    );
                if *source == 0
                    && let Some(project) = project
                {
                    let menu_id = project.clone();
                    let target = project.clone();
                    header = header
                        .on_mouse_down(
                            MouseButton::Right,
                            cx.listener(move |this, _, w, cx| {
                                cx.stop_propagation();
                                this.toggle(Popover::Project(target.clone()), w, cx);
                            }),
                        )
                        .child(
                            icon(
                                format!("project-menu-{key}"),
                                format!("Actions for {title}"),
                                "ellipsis",
                                p,
                                cx,
                                move |this, w, cx| {
                                    this.toggle(Popover::Project(menu_id.clone()), w, cx)
                                },
                            )
                            .size(px(24.))
                            .opacity(0.)
                            .group_hover("project-row", |s| s.opacity(1.))
                            .focus_visible(|s| s.opacity(1.).border_1().border_color(p.accent)),
                        );
                    let project = project.clone();
                    header = header.child(
                        icon(
                            format!("new-in-{key}"),
                            format!("New session in {title}"),
                            "plus",
                            p,
                            cx,
                            move |this, w, cx| {
                                if !this.dismiss(cx) {
                                    return;
                                }
                                let Some(root) = this
                                    .model
                                    .read(cx)
                                    .snapshot
                                    .projects
                                    .iter()
                                    .find(|v| v.id == project)
                                    .map(|v| v.root.clone())
                                else {
                                    return;
                                };
                                this.open(None, false, w, cx);
                                if this.tabs.get(&this.state(cx).active).is_some_and(|t| {
                                    t.session.is_none() && t.sending.is_none() && !t.intake.busy()
                                }) {
                                    this.configure_workspace(root, Some(project.clone()), cx);
                                }
                            },
                        )
                        .size(px(24.)),
                    );
                } else if let Some(project) = project
                    && let Some(owner) = self.sidebar_state.computers.source(*source)
                    && owner
                        .peer
                        .permits(bytebite_code_contracts::RemoteScope::Operate)
                    && owner.current(&self.remote)
                {
                    let peer = owner.peer.clone();
                    let epoch = owner.snapshot.epoch.clone();
                    let project = project.clone();
                    header = header.child(
                        icon(
                            format!("new-in-{key}"),
                            format!("New session in {title} on {}", owner.label),
                            "plus",
                            p,
                            cx,
                            move |this, window, cx| {
                                this.open_peer_project(&peer, &epoch, &project, window, cx)
                            },
                        )
                        .size(px(24.)),
                    );
                } else if key == "projects:recents" {
                    header = header.child(
                        icon(
                            "new-projectless",
                            "New session without a project",
                            "plus",
                            p,
                            cx,
                            |this, w, cx| {
                                if !this.dismiss(cx) {
                                    return;
                                }
                                this.open(None, false, w, cx);
                                if this.tabs.get(&this.state(cx).active).is_some_and(|t| {
                                    t.session.is_none() && t.sending.is_none() && !t.intake.busy()
                                }) {
                                    this.configure_workspace(String::new(), None, cx);
                                }
                            },
                        )
                        .size(px(24.)),
                    );
                }
                column()
                    .w_full()
                    .pt(px(top))
                    .pb(px(2.))
                    .child(header)
                    .into_any_element()
            }
            Some(Row::Session {
                source,
                session,
                index,
                background,
                layout,
            }) => {
                let owner = self.sidebar_state.computers.source(*source);
                let snapshot = match (source, owner) {
                    (0, _) => &self.model.read(cx).snapshot,
                    (_, Some(owner)) => &owner.snapshot,
                    _ => return div().into_any_element(),
                };
                let control_id = owner.map_or_else(
                    || format!("session-{session}"),
                    |o| {
                        format!(
                            "remote-session-{}",
                            json!([o.peer.activity_id(), o.snapshot.epoch, session])
                        )
                    },
                );
                let identity = format!("preview-{}-{}-{control_id}", self.activity, snapshot.epoch);
                let anchor = tip::mount(
                    identity,
                    |cx| tip::Key {
                        slot: slot.into(),
                        session: session.clone(),
                        epoch: owner
                            .map_or(&self.model.read(cx).snapshot, |o| &o.snapshot)
                            .epoch
                            .clone(),
                        peer: owner.map(|o| o.peer.clone()),
                        activity: self.activity,
                    },
                    window,
                    cx,
                );
                let snapshot = owner.map_or(&self.model.read(cx).snapshot, |o| &o.snapshot);
                let Some(s) = snapshot.sessions.get(*index).filter(|s| s.id == *session) else {
                    return div().into_any_element();
                };
                column()
                    .w_full()
                    .pb(px(2.))
                    .child(self.sidebar_session(
                        s,
                        owner,
                        (*background, layout),
                        control_id,
                        anchor,
                        window,
                        cx,
                    ))
                    .into_any_element()
            }
            Some(Row::Page {
                key,
                more,
                next,
                less,
            }) => {
                let mut paging = row().pl_3();
                if *more > 0 {
                    let group = key.clone();
                    let next = *next;
                    paging = paging.child(
                        button(
                            format!("more-{group}"),
                            format!("Show {more} more"),
                            p,
                            cx,
                            move |this, _, cx| {
                                this.show_counts.insert(group.clone(), next);
                                this.rebuild_sidebar(cx);
                                cx.notify();
                            },
                        )
                        .text_color(p.muted),
                    );
                }
                if *less {
                    let group = key.clone();
                    paging = paging.child(
                        button(
                            format!("less-{group}"),
                            "Show less",
                            p,
                            cx,
                            move |this, _, cx| {
                                this.show_counts.remove(&group);
                                this.rebuild_sidebar(cx);
                                cx.notify();
                            },
                        )
                        .text_color(p.muted),
                    );
                }
                paging.into_any_element()
            }
            Some(Row::Empty) => caption("No sessions yet", p)
                .px_3()
                .py_2()
                .into_any_element(),
            None => div().into_any_element(),
        }
    }

    fn sidebar_session(
        &self,
        s: &SessionSummary,
        owner: Option<&crate::peer::ActivityComputer>,
        (background, layout): (bool, &str),
        control_id: String,
        anchor: Entity<std::rc::Rc<tip::Trigger>>,
        window: &mut Window,
        cx: &Cx,
    ) -> Div {
        let touch = window.last_input_was_touch();
        let p = sidebar_palette(Palette::current(cx));
        let selected = !self.state(cx).library
            && match owner {
                Some(computer) => self.focused_peer(cx).is_some_and(|v| {
                    v.read(cx)
                        .showing(&computer.peer, &computer.snapshot.epoch, &s.id)
                }),
                None => {
                    self.tabs
                        .get(&self.state(cx).focused_tab())
                        .and_then(|t| t.session.as_ref())
                        == Some(&s.id)
                }
            };
        let now = chrono::Utc::now().timestamp_millis();
        let (age, next_age) = activity::age_with_deadline(s.last_activity_at_ms, now);
        let cards = self
            .sidebar_state
            .preference(self.model.read(cx))
            .map(|setting| &setting["cards"])
            .unwrap_or(&Value::Null);
        let compact = layout == "compact";
        use SessionState::*;
        let reads = owner.map_or(&self.model.read(cx).reads, |o| &o.reads);
        let status = Indicator::for_session(s, background, now, reads, p);
        let snapshot = owner.map_or(&self.model.read(cx).snapshot, |o| &o.snapshot);
        let project = s
            .project_id
            .as_ref()
            .and_then(|id| snapshot.projects.iter().find(|pr| &pr.id == id));
        let name = project
            .map(|pr| pr.name.as_str())
            .unwrap_or("Without a project");
        let computer = owner
            .filter(|_| self.activity)
            .map(|o| o.label.as_str())
            .or_else(|| {
                (self.activity && cards["computerNames"] == "every").then_some(
                    self.sidebar_state
                        .computers
                        .local_label
                        .as_deref()
                        .unwrap_or("This computer"),
                )
            });
        let name = computer.map_or_else(|| name.to_owned(), |c| format!("{c} · {name}"));
        let provider = provider_label(&s.provider);
        let worktree = if owner.is_none() {
            self.activity_worktree(&s.workspace)
        } else {
            None
        };
        let mut label = format!(
            "{}, {name}, {provider}, {}, {age}",
            s.title,
            status.map_or(if s.unread { "Unread" } else { "Idle" }, |mark| mark.label)
        );
        if !self.activity
            && let Some(owner) = owner
        {
            label.push_str(", ");
            label.push_str(&owner.label);
        }
        if let Some(branch) = worktree {
            label.push_str(", Worktree ");
            label.push_str(branch);
        }
        let menu_open = match owner {
            Some(o) => {
                matches!(&self.state(cx).popover, Some(Popover::PeerSession(row)) if row.matches(&o.peer, &snapshot.epoch, &s.id))
            }
            None => {
                self.state(cx)
                    .menu_trigger
                    .as_ref()
                    .is_none_or(|id| id.starts_with("session-menu-"))
                    && matches!(&self.state(cx).popover,Some(Popover::Session(id)) if id==&s.id)
            }
        };
        let mut title = row().w_full().gap_1().child(
            div()
                .flex_1()
                .truncate()
                .when(s.unread, |v| v.font_weight(FontWeight::MEDIUM))
                .child(s.title.clone()),
        );
        if compact && let Some(computer) = computer {
            title = title.child(caption(computer.to_owned(), p).truncate().max_w(px(82.)));
        }
        let details_first = !compact && layout != "title";
        let secondary = p.sidebar.blend(p.foreground.opacity(0.8));
        let refresh = &self.sidebar_state.row_refresh;
        if let Some(at) = status.and_then(|mark| mark.expires) {
            refresh.set(refresh.get().min(at));
        }
        if !compact || (self.activity && status.is_none()) {
            refresh.set(refresh.get().min(next_age));
        }
        let age = caption(age, p).text_color(secondary);
        let project = caption(name, p).text_color(secondary).min_w_0().truncate();
        let place = if let Some(branch) = worktree.filter(|_| !compact) {
            let tip = format!("Worktree · {branch}");
            row().flex_1().gap(px(6.)).child(project).child(
                row()
                    .id("session-worktree")
                    .min_w(px(14.))
                    .flex_shrink(99.)
                    .overflow_hidden()
                    .gap(px(4.))
                    .child(mark("folder-git-2", 14., secondary))
                    .child(
                        caption(branch.to_owned(), p)
                            .text_color(secondary)
                            .min_w_0()
                            .truncate(),
                    )
                    .tooltip(move |w, cx| {
                        gpui_component::tooltip::Tooltip::new(tip.clone()).build(w, cx)
                    }),
            )
        } else {
            project.flex_1()
        };
        let mut details = row().w_full().gap(px(8.)).child(place);
        let quick_archive = self.activity
            && !self.editing_session()
            && owner.is_none_or(|o| o.peer.manage() && o.current(&self.remote));
        let show_actions = menu_open || touch;
        let action_width = if quick_archive { 48. } else { 24. };
        let trailing = self.activity && cards["harness"] == "end";
        let harness = || {
            let icon = provider_mark(&s.provider, self.sidebar_state.provider_colors, p);
            if self.activity {
                row()
                    .w(px(16.))
                    .flex_shrink_0()
                    .justify_center()
                    .child(icon)
            } else {
                icon
            }
        };
        let mut end = row().flex_shrink_0().justify_end().gap(px(6.));
        if self.activity && compact && s.project_id.is_some() {
            end = end.child(mark("folder", 14., secondary));
        }
        if details_first || (self.activity && compact && status.is_none()) {
            end = end.child(age);
        } else if !compact {
            details = details.child(age);
        }
        if let Some(indicator) = status {
            end = end.child(indicator.render());
        }
        if compact && trailing {
            end = end.child(harness());
        }
        let end = if action_width > 0. {
            end.id(match owner {
                None => format!("session-marks-{}", s.id),
                Some(o) => format!(
                    "remote-marks-{}",
                    json!([o.peer.activity_id(), o.snapshot.epoch, s.id])
                ),
            })
            .when(show_actions, |d| d.min_w(px(action_width)).opacity(0.))
            .group_hover("session-row", |d| d.min_w(px(action_width)).opacity(0.))
            .into_any_element()
        } else {
            end.into_any_element()
        };
        if details_first {
            details = details.child(end);
        } else if self.activity || status.is_some() {
            title = title.child(end);
        }
        let mut lines = column()
            .flex_1()
            .gap(px(2.))
            .when(!self.activity && status.is_none(), |d| d.pr(px(22.)));
        lines = match layout {
            "compact" => lines.child(title),
            "title" => lines.child(title).child(details),
            _ => lines.child(details).child(title),
        };
        let mut menu_top = if details_first { 2. } else { 4. };
        if layout == "reply" {
            let preview = match session_state(s, background) {
                NeedsApproval | NeedsAnswer | Paused | Limited | Error => {
                    status.map(|mark| mark.label)
                }
                _ => s.latest_turn_preview.as_deref(),
            };
            if let Some(preview) = preview.filter(|s| !s.trim().is_empty()) {
                lines = lines.child(caption(preview.to_owned(), p).truncate().w_full());
            } else {
                // Without its last line the two remaining lines are centered in the card.
                menu_top += 9.;
            }
        }
        let height = if compact {
            32.
        } else if layout == "reply" {
            68.
        } else {
            49.
        };
        let target = s.id.clone();
        let remote = owner.map(|o| (o.peer.clone(), o.snapshot.epoch.clone()));
        let mut control = action(control_id, label, p, cx, move |this, w, cx| {
            if let Some((peer, epoch)) = &remote {
                this.open_listed_peer(peer, epoch, &target, w, cx);
            } else if this.dismiss(cx) {
                this.open(Some(target.clone()), false, w, cx);
            }
        })
        .when(owner.is_none(), |d| {
            d.on_drag(navigation::TabDrag::Sidebar(s.id.clone()), chrome::tab_drag)
        })
        .h(px(height))
        .px(px(8.))
        .gap(px(8.))
        .min_w_0()
        .flex_1();
        if !self.activity && !s.pinned && s.project_id.is_some() {
            control = control.pl(px(32.));
        }
        control = if trailing && compact {
            control.child(lines)
        } else if trailing {
            control.child(lines).child(harness().self_end().mb_1())
        } else {
            control.child(harness()).child(lines)
        };
        #[cfg(feature = "driver")]
        let control = control.when(owner.is_none() && !selected, |d| {
            d.key_context("DriverOtherSession")
        });
        let (control, mounted) = tip::trigger(control, anchor, cx);
        let position = |button: Stateful<Div>, right: f32| {
            button
                .size(px(24.))
                .absolute()
                .right(px(right))
                .top(px(menu_top))
                .opacity(if show_actions { 1. } else { 0. })
                .group_hover("session-row", |style| style.opacity(1.))
                .focus_visible(|style| {
                    style
                        .opacity(1.)
                        .bg(p.sidebar)
                        .border_1()
                        .border_color(p.accent)
                })
        };
        if let Some(owner) = owner {
            let archive = quick_archive.then(|| {
                let candidate = crate::remote::archive::ArchiveCandidate {
                    peer: owner.peer.clone(),
                    epoch: owner.snapshot.epoch.clone(),
                    session: s.id.clone(),
                    title: s.title.clone(),
                };
                let key = archive_actions::button_id(
                    &candidate.peer,
                    &candidate.epoch,
                    &candidate.session,
                );
                let button = icon(
                    key,
                    format!("Archive {} on {}", s.title, owner.label),
                    "archive",
                    p,
                    cx,
                    move |this, w, cx| {
                        if !w.last_input_was_touch() || touch {
                            this.archive_peer_activity(&candidate, w, cx);
                        }
                    },
                );
                position(button, 32.)
            });
            let target = mounted.clone();
            let menu = menu_icon(
                format!(
                    "session-menu-peer-{}",
                    json!([owner.peer.activity_id(), snapshot.epoch, s.id])
                ),
                format!("Actions for {} on {}", s.title, owner.label),
                "ellipsis",
                p,
                cx,
                move |this, w, cx| {
                    if !w.last_input_was_touch() || touch {
                        this.toggle_peer_actions(&target, w, cx);
                    }
                },
            );
            return row()
                .group("session-row")
                .relative()
                .w_full()
                .rounded(px(8.))
                .hover(move |d| d.bg(p.hover))
                .on_mouse_down(
                    MouseButton::Right,
                    cx.listener(move |this, _, w, cx| {
                        cx.stop_propagation();
                        this.toggle_peer_actions(&mounted, w, cx);
                    }),
                )
                .child(control)
                .children(archive)
                .child(position(menu, 8.));
        }
        let archive = quick_archive.then(|| {
            let target = s.id.clone();
            let title = s.title.clone();
            let epoch = self.model.read(cx).snapshot.epoch.clone();
            let button = icon(
                format!("session-archive-{target}"),
                format!("Archive {title}"),
                "archive",
                p,
                cx,
                move |this, w, cx| {
                    // A first tap must not activate an action that was hidden at rest.
                    if (w.last_input_was_touch() && !touch)
                        || !this.activity
                        || this.closing()
                        || this.state(cx).popover.is_some()
                        || this.model.read(cx).snapshot.epoch != epoch
                        || !this
                            .model
                            .read(cx)
                            .session(&target)
                            .is_some_and(|row| row.archive.is_none() && row.title == title)
                    {
                        return;
                    }
                    this.toggle(Popover::Session(target.clone()), w, cx);
                    this.request_session_archive(&target, w, cx);
                },
            );
            position(button, 32.)
        });
        let target = s.id.clone();
        let menu = menu_icon(
            format!("session-menu-{target}"),
            format!("Actions for {}", s.title),
            "ellipsis",
            p,
            cx,
            move |this, w, cx| this.toggle_session_actions(&target, w, cx),
        );
        let target = s.id.clone();
        row()
            .group("session-row")
            .w_full()
            .rounded(px(8.))
            .relative()
            .when(selected, |d| d.bg(p.selected))
            .hover(move |d| d.bg(p.hover))
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(move |this, _, w, cx| {
                    cx.stop_propagation();
                    this.toggle(Popover::Session(target.clone()), w, cx);
                }),
            )
            .child(control)
            .children(archive)
            .child(position(menu, 8.))
    }

    fn status_controls(&self, position: StatusPosition, cx: &Cx) -> Div {
        let p = if position == StatusPosition::Sidebar {
            sidebar_palette(Palette::current(cx))
        } else {
            Palette::current(cx)
        };
        let p = Palette {
            muted: p.sidebar_secondary,
            ..p
        };
        let mut footer = match position {
            StatusPosition::Rail => column().items_center().pb(px(12.)).w(px(40.)),
            StatusPosition::Bottom => row().h(px(36.)).absolute().left_0().bottom(px(8.)),
            StatusPosition::Sidebar => row().h(px(36.)),
        }
        .flex_shrink_0()
        .gap(px(2.))
        .px(px(8.))
        .child(
            action("settings", "Settings", p, cx, |this, w, cx| {
                if this.dismiss(cx) {
                    this.show_settings(false, w, cx);
                }
            })
            .size(px(24.))
            .justify_center()
            .child(mark("settings", 14., p.sidebar_secondary))
            .tooltip(|w, cx| gpui_component::tooltip::Tooltip::new("Settings").build(w, cx)),
        );
        for (which, popover, glyph) in [
            (usage::Panel::Updates, Popover::Updates, "circle-arrow-up"),
            (usage::Panel::Usage, Popover::Usage, "chart-column"),
            (usage::Panel::Resources, Popover::Resources, "gauge"),
        ] {
            if which == usage::Panel::Usage && position == StatusPosition::Sidebar {
                footer = footer.child(fill());
            }
            let highlight = which == usage::Panel::Updates
                && self
                    .model
                    .read(cx)
                    .snapshot
                    .provider_updates
                    .entries
                    .iter()
                    .any(|e| {
                        matches!(
                            e.state,
                            ProviderUpdateState::Available | ProviderUpdateState::Failed
                        )
                    });
            let popup = popover.clone();
            let mut ink = p;
            let glyph = if which == usage::Panel::Updates && self.usage_watch.updated.showing() {
                ink.muted = p.success;
                "check-circle"
            } else {
                glyph
            };
            let mut label =
                usage::label(which, self.model.read(cx), self.usage_watch.awaiting_sample);
            if which == usage::Panel::Usage
                && let Some((hint, critical)) = &self.usage_watch.closest
            {
                label.push_str(" · ");
                label.push_str(hint);
                if *critical {
                    ink.muted = p.danger;
                }
            }
            let label = SharedString::from(label);
            let owner = cx.weak_entity();
            footer = footer.child(
                menu_action(
                    format!("sidebar-{which:?}"),
                    label.clone(),
                    p,
                    cx,
                    move |this, w, cx| this.toggle(popover.clone(), w, cx),
                )
                .justify_center()
                .child(mark(glyph, 14., ink.muted))
                .tooltip(move |window, cx| {
                    if which == usage::Panel::Resources {
                        Self::resource_tooltip(owner.clone(), cx)
                    } else {
                        gpui_component::tooltip::Tooltip::new(label.clone()).build(window, cx)
                    }
                })
                .size(px(24.))
                .when(
                    highlight || self.state(cx).popover.as_ref() == Some(&popup),
                    |d| d.bg(p.selected),
                ),
            );
        }
        let awake = self.awake.status();
        let label = format!("Keep computer awake, {}", menus::awake_status(&awake));
        let open = self.state(cx).popover == Some(Popover::Awake);
        let ink = if open || awake.state == KeepAwakeState::Held {
            p.foreground
        } else {
            p.sidebar_secondary
        };
        let cup = div()
            .relative()
            .size(px(14.))
            .child(mark("coffee", 14., ink));
        let cup = match awake.state {
            KeepAwakeState::Held => cup.child(
                div()
                    .absolute()
                    .top(px(-2.))
                    .right(px(-2.))
                    .size(px(6.))
                    .rounded_full()
                    .bg(p.foreground),
            ),
            KeepAwakeState::Failed => cup.child(
                div()
                    .absolute()
                    .top(px(-4.))
                    .right(px(-4.))
                    .size(px(10.))
                    .rounded(px(2.))
                    .bg(p.sidebar)
                    .child(mark("warning", 10., p.warning)),
            ),
            KeepAwakeState::Inactive => cup,
        };
        footer = footer.child(
            menu_action("keep-awake", label.clone(), p, cx, |this, w, cx| {
                this.toggle(Popover::Awake, w, cx)
            })
            .size(px(24.))
            .justify_center()
            .aria_expanded(open)
            .when(open, |d| d.bg(p.hover))
            .child(cup)
            .tooltip(move |w, cx| {
                gpui_component::tooltip::Tooltip::new(label.clone()).build(w, cx)
            }),
        );
        footer
    }

    pub(super) fn sidebar_view(&self, window: &mut Window, cx: &mut Cx) -> Div {
        let p = sidebar_palette(Palette::current(cx));
        let new_session = !self.state(cx).library
            && !self.state(cx).on_remote_tab()
            && self
                .tabs
                .get(&self.state(cx).active)
                .is_some_and(|t| t.session.is_none());
        let title = row()
            .h(px(36.))
            .pl(px(16.))
            .pr(px(8.))
            .gap(px(2.))
            .flex_shrink_0()
            .child(
                fill()
                    .text_size(px(p.ui_size + 6.))
                    .font_weight(FontWeight::MEDIUM)
                    .truncate()
                    .child("ByteBite Code"),
            )
            .child(icon(
                "search-sessions",
                "Search sessions",
                "search",
                Palette {
                    muted: p.sidebar_secondary,
                    ..p
                },
                cx,
                |this, w, cx| {
                    if this.dismiss(cx) {
                        this.show_search(false, w, cx);
                    }
                },
            ));
        let top = column()
            .px(px(8.))
            .pt(px(4.))
            .pb(px(12.))
            .gap(px(2.))
            .flex_shrink_0()
            .child(
                action("new-session", "New session", p, cx, |this, w, cx| {
                    if this.dismiss(cx) {
                        this.open(None, false, w, cx);
                    }
                })
                .w_full()
                .px(px(8.))
                .gap(px(8.))
                .h(px(32.))
                .rounded(px(8.))
                .when(new_session, |d| d.bg(p.selected))
                .child(mark("square-pen", 16., p.sidebar_secondary))
                .child(fill().child("New session"))
                .child(caption(shortcut("N"), p).text_color(p.sidebar_secondary)),
            )
            .child(
                action("extensions", "Extensions", p, cx, |this, w, cx| {
                    if this.dismiss(cx) {
                        this.show_extensions(None, w, cx);
                    }
                })
                .w_full()
                .px(px(8.))
                .gap(px(8.))
                .h(px(32.))
                .rounded(px(8.))
                .when(self.state(cx).library, |d| d.bg(p.selected))
                .child(mark("blocks", 16., p.sidebar_secondary))
                .child("Extensions"),
            );
        let mut switch = row()
            .pl(px(16.))
            .pr(px(8.))
            .gap(px(12.))
            .h(px(28.))
            .mb(px(8.))
            .flex_shrink_0();
        let tab_palette = Palette {
            hover: transparent_black(),
            ..p
        };
        for (activity, label) in [(false, "Projects"), (true, "Activity")] {
            switch = switch.child(
                action(
                    format!("sidebar-{label}"),
                    format!("{label} view"),
                    tab_palette,
                    cx,
                    move |this, _, cx| {
                        if this.activity != activity && this.dismiss(cx) {
                            this.sidebar_setting(activity, None, cx);
                        }
                    },
                )
                .when(activity && self.activity, |tab| {
                    tab.on_mouse_down(
                        MouseButton::Right,
                        cx.listener(|this, _, w, cx| {
                            cx.stop_propagation();
                            if this.activity && this.state(cx).popover.is_none() {
                                this.toggle(Popover::Activity, w, cx);
                                if this.state(cx).popover == Some(Popover::Activity) {
                                    this.window_state.update(cx, |state, _| {
                                        state.menu_trigger = Some("activity-options".into())
                                    });
                                }
                            }
                        }),
                    )
                })
                .group("sidebar-tab")
                .h(px(24.))
                .text_size(px((p.ui_size - 2.).max(10.)))
                .text_color(p.muted)
                .when(self.activity == activity, |d| {
                    d.text_color(p.foreground).font_weight(FontWeight::MEDIUM)
                })
                .child(
                    div()
                        .group_hover("sidebar-tab", move |s| s.text_color(p.foreground))
                        .child(label),
                ),
            );
        }
        switch = switch.child(fill());
        switch = if self.activity {
            let active = self.sidebar_state.filter_count();
            switch
                .children(self.computer_filter(p, cx))
                .when(active > 0, |d| {
                    d.child(caption(active.to_string(), p).text_color(p.accent))
                })
                .child(
                    menu_icon(
                        "activity-options",
                        if active > 0 {
                            format!("Activity settings, {active} filters")
                        } else {
                            "Activity settings".into()
                        },
                        "sliders-horizontal",
                        p,
                        cx,
                        |this, w, cx| this.toggle(Popover::Activity, w, cx),
                    )
                    .size(px(24.)),
                )
        } else {
            switch.child(
                icon(
                    "add-project",
                    "Add project",
                    "plus",
                    p,
                    cx,
                    |this, w, cx| {
                        if this.dismiss(cx) {
                            this.choose_folder(true, w, cx);
                        }
                    },
                )
                .size(px(24.)),
            )
        };
        let sessions = self
            .session_rows
            .clone()
            .cached(StyleRefinement::default().size_full());
        let footer = self.status_controls(StatusPosition::Sidebar, cx);
        let archive = self.archive_tray(p, window, cx);
        column()
            .w(px(self.sidebar_width))
            .h_full()
            .min_h_0()
            .flex_shrink_0()
            .bg(p.sidebar.opacity(cx.global::<Appearance>().sidebar_opacity))
            .text_color(p.foreground)
            .text_size(px(p.ui_size))
            .child(title)
            .child(top)
            .child(switch)
            .child(column().flex_1().min_h_0().px(px(8.)).child(sessions))
            .when(
                self.activity && (self.sidebar_state.empty || self.sidebar_state.hidden > 0),
                |d| d.child(self.activity_notice(p, cx)),
            )
            .when(
                (self.activity || !self.sidebar_state.computers.items.is_empty())
                    && self.sidebar_state.computers.incomplete,
                |d| {
                    d.child(
                        caption("Some computers could not be listed.", p)
                            .px_2()
                            .py_1(),
                    )
                },
            )
            .child(archive)
            .child(footer)
    }
}

impl tip::List for Desktop {
    fn preview(&mut self) -> &mut Option<tip::Preview> {
        &mut self.sidebar_state.preview
    }

    fn row<'a>(&'a self, key: &tip::Key, w: &mut Window, cx: &'a mut Cx) -> Option<tip::Row<'a>> {
        if self.activity != key.activity
            || (self.state(cx).covered() && !self.state(cx).on_remote_tab())
            || self.search.is_some()
            || self.closing()
            || self.state(cx).popover.is_some()
            || self.sidebar_state.session_edit.is_some()
            || self.attachment_open(cx)
            || self.expanded_preview(cx)
            || (!self.sidebar && self.sidebar_state.peek != peek::Peek::Open)
            || self.modal_blocks_input(w, cx)
            || self.state(cx).visible_tabs(&self.tabs).any(|id| {
                self.tabs
                    .get(&id)
                    .is_some_and(|t| t.media.read(cx).gallery_open())
            })
        {
            return None;
        }
        let (computer, snapshot) =
            match &key.peer {
                None if self.submissions.read(cx).online => (0, &self.model.read(cx).snapshot),
                Some(peer) => {
                    let (slot, owner) =
                        self.sidebar_state.computers.items.iter().enumerate().find(
                            |(_, owner)| &owner.peer == peer && owner.current(&self.remote),
                        )?;
                    (slot + 1, &owner.snapshot)
                }
                _ => return None,
            };
        let identifies = |row: &Row| {
            matches!(row, Row::Session {source, session, ..}
            if *source == computer && session == &key.session)
        };
        if !self
            .sidebar_rows
            .get(key.slot.get())
            .is_some_and(identifies)
        {
            key.slot.set(self.sidebar_rows.iter().position(identifies)?);
        }
        let Row::Session {
            index, background, ..
        } = self.sidebar_rows.get(key.slot.get())?
        else {
            return None;
        };
        let row = snapshot.sessions.get(*index)?;
        (key.epoch == snapshot.epoch && row.id == key.session && row.archive.is_none()).then_some(
            tip::Row {
                session: row,
                background: *background,
                sequence: snapshot.sequence,
                palette: Palette::current(cx),
            },
        )
    }

    fn request(&self, key: &tip::Key, row: &tip::Row<'_>) -> PreviewRequest {
        match &key.peer {
            Some(peer) => {
                PreviewRequest::peer(&self.remote, peer, &key.epoch, row.sequence, row.session)
            }
            None => {
                PreviewRequest::local(&self.host.workspace, &key.epoch, row.sequence, row.session)
            }
        }
    }
}

impl Desktop {
    pub(super) fn dismiss_session_preview(&mut self, cx: &mut Cx) -> bool {
        tip::dismiss(self, cx)
    }
}

#[cfg(test)]
mod tests {
    use super::{INITIAL, Row, adjacent, shelf};

    #[test]
    fn adjacent_navigation_clamps_but_waiting_wraps() {
        let ids = ["failed", "approval", "question"];
        assert_eq!(adjacent(&ids, None, -1), Some("question"));
        assert_eq!(adjacent(&ids, None, 1), Some("failed"));
        assert_eq!(adjacent(&ids, Some(&"question"), 1), None);
        assert_eq!(adjacent(&ids, Some(&"failed"), -1), None);
        assert_eq!(adjacent(&ids, Some(&"question"), 0), Some("failed"));
        assert_eq!(adjacent(&ids, Some(&"filtered-out"), 0), Some("failed"));
        assert_eq!(adjacent(&ids[..1], Some(&"failed"), 0), None);
        assert_eq!(adjacent::<&str>(&[], None, 0), None);
    }

    #[test]
    fn a_page_reveals_twenty_five_hidden_sessions_without_losing_waiting_work() {
        let page = |shown| {
            let mut rows = vec![];
            let members = (0..40).map(|index| (index, matches!(index, 6 | 20 | 38)));
            shelf(&mut rows, "project".into(), shown, members, |index| {
                Row::Session {
                    source: 0,
                    session: index.to_string(),
                    index,
                    background: false,
                    layout: "compact",
                }
            });
            rows
        };
        let first = page(INITIAL);
        assert_eq!(first.len(), 9);
        assert!(matches!(
            first.last(),
            Some(Row::Page {
                more: 25,
                next: 32,
                less: false,
                ..
            })
        ));
        let second = page(32);
        assert_eq!(second.len(), 34);
        assert!(matches!(
            second.get(32),
            Some(Row::Session { index: 38, .. })
        ));
        assert!(matches!(
            second.last(),
            Some(Row::Page {
                more: 7,
                next: 40,
                less: true,
                ..
            })
        ));
    }
}
