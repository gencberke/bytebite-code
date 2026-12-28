use super::*;
use bytebite_code_contracts::SessionSummary;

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
        ids: Option<Vec<String>>,
        protected: Option<(String, Vec<String>)>,
    ) -> Result<Self, String> {
        if let (Some((epoch, sequence)), Some(ids)) = (baseline, ids)
            && !ids.is_empty()
            && ids.len() <= 32
            && let Reply::SessionRows {
                epoch: current,
                sequence: next,
                sessions,
            } = remote
                .agent(
                    peer,
                    Call::SessionRows {
                        session_ids: ids.clone(),
                    },
                )
                .await?
            && current == epoch
            && next >= sequence
            && sessions
                .iter()
                .all(|row| ids.contains(&row.id) && row.archive.is_none())
        {
            return Ok(Self::Rows {
                ids,
                rows: sessions,
                sequence: next,
            });
        }
        let (snapshot, verified) = remote.reader_snapshot(peer, protected).await?;
        Ok(Self::Full(Box::new(snapshot), verified))
    }

    fn apply(self, snapshot: &mut Option<Snapshot>) -> Option<Vec<String>> {
        match self {
            Self::Full(next, verified) => {
                *snapshot = Some(*next);
                verified
            }
            Self::Rows {
                ids,
                rows,
                sequence,
            } => {
                if let Some(snapshot) = snapshot {
                    snapshot.sessions.retain(|s| !ids.contains(&s.id));
                    snapshot.sessions.extend(rows);
                    snapshot.sequence = sequence;
                    snapshot.sessions.sort_by(|a, b| {
                        b.last_activity_at_ms
                            .total_cmp(&a.last_activity_at_ms)
                            .then(a.id.cmp(&b.id))
                    });
                }
                Some(ids)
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
        self.offline(cx);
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

    fn offline(&mut self, cx: &mut Context<Self>) {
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
        self.clear_reader(cx);
        self.import = confirmed;
        self.starting = starting;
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
                        this.selected = None;
                        this.archived = false;
                        this.notice = Some(
                            if change == crate::remote::AccessChange::Features && !this.retained.is_empty() {
                                "Available tools changed. Unsaved work is kept in this window. Reconnect when the original permissions return.".into()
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
        let latest = self.reading.is_none()
            && self.items.is_none()
            && self.chunk.is_none()
            && !self.page.as_ref().is_some_and(|p| p.has_newer);
        self.loading = Some(cx.spawn(async move |this, cx| {
            let read = async move {
                if verifying_import {
                    remote.cursor(&peer).await?;
                }
                let prior = baseline.as_ref().map(|(epoch, _)| epoch.clone());
                let overview = Overview::fetch(&remote, &peer, baseline, ids, protected).await?;
                let epoch = match &overview {
                    Overview::Full(s, _) => s.epoch.as_str(),
                    Overview::Rows { .. } => prior.as_deref().unwrap_or_default(),
                };
                let mut detail = None;
                let mut unavailable = false;
                if let Some(id) = &selected
                    && reconnect_epoch.as_deref().is_none_or(|e| e == epoch)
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
                    && this.snapshot.as_ref().map(|s| &s.epoch)
                        .or(this.reconnect_epoch.as_ref()).is_some_and(|epoch| *epoch != next.epoch)
                    && this.has_volatile_work(cx)
                {
                    this.offline(cx);
                    this.notice = Some("The remote session store changed. Unsaved work is kept in this window. Return to This computer to choose a session.".into());
                    return;
                }
                let old_epoch = this
                    .snapshot
                    .as_ref()
                    .map(|s| s.epoch.clone())
                    .or_else(|| this.reconnect_epoch.take());
                let refreshed_ids = overview.apply(&mut this.snapshot);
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
                    && let Some((view, page)) = detail
                {
                    if view.control.epoch != snapshot.epoch
                        || page.as_ref().is_some_and(|p| p.epoch != snapshot.epoch)
                    {
                        this.disconnect(cx);
                        return;
                    }
                    this.session = Some(view);
                    this.reconcile_questions();
                    this.restore_edit();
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
