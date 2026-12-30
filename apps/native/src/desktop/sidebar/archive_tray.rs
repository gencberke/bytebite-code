//! The tray composes owner-scoped pages into one virtual list. Settings
//! and this computer share a single reader and observed local Restore.
use super::archive_computers::Load;
use super::*;
use crate::preferences::ArchiveStamp;
use crate::remote::{Peer, archive::Archived};
use bytebite_code_contracts::ArchivedSession;
use bytebite_code_native_client::workspace_access::LocalArchiveEntry;

#[derive(Clone, PartialEq, Eq)]
pub(in crate::desktop) enum ArchiveTarget {
    Local(String, ArchiveStamp),
    Peer(Archived),
}

impl ArchiveTarget {
    pub(in crate::desktop) fn key(&self) -> String {
        match self {
            Self::Local(id, _) => id.clone(),
            Self::Peer(row) => format!(
                "peer-{}",
                serde_json::json!([row.peer.activity_id(), row.epoch, row.session])
            ),
        }
    }
}

#[derive(Clone, PartialEq, Eq)]
struct Group {
    owner: Option<crate::remote::ReadGrant>,
    errors: usize,
    rows: usize,
    footer: Option<Footer>,
}

impl Group {
    fn len(&self, grouped: bool) -> usize {
        self.rows + usize::from(grouped) + usize::from(self.footer.is_some())
    }
}

/// Cached measurements belong to a group position, not just the item
/// count. When a header or page moves, keep the top computer in view.
struct TrayList {
    state: ListState,
    groups: std::cell::RefCell<Vec<Group>>,
}

impl TrayList {
    fn sync(&self, next: &[Group], count: usize) -> ListState {
        let mut old = self.groups.borrow_mut();
        if old.as_slice() != next {
            let mut top = self.state.logical_scroll_top();
            let mut first = 0;
            for group in old.iter() {
                let end = first + group.len(old.len() > 1);
                if top.item_ix < end {
                    if let Some(i) = next.iter().position(|g| g.owner == group.owner) {
                        let start: usize = next[..i].iter().map(|g| g.len(next.len() > 1)).sum();
                        top.item_ix = start
                            + (top.item_ix - first)
                                .min(next[i].len(next.len() > 1).saturating_sub(1));
                    }
                    break;
                }
                first = end;
            }
            self.state.splice(0..self.state.item_count(), count);
            if top.item_ix < count {
                self.state.scroll_to(top);
            }
            old.clear();
            old.extend_from_slice(next);
        }
        self.state.clone()
    }
}

#[derive(Clone, PartialEq, Eq)]
enum Footer {
    Loading,
    Error(String),
    More,
    Empty,
}

impl Footer {
    fn for_page(empty: bool, loading: bool, error: Option<&str>, more: bool) -> Option<Self> {
        if loading {
            Some(Self::Loading)
        } else if let Some(error) = error {
            Some(Self::Error(error.to_owned()))
        } else if more {
            Some(Self::More)
        } else {
            empty.then_some(Self::Empty)
        }
    }

    fn render(&self, peer: Option<&Peer>, p: Palette, cx: &Cx) -> Div {
        let key = |name: &str| match peer {
            Some(peer) => format!("{name}-{}", peer.activity_id()),
            None => name.to_owned(),
        };
        let mut body = column();
        let (name, label, retry) = match self {
            Self::Loading => return caption("Reading archived sessions…", p).px_2().py_1(),
            Self::Empty => return caption("No archived sessions.", p).px_2().py_1(),
            Self::Error(error) => {
                body = body.child(
                    caption(error.clone(), p)
                        .id(SharedString::from(key("archive-list-error")))
                        .role(Role::Alert)
                        .text_color(p.danger)
                        .px_2()
                        .py_1(),
                );
                ("retry-archive-tray", "Retry", true)
            }
            Self::More => ("archive-more", "Show more", false),
        };
        let target = peer.cloned();
        body.child(button(
            key(name),
            label,
            p,
            cx,
            move |this, w, cx| match target.as_ref() {
                Some(peer) => {
                    this.load_peer_archive(peer, if retry { Load::Retry } else { Load::Next }, cx)
                }
                None => this.tray_more(w, cx),
            },
        ))
    }
}

