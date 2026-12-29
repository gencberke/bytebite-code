use super::*;
use bytebite_code_contracts::{ArchivedSession, ArchivedSessionQuery};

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

#[derive(Default)]
pub struct Archive {
    pub rows: Vec<ArchivedSession>,
    pub next: Option<String>,
    pub loading: bool,
    tray_open: bool,
    generation: u64,
    loaded: bool,
    refresh_again: bool,
    pub error: Option<String>,
    restore: Option<(String, u64)>,
    restore_errors: HashMap<String, (u64, String)>,
    restored_during_read: HashMap<String, u64>,
    retry_cursor: Option<String>,
    #[cfg(feature = "driver")]
    reads: usize,
}

impl Archive {
    pub(super) fn leave_settings(&mut self) {
        self.cancel_restore();
        if !self.tray_open {
            *self = Self {
                generation: self.generation + 1,
                ..Self::default()
            };
        }
    }

    pub fn restore_error(&self, row: &ArchivedSession) -> Option<&str> {
        self.restore_errors
            .get(&row.session_id)
            .filter(|(stamp, _)| *stamp == row.archived_at_ms.to_bits())
            .map(|(_, message)| message.as_str())
    }

    pub(super) fn stamp(&self, id: &str) -> Option<u64> {
        self.rows
            .iter()
            .find(|row| row.session_id == id)
            .map(|row| row.archived_at_ms.to_bits())
    }

    pub(super) fn restore_result(&mut self, target: &str, stamp: u64, error: Option<&str>) {
        if self.stamp(target) != Some(stamp) {
            return;
        }
        if let Some(error) = error {
            self.restore_errors
                .insert(target.to_owned(), (stamp, error.into()));
            return;
        }
        // A local receipt can precede an event gap. Retire only that archive
        // occurrence now. The event or recovery snapshot owns the prefix read.
        self.restore_errors.remove(target);
        self.rows.retain(|row| row.session_id != target);
        if self.loading {
            self.restored_during_read.insert(target.to_owned(), stamp);
        }
    }

    fn current(&self, id: &str, stamp: u64) -> bool {
        !self.loading && self.stamp(id) == Some(stamp)
    }

    pub(super) fn cancel_restore(&mut self) -> bool {
        self.restore.take().is_some()
    }
}

