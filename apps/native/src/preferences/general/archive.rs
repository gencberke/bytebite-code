use super::*;
use crate::archive::{Stamp, archived_label};

// A stable focus handle follows the clicked row through a refusal, or
// moves to the nearest remaining Restore button after a successful receipt.
// Rebinding the handle leaves focus alone if the user already moved on.
pub(super) struct RestoreFocus {
    session: String,
    index: usize,
    handle: FocusHandle,
}

impl Preferences {
    #[cfg(feature = "driver")]
    pub fn archive_evidence(&self, window: &Window, cx: &App) -> Value {
        self.archive.read(cx).evidence(
            self.general_state
                .restore_focus
                .as_ref()
                .is_some_and(|focus| focus.handle.is_focused(window)),
        )
    }

    pub(in crate::preferences) fn sync_archive(&mut self, cx: &mut Context<Self>) {
        let open = self.visible && !self.onboarding && self.page == Page::Archive;
        if open {
            self.invalidate_proposal();
        }
        self.archive
            .update(cx, |archive, cx| archive.set_settings(open, cx));
    }

    pub(super) fn archived_sessions(&self, cx: &Context<Self>) -> Div {
        let archive = self.archive.read(cx);
        let state = archive.page();
        let mut card = self.card(cx);
        let focused = self.general_state.restore_focus.as_ref().map(|focus| {
            let index = state
                .rows
                .iter()
                .position(|row| row.details.session_id == focus.session)
                .unwrap_or_else(|| focus.index.min(state.rows.len().saturating_sub(1)));
            (index, &focus.handle)
        });
        for (index, row) in state.rows.iter().enumerate() {
            let stamp = Stamp::of(row);
            let open_stamp = stamp.clone();
            let generation = self.general_state.generation;
            let session = row.details.session_id.clone();
            let project = row
                .details
                .project_name
                .as_deref()
                .unwrap_or("Without a project");
            let detail = format!("{project} · {}", archived_label(row.details.archived_at_ms));
            let mut group = actions().child(
                button(
                    format!("open-archive-{session}"),
                    "Open",
                    cx,
                    move |this, _, cx| {
                        let state = this.archive.read(cx).page();
                        if this.general_state.generation == generation
                            && state.current(&session, &open_stamp)
                            && let Some(row) =
                                state.rows.iter().find(|r| r.details.session_id == session)
                        {
                            cx.emit(PreferencesEvent::OpenArchive(row.clone()));
                        }
                    },
                )
                .ghost()
                .disabled(state.loading)
                .accessibility_label(format!("Open {}", row.details.title))
                .map(|open| {
                    #[cfg(feature = "driver")]
                    let open = open.relative().children(
                        cx.try_global::<crate::preferences::ArchiveProbe>()
                            .and_then(|probe| (probe.open)(cx)),
                    );
                    open
                }),
            );
            let target = row.details.session_id.clone();
            let pending = archive.restoring(&target);
            let label = if pending { "Restoring…" } else { "Restore" };
            group = group.child(
                button(
                    format!("restore-session-{target}"),
                    label,
                    cx,
                    move |this, window, cx| {
                        if this.general_state.generation != generation
                            || !this.visible
                            || this.onboarding
                            || this.page != Page::Archive
                            || this.archive.read(cx).restoring(&target)
                            || !this.archive.read(cx).page().current(&target, &stamp)
                        {
                            return;
                        }
                        let handle = cx.focus_handle();
                        handle.focus(window, cx);
                        this.general_state.restore_focus = Some(RestoreFocus {
                            session: target.clone(),
                            index,
                            handle,
                        });
                        this.archive
                            .update(cx, |archive, cx| archive.restore(&target, &stamp, cx));
                    },
                )
                .when_some(
                    focused.filter(|(i, _)| *i == index),
                    |button, (_, handle)| button.track_focus(handle),
                )
                .disabled(pending || state.loading)
                .accessibility_label(format!("{label} {}", row.details.title))
                .map(|restore| {
                    #[cfg(feature = "driver")]
                    let restore = restore.relative().children(
                        cx.try_global::<crate::preferences::ArchiveProbe>()
                            .and_then(|probe| (probe.restore)(cx)),
                    );
                    restore
                }),
            );
            card = card.child(self.row(row.details.title.clone(), &detail, group, cx));
            if let Some(error) = state.restore_error(row) {
                card = card.child(self.error(error.to_owned(), cx).px_4().pb_2());
            }
        }
        if state.loading {
            card = card.child(self.note("Reading archived sessions…", cx).px_4().py_2());
        } else if let Some(error) = &state.error {
            card = card.child(self.row(
                error.clone(),
                "",
                button("retry-archive", "Retry", cx, |this, _, cx| {
                    this.archive
                        .update(cx, |archive, cx| archive.read_page(None, cx))
                }),
                cx,
            ));
        } else if let Some(cursor) = state.next.clone() {
            card = card.child(div().px_4().py_2().child(button(
                "more-archives",
                "Show more",
                cx,
                move |this, _, cx| {
                    this.archive.update(cx, |archive, cx| {
                        archive.read_page(Some(cursor.clone()), cx)
                    })
                },
            )));
        } else if state.rows.is_empty() {
            card = card.child(
                self.note("No archived sessions.", cx)
                    .px_4()
                    .py_2()
                    .when_some(focused, |note, (_, handle)| note.track_focus(handle)),
            );
        }
        self.described_section("Archived sessions","Restore a session to cancel its own timer. A subagent session is still deleted with its parent.",card, cx)
    }
}
