use super::*;
use bytebite_code_contracts::SessionSummary;

// The reader pages at most 256 batches of 32 sessions (remote/reader.rs).
const OVERVIEW_LIMIT: usize = 256 * 32;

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
        self.reload_due = false;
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

    pub(super) fn reload(&mut self, ids: Option<Vec<String>>, cx: &mut Context<Self>) {
        if self.disconnected {
            return;
        }
        // Coalesce concurrent change hints into one full reconciliation.
        if self.loading.is_some() || self.sending {
            self.reload_due = true;
            cx.notify();
            return;
        }
        self.reload_due = false;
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
                let refreshed = this.files.as_ref().is_some_and(|_| {
                    let rows = match &overview {
                        Overview::Full(next, _) => &next.sessions,
                        Overview::Rows { rows, .. } => rows,
                    };
                    rows.iter().any(|row| {
                        !row.latest_turn_status.is_active()
                            && this
                                .snapshot
                                .as_ref()
                                .and_then(|s| s.sessions.iter().find(|s| s.id == row.id))
                                .is_some_and(|old| {
                                    old.latest_turn_status != row.latest_turn_status
                                        || old.latest_turn_started_at_ms
                                            != row.latest_turn_started_at_ms
                                })
                    })
                });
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
                if this.reload_due {
                    this.reload(None, cx);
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
}
