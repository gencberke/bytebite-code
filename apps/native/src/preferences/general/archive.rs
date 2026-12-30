use super::*;
use bytebite_code_contracts::ArchivedSessionQuery;
use bytebite_code_native_client::workspace_access::{LocalArchiveEntry, LocalArchivePage};

use std::collections::{HashMap, HashSet};

use chrono::Datelike;

pub fn archived_label(archived_at_ms: f64) -> String {
    chrono::DateTime::from_timestamp_millis(archived_at_ms as i64).map_or_else(
        || "Archived".to_owned(),
        |date| {
            let date = date.with_timezone(&chrono::Local);
            let format = if chrono::Local::now().year() == date.year() {
                "%b %-d, %-I:%M %p"
            } else {
                "%b %-d, %Y, %-I:%M %p"
            };
            format!("Archived {}", date.format(format))
        },
    )
}

const PAGE_SIZE: usize = 50;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Stamp {
    epoch: String,
    observed: u32,
}

impl Stamp {
    pub fn of(row: &LocalArchiveEntry) -> Self {
        Self {
            epoch: row.epoch.clone(),
            observed: row.observed,
        }
    }

    pub fn matches(&self, row: &LocalArchiveEntry) -> bool {
        self.observed == row.observed && self.epoch == row.epoch
    }
}

#[derive(Default)]
pub struct Archive {
    pub rows: Vec<LocalArchiveEntry>,
    pub next: Option<String>,
    pub loading: bool,
    tray_open: bool,
    generation: u64,
    loaded: bool,
    refresh_again: bool,
    pub error: Option<String>,
    restore_focus: Option<RestoreFocus>,
    restore_errors: HashMap<String, (Stamp, String)>,
    restored_during_read: HashMap<String, Stamp>,
    retry_prefix: usize,
    #[cfg(feature = "driver")]
    reads: usize,
}

// A stable focus handle follows the clicked row through a refusal, or
// moves to the nearest remaining Restore button after a successful receipt.
// Rebinding the handle leaves focus alone if the user already moved on.
struct RestoreFocus {
    session: String,
    index: usize,
    handle: FocusHandle,
}

impl Archive {
    pub(super) fn leave_settings(&mut self) {
        self.restore_focus = None;
        if !self.tray_open {
            *self = Self {
                generation: self.generation + 1,
                ..Self::default()
            };
        }
    }

    pub fn restore_error_count(&self) -> usize {
        self.restore_errors.len()
    }

    pub fn restore_error(&self, row: &LocalArchiveEntry) -> Option<&str> {
        self.restore_errors
            .get(&row.details.session_id)
            .filter(|(stamp, _)| stamp.matches(row))
            .map(|(_, message)| message.as_str())
    }

    pub(super) fn stamp(&self, id: &str) -> Option<Stamp> {
        self.rows
            .iter()
            .find(|row| row.details.session_id == id)
            .map(Stamp::of)
    }

    pub(super) fn restore_result(
        &mut self,
        target: &str,
        stamp: &Stamp,
        error: Option<&str>,
    ) -> bool {
        // Reopening the list or fetching another page can bring back a
        // restored entry that is not in the currently displayed prefix.
        if self.loading && error.is_none() {
            self.restored_during_read
                .insert(target.to_owned(), stamp.clone());
        }
        if self.stamp(target).as_ref() != Some(stamp) {
            return false;
        }
        if let Some(error) = error {
            self.restore_errors
                .insert(target.to_owned(), (stamp.clone(), error.into()));
            // A concurrent refresh may replace the row before the next paint.
            return !self.loading;
        } else {
            self.restore_errors.remove(target);
            self.rows.retain(|row| row.details.session_id != target);
        }
        true
    }

    fn current(&self, id: &str, stamp: &Stamp) -> bool {
        !self.loading && self.stamp(id).as_ref() == Some(stamp)
    }

