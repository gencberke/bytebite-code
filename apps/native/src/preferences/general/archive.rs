use super::*;
use bytebite_code_contracts::{ArchivedSession, ArchivedSessionQuery};
use chrono::{DateTime, Datelike, Local};
use std::collections::{HashMap, HashSet};

const PAGE_SIZE: usize = 50;

#[derive(Default)]
pub(super) struct Archive {
    rows: Vec<ArchivedSession>,
    next: Option<String>,
    loading: bool,
    loaded: bool,
    refresh_again: bool,
    active_count: Option<usize>,
    error: Option<String>,
    restore: Option<(String, u64)>,
    restore_errors: HashMap<String, (u64, String)>,
    retry_cursor: Option<String>,
}

impl Archive {
    pub(super) fn restore_result(&mut self, target: &str, error: Option<&str>) {
        self.restore_errors.remove(target);
        if let Some(error) = error
            && let Some(row) = self.rows.iter().find(|r| r.session_id == target)
        {
            self.restore_errors.insert(
                target.to_owned(),
                (row.archived_at_ms.to_bits(), error.into()),
            );
        }
    }

    fn current(&self, id: &str, stamp: u64) -> bool {
        !self.loading
            && self
                .rows
                .iter()
                .any(|row| row.session_id == id && row.archived_at_ms.to_bits() == stamp)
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
    pub(in crate::preferences) fn sync_archive(&mut self, model: &Model, cx: &mut Context<Self>) {
        if self.page != Page::Archive || self.onboarding || !self.visible {
            return;
        }
        self.invalidate_proposal();
        let state = &mut self.general_state.archive;
        let count = model.snapshot.sessions.len();
        let changed = state
            .active_count
            .replace(count)
            .is_some_and(|old| old != count);
        if changed || (!state.loading && !state.loaded) {
            self.refresh_archive(cx);
        }
    }

    pub fn refresh_archive(&mut self, cx: &mut Context<Self>) {
        if self.page != Page::Archive || self.onboarding || !self.visible {
            return;
        }
        if self.general_state.archive.loading {
            self.general_state.archive.refresh_again = true;
            return;
        }
        self.read_archives(None, cx);
    }

    fn read_archives(&mut self, cursor: Option<String>, cx: &mut Context<Self>) {
        if !self.visible || self.onboarding || self.page != Page::Archive {
            return;
        }
        let state = &mut self.general_state.archive;
        if state.loading || (cursor.is_some() && cursor != state.next) {
            return;
        }
        state.loading = true;
        state.error = None;
        state.retry_cursor = cursor.clone();
        state.cancel_restore();
        let generation = self.general_state.generation;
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
                if this.general_state.generation != generation {
                    return;
                }
                let state = &mut this.general_state.archive;
                state.loading = false;
                state.loaded = true;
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
        let now = Local::now();
        for row in &state.rows {
            let stamp = row.archived_at_ms.to_bits();
            let generation = self.general_state.generation;
            let session = row.session_id.clone();
            let project = row.project_name.as_deref().unwrap_or("Without a project");
            let detail = DateTime::from_timestamp_millis(row.archived_at_ms as i64).map_or_else(
                || project.to_owned(),
                |date| {
                    let date = date.with_timezone(&Local);
                    let fmt = if now.year() == date.year() {
                        "%b %-d, %H:%M"
                    } else {
                        "%b %-d, %Y, %H:%M"
                    };
                    format!("{project} · Archived {}", date.format(fmt))
                },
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
                        cx.try_global::<crate::preferences::ArchiveOpenProbe>()
                            .and_then(|probe| (probe.0)(cx)),
                    );
                    open
                }),
            );
            let target = row.session_id.clone();
            let pending = self
                .general_state
                .pending
                .iter()
                .any(|(_, action)| matches!(action,Change::Restore(id) if id==&target));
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
                            || this.general_state.pending.iter().any(
                                |(_, action)| matches!(action,Change::Restore(id) if id==&target),
                            )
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
                .accessibility_label(format!("{label} {}", row.title)),
            );
            card = card.child(self.row(row.title.clone(), &detail, group));
            if let Some((at, error)) = state.restore_errors.get(&row.session_id)
                && *at == stamp
            {
                card = card.child(self.error(error.clone()).px_4().pb_2());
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
    }
}
