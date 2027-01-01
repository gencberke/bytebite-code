use super::*;
use bytebite_code_contracts::SessionSummary;

// The reader pages at most 256 batches of 32 sessions (remote/reader.rs).
const OVERVIEW_LIMIT: usize = 256 * 32;

/// What the host reported as changed. Without ids it can be anything.
#[derive(Debug, PartialEq)]
pub(super) enum Change {
    All,
    Sessions(Vec<String>),
}

impl Change {
    fn new(ids: Option<Vec<String>>) -> Self {
        ids.filter(|ids| activity::requested_ids(ids).is_some())
            .map_or(Self::All, Self::Sessions)
    }

    fn and(self, other: Self) -> Self {
        let (Self::Sessions(mut ids), Self::Sessions(more)) = (self, other) else {
            return Self::All;
        };
        for id in more {
            if !ids.contains(&id) {
                ids.push(id);
            }
        }
        // Too many Sessions for one request need the whole list again.
        Self::new(Some(ids))
    }

    fn ids(self) -> Option<Vec<String>> {
        match self {
            Self::All => None,
            Self::Sessions(ids) => Some(ids),
        }
    }
}

enum Overview {
    Full(Box<Snapshot>, Option<Vec<String>>),
    Rows {
        ids: Vec<String>,
        rows: Vec<SessionSummary>,
        sequence: u32,
    },
}

impl Overview {
    async fn fetch(
        remote: &Remote,
        peer: &Peer,
        baseline: Option<(String, u32)>,
        incoming: Option<(String, u32)>,
        ids: Option<Vec<String>>,
        protected: Option<(String, Vec<String>)>,
    ) -> Result<Self, String> {
        if let (Some((epoch, sequence)), Some(ids)) = (baseline.as_ref(), ids)
            && let Some(requested) = activity::requested_ids(&ids)
            && let Reply::SessionRows {
                epoch: current,
                sequence: next,
                sessions,
            } = remote
                .peer_request(
                    peer,
                    Call::SessionRows {
                        session_ids: ids.clone(),
                    },
                )
                .await?
            && &current == epoch
            && next >= *sequence
            && activity::valid_rows(requested, &sessions)
        {
            return Ok(Self::Rows {
                ids,
                rows: sessions,
                sequence: next,
            });
        }
        let (snapshot, verified) = remote.reader_snapshot(peer, protected).await?;
        Self::full(snapshot, verified, baseline.as_ref(), incoming.as_ref())
    }

    fn full(
        snapshot: Snapshot,
        verified: Option<Vec<String>>,
        baseline: Option<&(String, u32)>,
        incoming: Option<&(String, u32)>,
    ) -> Result<Self, String> {
        if activity::stale(&snapshot, baseline.or(incoming)) {
            return Err("The remote session list is out of date.".into());
        }
        Ok(Self::Full(Box::new(snapshot), verified))
    }

    fn apply(self, view: &mut PeerView) -> Result<Option<Vec<String>>, ()> {
        match self {
            Self::Full(next, verified) => {
                let now = chrono::Utc::now().timestamp_millis();
                if let Some(previous) = &view.snapshot {
                    view.reads.reconcile(previous, &next, now);
                } else if let Some(transfer) = view.incoming_reads.take() {
                    view.reads = transfer.restore(&view.peer, &next, now);
                }
                view.snapshot = Some(*next);
                Ok(verified)
            }
            Self::Rows {
                ids,
                rows,
                sequence,
            } => {
                let snapshot = view.snapshot.as_mut().ok_or(())?;
                let changed = ids.iter().map(String::as_str).collect();
                if !activity::apply_rows(
                    snapshot,
                    &mut view.reads,
                    &changed,
                    rows,
                    sequence,
                    OVERVIEW_LIMIT,
                ) {
                    return Err(());
                }
                Ok(Some(ids))
            }
        }
    }
}

/// Only a settlement in the open Files panel's session or workspace may
/// invalidate its preview and listing.
fn files_panel_refreshed(
    scope: Option<(&str, &str)>,
    overview: &Overview,
    snapshot: Option<&Snapshot>,
) -> bool {
    let Some((session, workspace)) = scope else {
        return false;
    };
    let rows = match overview {
        Overview::Full(next, _) => &next.sessions,
        Overview::Rows { rows, .. } => rows,
    };
    let snapshot = match snapshot {
        Some(snapshot) => snapshot,
        None => return false,
    };
    rows.iter().any(|row| {
        (row.id == session || row.workspace == workspace)
            && !row.latest_turn_status.is_active()
            && snapshot
                .sessions
                .iter()
                .find(|old| old.id == row.id)
                // A Session that began and ended unseen can have changed a file too.
                .is_none_or(|old| {
                    old.latest_turn_status != row.latest_turn_status
                        || old.latest_turn_started_at_ms != row.latest_turn_started_at_ms
                })
    })
}