    fn finish_read(&mut self, page: Option<LocalArchivePage>, more: bool, requested: usize) {
        self.loading = false;
        self.loaded = true;
        let restored = std::mem::take(&mut self.restored_during_read);
        if !more {
            // A failed refresh cannot leave stale actions in either view.
            self.rows.clear();
        }
        let Some(page) = page else {
            if !more {
                self.restore_errors.clear();
            }
            self.error = Some("Archived sessions could not be read.".into());
            self.next = None;
            self.retry_prefix = self.rows.len().saturating_add(requested);
            return;
        };
        self.retry_prefix = 0;
        let mut seen: HashSet<_> = self
            .rows
            .iter()
            .map(|row| row.details.session_id.clone())
            .collect();
        self.rows.extend(
            page.sessions
                .into_iter()
                .filter(|row| {
                    !restored
                        .get(&row.details.session_id)
                        .is_some_and(|stamp| stamp.matches(row))
                })
                .filter(|row| seen.insert(row.details.session_id.clone())),
        );
        self.next = page.next_cursor;
        self.restore_errors.retain(|id, (stamp, _)| {
            self.rows
                .iter()
                .any(|row| row.details.session_id == *id && stamp.matches(row))
        });
    }
}

// A failed continuation leaves the existing prefix readable. Retry rebuilds
// the requested prefix from the start, without reusing a failed cursor.
fn read_rows(
    mut cursor: Option<String>,
    requested: usize,
    mut read: impl FnMut(ArchivedSessionQuery) -> Result<LocalArchivePage, String>,
) -> Result<LocalArchivePage, String> {
    let mut sessions = Vec::new();
    loop {
        let page = read(ArchivedSessionQuery {
            cursor: cursor.clone(),
            limit: Some(PAGE_SIZE as u32),
        })?;
        if page.next_cursor.is_some() && (page.sessions.is_empty() || page.next_cursor == cursor) {
            return Err("The archive changed.".into());
        }
        sessions.extend(page.sessions);
        cursor = page.next_cursor;
        if sessions.len() >= requested || cursor.is_none() {
            break;
        }
    }
    Ok(LocalArchivePage {
        sessions,
        next_cursor: cursor,
    })
}

impl Preferences {
    pub fn archive_watched(&self) -> bool {
        self.general_state.archive.tray_open
            || (self.visible && !self.onboarding && self.page == Page::Archive)
    }

    pub fn tray(&self) -> Option<&Archive> {
        let state = &self.general_state.archive;
        state.tray_open.then_some(state)
    }

    pub fn archive_count(&self) -> Option<(usize, bool)> {
        let state = &self.general_state.archive;
        (state.loaded && state.error.is_none()).then_some((state.rows.len(), state.next.is_some()))
    }

    pub fn set_tray(&mut self, open: bool, cx: &mut Context<Self>) {
        if self.general_state.archive.tray_open == open {
            return;
        }
        self.general_state.archive.tray_open = open;
        if !self.archive_watched() {
            self.general_state.archive.leave_settings();
        } else if open && !self.general_state.archive.loaded && !self.general_state.archive.loading
        {
            self.refresh_archive(cx);
        }
        cx.notify();
    }

    pub fn tray_more(&mut self, cx: &mut Context<Self>) {
        let Some(state) = self.tray() else { return };
        let cursor = if state.error.is_some() {
            None
        } else if state.next.is_some() {
            state.next.clone()
        } else {
            return;
        };
        self.read_archives(cursor, cx);
    }

    pub fn restoring(&self, session: &str) -> bool {
        self.general_state
            .pending
            .iter()
            .any(|(_, action)| matches!(action, Change::Restore(id, _) if id == session))
    }

