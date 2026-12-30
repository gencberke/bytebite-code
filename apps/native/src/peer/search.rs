//! Queries are submitted explicitly to this computer. Never merge results
//! from another grant, the local index or a different store epoch.
use super::*;
use bytebite_code_contracts::{SessionSearchQuery, SessionSearchResults};
use std::collections::HashMap;

#[derive(Default)]
pub(super) struct Archive {
    rows: Vec<bytebite_code_contracts::RemoteSession>,
    next: Option<u32>,
    loaded: bool,
}

pub(super) struct Search {
    pub(super) archive: Option<Archive>,
    input: Entity<InputState>,
    _listener: Subscription,
    task: Option<Task<()>>,
    results: Option<SessionSearchResults>,
    error: Option<&'static str>,
}

impl PeerView {
    /// The reader revalidates the grant and epoch before loading the selected
    /// Session. Its ordinary match reader also checks Turn, Item and text ref.
    pub fn open_search(
        &mut self,
        epoch: String,
        session: String,
        hit: Option<crate::remote::SearchHit>,
    ) {
        self.open_listed(epoch.clone(), session.clone(), false);
        if self.reconnect_epoch.as_ref() == Some(&epoch) && self.selected.as_ref() == Some(&session)
        {
            self.jump = hit.filter(|m| m.hit().session_id == session);
        }
    }

    pub fn reveal_hit(
        &mut self,
        epoch: &str,
        session: &str,
        hit: crate::remote::SearchHit,
        cx: &mut Context<Self>,
    ) {
        if self.selected.as_deref() != Some(session)
            || hit.hit().session_id != session
            || self.archived
            || self.starting
            || self.disconnected
            || self
                .snapshot
                .as_ref()
                .map(|s| &s.epoch)
                .or(self.reconnect_epoch.as_ref())
                .is_none_or(|e| e != epoch)
        {
            return;
        }
        if self.session.is_none() {
            self.jump = Some(hit);
        } else {
            self.open_match(hit, cx);
        }
    }

    pub(super) fn toggle_search(
        &mut self,
        archived: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self
            .search
            .take()
            .is_none_or(|old| old.archive.is_some() != archived)
            && !self.disconnected
            && self.snapshot.is_some()
        {
            let input = cx.new(|cx| {
                InputState::new(window, cx).placeholder(if archived {
                    "Archived titles"
                } else {
                    "Titles and messages"
                })
            });
            let listener = cx.subscribe(&input, |this, field, event: &InputEvent, cx| {
                let Some(search) = this.search.as_mut().filter(|s| s.input == field) else {
                    return;
                };
                match event {
                    InputEvent::Change => {
                        search.task = None;
                        search.results = None;
                        if search.archive.is_some() {
                            search.archive = Some(Archive::default());
                        }
                        search.error = None;
                        cx.notify();
                    }
                    InputEvent::PressEnter { .. } => this.search_remote(0, cx),
                    _ => {}
                }
            });
            input.update(cx, |field, cx| field.focus(window, cx));
            self.search = Some(Search {
                archive: archived.then(Archive::default),
                input,
                _listener: listener,
                task: None,
                results: None,
                error: None,
            });
            if archived {
                self.search_remote(0, cx);
            }
        }
        cx.notify();
    }

    fn search_remote(&mut self, offset: u32, cx: &mut Context<Self>) {
        let (Some(search), Some(snapshot)) = (&mut self.search, &self.snapshot) else {
            return;
        };
        if search.task.is_some() || self.disconnected || !self.peer.permits(Scope::Read) {
            return;
        }
        let input = search.input.clone();
        let query = input.read(cx).value().trim().to_string();
        search.results = None;
        search.error = None;
        cx.notify();
        if let Some(archive) = &mut search.archive {
            if offset == 0 {
                *archive = Archive::default();
            } else if archive.next != Some(offset) {
                return;
            }
        }
        if (query.is_empty() && search.archive.is_none()) || query.chars().count() > 200 {
            search.error = Some("Enter 1 to 200 characters.");
            return;
        }
        let epoch = snapshot.epoch.clone();
        let call = if search.archive.is_some() {
            Call::Browse {
                query: query.clone(),
                archived: true,
                project_id: None,
                offset,
            }
        } else {
            Call::Search {
                query: SessionSearchQuery {
                    query: query.clone(),
                    active_session_id: self.selected.clone().filter(|_| !self.archived),
                    picked_session_id: None,
                },
                titles_only: false,
            }
        };
        let remote = self.remote.clone();
        let peer = self.peer.clone();
        search.task = Some(cx.spawn(async move |this, cx| {
            let reply = owned_read(async move { remote.peer_request(&peer, call).await }).await;
            let _ = this.update(cx, |this, cx| {
                let Some(search) = this.search.as_mut().filter(|s| s.input == input) else {
                    return;
                };
                search.task = None;
                cx.notify();
                if this.disconnected
                    || input.read(cx).value().trim() != query
                    || this.snapshot.as_ref().is_none_or(|s| s.epoch != epoch)
                {
                    return;
                }
                match reply {
                    Ok(Ok(Reply::Browse {
                        epoch: received,
                        sessions,
                        next_offset,
                        ..
                    })) if received == epoch
                        && sessions.len() <= 64
                        && sessions
                            .iter()
                            .all(|row| row.archived && !row.id.is_empty())
                        && next_offset.is_none_or(|next| next > offset)
                        && search.archive.is_some() =>
                    {
                        let archive = search.archive.as_mut().unwrap();
                        for row in sessions {
                            if !archive.rows.iter().any(|old| old.id == row.id) {
                                archive.rows.push(row);
                            }
                        }
                        archive.loaded = true;
                        archive.next = next_offset;
                    }
                    Ok(Ok(Reply::Search { results }))
                        if search.archive.is_none()
                            && results.query == query
                            && results.epoch == epoch =>
                    {
                        search.results = Some(results)
                    }
                    _ => search.error = Some("Search failed. Refresh and try again."),
                }
            });
        }));
    }