impl PeerView {
    pub fn set_window_visible(&mut self, visible: bool, cx: &mut Context<Self>) {
        if self.window_visible == visible {
            return;
        }
        self.window_visible = visible;
        if !visible {
            if self.local_work.checking() {
                self.notice = Some("Review canceled. Local work was kept.".into());
            }
            self.local_work.close();
            self.deliveries = None;
            self.receipt.hide();
            self.pause_idle_reader(cx);
        } else if self.reader_paused && self.lease.is_none() {
            // Check the exact grant and fetch a full overview before showing
            // cached controls. Do not restart a cancelled or exhausted retry.
            self.check_lease(true, cx);
        }
        cx.notify();
    }

    fn pause_idle_reader(&mut self, cx: &App) -> bool {
        // File transfers, terminals and command receipts share the live route.
        // Reconsider at the next renewal once active work has settled.
        if self.window_visible
            || self.lease.is_none()
            || !self.can_hide()
            || self
                .files
                .as_ref()
                .is_some_and(|panel| panel.read(cx).needs_connection())
            || self
                .terminal
                .as_ref()
                .is_some_and(|terminal| terminal.read(cx).needs_connection())
            || self.upload.is_some()
            || self.loading.is_some()
            || self.reading.is_some()
        {
            return false;
        }
        self.lease = None;
        self.watch = None;
        self.reader_paused = true;
        true
    }

    pub(super) fn disconnect(&mut self, cx: &mut Context<Self>) {
        let paused = self.take_paused_files(cx);
        // Wait, the lease and the overview can all fail first. Carry only
        // presentation state across a retry, never the old control or page.
        self.receipt.pause();
        let receipt = std::mem::take(&mut self.receipt);
        let incoming = match &self.snapshot {
            Some(snapshot) => Some(ReadTransfer::reconnect(
                &self.peer,
                snapshot,
                &mut self.reads,
            )),
            None => self.incoming_reads.take(),
        };
        self.offline(cx);
        if self
            .remote
            .grant_changes()
            .borrow()
            .as_ref()
            .is_some_and(|d| d.retains_read_grant(&self.peer))
        {
            self.receipt = receipt;
            self.incoming_reads = incoming;
        }
        self.paused_files = paused;
        self.schedule_retry(cx);
    }

    pub(super) fn stop_reconnecting(&mut self, cx: &mut Context<Self>) {
        if self.snapshot.is_some() {
            return;
        }
        self.offline(cx);
        self.notice = Some("Reconnection stopped. No messages were replayed.".into());
    }

    fn schedule_retry(&mut self, cx: &mut Context<Self>) {
        // Bound background work even if the route keeps reconnecting but
        // the host repeatedly fails to provide a usable snapshot.
        let Some(&seconds) = [2, 4, 8, 16, 30, 30].get(self.retry_count) else {
            self.notice = Some("Still offline. Reconnect when this computer is available.".into());
            return;
        };
        self.retry_count += 1;
        self.lease = Some(cx.spawn(async move |this, cx| {
            cx.background_executor()
                .timer(Duration::from_secs(seconds))
                .await;
            let _ = this.update(cx, |this, cx| {
                if !this.disconnected {
                    return;
                }
                if this.sending {
                    this.schedule_retry(cx);
                    cx.notify();
                } else {
                    this.check_lease(true, cx);
                }
            });
        }));
    }

    /// A confirmed removal ends both the visible visit and its local grant.
    /// Even a view held by the last painted frame must stop using the route.
    pub fn end_access(&mut self, cx: &mut Context<Self>) {
        self.offline(cx);
        self.import = None;
        self.stopping = None;
        self.uncertain_change = None;
        self.retained = Default::default();
        self.sibling = None;
        self.selected = None;
        self.project_start = None;
        self.starting = false;
        self.archived = false;
    }