struct Card<'a> {
    entry: &'a ArchivedSession,
    target: ArchiveTarget,
    computer: Option<&'a str>,
    selected: bool,
    readable: bool,
    writable: bool,
    restoring: bool,
    error: Option<&'a str>,
}

impl Desktop {
    fn archive_card(&self, card: Card<'_>, p: Palette, cx: &Cx) -> Div {
        let Card {
            entry,
            target,
            computer,
            selected,
            readable,
            writable,
            restoring,
            error,
        } = card;
        let key = target.key();
        let label = computer.map_or_else(
            || entry.title.clone(),
            |name| format!("{} on {name}", entry.title),
        );
        let secondary = p.sidebar.blend(p.foreground.opacity(0.8));
        let project = entry.project_name.clone().unwrap_or_else(|| {
            if entry.project_id.is_some() {
                "Project".into()
            } else {
                "Without a project".into()
            }
        });
        let mut project_row = row()
            .w_full()
            .gap(px(6.))
            .pr(px(24.))
            .text_size(px((p.ui_size - 2.).max(10.)))
            .text_color(secondary);
        if entry.project_id.is_some() {
            project_row = project_row.child(mark("folder", 14., secondary));
        }
        project_row = project_row.child(div().flex_1().min_w_0().truncate().child(project));
        let title = div()
            .w_full()
            .min_w_0()
            .truncate()
            .text_size(px(p.ui_size))
            .text_color(p.foreground)
            .child(entry.title.clone());
        let date = div()
            .w_full()
            .min_w_0()
            .truncate()
            .text_size(px((p.ui_size - 2.).max(10.)))
            .text_color(p.muted)
            .child(crate::preferences::archived_label(entry.archived_at_ms));
        let open_target = target.clone();
        let open = action(
            format!("open-archived-{key}"),
            label.clone(),
            p,
            cx,
            move |this, w, cx| match &open_target {
                ArchiveTarget::Local(id, stamp) => this.read_from_tray(id, stamp, w, cx),
                ArchiveTarget::Peer(row) if readable => this.read_peer_archive(row, w, cx),
                _ => {
                    this.notice = Some("Reconnect this computer to open archived sessions.".into());
                    cx.notify();
                }
            },
        )
        .tab_stop(readable)
        .when(!readable, |d| d.cursor_default().opacity(0.6))
        .w_full()
        .flex_col()
        .items_start()
        .h_auto()
        .gap(px(4.))
        .px(px(8.))
        .py(px(8.))
        .rounded(px(8.))
        .child(project_row)
        .child(title)
        .child(date);
        let restore_target = target.clone();
        let restore = writable.then(|| {
            icon(
                format!("restore-{key}"),
                format!("Restore {label}"),
                "rotate-ccw",
                p,
                cx,
                move |this, w, cx| {
                    if !restoring {
                        match &restore_target {
                            ArchiveTarget::Local(id, stamp) => {
                                this.restore_from_tray(id, stamp, w, cx)
                            }
                            ArchiveTarget::Peer(row) => this.restore_peer_archive(row, w, cx),
                        }
                    }
                },
            )
            .size(px(24.))
            .absolute()
            .top(px(4.))
            .right(px(8.))
            .tab_stop(!restoring)
            .when(restoring, |d| d.cursor_default())
            .opacity(if restoring { 0.5 } else { 0. })
            .group_hover("archive-card", move |s| {
                s.opacity(if restoring { 0.5 } else { 1. })
            })
            .focus_visible(move |s| {
                s.opacity(if restoring { 0.5 } else { 1. })
                    .border_1()
                    .border_color(p.accent)
            })
        });

        column()
            .group("archive-card")
            .flex_shrink_0()
            .relative()
            .w_full()
            .rounded(px(8.))
            .when(selected, |d| d.bg(p.selected))
            .hover(move |d| d.bg(p.hover))
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(move |this, _, w, cx| {
                    cx.stop_propagation();
                    if !readable {
                        this.notice = Some("Reconnect this computer to copy session IDs.".into());
                        cx.notify();
                    } else if this.tray_details(&target, cx).is_some() {
                        this.toggle(Popover::ArchiveIds(target.clone()), w, cx);
                    }
                }),
            )
            .child(open)
            .children(restore)
            .when_some(error, |el, text| {
                el.child(
                    caption(text.to_owned(), p)
                        .id(SharedString::from(format!("restore-error-{key}")))
                        .role(Role::Alert)
                        .text_color(p.danger)
                        .px_2()
                        .py_1(),
                )
            })
    }
}