// A live refresh rereads the visible prefix. A failed continuation leaves the
// existing rows intact and retries its own opaque cursor.
fn read_rows(
    mut cursor: Option<String>,
    requested: usize,
    mut read: impl FnMut(
        ArchivedSessionQuery,
    ) -> Result<bytebite_code_contracts::ArchivedSessionPage, String>,
) -> Result<bytebite_code_contracts::ArchivedSessionPage, String> {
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
    Ok(bytebite_code_contracts::ArchivedSessionPage {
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

    pub fn archive_count(&self) -> Option<String> {
        let state = &self.general_state.archive;
        (state.loaded && state.error.is_none()).then(|| {
            format!(
                "{}{}",
                state.rows.len(),
                if state.next.is_some() { "+" } else { "" }
            )
        })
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
            state.retry_cursor.clone()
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

    pub fn track_restore(
        &mut self,
        token: String,
        session: &str,
        stamp: Option<u64>,
        cx: &mut Context<Self>,
    ) {
        let state = &mut self.general_state;
        state.archive.cancel_restore();
        state.archive.restore_errors.remove(session);
        state
            .pending
            .push((token, Change::Restore(session.to_owned(), stamp)));
        cx.notify();
    }

    #[cfg(feature = "driver")]
    pub fn archive_evidence(&self) -> Value {
        let state = &self.general_state.archive;
        serde_json::json!({
            "reads": state.reads,
            "rows": state.rows.len(),
            "settled": state.loaded && !state.loading && state.error.is_none()
                && !self.general_state.pending.iter().any(|(_, change)| matches!(change, Change::Restore(..))),
            "confirming": state.restore.is_some()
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
        state.retry_cursor = cursor.clone();
        state.cancel_restore();
        let generation = state.generation;
        let engine = self.general_state.engine.clone();
        let more = cursor.is_some();
        let requested = if more {
            PAGE_SIZE
        } else {
            state.rows.len().max(PAGE_SIZE)
        };
        let read = tokio::task::spawn_blocking(move || {
            read_rows(cursor, requested, |query| {
                engine.read_archived_sessions(query)
            })
        });
        cx.spawn(async move |this, cx| {
            let result = read.await;
            let _ = this.update(cx, |this, cx| {
                if this.general_state.archive.generation != generation {
                    return;
                }
                let state = &mut this.general_state.archive;
                state.loading = false;
                state.loaded = true;
                let restored = std::mem::take(&mut state.restored_during_read);
                match result {
                    Ok(Ok(page)) => {
                        if !more {
                            state.rows.clear();
                        }
                        let mut seen: HashSet<_> = state
                            .rows
                            .iter()
                            .map(|row| row.session_id.clone())
                            .collect();
                        state.rows.extend(
                            page.sessions
                                .into_iter()
                                .filter(|row| {
                                    restored.get(&row.session_id)
                                        != Some(&row.archived_at_ms.to_bits())
                                })
                                .filter(|row| seen.insert(row.session_id.clone())),
                        );
                        state.next = page.next_cursor;
                        state.retry_cursor = None;
                        state.restore_errors.retain(|id, _| seen.contains(id));
                    }
                    _ => state.error = Some("Archived sessions could not be read.".into()),
                }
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
        for row in &state.rows {
            let stamp = row.archived_at_ms.to_bits();
            let generation = self.general_state.generation;
            let session = row.session_id.clone();
            let project = row.project_name.as_deref().unwrap_or("Without a project");
            let detail = format!(
                "{project} · {}",
                crate::preferences::archived_label(row.archived_at_ms)
            );
            let mut group = actions().child(
                button(
                    format!("open-archive-{session}"),
                    "Open",
                    cx,
                    move |this, _, cx| {
                        let state = &this.general_state.archive;
                        if this.general_state.generation == generation
                            && state.current(&session, stamp)
                            && let Some(row) = state.rows.iter().find(|r| r.session_id == session)
                        {
                            cx.emit(PreferencesEvent::OpenArchive(row.clone()));
                        }
                    },
                )
                .ghost()
                .disabled(state.loading)
                .accessibility_label(format!("Open {}", row.title))
                .map(|open| {
                    #[cfg(feature = "driver")]
                    let open = open.relative().children(
                        cx.try_global::<crate::preferences::ArchiveProbe>()
                            .and_then(|probe| (probe.open)(cx)),
                    );
                    open
                }),
            );
            let target = row.session_id.clone();
            let pending = self.restoring(&target);
            let confirming = state.restore.as_ref() == Some(&(target.clone(), stamp));
            if confirming {
                group = group.child(
                    button(
                        format!("cancel-restore-{target}"),
                        "Cancel",
                        cx,
                        |this, _, cx| {
                            this.general_state.archive.cancel_restore();
                            cx.notify();
                        },
                    )
                    .ghost(),
                );
            }
            let label = if pending {
                "Restoring…"
            } else if confirming {
                "Confirm restore"
            } else {
                "Restore"
            };
            group = group.child(
                button(
                    format!("restore-session-{target}"),
                    label,
                    cx,
                    move |this, _, cx| {
                        if this.general_state.generation != generation
                            || !this.general_state.archive.current(&target, stamp)
                            || this.restoring(&target)
                        {
                            return;
                        }
                        let archive = &mut this.general_state.archive;
                        let expected = (target.clone(), stamp);
                        if confirming {
                            if archive.restore.as_ref() != Some(&expected) {
                                return;
                            }
                            archive.cancel_restore();
                            archive.restore_errors.remove(&target);
                            this.send(
                                Command::RestoreSession {
                                    command_id: id(),
                                    session_id: target.clone(),
                                },
                                cx,
                            );
                        } else {
                            this.general_state.retention = None;
                            archive.restore = Some(expected);
                            cx.notify();
                        }
                    },
                )
                .disabled(pending || state.loading)
                .accessibility_label(format!("{label} {}", row.title))
                .map(|restore| {
                    #[cfg(feature = "driver")]
                    let restore = restore.relative().children(
                        cx.try_global::<crate::preferences::ArchiveProbe>()
                            .and_then(|probe| (probe.restore)(cx)),
                    );
                    restore
                }),
            );
            card = card.child(self.row(row.title.clone(), &detail, group));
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
                    this.read_archives(this.general_state.archive.retry_cursor.clone(), cx)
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
            card = card.child(self.note("No archived sessions.").px_4().py_2());
        }
        self.described_section("Archived sessions","Restore a session to cancel its own timer. A subagent session is still deleted with its parent.",card)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bytebite_code_contracts::{ArchiveReason, ArchivedSessionPage};

    fn entry(n: usize) -> ArchivedSession {
        ArchivedSession {
            session_id: n.to_string(),
            title: n.to_string(),
            workspace: String::new(),
            provider_conversation_reference: None,
            project_id: None,
            project_name: None,
            archived_at_ms: (1000 - n) as f64,
            reason: ArchiveReason::Manual,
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
            Ok(ArchivedSessionPage {
                sessions: (offset..offset + count).map(entry).collect(),
                next_cursor: Some(if offset == 0 { "opaque-next" } else { "third" }.into()),
            })
        })
        .unwrap();
        assert_eq!(page.sessions.len(), 100);
        assert_eq!(page.sessions[99].session_id, "99");
        assert_eq!(page.next_cursor.as_deref(), Some("third"));
        assert!(
            read_rows(None, 50, |_| Ok(ArchivedSessionPage {
                sessions: vec![],
                next_cursor: Some("bad".into())
            }))
            .is_err()
        );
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
        let original = archive.rows[0].archived_at_ms.to_bits();
        archive.leave_settings();
        assert!(archive.current("1", original));
        assert_eq!(archive.next.as_deref(), Some("next"));
        archive.rows[0].archived_at_ms += 100.;
        archive.restore_result("1", original, Some("Old refusal"));
        assert_eq!(archive.restore_error(&archive.rows[0]), None);
        let current = archive.rows[0].archived_at_ms.to_bits();
        archive.restore_result("1", current, Some("New refusal"));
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
        let stamp = archive.rows[1].archived_at_ms.to_bits();
        archive.rows.reverse();
        assert!(archive.current("1", stamp));
        archive.loading = true;
        assert!(!archive.current("1", stamp));
        archive.loading = false;
        archive.rows[0].archived_at_ms += 100.;
        assert!(!archive.current("1", stamp));
        archive.restore_result("1", stamp, Some("older error"));
        archive.restore_result("1", stamp, None);
        assert!(archive.restore_errors.is_empty());
        assert_eq!(archive.rows.len(), 2);
        let current = archive.stamp("1").unwrap();
        archive.restore_result("1", current, Some("current error"));
        assert_eq!(archive.restore_errors["1"].0, current);
        archive.restore_result("1", current, None);
        assert_eq!(archive.stamp("1"), None);
        assert_eq!(archive.rows.len(), 1);
    }
}
