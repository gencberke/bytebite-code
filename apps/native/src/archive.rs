//! One reader for the local archive. Lists own their focus and scroll position.
//! Restore commands outlive both lists and are guarded by the engine's observed target.
use crate::{
    submissions::Submissions,
    workspace_access::{LocalArchiveEntry, LocalArchivePage, LocalWorkspace},
};
use bytebite_code_contracts::{ArchivedSessionQuery, Command, CommandReceipt};
use chrono::Datelike;
use gpui::{Context, Entity};
use std::collections::{HashMap, HashSet};
use uuid::Uuid;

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
    settings_open: bool,
    generation: u64,
    loaded: bool,
    refresh_again: bool,
    pub error: Option<String>,
    restore_errors: HashMap<String, (Stamp, String)>,
    restored_during_read: HashMap<String, Stamp>,
    retry_prefix: usize,
    #[cfg(feature = "driver")]
    reads: usize,
}

impl Archive {
    fn watched(&self) -> bool {
        self.tray_open || self.settings_open
    }

    fn release_if_hidden(&mut self) {
        if !self.watched() {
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

    fn stamp(&self, id: &str) -> Option<Stamp> {
        self.rows
            .iter()
            .find(|row| row.details.session_id == id)
            .map(Stamp::of)
    }

    fn restore_result(&mut self, target: &str, stamp: &Stamp, error: Option<&str>) -> bool {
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

    pub(crate) fn current(&self, id: &str, stamp: &Stamp) -> bool {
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
    let mut sessions: Vec<LocalArchiveEntry> = Vec::new();
    let requested = requested.next_multiple_of(PAGE_SIZE);
    loop {
        let page = read(ArchivedSessionQuery {
            cursor: cursor.clone(),
            // The engine may answer with fewer and a cursor for the rest.
            limit: Some((requested - sessions.len()) as u32),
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

struct Restore {
    session: String,
    // Only a list action owns a row error. The transcript and Undo handle
    // their own receipts while all four controls share pending state.
    row: Option<Stamp>,
}

pub struct LocalArchive {
    engine: LocalWorkspace,
    submissions: Entity<Submissions>,
    page: Archive,
    pending: HashMap<String, Restore>,
}

pub enum RestoreReceipt {
    Handled,
    // A replaced, hidden or paged-out row cannot carry this refusal.
    Unshown(String),
}

impl LocalArchive {
    pub fn new(engine: LocalWorkspace, submissions: Entity<Submissions>) -> Self {
        Self {
            engine,
            submissions,
            page: Archive::default(),
            pending: HashMap::new(),
        }
    }

    pub(crate) fn page(&self) -> &Archive {
        &self.page
    }

    pub(crate) fn set_settings(&mut self, open: bool, cx: &mut Context<Self>) {
        if self.page.settings_open == open {
            return;
        }
        self.page.settings_open = open;
        // Entering Archive is also a retry when the tray already holds a
        // failed page. Do not start a second read while one is in progress.
        if open && self.page.loaded && !self.page.loading {
            self.refresh(cx);
        } else {
            self.viewers_changed(cx);
        }
    }

    pub fn tray(&self) -> Option<&Archive> {
        let state = &self.page;
        state.tray_open.then_some(state)
    }

    pub fn count(&self) -> Option<(usize, bool)> {
        let state = &self.page;
        (state.loaded && state.error.is_none()).then_some((state.rows.len(), state.next.is_some()))
    }

    pub fn set_tray(&mut self, open: bool, cx: &mut Context<Self>) {
        if self.page.tray_open == open {
            return;
        }
        self.page.tray_open = open;
        self.viewers_changed(cx);
    }

    fn viewers_changed(&mut self, cx: &mut Context<Self>) {
        self.page.release_if_hidden();
        if self.page.watched() && !self.page.loaded && !self.page.loading {
            self.refresh(cx);
            return;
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
        self.read_page(cursor, cx);
    }

    pub fn restoring(&self, session: &str) -> bool {
        self.pending
            .values()
            .any(|restore| restore.session == session)
    }

    // Both local lists use the same observed archive occurrence. Even
    // during a subscription gap, the local engine checks it on admission.
    pub fn restore(&mut self, session: &str, stamp: &Stamp, cx: &mut Context<Self>) -> bool {
        if !self.page.watched() || self.restoring(session) {
            return false;
        }
        let archive = &mut self.page;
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
        let token = Uuid::new_v4().to_string();
        let command = Command::RestoreSession {
            command_id: token.clone(),
            session_id: session.to_owned(),
        };
        if !self.submissions.read(cx).local(
            crate::dispatch::Purpose::ArchiveTrayRestore,
            command,
            Some(row.restore_target()),
        ) {
            archive.restore_result(
                session,
                stamp,
                Some("The application is busy. Restore was not sent. Try again."),
            );
            cx.notify();
            return false;
        }
        self.track(token, session, Some(stamp.clone()), cx);
        true
    }

    pub fn track_external_restore(&mut self, token: String, session: &str, cx: &mut Context<Self>) {
        self.track(token, session, None, cx);
    }

    fn track(&mut self, token: String, session: &str, row: Option<Stamp>, cx: &mut Context<Self>) {
        self.page.restore_errors.remove(session);
        self.pending.insert(
            token,
            Restore {
                session: session.to_owned(),
                row,
            },
        );
        cx.notify();
    }

    pub fn receipt(
        &mut self,
        token: &str,
        result: &Result<CommandReceipt, String>,
        cx: &mut Context<Self>,
    ) -> Option<RestoreReceipt> {
        let restore = self.pending.remove(token)?;
        cx.notify();
        let stamp = restore.row?;
        let error = match result {
            Ok(r) if r.command_id == token && r.accepted => None,
            Ok(r) if r.command_id == token => Some(format!(
                "{} The session could not be restored.",
                r.error.as_deref().unwrap_or("The change was declined."),
            )),
            _ => Some(
                "Could not confirm the change. Check the saved value before trying again.".into(),
            ),
        };
        if !self
            .page
            .restore_result(&restore.session, &stamp, error.as_deref())
            && let Some(error) = error
        {
            return Some(RestoreReceipt::Unshown(error));
        }
        Some(RestoreReceipt::Handled)
    }

    #[cfg(feature = "driver")]
    pub(crate) fn evidence(&self, restore_focused: bool) -> serde_json::Value {
        let state = &self.page;
        serde_json::json!({
            "reads": state.reads,
            "rows": state.rows.len(),
            "settled": state.loaded && !state.loading && state.error.is_none() && self.pending.is_empty(),
            "restore_focused": restore_focused
        })
    }

    pub fn refresh(&mut self, cx: &mut Context<Self>) {
        if !self.page.watched() {
            return;
        }
        if self.page.loading {
            self.page.refresh_again = true;
            return;
        }
        self.read_page(None, cx);
    }

    pub(crate) fn read_page(&mut self, cursor: Option<String>, cx: &mut Context<Self>) {
        if !self.page.watched() {
            return;
        }
        let state = &mut self.page;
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
        let engine = self.engine.clone();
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
                if this.page.generation != generation {
                    return;
                }
                let state = &mut this.page;
                state.finish_read(result.ok().and_then(Result::ok), more, requested);
                if std::mem::take(&mut state.refresh_again) {
                    this.refresh(cx);
                } else {
                    cx.notify();
                }
            });
        })
        .detach();
        cx.notify();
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
            // The engine gives no more than its own largest page.
            let count = (query.limit.unwrap() as usize).min(50);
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
    fn a_refresh_reads_the_loaded_prefix_in_the_largest_pages() {
        let mut reads = 0;
        let page = read_rows(None, 500, |query| {
            reads += 1;
            let offset = query.cursor.map_or(0, |cursor| cursor.parse().unwrap());
            let count = (query.limit.unwrap() as usize).min(200);
            Ok(LocalArchivePage {
                sessions: (offset..offset + count).map(entry).collect(),
                next_cursor: Some((offset + count).to_string()),
            })
        })
        .unwrap();
        assert_eq!((page.sessions.len(), reads), (500, 3));
        assert_eq!(page.next_cursor.as_deref(), Some("500"));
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
    fn a_late_receipt_cannot_mark_a_new_archive_while_the_tray_stays_open() {
        let mut archive = Archive {
            rows: vec![entry(1)],
            tray_open: true,
            loaded: true,
            next: Some("next".into()),
            ..Default::default()
        };
        let original = Stamp::of(&archive.rows[0]);
        archive.release_if_hidden();
        assert!(archive.current("1", &original));
        assert_eq!(archive.next.as_deref(), Some("next"));
        archive.rows[0].observed += 1;
        archive.restore_result("1", &original, Some("Old refusal"));
        assert_eq!(archive.restore_error(&archive.rows[0]), None);
        let current = Stamp::of(&archive.rows[0]);
        archive.restore_result("1", &current, Some("New refusal"));
        assert_eq!(archive.restore_error(&archive.rows[0]), Some("New refusal"));
    }

    #[::core::prelude::v1::test]
    fn only_the_last_viewer_releases_rows_and_invalidates_the_read() {
        for tray_open in [false, true] {
            let mut archive = Archive {
                rows: vec![entry(1)],
                next: Some("next".into()),
                loading: true,
                tray_open,
                settings_open: !tray_open,
                ..Default::default()
            };
            let generation = archive.generation;
            archive.release_if_hidden();
            assert_eq!(archive.rows.len(), 1);
            assert_eq!(archive.generation, generation);
            assert!(archive.loading);
            archive.tray_open = false;
            archive.settings_open = false;
            archive.release_if_hidden();
            assert_ne!(archive.generation, generation);
            assert!(!archive.loading);
            assert!(archive.rows.is_empty() && archive.next.is_none());
        }
    }

    #[::core::prelude::v1::test]
    fn restore_targets_an_archive_event_not_a_row_position_or_reused_session_id() {
        let mut archive = Archive {
            rows: vec![entry(0), entry(1)],
            ..Default::default()
        };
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
