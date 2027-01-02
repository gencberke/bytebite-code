//! The tray composes owner-scoped pages into one virtual list. Settings
//! and this computer share a single reader and observed local Restore.
use super::archive_computers::Load;
use super::*;
use crate::remote::{Peer, archive::Archived};
use bytebite_code_contracts::ArchivedSession;
use bytebite_code_native::archive::Stamp as ArchiveStamp;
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

/// The rows up to `height`. A column measures a part that scrolls without its
/// limit, so the tray's fill would go on below them without this frame.
fn capped(rows: List, height: f32) -> Div {
    div().w_full().child(
        rows.with_sizing_behavior(ListSizingBehavior::Infer)
            .w_full()
            .max_h(px(height)),
    )
}

/// A guess for the rows that were not drawn yet, so a scroll can reach them.
const ROW_HEIGHT: Pixels = px(32.);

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
            let _ = self.state.clone().with_uniform_item_height(ROW_HEIGHT);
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

impl Sidebar {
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
            .child(bytebite_code_native::archive::archived_label(
                entry.archived_at_ms,
            ));
        let open_target = target.clone();
        let open = action(
            format!("open-archived-{key}"),
            label.clone(),
            p,
            cx,
            move |this, _, cx| {
                if readable || matches!(&open_target, ArchiveTarget::Local(..)) {
                    cx.emit(SidebarEvent::Tray(open_target.clone(), false));
                } else {
                    this.services.notices.show(
                        "Reconnect this computer to open archived sessions.".into(),
                        cx,
                    );
                    cx.notify();
                }
            },
        )
        .tab_stop(readable)
        .when(!readable, |d| d.opacity(0.6))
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
                move |_, _, cx| {
                    if !restoring {
                        cx.emit(SidebarEvent::Tray(restore_target.clone(), true));
                    }
                },
            )
            .size(px(24.))
            .absolute()
            .top(px(4.))
            .right(px(8.))
            .tab_stop(!restoring)
            .opacity(if restoring { 0.5 } else { 0. })
            .group_hover("archive-card", move |s| {
                s.opacity(if restoring { 0.5 } else { 1. })
            })
            .focus_visible(move |s| {
                s.opacity(if restoring { 0.5 } else { 1. })
                    .shadow(p.focus_ring())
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
                        this.services
                            .notices
                            .show("Reconnect this computer to copy session IDs.".into(), cx);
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

impl Sidebar {
    pub(super) fn archive_tray(&self, p: Palette, window: &mut Window, cx: &mut Cx) -> Div {
        let archive = self.archive.read(cx);
        let open = archive.tray().is_some();
        let computers = self
            .sidebar_state
            .peer_archives
            .as_deref()
            .unwrap_or_default();
        let count = archive
            .count()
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
        let header = action("archive", "Archived", p, cx, |_, _, cx| {
            cx.emit(SidebarEvent::ToggleArchive);
        })
        .track_focus(&self.archive_heading)
        .aria_expanded(open)
        .w_full()
        .h(px(32.))
        .px(px(8.))
        .gap(px(8.))
        .font_weight(FontWeight::MEDIUM)
        .text_color(p.sidebar_secondary)
        .child(mark("archive", 16., p.sidebar_secondary))
        .child(fill().child("Archived"))
        .when_some(count, |d, n| {
            d.child(caption(n, p).text_color(p.sidebar_secondary))
        })
        .child(mark(
            if open {
                "chevron-down"
            } else {
                "chevron-right"
            },
            16.,
            p.sidebar_secondary,
        ));
        let tray = column()
            .mx(px(8.))
            .my(px(12.))
            .gap(px(4.))
            .min_h(px(top))
            .rounded(px(8.))
            .bg(p.sidebar_accent)
            .flex_shrink_0()
            .child(header)
            .children(undo);
        let Some(page) = self.archive.read(cx).tray() else {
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
                    state: ListState::new(count, ListAlignment::Top, px(160.))
                        .with_uniform_item_height(ROW_HEIGHT),
                    groups: std::cell::RefCell::new(groups.clone()),
                })
                .read(cx)
                .sync(&groups, count);
            let rows = list(
                state,
                cx.processor(move |this, index, _, cx| {
                    this.tray_row(&groups, index, p, cx).into_any_element()
                }),
            );
            tray = tray.child(capped(rows, height));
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
        self.archive.update(cx, |archive, cx| archive.tray_more(cx));
    }

    fn tray_row(&self, groups: &[Group], mut index: usize, p: Palette, cx: &Cx) -> Div {
        let archive = self.archive.read(cx);
        let Some(page) = archive.tray() else {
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
                    let offline = computer
                        .map_or(!self.services.submissions.read(cx).online, |c| {
                            c.live().is_none()
                        });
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
                    let readable = section.page.actionable()
                        && section.live().is_some()
                        && self.remote.readable(peer);
                    Card {
                        entry,
                        computer: Some(name),
                        selected: false,
                        readable,
                        writable: readable && peer.manage(),
                        restoring: self.restoring_peer(&target),
                        error: section.restore_error(&target),
                        target: ArchiveTarget::Peer(target),
                    }
                } else {
                    let Some(row) = page.rows.get(index) else {
                        return div();
                    };
                    let selected = !self.state(cx).covered()
                        && self.state(cx).archive.as_ref().is_some_and(|a| {
                            self.state(cx).session.as_ref() == Some(&row.details.session_id)
                                && a.epoch == row.epoch
                                && a.observed >= row.observed
                                && a.archived_at_ms == row.details.archived_at_ms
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
                        writable: !self.services.submissions.read(cx).closing() && !page.loading,
                        restoring: archive.restoring(&row.details.session_id),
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
        let archive = self.archive.read(cx);
        let page = archive.tray()?;
        if !(self.state(cx).sidebar || self.state(cx).peeking())
            || self.services.submissions.read(cx).closing()
            || self.services.model.read(cx).session(session).is_some()
            || page.loading
        {
            return None;
        }
        page.rows
            .iter()
            .find(|row| row.details.session_id == session && stamp.matches(row))
    }

    pub(in crate::desktop) fn read_from_tray(
        &mut self,
        session: &str,
        stamp: &ArchiveStamp,
        _: &mut Window,
        cx: &mut Cx,
    ) {
        if !self.services.submissions.read(cx).online || self.archive.read(cx).restoring(session) {
            return;
        }
        if let Some(row) = self.tray_entry(session, stamp, cx).cloned() {
            cx.emit(SidebarEvent::ReadArchive(row));
        }
    }

    pub(in crate::desktop) fn restore_from_tray(
        &mut self,
        session: &str,
        stamp: &ArchiveStamp,
        w: &mut Window,
        cx: &mut Cx,
    ) {
        if self.tray_entry(session, stamp, cx).is_some()
            && self
                .archive
                .update(cx, |archive, cx| archive.restore(session, stamp, cx))
        {
            self.archive_heading.focus(w, cx);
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
                    this.services
                        .notices
                        .show(format!("Could not copy. {value}"), cx);
                }
            }));
        }
        menu
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ::core::prelude::v1::test;
    use gpui::TestAppContext;
    use std::{cell::Cell, rc::Rc};

    struct Tray(ListState, Rc<Cell<Pixels>>);

    impl Render for Tray {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let rows = list(self.0.clone(), |_, _, _| {
                div().w_full().h(px(95.)).into_any_element()
            });
            // As the sidebar holds it: never squeezed by what is around it.
            let height = self.1.clone();
            column()
                .size_full()
                .child(
                    column()
                        .flex_shrink_0()
                        .child(div().h(px(32.)))
                        .child(capped(rows, 300.)),
                )
                .on_children_prepainted(move |bounds, _, _| height.set(bounds[0].size.height))
        }
    }

    #[gpui::test]
    fn the_fill_of_a_long_archive_ends_with_its_rows(cx: &mut TestAppContext) {
        let state =
            ListState::new(14, ListAlignment::Top, px(160.)).with_uniform_item_height(ROW_HEIGHT);
        // Debug selectors are disabled in the profile used for driver measurements.
        let height = Rc::new(Cell::new(px(0.)));
        let (_, cx) = cx.add_window_view(|_, _| Tray(state, height.clone()));
        for _ in 0..3 {
            cx.update(|window, _| window.refresh());
            cx.run_until_parked();
        }
        assert_eq!(height.get(), px(332.));
    }
}