    fn offline(&mut self, cx: &mut Context<Self>) {
        self.incoming_reads = None;
        self.reads = Default::default();
        self.reader_paused = false;
        self.lease = None;
        self.watch = None;
        self.loading = None;
        self.due = None;
        if let Some(previous) = self.snapshot.take() {
            self.reconnect_epoch = Some(previous.epoch);
        }
        self.search = None;
        self.visit = Uuid::new_v4().to_string();
        let importing = self.import_busy();
        let confirmed = self.take_confirmation();
        let terminal_open = self.terminal.is_some();
        let starting = self.starting;
        let project = self.project_start.take();
        self.clear_reader(cx);
        self.import = confirmed;
        self.starting = starting;
        self.project_start = project;
        self.disconnected = true;
        self.notice = Some(if importing {
            "Connection lost during import. Check the host before trying again.".into()
        } else if terminal_open {
            format!(
                "Disconnected. Reattach when {} is online. Pending input will not be replayed.",
                self.label
            )
        } else {
            "Connection lost or access ended. Reconnect or reopen this computer in Settings if permissions changed."
                .into()
        });
        cx.notify();
    }

    pub(super) fn connect(&mut self, cx: &mut Context<Self>) {
        if self.sending || !self.peer.permits(Scope::Read) {
            return;
        }
        self.retry_count = 0;
        self.disconnected = false;
        self.notice = None;
        self.check_lease(true, cx);
        cx.notify();
    }

    // Lease renewal is independent of a pending long poll. Both tasks
    // belong to the view unless a live operation still needs the route.
    fn check_lease(&mut self, first: bool, cx: &mut Context<Self>) {
        if self.pause_idle_reader(cx) {
            return;
        }
        let remote = self.remote.clone();
        let peer = self.peer.clone();
        self.lease = Some(cx.spawn(async move |this, cx| {
            if !first {
                cx.background_executor().timer(Duration::from_secs(4)).await;
            }
            let result = owned_read(async move { remote.reader_cursor(&peer).await }).await;
            let _ = this.update(cx, |this, cx| {
                let cursor = match result {
                    Ok(Ok(Some(cursor))) => cursor,
                    Ok(Err(change)) => {
                        this.offline(cx);
                        this.import = None;
                        this.stopping = None;
                        this.stop_notice = None;
                        // An identical grant can reconnect with fewer negotiated
                        // tools. Keep parked local work bound to the original
                        // Peer and epoch. No command can use the changed route.
                        if change == crate::remote::AccessChange::Grant {
                            this.retained = Default::default();
                        }
                        this.uncertain_change = None;
                        this.starting = false;
                        this.project_start = None;
                        this.selected = None;
                        this.archived = false;
                        this.notice = Some(
                            if change == crate::remote::AccessChange::Features && !this.retained.is_empty() {
                                "Available tools changed. Unsaved work is kept in this window. Return to This computer. Reopening this connection may require discarding that work.".into()
                            } else {
                                "Access changed or ended. Review this computer in Settings.".into()
                            },
                        );
                        return;
                    }
                    _ => {
                        this.disconnect(cx);
                        return;
                    }
                };
                if first {
                    this.disconnected = false;
                    if !this.reader_paused || this.snapshot.is_none() {
                        this.notice = None;
                    }
                    this.reload(None, cx);
                    this.watch(cursor, cx);
                }
                this.check_lease(false, cx);
            });
        }));
    }

    fn watch(&mut self, cursor: String, cx: &mut Context<Self>) {
        let remote = self.remote.clone();
        let peer = self.peer.clone();
        self.watch = Some(cx.spawn(async move |this, cx| {
            // Also bound request frequency for immediately completing peers.
            cx.background_executor()
                .timer(Duration::from_millis(300))
                .await;
            let previous = cursor.clone();
            let result = owned_read(async move { remote.wait(&peer, cursor).await }).await;
            let _ = this.update(cx, |this, cx| {
                let Ok(Ok((cursor, ids))) = result else {
                    this.disconnect(cx);
                    return;
                };
                if this.pause_idle_reader(cx) {
                    return;
                }
                if cursor != previous {
                    this.reload(ids, cx);
                }
                this.watch(cursor, cx);
            });
        }));
    }

    fn files_refreshed(&self, overview: &Overview, cx: &App) -> bool {
        let scope = self.files_scope(cx);
        files_panel_refreshed(
            scope
                .as_ref()
                .map(|(session, workspace)| (session.as_str(), workspace.as_str())),
            overview,
            self.snapshot.as_ref(),
        )
    }