impl Desktop {
    pub(in crate::desktop) fn toggle_sidebar(&mut self, window: &Window, cx: &mut Cx) {
        self.sidebar_state.peek = Default::default();
        self.sidebar = !self.sidebar;
        self.schedule_layout(window, cx);
        if !self.sidebar {
            self.preferences
                .update(cx, |prefs, cx| prefs.set_tray(false, cx));
        }
        cx.notify();
    }

    pub(super) fn archive_tray(&self, p: Palette, window: &mut Window, cx: &mut Cx) -> Div {
        let prefs = self.preferences.read(cx);
        let open = prefs.tray().is_some();
        let computers = self
            .sidebar_state
            .peer_archives
            .as_deref()
            .unwrap_or_default();
        let count = prefs
            .archive_count()
            .and_then(|local| {
                computers.iter().try_fold(local, |(n, more), section| {
                    let page = &section.page;
                    (page.ready() && page.error().is_none() && section.live().is_some())
                        .then_some((n + page.rows().len(), more || page.has_more()))
                })
            })
            .map(|(n, more)| format!("{n}{}", if more { "+" } else { "" }));
        let undo = self.archive_undo_row(p, cx);
        let top = if undo.is_some() { 64. } else { 36. };
        let header = action("archive", "Archived", p, cx, |this, _, cx| {
            if this.dismiss(cx) {
                this.preferences
                    .update(cx, |prefs, cx| prefs.set_tray(prefs.tray().is_none(), cx));
                cx.notify();
            }
        })
        .track_focus(&self.archive_heading)
        .aria_expanded(open)
        .w_full()
        .h(px(32.))
        .px(px(8.))
        .gap(px(8.))
        .font_weight(FontWeight::MEDIUM)
        .text_color(p.foreground.opacity(0.8))
        .child(mark("archive", 16., p.muted))
        .child(fill().child("Archived"))
        .when_some(count, |d, n| d.child(caption(n, p)))
        .child(mark(
            if open {
                "chevron-down"
            } else {
                "chevron-right"
            },
            16.,
            p.muted,
        ));
        let tray = column()
            .mx(px(8.))
            .my(px(12.))
            .gap(px(4.))
            .min_h(px(top))
            .rounded(px(8.))
            .bg(p.foreground.opacity(if p.dark { 0.065 } else { 0.08 }))
            .flex_shrink_0()
            .child(header)
            .children(undo);
        let Some(page) = self.preferences.read(cx).tray() else {
            return tray;
        };
        let grouped = !computers.is_empty();
        let mut footer = Footer::for_page(
            page.rows.is_empty(),
            page.loading,
            page.error.as_deref(),
            page.next.is_some(),
        );
        let mut groups = vec![Group {
            owner: None,
            errors: page.restore_error_count(),
            rows: page.rows.len(),
            footer: if grouped { footer.take() } else { None },
        }];
        for section in computers {
            let page = &section.page;
            groups.push(Group {
                owner: Some(section.binding.clone()),
                errors: section.restore_error_count(),
                rows: page.rows().len(),
                footer: section.live().and_then(|_| {
                    Footer::for_page(
                        page.rows().is_empty(),
                        page.loading(),
                        page.error(),
                        page.has_more(),
                    )
                }),
            });
        }
        let count = groups.iter().map(|group| group.len(grouped)).sum::<usize>();
        let mut tray = tray;
        if count != 0 {
            let height = (window.viewport_size().height.as_f32() / 2.
                - top
                - if footer.is_some() { 56. } else { 0. })
            .max(60.);
            let state = window
                .use_keyed_state("archived-list", cx, |_, _| TrayList {
                    state: ListState::new(count, ListAlignment::Top, px(160.)),
                    groups: std::cell::RefCell::new(groups.clone()),
                })
                .read(cx)
                .sync(&groups, count);
            tray = tray.child(
                list(
                    state,
                    cx.processor(move |this, index, _, cx| {
                        this.tray_row(&groups, index, p, cx).into_any_element()
                    }),
                )
                .with_sizing_behavior(ListSizingBehavior::Infer)
                .w_full()
                .max_h(px(height)),
            );
        }
        tray.children(footer.as_ref().map(|f| f.render(None, p, cx)))
    }