    // Both local lists use the same observed archive occurrence. Even
    // during a subscription gap, the local engine checks it on admission.
    pub fn restore_archived(
        &mut self,
        session: &str,
        stamp: &Stamp,
        cx: &mut Context<Self>,
    ) -> bool {
        if !self.archive_watched() || self.restoring(session) {
            return false;
        }
        let archive = &mut self.general_state.archive;
        if archive.loading {
            return false;
        }
        let Some(row) = archive
            .rows
            .iter()
            .find(|row| row.details.session_id == session && stamp.matches(row))
        else {
            return false;
        };
        let token = id();
        let command = Command::RestoreSession {
            command_id: token.clone(),
            session_id: session.to_owned(),
        };
        if !self.dispatch.submit(command, Some(row.restore_target())) {
            archive.restore_result(
                session,
                stamp,
                Some("The application is busy. Restore was not sent. Try again."),
            );
            cx.notify();
            return false;
        }
        self.track_restore(token, session, Some(stamp.clone()), cx);
        true
    }

    pub fn track_restore(
        &mut self,
        token: String,
        session: &str,
        stamp: Option<Stamp>,
        cx: &mut Context<Self>,
    ) {
        let state = &mut self.general_state;
        state.archive.restore_errors.remove(session);
        state
            .pending
            .push((token, Change::Restore(session.to_owned(), stamp)));
        cx.notify();
    }

    #[cfg(feature = "driver")]
    pub fn archive_evidence(&self, window: &Window) -> Value {
        let state = &self.general_state.archive;
        serde_json::json!({
            "reads": state.reads,
            "rows": state.rows.len(),
            "settled": state.loaded && !state.loading && state.error.is_none()
                && !self.general_state.pending.iter().any(|(_, change)| matches!(change, Change::Restore(..))),
            "restore_focused": state.restore_focus.as_ref().is_some_and(|focus| focus.handle.is_focused(window))
        })
    }

    pub(in crate::preferences) fn sync_archive(&mut self, cx: &mut Context<Self>) {
        if self.page != Page::Archive || self.onboarding || !self.visible {
            return;
        }
        self.invalidate_proposal();
        // Membership changes are handled by the subscription, independently
        // of surface redraws and the number of active sessions.
        let state = &self.general_state.archive;
        if !state.loading && !state.loaded {
            self.refresh_archive(cx);
        }
    }

    pub fn refresh_archive(&mut self, cx: &mut Context<Self>) {
        if !self.archive_watched() {
            return;
        }
        if self.general_state.archive.loading {
            self.general_state.archive.refresh_again = true;
            return;
        }
        self.read_archives(None, cx);
    }

