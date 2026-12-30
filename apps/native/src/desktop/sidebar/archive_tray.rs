//! Expand the local archive inside the sidebar. The list and Settings
//! watch the same paged read, with no reads when both are closed.
use super::*;
use crate::preferences::ArchiveStamp;
use bytebite_code_native_client::workspace_access::LocalArchiveEntry;

impl Desktop {
    fn archive_card(
        &self,
        archive: &LocalArchiveEntry,
        selected: bool,
        restoring: bool,
        p: Palette,
        cx: &Cx,
    ) -> Div {
        let entry = &archive.details;
        let id = entry.session_id.clone();
        let stamp = ArchiveStamp::of(archive);
        let secondary = p.sidebar.blend(p.foreground.opacity(0.8));
        let project = entry
            .project_name
            .clone()
            .unwrap_or_else(|| "Without a project".into());
        let mut project_row = row()
            .w_full()
            .gap(px(6.))
            .pr(px(24.))
            .text_size(px((p.ui_size - 2.).max(10.)))
            .text_color(secondary);
        if entry.project_name.is_some() {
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
        let open_id = id.clone();
        let open_stamp = stamp.clone();
        let open = action(
            format!("open-archived-{}", entry.session_id),
            entry.title.clone(),
            p,
            cx,
            move |this, w, cx| this.read_from_tray(&open_id, &open_stamp, w, cx),
        )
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
        let restore_id = id.clone();
        let restore_stamp = stamp.clone();
        let restore = icon(
            format!("restore-{}", entry.session_id),
            format!("Restore {}", entry.title),
            "rotate-ccw",
            p,
            cx,
            move |this, w, cx| {
                if !restoring {
                    this.restore_from_tray(&restore_id, &restore_stamp, w, cx);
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
                    this.tray_ids(&id, &stamp, w, cx);
                }),
            )
            .child(open)
            .child(restore)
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
        let count = prefs.archive_count();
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
        let count = page.rows.len();
        let more = page.next.is_some();
        let loading = page.loading;
        let error = page.error.clone();
        let footer = if loading {
            Some(caption("Reading archived sessions…", p).px_2().py_1())
        } else if let Some(error) = error {
            Some(
                column()
                    .child(
                        caption(error, p)
                            .id("archive-list-error")
                            .role(Role::Alert)
                            .text_color(p.danger)
                            .px_2()
                            .py_1(),
                    )
                    .child(button(
                        "retry-archive-tray",
                        "Retry",
                        p,
                        cx,
                        Self::tray_more,
                    )),
            )
        } else if more {
            Some(column().child(button("archive-more", "Show more", p, cx, Self::tray_more)))
        } else if count == 0 {
            Some(caption("No archived sessions.", p).px_2().py_1())
        } else {
            None
        };
        let mut tray = tray;
        if count != 0 {
            let height = (window.viewport_size().height.as_f32() / 2.
                - top
                - if footer.is_some() { 56. } else { 0. })
            .max(60.);
            let state = window
                .use_keyed_state("archived-list", cx, |_, _| {
                    ListState::new(count, ListAlignment::Top, px(160.))
                })
                .read(cx)
                .clone();
            let old = state.item_count();
            if old != count {
                let kept = old.min(count);
                state.splice(kept..old, count - kept);
            }
            tray = tray.child(
                list(
                    state,
                    cx.processor(move |this, index, _, cx| {
                        this.tray_row(index, p, cx).into_any_element()
                    }),
                )
                .with_sizing_behavior(ListSizingBehavior::Infer)
                .w_full()
                .max_h(px(height)),
            );
        }
        tray.children(footer)
    }

    fn tray_more(&mut self, _: &mut Window, cx: &mut Cx) {
        self.preferences.update(cx, |prefs, cx| prefs.tray_more(cx));
    }

    fn tray_row(&self, index: usize, p: Palette, cx: &Cx) -> Div {
        let prefs = self.preferences.read(cx);
        let Some(page) = prefs.tray() else {
            return div();
        };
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
        column()
            .w_full()
            .child(self.archive_card(
                row,
                selected,
                prefs.restoring(&row.details.session_id),
                p,
                cx,
            ))
            .when_some(page.restore_error(row), |el, error| {
                el.child(
                    caption(error.to_owned(), p)
                        .text_color(p.danger)
                        .px_2()
                        .py_1(),
                )
            })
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

    fn tray_ids(&mut self, session: &str, stamp: &ArchiveStamp, w: &mut Window, cx: &mut Cx) {
        if self.tray_entry(session, stamp, cx).is_some() {
            self.toggle(
                Popover::ArchiveIds(session.to_owned(), stamp.clone()),
                w,
                cx,
            );
        }
    }

    pub(in crate::desktop) fn archived_ids_menu(
        &self,
        session: &str,
        stamp: &ArchiveStamp,
        p: Palette,
        cx: &Cx,
    ) -> Div {
        let mut menu = panel(p).w(px(214.)).p(px(4.));
        let Some(entry) = self.tray_entry(session, stamp, cx) else {
            return menu.child(caption("Session unavailable", p));
        };
        let entry = &entry.details;
        for (key, label, value) in [
            (
                "copy-archive-session",
                "Copy session ID",
                Some(&entry.session_id),
            ),
            (
                "copy-archive-thread",
                "Copy thread ID",
                entry.provider_conversation_reference.as_ref(),
            ),
        ] {
            if let Some(value) = value.filter(|s| !s.is_empty()).cloned() {
                menu = menu.child(menu_item(key, label, "copy", p, cx, move |this, _, cx| {
                    if crate::clipboard::CopyIntent::begin(cx)
                        .write(value.clone(), cx)
                        .is_err()
                    {
                        this.notice = Some(format!("Could not copy. {value}"));
                    }
                }));
            }
        }
        menu
    }
}