    #[cfg(feature = "driver")]
    pub(in crate::desktop) fn driver_archive_group(
        &self,
    ) -> Option<(String, usize, bool, Option<ArchiveTarget>)> {
        let [section] = self.sidebar_state.peer_archives.as_deref()? else {
            return None;
        };
        let peer = section.live()?;
        let page = &section.page;
        if !self.remote.readable(peer) || !page.ready() || page.loading() || page.error().is_some()
        {
            return None;
        }
        let row = if let [entry] = page.rows() {
            Some(ArchiveTarget::Peer(Archived::new(
                peer,
                page.epoch()?,
                entry,
            )))
        } else {
            None
        };
        Some((section.label.clone(), page.rows().len(), peer.manage(), row))
    }

    fn tray_more(&mut self, _: &mut Window, cx: &mut Cx) {
        self.preferences.update(cx, |prefs, cx| prefs.tray_more(cx));
    }

    fn tray_row(&self, groups: &[Group], mut index: usize, p: Palette, cx: &Cx) -> Div {
        let prefs = self.preferences.read(cx);
        let Some(page) = prefs.tray() else {
            return div();
        };
        for (number, group) in groups.iter().enumerate() {
            let computer = match number.checked_sub(1) {
                Some(i) => {
                    let Some(section) = self
                        .sidebar_state
                        .peer_archives
                        .as_ref()
                        .and_then(|v| v.get(i))
                    else {
                        return div();
                    };
                    Some(section)
                }
                None => None,
            };
            let name = computer.map_or("This computer", |c| c.label.as_str());
            if groups.len() > 1 {
                if index == 0 {
                    let glyph = if computer.is_some_and(|c| c.laptop) {
                        "laptop"
                    } else {
                        "desktop"
                    };
                    let offline = computer.map_or(!self.online, |c| c.live().is_none());
                    return row()
                        .h(px(30.))
                        .gap(px(6.))
                        .px(px(8.))
                        .text_color(p.muted)
                        .child(mark(glyph, 14., p.muted))
                        .child(caption(name.to_owned(), p).flex_1().min_w_0().truncate())
                        .when(offline, |r| r.child(caption("Offline", p)));
                }
                index -= 1;
            }
            if index < group.rows {
                let card = if let Some(section) = computer {
                    let (Some(entry), Some(peer), Some(epoch)) = (
                        section.page.rows().get(index),
                        section.peer.as_ref(),
                        section.page.epoch(),
                    ) else {
                        return div();
                    };
                    let target = Archived::new(peer, epoch, entry);
                    Card {
                        entry,
                        computer: Some(name),
                        selected: false,
                        readable: section.live().is_some() && self.remote.readable(peer),
                        writable: section.live().is_some_and(Peer::manage)
                            && self.remote.readable(peer),
                        restoring: self.restoring_peer(&target),
                        error: section.restore_error(&target),
                        target: ArchiveTarget::Peer(target),
                    }
                } else {
                    let Some(row) = page.rows.get(index) else {
                        return div();
                    };
                    let selected = !self.covered()
                        && self
                            .tabs
                            .get(&self.active)
                            .and_then(|t| t.archive.as_ref())
                            .is_some_and(|a| {
                                a.details.session_id == row.details.session_id
                                    && a.epoch == row.epoch
                                    && a.observed >= row.observed
                                    && a.details.archived_at_ms == row.details.archived_at_ms
                            });
                    Card {
                        entry: &row.details,
                        target: ArchiveTarget::Local(
                            row.details.session_id.clone(),
                            ArchiveStamp::of(row),
                        ),
                        computer: (groups.len() > 1).then_some(name),
                        selected,
                        readable: true,
                        writable: self.online,
                        restoring: prefs.restoring(&row.details.session_id),
                        error: page.restore_error(row),
                    }
                };
                return self.archive_card(card, p, cx);
            }
            index -= group.rows;
            if let Some(footer) = &group.footer {
                if index == 0 {
                    return match computer {
                        Some(section) => section
                            .live()
                            .map_or_else(div, |peer| footer.render(Some(peer), p, cx)),
                        None => footer.render(None, p, cx),
                    };
                }
                index -= 1;
            }
        }
        div()
    }