    fn read_archives(&mut self, cursor: Option<String>, cx: &mut Context<Self>) {
        if !self.archive_watched() {
            return;
        }
        let state = &mut self.general_state.archive;
        if state.loading || (cursor.is_some() && cursor != state.next) {
            return;
        }
        state.loading = true;
        #[cfg(feature = "driver")]
        {
            state.reads += 1;
        }
        state.error = None;
        let generation = state.generation;
        let engine = self.general_state.engine.clone();
        let more = cursor.is_some();
        let requested = if more {
            PAGE_SIZE
        } else {
            state.rows.len().max(PAGE_SIZE).max(state.retry_prefix)
        };
        let read = tokio::task::spawn_blocking(move || {
            read_rows(cursor, requested, |query| {
                engine.read_local_archived_sessions(query)
            })
        });
        cx.spawn(async move |this, cx| {
            let result = read.await;
            let _ = this.update(cx, |this, cx| {
                if this.general_state.archive.generation != generation {
                    return;
                }
                let state = &mut this.general_state.archive;
                state.finish_read(result.ok().and_then(Result::ok), more, requested);
                if std::mem::take(&mut state.refresh_again) {
                    this.refresh_archive(cx);
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    pub(super) fn archived_sessions(&self, cx: &Context<Self>) -> Div {
        let state = &self.general_state.archive;
        let mut card = self.card();
        let focused = state.restore_focus.as_ref().map(|focus| {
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
            let detail = format!(
                "{project} · {}",
                crate::preferences::archived_label(row.details.archived_at_ms)
            );
            let mut group = actions().child(
                button(
                    format!("open-archive-{session}"),
                    "Open",
                    cx,
                    move |this, _, cx| {
                        let state = &this.general_state.archive;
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
            let pending = self.restoring(&target);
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
                            || this.restoring(&target)
                            || !this.general_state.archive.current(&target, &stamp)
                        {
                            return;
                        }
                        let handle = cx.focus_handle();
                        handle.focus(window, cx);
                        this.general_state.archive.restore_focus = Some(RestoreFocus {
                            session: target.clone(),
                            index,
                            handle,
                        });
                        this.restore_archived(&target, &stamp, cx);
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
            card = card.child(self.row(row.details.title.clone(), &detail, group));
            if let Some(error) = state.restore_error(row) {
                card = card.child(self.error(error.to_owned()).px_4().pb_2());
            }
        }
        if state.loading {
            card = card.child(self.note("Reading archived sessions…").px_4().py_2());
        } else if let Some(error) = &state.error {
            card = card.child(self.row(
                error.clone(),
                "",
                button("retry-archive", "Retry", cx, |this, _, cx| {
                    this.read_archives(None, cx)
                }),
            ));
        } else if let Some(cursor) = state.next.clone() {
            card = card.child(div().px_4().py_2().child(button(
                "more-archives",
                "Show more",
                cx,
                move |this, _, cx| this.read_archives(Some(cursor.clone()), cx),
            )));
        } else if state.rows.is_empty() {
            card = card.child(
                self.note("No archived sessions.")
                    .px_4()
                    .py_2()
                    .when_some(focused, |note, (_, handle)| note.track_focus(handle)),
            );
        }
        self.described_section("Archived sessions","Restore a session to cancel its own timer. A subagent session is still deleted with its parent.",card)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bytebite_code_contracts::{ArchiveReason, ArchivedSession};

    fn entry(n: usize) -> LocalArchiveEntry {
        LocalArchiveEntry {
            observed: n as u32,
            epoch: "test".into(),
            details: ArchivedSession {
                session_id: n.to_string(),
                title: n.to_string(),
                workspace: String::new(),
                provider_conversation_reference: None,
                project_id: None,
                project_name: None,
                archived_at_ms: (1000 - n) as f64,
                reason: ArchiveReason::Manual,
            },
        }
    }

    #[::core::prelude::v1::test]
    fn live_refresh_preserves_the_visible_prefix_and_continues_with_the_last_cursor() {
        let page = read_rows(None, 76, |query| {
            let offset = match query.cursor.as_deref() {
                None => 0,
                Some("opaque-next") => 50,
                _ => panic!("unexpected cursor"),
            };
            let count = query.limit.unwrap() as usize;
            Ok(LocalArchivePage {
                sessions: (offset..offset + count).map(entry).collect(),
                next_cursor: Some(if offset == 0 { "opaque-next" } else { "third" }.into()),
            })
        })
        .unwrap();
        assert_eq!(page.sessions.len(), 100);
        assert_eq!(page.sessions[99].details.session_id, "99");
        assert_eq!(page.next_cursor.as_deref(), Some("third"));
        assert!(
            read_rows(None, 50, |_| Ok(LocalArchivePage {
                sessions: vec![],
                next_cursor: Some("bad".into())
            }))
            .is_err()
        );
    }

    #[::core::prelude::v1::test]
    fn a_read_started_before_restore_cannot_republish_the_absent_entry() {
        for more in [false, true] {
            let mut archive = Archive {
                loading: true,
                rows: if more { vec![entry(0)] } else { vec![] },
                ..Default::default()
            };
            let mut replacement = entry(2);
            replacement.epoch = "next".into();
            archive.restore_result("1", &Stamp::of(&entry(1)), None);
            archive.restore_result("2", &Stamp::of(&entry(2)), None);
            archive.finish_read(
                Some(LocalArchivePage {
                    sessions: vec![entry(1), replacement],
                    next_cursor: None,
                }),
                more,
                PAGE_SIZE,
            );
            assert!(archive.stamp("1").is_none());
            assert_eq!(archive.stamp("2").unwrap().epoch, "next");
            assert!(!archive.restore_result("2", &Stamp::of(&entry(2)), Some("old")));
            assert_eq!(archive.restore_error(archive.rows.last().unwrap()), None);
        }
    }

    #[::core::prelude::v1::test]
    fn a_refusal_that_may_lose_its_row_must_reach_the_window() {
        for failed_read in [false, true] {
            let mut archive = Archive {
                rows: vec![entry(1)],
                loading: true,
                ..Default::default()
            };
            let old = Stamp::of(&archive.rows[0]);
            assert!(!archive.restore_result("1", &old, Some("Restoration was declined.")));
            let mut newer = entry(1);
            newer.observed += 1;
            archive.finish_read(
                (!failed_read).then_some(LocalArchivePage {
                    sessions: vec![newer],
                    next_cursor: None,
                }),
                false,
                PAGE_SIZE,
            );
            assert_eq!(archive.restore_error_count(), 0);
        }
    }

    #[::core::prelude::v1::test]
    fn a_failed_continuation_keeps_the_prefix_but_a_failed_refresh_invalidates_it() {
        let mut archive = Archive {
            rows: (0..PAGE_SIZE).map(entry).collect(),
            next: Some("invalid".into()),
            ..Default::default()
        };
        let first = archive.stamp("0").unwrap();
        archive.finish_read(None, true, PAGE_SIZE);
        assert!(archive.current("0", &first));
        assert!(archive.next.is_none());
        assert_eq!(archive.retry_prefix, PAGE_SIZE * 2);
        archive.finish_read(None, false, archive.retry_prefix);
        assert!(archive.rows.is_empty());
        assert!(!archive.current("0", &first));
        assert_eq!(archive.retry_prefix, PAGE_SIZE * 2);
    }

    #[::core::prelude::v1::test]
    fn closing_settings_keeps_the_open_tray_but_a_late_receipt_cannot_mark_a_new_archive() {
        let mut archive = Archive {
            rows: vec![entry(1)],
            tray_open: true,
            loaded: true,
            next: Some("next".into()),
            ..Default::default()
        };
        let original = Stamp::of(&archive.rows[0]);
        archive.leave_settings();
        assert!(archive.current("1", &original));
        assert_eq!(archive.next.as_deref(), Some("next"));
        archive.rows[0].observed += 1;
        archive.restore_result("1", &original, Some("Old refusal"));
        assert_eq!(archive.restore_error(&archive.rows[0]), None);
        let current = Stamp::of(&archive.rows[0]);
        archive.restore_result("1", &current, Some("New refusal"));
        assert_eq!(archive.restore_error(&archive.rows[0]), Some("New refusal"));
        let generation = archive.generation;
        archive.tray_open = false;
        archive.leave_settings();
        assert_ne!(archive.generation, generation);
        assert!(archive.rows.is_empty() && archive.next.is_none());
    }

    #[::core::prelude::v1::test]
    fn restore_targets_an_archive_event_not_a_row_position_or_reused_session_id() {
        let mut archive = Archive::default();
        archive.rows = vec![entry(0), entry(1)];
        let stamp = Stamp::of(&archive.rows[1]);
        archive.rows.reverse();
        assert!(archive.current("1", &stamp));
        archive.loading = true;
        assert!(!archive.current("1", &stamp));
        archive.loading = false;
        archive.rows[0].observed += 1;
        assert!(!archive.current("1", &stamp));
        archive.restore_result("1", &stamp, Some("older error"));
        archive.restore_result("1", &stamp, None);
        assert!(archive.restore_errors.is_empty());
        assert_eq!(archive.rows.len(), 2);
        let current = archive.stamp("1").unwrap();
        archive.restore_result("1", &current, Some("current error"));
        assert_eq!(archive.restore_errors["1"].0, current);
        archive.restore_result("1", &current, None);
        assert_eq!(archive.stamp("1"), None);
        assert_eq!(archive.rows.len(), 1);
    }
}