    pub(super) fn search_panel(
        &self,
        search: &Search,
        snapshot: &Snapshot,
        cx: &Context<Self>,
    ) -> Div {
        let panel = div()
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .gap_2()
            .px_2()
            .child(Input::new(&search.input))
            .child(
                Button::new("run-remote-search")
                    .small()
                    .label(if search.task.is_some() {
                        "Searching…"
                    } else if search.archive.is_some() {
                        "Search archived titles"
                    } else {
                        "Search this computer"
                    })
                    .disabled(search.task.is_some())
                    .on_click(cx.listener(|this, _, _, cx| this.search_remote(0, cx))),
            );
        if let Some(error) = search.error {
            return panel.child(self.note(error));
        }
        if let Some(archive) = &search.archive {
            let mut list = div()
                .id("archive-list")
                .flex_1()
                .min_h_0()
                .overflow_y_scroll();
            let mut found = false;
            let active: std::collections::HashSet<_> =
                snapshot.sessions.iter().map(|s| s.id.as_str()).collect();
            for (index, row) in archive.rows.iter().enumerate() {
                if active.contains(row.id.as_str()) {
                    continue;
                }
                found = true;
                let id = row.id.clone();
                let input = search.input.clone();
                let epoch = snapshot.epoch.clone();
                let hover = self.palette.hover;
                let mut entry = div()
                    .id(format!("archive-row-{index}"))
                    .rounded_md()
                    .px_2()
                    .py_2()
                    .when(self.archived && self.selected.as_ref() == Some(&id), |d| {
                        d.bg(self.palette.selected)
                    })
                    .child(div().truncate().child(row.title.clone()));
                if let Some(project) = snapshot
                    .projects
                    .iter()
                    .find(|p| Some(&p.id) == row.project_id.as_ref())
                {
                    entry = entry.child(self.note(project.name.clone()).truncate());
                }
                if self.can_close(cx) {
                    entry =
                        entry
                            .cursor_pointer()
                            .hover(move |d| d.bg(hover))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                if this.disconnected
                                    || !this.can_close(cx)
                                    || this.snapshot.as_ref().is_none_or(|s| {
                                        s.epoch != epoch || s.sessions.iter().any(|r| r.id == id)
                                    })
                                    || !this
                                        .search
                                        .as_ref()
                                        .filter(|s| s.input == input)
                                        .and_then(|s| s.archive.as_ref())
                                        .is_some_and(|a| a.rows.iter().any(|r| r.id == id))
                                {
                                    return;
                                }
                                if !this.claim_session(&id, cx) {
                                    return;
                                }
                                this.clear_reader(cx);
                                this.archived = true;
                                this.selected = Some(id.clone());
                                this.notice = None;
                                this.stop_notice = None;
                                this.reload(None, cx);
                            }));
                }
                list = list.child(entry);
            }
            if !found && archive.loaded {
                list = list.child(self.note("No matching archived sessions."));
            }
            if let Some(offset) = archive.next {
                list = list.child(
                    Button::new("more-archives")
                        .small()
                        .label("Show more")
                        .disabled(search.task.is_some())
                        .on_click(
                            cx.listener(move |this, _, _, cx| this.search_remote(offset, cx)),
                        ),
                );
            }
            return panel.child(list);
        }
        let Some(results) = &search.results else {
            return panel;
        };
        let sessions: HashMap<_, _> = snapshot
            .sessions
            .iter()
            .filter(|s| s.archive.is_none())
            .map(|s| (&s.id, s))
            .collect();
        let mut list = div()
            .id("remote-search-results")
            .flex_1()
            .min_h_0()
            .overflow_y_scroll();
        let mut found = false;
        for (index, (id, hit)) in results
            .sessions
            .iter()
            .map(|r| (&r.session_id, None))
            .chain(results.messages.iter().map(|r| (&r.session_id, Some(r))))
            .enumerate()
        {
            let Some(row) = sessions.get(id) else {
                continue;
            };
            found = true;
            let mut entry = div()
                .id(format!("remote-hit-{index}"))
                .px_2()
                .py_2()
                .rounded_md()
                .child(div().truncate().child(row.title.clone()));
            if let Some(message) = hit {
                entry = entry.child(self.note(message.snippet.clone()));
            }
            if self.can_close(cx) {
                let epoch = results.epoch.clone();
                let id = id.clone();
                let hit = hit.cloned();
                let hover = self.palette.hover;
                entry = entry
                    .cursor_pointer()
                    .hover(move |d| d.bg(hover))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if !this.can_close(cx)
                            || this.disconnected
                            || this.snapshot.as_ref().is_none_or(|s| {
                                s.epoch != epoch
                                    || !s
                                        .sessions
                                        .iter()
                                        .any(|row| row.id == id && row.archive.is_none())
                            })
                        {
                            return;
                        }
                        if this.select(id.clone(), cx) {
                            this.jump = hit.clone().map(crate::remote::SearchHit::new);
                        }
                    }));
            }
            list = list.child(entry);
        }
        if found {
            panel.child(list)
        } else {
            panel.child(self.note("No matching sessions."))
        }
    }
}