    fn tray_entry<'a>(
        &self,
        session: &str,
        stamp: &ArchiveStamp,
        cx: &'a App,
    ) -> Option<&'a LocalArchiveEntry> {
        let prefs = self.preferences.read(cx);
        let page = prefs.tray()?;
        if !(self.sidebar || self.sidebar_peeking())
            || self.closing()
            || self.model.session(session).is_some()
            || page.loading
        {
            return None;
        }
        page.rows
            .iter()
            .find(|row| row.details.session_id == session && stamp.matches(row))
    }

    fn read_from_tray(&mut self, session: &str, stamp: &ArchiveStamp, w: &mut Window, cx: &mut Cx) {
        if !self.online || !self.can_select_tab(cx) || self.preferences.read(cx).restoring(session)
        {
            return;
        }
        if let Some(row) = self.tray_entry(session, stamp, cx).cloned() {
            self.open_archived(row, w, cx);
        }
    }

    fn restore_from_tray(
        &mut self,
        session: &str,
        stamp: &ArchiveStamp,
        w: &mut Window,
        cx: &mut Cx,
    ) {
        let Some(entry) = self.tray_entry(session, stamp, cx) else {
            return;
        };
        if !self.online || self.preferences.read(cx).restoring(session) || !self.can_select_tab(cx)
        {
            return;
        }
        let token = id();
        let command = Command::RestoreSession {
            command_id: token.clone(),
            session_id: session.to_owned(),
        };
        if self.send_observed(command, Some(entry.restore_target()), cx) {
            self.archive_heading.focus(w, cx);
            self.preferences.update(cx, |prefs, cx| {
                prefs.track_restore(token, session, Some(stamp.clone()), cx);
            });
        }
    }

    fn tray_details<'a>(
        &'a self,
        target: &ArchiveTarget,
        cx: &'a Cx,
    ) -> Option<&'a ArchivedSession> {
        match target {
            ArchiveTarget::Local(id, stamp) => Some(&self.tray_entry(id, stamp, cx)?.details),
            ArchiveTarget::Peer(row) if self.listed_archive(row, cx) => {
                self.archive_section(&row.peer)?.page.find(row)
            }
            _ => None,
        }
    }

    pub(in crate::desktop) fn archived_ids_menu(
        &self,
        target: &ArchiveTarget,
        p: Palette,
        cx: &Cx,
    ) -> Div {
        let mut menu = panel(p).w(px(214.)).p(px(4.));
        let Some(entry) = self.tray_details(target, cx) else {
            return menu.child(caption("Session unavailable", p));
        };
        menu = menu.child(caption(entry.title.clone(), p).truncate().px_2().py_1());
        for (key, label, thread) in [
            ("copy-archive-session", "Copy session ID", false),
            ("copy-archive-thread", "Copy thread ID", true),
        ] {
            if thread
                && entry
                    .provider_conversation_reference
                    .as_deref()
                    .is_none_or(str::is_empty)
            {
                continue;
            }
            let target = target.clone();
            menu = menu.child(menu_item(key, label, "copy", p, cx, move |this, _, cx| {
                let Some(entry) = this.tray_details(&target, cx) else {
                    return;
                };
                let value = if thread {
                    let Some(id) = entry
                        .provider_conversation_reference
                        .as_ref()
                        .filter(|v| !v.is_empty())
                    else {
                        return;
                    };
                    id.clone()
                } else {
                    entry.session_id.clone()
                };
                if crate::clipboard::CopyIntent::begin(cx)
                    .write(value.clone(), cx)
                    .is_err()
                {
                    this.notice = Some(format!("Could not copy. {value}"));
                }
            }));
        }
        menu
    }
}