    pub(super) fn reload(&mut self, ids: Option<Vec<String>>, cx: &mut Context<Self>) {
        if self.disconnected {
            return;
        }
        let mut change = Change::new(ids);
        if let Some(due) = self.due.take() {
            change = due.and(change);
        }
        // One read at a time. The next covers every change since this one.
        if self.loading.is_some() || self.sending {
            self.due = Some(change);
            cx.notify();
            return;
        }
        let ids = change.ids();
        let remote = self.remote.clone();
        let peer = self.peer.clone();
        let selected = self.selected.clone();
        let archived = self.archived;
        let expanded = self.starting && peer.profiles();
        let known_catalogs = self
            .session
            .as_ref()
            .filter(|_| ids.is_some())
            .map(|s| (s.revision.clone(), s.catalogs.clone()));
        let reconnect_epoch = self.reconnect_epoch.clone();
        let baseline = self
            .snapshot
            .as_ref()
            .map(|s| (s.epoch.clone(), s.sequence));
        let verifying_import = self
            .import
            .as_ref()
            .is_some_and(import::Import::awaiting_overview);
        let protected = baseline
            .as_ref()
            .map(|(epoch, _)| epoch)
            .or(reconnect_epoch.as_ref())
            .map(|epoch| {
                let mut ids = self
                    .retained
                    .protected_sessions(&peer, epoch, selected.as_deref());
                // A moving, paginated overview can skip a just-imported session.
                if verifying_import
                    && let Some(id) = self.import.as_ref().and_then(import::Import::receipt_id)
                {
                    ids.insert(0, id.to_owned());
                }
                (epoch.clone(), ids)
            });
        // A handoff supplies a revision floor, never a row baseline or a
        // source of IDs to request from the host. Always fetch a full list first.
        let incoming = self.incoming_reads.as_ref().and_then(|r| r.floor(&peer));
        let latest = self.project_start.is_none()
            && self.reading.is_none()
            && self.items.is_none()
            && self.chunk.is_none()
            && !self.page.as_ref().is_some_and(|p| p.has_newer);
        self.loading = Some(cx.spawn(async move |this, cx| {
            let read = async move {
                if verifying_import {
                    remote.cursor(&peer).await?;
                }
                let prior = baseline.as_ref().map(|(epoch, _)| epoch.clone());
                let overview = Overview::fetch(&remote, &peer, baseline, incoming, ids, protected).await?;
                let epoch = match &overview {
                    Overview::Full(s, _) => s.epoch.as_str(),
                    Overview::Rows { .. } => prior.as_deref().unwrap_or_default(),
                };
                let mut detail = None;
                let mut unavailable = false;
                if let Some(id) = &selected
                    && prior.as_deref().or(reconnect_epoch.as_deref()).is_none_or(|e| e == epoch)
                {
                    let needed = match &overview {
                        Overview::Full(s, verified) => {
                            // At the row limit a moving scan may leave even the selected
                            // session unverified. Still refresh its control and Stop target.
                            verified.as_ref().is_some_and(|ids| !ids.contains(id))
                                || archived != s.sessions.iter().any(|row| &row.id == id)
                        }
                        Overview::Rows { rows, ids, .. } => {
                            if archived {
                                ids.contains(id) && !rows.iter().any(|row| &row.id == id)
                            } else {
                                rows.iter().any(|row| &row.id == id)
                            }
                        }
                    };
                    if needed {
                        match remote.control(&peer, id, epoch).await {
                            Err(error) if error == "Session unavailable" => unavailable = true,
                            Err(error) => return Err(error),
                            Ok(view) if view.control.summary.archive.is_some() != archived => {
                                unavailable = true
                            }
                            Ok(mut view) => {
                                if !archived {
                                    view.catalogs = match &known_catalogs {
                                        Some((revision, catalogs))
                                            if revision == &view.revision =>
                                        {
                                            catalogs.clone()
                                        }
                                        _ => {
                                            remote
                                                .catalogs(
                                                    &peer,
                                                    id,
                                                    &view.control.summary.provider,
                                                    &view.revision,
                                                    expanded && view.template.is_some(),
                                                )
                                                .await
                                        }
                                    };
                                }
                                let page = if latest {
                                    Some(remote.history(&peer, id, HistoryWindow::Latest).await?)
                                } else {
                                    None
                                };
                                detail = Some((view, page));
                            }
                        }
                    }
                }
                Ok::<_, String>((overview, detail, selected, unavailable))
            };
            let result = owned_read(async move {
                if verifying_import {
                    tokio::time::timeout(import::IMPORT_DEADLINE, read)
                        .await
                        .unwrap_or_else(|_| Err("Import overview timed out.".into()))
                } else {
                    read.await
                }
            })
            .await;
            let _ = this.update(cx, |this, cx| {
                this.loading = None;
                let Ok(Ok((overview, detail, selected, unavailable))) = result else {
                    this.disconnect(cx);
                    return;
                };
                let refreshed = this.files_refreshed(&overview, cx);
                // A restart can race the click, even after Desktop checked
                // the parked work against the listed epoch. Preserve that
                // work before applying a new store to the answer/queue state.
                if let Overview::Full(next, _) = &overview
                    && (this.sibling_epoch().is_some_and(|epoch| epoch != next.epoch)
                        || this.snapshot.as_ref().map(|s| &s.epoch)
                            .or(this.reconnect_epoch.as_ref()).is_some_and(|epoch| *epoch != next.epoch)
                            && this.has_volatile_work(cx))
                {
                    this.offline(cx);
                    this.notice = Some(if this.sibling.is_some() {
                        "The session store changed. Close the other view of this computer before reconnecting. Local work is kept in this window."
                    } else {
                        "The remote session store changed. Unsaved work is kept in this window. Return to This computer. Reopening this connection may require discarding that work."
                    }.into());
                    return;
                }
                let old_epoch = this
                    .snapshot
                    .as_ref()
                    .map(|s| s.epoch.clone())
                    .or_else(|| this.reconnect_epoch.take());
                let Ok(refreshed_ids) = overview.apply(this) else {
                    this.disconnect(cx);
                    return;
                };
                let Some(snapshot) = this.snapshot.as_ref() else {
                    this.disconnect(cx);
                    return;
                };
                this.retained
                    .questions
                    .reconcile_overview(snapshot, refreshed_ids.as_deref());
                if old_epoch.as_ref().is_some_and(|e| e != &snapshot.epoch)
                    || (unavailable && selected == this.selected && archived == this.archived)
                    || this.selected.as_ref().is_some_and(|id| {
                        refreshed_ids.as_ref().is_none_or(|ids| ids.contains(id))
                            && this.archived == snapshot.sessions.iter().any(|r| r.id == *id)
                    })
                {
                    if old_epoch.as_ref().is_some_and(|e| e != &snapshot.epoch) {
                        this.search = None;
                        this.visit = Uuid::new_v4().to_string();
                    }
                    let replaced = old_epoch.as_ref().is_some_and(|e| e != &snapshot.epoch);
                    // The host no longer exposes this session. Do not park a
                    // previously displayed prompt after the overview removed it.
                    this.questions.clear();
                    if let Some(id) = &this.selected {
                        this.retained.questions.forget_session(id);
                    }
                    this.selected = None;
                    this.archived = false;
                    let confirmation = if replaced {
                        None
                    } else {
                        this.take_confirmation()
                    };
                    this.clear_reader(cx);
                    this.import = confirmation;
                    if replaced {
                        this.stopping = None;
                        this.stop_notice = None;
                        this.retained = Default::default();
                        this.uncertain_change = None;
                    }
                    this.notice = Some("The remote session list changed. Choose a session.".into());
                } else if selected == this.selected
                    && archived == this.archived
                    && let Some(start) = &this.project_start
                    && (!start.listed(snapshot)
                        || detail.as_ref().is_some_and(|(view, _)| !start.accepts(view)))
                {
                    this.clear_reader(cx);
                    this.selected = None;
                    this.notice = Some("The host no longer offers this session as a template for this project.".into());
                } else if selected == this.selected
                    && archived == this.archived
                    && let Some((view, page)) = detail
                {
                    if view.control.epoch != snapshot.epoch
                        || page.as_ref().is_some_and(|p| p.epoch != snapshot.epoch)
                    {
                        this.disconnect(cx);
                        return;
                    }
                    this.receipt.adopt();
                    this.session = Some(view);
                    if this.project_start.is_none() {
                        this.reconcile_questions();
                    }
                    if page.is_some()
                        && this.items.is_none()
                        && this.chunk.is_none()
                        && this.reading.is_none()
                        && this.page.as_ref().is_none_or(|p| !p.has_newer)
                    {
                        if this.page.is_none()
                            || this.scroll.max_offset().y + this.scroll.offset().y < px(28.)
                        {
                            this.scroll.scroll_to_bottom();
                        }
                        this.page = page;
                    }
                }
                if this.session.is_some()
                    && this.page.is_some()
                    && let Some(hit) = this.jump.take()
                {
                    this.open_match(hit, cx);
                }
                this.sync_import(cx);
                this.reader_paused = false;
                this.retry_count = 0;
                this.sync_files(refreshed, cx);
                this.refresh_local_work();
                if this.pause_idle_reader(cx) {
                    return;
                }
                if let Some(due) = this.due.take() {
                    this.reload(due.ids(), cx);
                }
                cx.notify();
            });
        }));
        cx.notify();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    // Not the attribute of the same name that GPUI's glob brings.
    #[cfg(feature = "driver")]
    use ::core::prelude::v1::test;

    fn finished() -> Snapshot {
        serde_json::from_value(serde_json::json!({
            "epoch":"store","sequence":11,"providerUpdates":{"checksEnabled":false,"entries":[]},
            "projects":[],"sessions":[{
                "id":"same","title":"Session","workspace":"test","provider":"test","providerInstance":"test",
                "createdAtMs":0,"lastActivityAtMs":0,"latestTurnStatus":"completed",
                "latestModelSelection":{"provider":"test","model":"test"},"pendingRequests":0
            }]
        })).unwrap()
    }

    #[::core::prelude::v1::test]
    fn first_reader_overview_cannot_replay_unread_and_restart_the_grace_period() {
        use crate::activity::state::SessionState;
        use crate::peer::retention::tests::connected_peer;

        let peer = connected_peer("account", "host", "grant", &["read"]);
        let mut old = finished();
        old.sessions[0].unread = true;
        old.sequence = 10;
        let mut owner = ActivityComputer {
            peer: peer.clone(),
            label: "Host".into(),
            laptop: false,
            snapshot: finished(),
            reads: Default::default(),
        };
        let at = chrono::Utc::now().timestamp_millis() - 5_000;
        owner.reads.reconcile(&old, &owner.snapshot, at);
        let transfer = owner.take_reads().unwrap();
        let floor = transfer.floor(&peer);
        assert!(Overview::full(old.clone(), None, None, floor.as_ref()).is_err());
        let other = connected_peer("account", "host", "other-grant", &["read"]);
        assert!(Overview::full(old.clone(), None, None, transfer.floor(&other).as_ref()).is_ok());
        old.epoch = "other-store".into();
        assert!(Overview::full(old, None, None, floor.as_ref()).is_ok());
        let Overview::Full(accepted, _) =
            Overview::full(finished(), None, None, floor.as_ref()).unwrap()
        else {
            panic!("expected a full overview");
        };
        let reads = transfer.restore(&peer, &accepted, at + 5_000);
        assert_eq!(
            reads.expiry(&accepted.sessions[0], SessionState::Done),
            Some(at + 30_000)
        );
    }

    #[::core::prelude::v1::test]
    fn reader_delta_rejects_duplicates_and_overflow_but_allows_replacement_at_capacity() {
        let mut snapshot = finished();
        let mut reads = crate::activity::state::ReadTimes::default();
        let row = snapshot.sessions[0].clone();
        let ids = [row.id.clone(), "new".into()];
        assert!(activity::requested_ids(&[row.id.clone(), row.id.clone()]).is_none());
        assert!(!activity::valid_rows(
            activity::requested_ids(&ids).unwrap(),
            &[row.clone(), row.clone()]
        ));
        snapshot.sessions.extend((1..OVERVIEW_LIMIT).map(|index| {
            let mut entry = row.clone();
            entry.id = index.to_string();
            entry
        }));
        let mut added = row.clone();
        added.id = "new".into();
        let insert = activity::requested_ids(&ids[1..]).unwrap();
        assert!(!activity::apply_rows(
            &mut snapshot,
            &mut reads,
            &insert,
            vec![added.clone()],
            12,
            OVERVIEW_LIMIT
        ));
        assert_eq!(snapshot.sequence, 11);
        assert_eq!(snapshot.sessions.len(), OVERVIEW_LIMIT);
        let replace = activity::requested_ids(&ids).unwrap();
        assert!(activity::apply_rows(
            &mut snapshot,
            &mut reads,
            &replace,
            vec![added],
            12,
            OVERVIEW_LIMIT
        ));
        assert_eq!(snapshot.sequence, 12);
        assert_eq!(snapshot.sessions.len(), OVERVIEW_LIMIT);
        assert!(!snapshot.sessions.iter().any(|s| s.id == "same"));
    }

    #[::core::prelude::v1::test]
    fn a_full_overview_may_restart_its_sequence_only_for_a_new_store() {
        let mut next: Snapshot = serde_json::from_value(serde_json::json!({
            "epoch":"store","sequence":10,"providerUpdates":{"checksEnabled":false,"entries":[]},
            "projects":[],"sessions":[]
        }))
        .unwrap();
        let baseline = ("store".to_owned(), 11);
        assert!(Overview::full(next.clone(), None, Some(&baseline), None).is_err());
        next.epoch = "new-store".into();
        assert!(Overview::full(next, None, Some(&baseline), None).is_ok());
    }

    #[::core::prelude::v1::test]
    fn changes_during_a_read_add_up_and_fall_back_to_the_whole_list() {
        let some = |ids: &[&str]| Change::new(Some(ids.iter().map(|id| id.to_string()).collect()));
        // A repeated id would make the host read refuse the whole request.
        assert_eq!(some(&["a"]).and(some(&["b", "a"])), some(&["a", "b"]));
        assert_eq!(some(&["a"]).and(Change::new(None)), Change::All);
        assert_eq!(Change::new(None).and(some(&["a"])), Change::All);
        assert_eq!(some(&[]), Change::All);
        let many: Vec<_> = (0..32).map(|n| n.to_string()).collect();
        let full = Change::new(Some(many));
        assert_ne!(full, Change::All);
        assert_eq!(full.and(some(&["another"])), Change::All);
    }

    #[::core::prelude::v1::test]
    fn files_panel_only_invalidates_for_its_own_session_or_workspace() {
        let snapshot = |rows: &[(&str, &str, &str, u32)]| -> Snapshot {
            serde_json::from_value(serde_json::json!({
                "epoch":"store","sequence":11,"providerUpdates":{"checksEnabled":false,"entries":[]},
                "projects":[],"sessions":rows.iter().map(|(id, workspace, status, started)| serde_json::json!({
                    "id":id,"title":id,"workspace":workspace,"provider":"test","providerInstance":"test",
                    "createdAtMs":0,"lastActivityAtMs":0,"latestTurnStatus":status,
                    "latestTurnStartedAtMs":started,
                    "latestModelSelection":{"provider":"test","model":"test"},"pendingRequests":0
                })).collect::<Vec<_>>()
            }))
            .unwrap()
        };
        let old = snapshot(&[
            ("same", "/work", "completed", 0),
            ("other", "/other", "working", 1),
        ]);
        let next = snapshot(&[
            ("same", "/work", "completed", 0),
            ("other", "/other", "completed", 2),
        ]);
        let overview = Overview::Rows {
            ids: vec!["other".into()],
            rows: vec![next.sessions[1].clone()],
            sequence: 12,
        };
        assert!(!files_panel_refreshed(
            Some(("same", "/work")),
            &overview,
            Some(&old)
        ));
        assert!(files_panel_refreshed(
            Some(("other", "/other")),
            &overview,
            Some(&old)
        ));
        assert!(
            files_panel_refreshed(Some(("another", "/other")), &overview, Some(&old)),
            "the same workspace is in scope"
        );
        assert!(!files_panel_refreshed(
            Some(("another", "/elsewhere")),
            &overview,
            Some(&old)
        ));
        assert!(!files_panel_refreshed(None, &overview, Some(&old)));
        let mut before = old.clone();
        before.sessions.clear();
        assert!(
            files_panel_refreshed(Some(("another", "/other")), &overview, Some(&before)),
            "a Session can start and finish while the reader is paused"
        );
    }

    #[cfg(feature = "driver")]
    #[gpui::test]
    fn a_queued_reload_notifies_immediately_during_a_read(cx: &mut gpui::TestAppContext) {
        use crate::peer::retention::tests::status;
        Remote::with_local_account(|remote| {
            let mut status = status("account", "host", "grant", &["read"]);
            status.client.origin = Some("server".into());
            remote.test_reader_directory(&status.client);
            let peer = status.devices().pop().unwrap().peer.unwrap();
            let draws = std::rc::Rc::new(std::cell::Cell::new(0));
            let counted = draws.clone();
            let view = cx.new(|cx| {
                let mut view = PeerView::new(
                    remote,
                    peer,
                    "Remote".into(),
                    Palette::new(false, false),
                    Retained::default(),
                    Default::default(),
                    cx,
                );
                view.lease = None;
                view
            });
            cx.update(|cx| {
                cx.observe(&view, move |_, _| counted.set(counted.get() + 1))
                    .detach();
            });
            view.update(cx, |view, cx| {
                view.loading = Some(cx.spawn(async |_, _| std::future::pending::<()>().await));
                view.reload(Some(vec!["same".into()]), cx);
                assert_eq!(view.due, Some(Change::Sessions(vec!["same".into()])));
            });
            cx.run_until_parked();
            assert_eq!(draws.get(), 1, "the queued reload still paints its change");
            drop(view);
        });
    }

    #[cfg(feature = "driver")]
    #[gpui::test]
    fn a_background_refresh_neither_blocks_an_approval_nor_loses_its_change(
        cx: &mut gpui::TestAppContext,
    ) {
        use crate::peer::retention::tests::status;
        use serde_json::{from_value, json};
        Remote::with_local_account(|remote| {
            cx.update(|cx| {
                let mut status = status("account", "host", "grant", &["read", "respond"]);
                status.client.origin = Some("server".into());
                remote.test_reader_directory(&status.client);
                let peer = status.devices().pop().unwrap().peer.unwrap();
                let view = cx.new(|cx| {
                    PeerView::new(
                        remote,
                        peer,
                        "Remote".into(),
                        Palette::new(false, false),
                        Retained::default(),
                        Default::default(),
                        cx,
                    )
                });
                view.update(cx, |view, cx| {
                    // Keep all transport work queued until the test drops the tasks.
                    view.lease = None;
                    let text = json!({"preview":"test","complete":true,"byteLength":"4",
                        "textRef":{"id":"field","revision":"1"}});
                    let turn = json!({
                        "id":"turn","sessionId":"same","position":0,"origin":"user","status":"working",
                        "startedAtMs":1,"modelProvider":text,"modelId":text,"runtimeMode":text,
                        "itemCount":1,"requestCount":1,"noticeCount":0,"planCount":0,
                        "hasUnfinishedContent":false,"hasUnfinishedMessageContent":false
                    });
                    let request: bytebite_code_contracts::ApprovalRequest = from_value(json!({
                        "id":"request","turnId":"turn","providerReference":"r","itemId":null,
                        "title":"Run","subject":"ls","isCommand":true,"reason":"","scope":"",
                        "details":"","status":"pending","selectedOption":null,
                        "responseSubmitted":false,"uncertain":false,
                        "options":[{"id":"allow","label":"Allow","detail":"","kind":"allowOnce"}]
                    }))
                    .unwrap();
                    let snapshot = finished();
                    view.session = Some(SessionView {
                        control: from_value(json!({
                            "epoch":"store","sequence":11,"sessionId":"same","runtimePresent":true,
                            "summary":snapshot.sessions[0],"latestTurn":turn,
                            "pendingRequests":[request]
                        }))
                        .unwrap(),
                        activity: "activity".into(),
                        revision: "revision".into(),
                        template: None,
                        editable: None,
                        catalogs: Default::default(),
                    });
                    view.page = Some(
                        from_value(json!({
                            "epoch":"store","sequence":11,"sessionId":"same","entries":[turn],
                            "hasOlder":false,"hasNewer":false
                        }))
                        .unwrap(),
                    );
                    view.snapshot = Some(snapshot);
                    view.selected = Some("same".into());
                    view.request_id = Some("request".into());

                    view.reload(Some(vec!["same".into()]), cx);
                    assert!(view.loading.is_some());
                    view.reload(Some(vec!["other".into()]), cx);
                    assert_eq!(view.due, Some(Change::Sessions(vec!["other".into()])));
                    assert!(!view.can_act(), "only reviewed actions pass a refresh");

                    let approve = Call::Approve {
                        session_id: "same".into(),
                        turn_id: "turn".into(),
                        request_id: "request".into(),
                        option_id: "allow".into(),
                    };
                    view.submit(approve.clone(), Some(request.clone()), "stale", cx);
                    assert!(!view.sending && view.loading.is_some());
                    view.submit(approve, Some(request), "revision", cx);
                    assert!(view.sending, "the refresh must not swallow the click");
                    // The old read cannot replace the view during the action, and
                    // the watch will not report its change a second time.
                    assert!(view.loading.is_none());
                    assert_eq!(view.due, Some(Change::All));
                    view.reload(Some(vec!["later".into()]), cx);
                    assert_eq!(view.due, Some(Change::All));
                });
            });
        });
    }
}
