//! The local event stream owns two immediate recoveries. A longer outage
//! belongs to the window, which can pause for Quit and resume on cancellation.
//! No recovery path resubmits a provider command.
use super::*;

#[derive(Default)]
pub(super) struct Recovery {
    wait: Option<Task<()>>,
    connecting: bool,
    backoff: Backoff,
}

#[derive(Default)]
struct Backoff {
    attempts: u8,
    subscribed: Option<Instant>,
}

impl Backoff {
    fn delay(&self) -> Duration {
        Duration::from_secs((2u64 << self.attempts.min(4)).min(30))
    }

    fn gap(&mut self, now: Instant) {
        if self
            .subscribed
            .take()
            .is_some_and(|start| now.duration_since(start) >= crate::connection::STABLE_CONNECTION)
        {
            self.attempts = 0;
        }
    }
}

impl Recovery {
    pub(super) fn connecting(&self) -> bool {
        self.connecting
    }

    pub(super) fn cancel_wait(&mut self) {
        self.wait = None;
    }

    fn begin(&mut self) -> bool {
        if self.connecting {
            return false;
        }
        self.cancel_wait();
        self.connecting = true;
        self.backoff.attempts = self.backoff.attempts.saturating_add(1);
        true
    }
}

impl Desktop {
    pub(super) fn schedule_reconnect(&mut self, window: &Window, cx: &mut Cx) {
        if self.submissions.read(cx).online
            || self.closing()
            || self.recovery.connecting()
            || self.recovery.wait.is_some()
        {
            return;
        }
        let after = self.recovery.backoff.delay();
        self.recovery.wait = Some(cx.spawn_in(window, async move |this, cx| {
            cx.background_executor().timer(after).await;
            let _ = this.update_in(cx, |this, window, cx| this.reconnect(window, cx));
        }));
    }

    pub(super) fn listen(events: Receiver<Delivery>, window: &Window, cx: &mut Cx) -> Task<()> {
        cx.spawn_in(window, async move |this, cx| {
            while let Ok(delivery) = events.recv().await {
                let offline = matches!(&delivery, Delivery::Offline);
                if this
                    .update_in(cx, |this, window, cx| match delivery {
                        Delivery::Reconnected(model) => {
                            this.recovery.backoff.gap(Instant::now());
                            this.replace_snapshot(*model, window, cx)
                        }
                        Delivery::Events(events) => this.apply(events, window, cx),
                        Delivery::Offline => {
                            this.submissions.update(cx, |sub, _| sub.online = false);
                            this.sidebar
                                .update(cx, |s, _| s.sidebar_state.undo.disconnect());
                            this.responses
                                .update(cx, |responses, _| responses.cancel_question_advances());
                            let mut interrupted = false;
                            for view in this.tabs.values() {
                                let mut tab = view.as_mut(cx);
                                interrupted |= tab.cancel_message_copies();
                            }
                            interrupted |= crate::clipboard::cancel_pending(cx);
                            if interrupted {
                                conversation::copy_cancelled(&this.notices, cx);
                            }
                            this.recovery.backoff.gap(Instant::now());
                            this.disconnect_import(cx);
                            this.sync_usage_watch(cx);
                            this.retain_inherited(cx);
                            this.inspector.update(cx, |view, cx| view.hide(cx));
                            this.sync_other_panel(true, window, cx);
                            this.notifications.disconnected();
                            this.schedule_reconnect(window, cx);
                            cx.notify();
                        }
                    })
                    .is_err()
                    || offline
                {
                    break;
                }
            }
        })
    }

    pub(super) fn reconnect(&mut self, window: &mut Window, cx: &mut Cx) {
        if self.submissions.read(cx).online || self.closing() || !self.recovery.begin() {
            return;
        }
        cx.notify();
        let host = self.host.clone();
        let task = tokio::task::spawn_blocking(move || host.connect());
        cx.spawn_in(window, async move |this, cx| {
            let result = task.await;
            let _ = this.update_in(cx, |this, window, cx| {
                this.recovery.connecting = false;
                if this.submissions.read(cx).online || this.closing() {
                    return;
                }
                match result {
                    Ok(Ok((connection, model, events))) => {
                        this._connection = connection;
                        this._receive = Self::listen(events, window, cx);
                        this.replace_snapshot(model, window, cx);
                        this.flush_selection(cx);
                    }
                    _ => this.schedule_reconnect(window, cx),
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn reconcile_removals(&mut self, next: &Model, window: &mut Window, cx: &mut Cx) {
        // The old model still owns Side chat links. Close the focused tab
        // last so its replacement is a survivor, even after a bulk removal.
        let mut removed = self.composers.removals_through(next);
        if let Some(id) = self
            .tab(self.state(cx).active, cx)
            .and_then(|t| t.session.as_ref())
            && let Some(i) = removed.iter().position(|item| item == id)
        {
            let focused = removed.swap_remove(i);
            removed.push(focused);
        }
        for id in removed {
            self.remove_if_confirmed(&id, window, cx);
        }
    }

    fn replace_snapshot(&mut self, mut model: Model, window: &mut Window, cx: &mut Cx) {
        // A subscription gap does not cancel an interrupt in the local
        // engine. Hold duplicate clicks until its normal deadline or rejection.
        if self.model.read(cx).snapshot.epoch != model.snapshot.epoch {
            self.cancel_pending_copies(cx);
            self.submissions.update(cx, |s, _| s.stops.clear());
            self.submissions
                .update(cx, |sub, _| sub.task_stops = Default::default());
            self.close_search(window, cx);
        }
        self.recovery.backoff.subscribed = Some(Instant::now());
        self.responses.update(cx, |responses, _| {
            responses.reconnect(&model.snapshot.epoch)
        });

        self.notifications.connected(&model);
        if self.model.read(cx).snapshot.epoch == model.snapshot.epoch
            && let Some(next) = &model.snapshot.draft
        {
            self.reconcile_branch(next, cx);
        }
        let was_offline = !self.submissions.read(cx).online;
        let settings_changed = self.model.read(cx).settings.sequence != model.settings.sequence;
        model.reads = self
            .model
            .update(cx, |old, _| std::mem::take(&mut old.reads));
        model.reads.reconcile(
            &self.model.read(cx).snapshot,
            &model.snapshot,
            chrono::Utc::now().timestamp_millis(),
        );
        // Removal can save a panel layout. Merge against the latest settings
        // before retiring any old tabs, including those in a split pane.
        self.panel_store.connect(&model);
        self.reconcile_removals(&model, window, cx);
        // A new Session can still be waiting for its first listing. Only
        // retire ordinary tabs and selections that were previously listed.
        let gone =
            |id: &str| self.model.read(cx).session(id).is_some() && model.session(id).is_none();
        let active = self
            .tab(self.state(cx).focused_tab(), cx)
            .and_then(Conversation::ordinary_session);
        self.navigation.cancel_unavailable(active, gone);
        let missing: HashSet<_> = self
            .tabs
            .iter()
            .map(|(key, view)| (key, view.read(cx)))
            .filter_map(|(&key, tab)| {
                tab.ordinary_session()
                    .is_some_and(|id| gone(id) && self.composers.confirmed_archived(id))
                    .then_some(key)
            })
            .collect();
        let reload_history = !missing.is_empty()
            || self.model.read(cx).snapshot.epoch != model.snapshot.epoch
            || self.model.read(cx).snapshot.sequence != model.snapshot.sequence;
        // An unchanged subscription cannot hide a different archive occurrence.
        if reload_history {
            self.sidebar
                .update(cx, |rail, cx| rail.release_undo_focus(window, cx));
            self.sidebar
                .update(cx, |s, _| s.sidebar_state.undo = Default::default());
        }
        let new_epoch = self.model.read(cx).snapshot.epoch != model.snapshot.epoch;
        self.model.update(cx, |current, _| *current = model);
        self.observe_app_channel(window, cx);
        if new_epoch {
            self.pause_updated_notice();
            self.usage_watch.updated = Default::default();
        }
        self.observe_status_requests(new_epoch, cx);
        self.submissions.update(cx, |sub, cx| {
            sub.task_stops
                .observed(self.model.read(cx).snapshot.sequence)
        });
        let sidebar_changed = self
            .sidebar
            .update(cx, |rail, cx| rail.observe_sidebar_choices(new_epoch, cx));
        self.sidebar
            .update(cx, |rail, cx| rail.refresh_activity_checkouts(cx));
        self.awake
            .sync(&self.model.read(cx).settings, &self.model.read(cx).snapshot);
        self.reconcile_panels(!new_epoch, cx);
        self.submissions.update(cx, |sub, _| sub.online = true);
        self.forget_queue_resumes(cx);
        self.reconcile_queue_edits(window, cx);
        self.sync_configuration(cx);
        // A fresh subscription can carry later settings even when the
        // transcript revision is unchanged. Preserve the pending read,
        // scroll anchor and live page in that case.
        if reload_history || settings_changed || sidebar_changed {
            self.rebuild_sidebar(cx);
        }
        if reload_history {
            self.pages.update(cx, |pages, _| pages.clear());
            if let Some(details) = &self.details {
                details.update(cx, |view, cx| view.invalidate_tasks(cx));
            }
            for reader in
                std::iter::once(&self.inspector).chain(self.other_panel.as_ref().map(|p| &p.view))
            {
                reader.update(cx, |view, _| view.invalidate_task_page());
            }
            // A gap may have hidden a restore and an archive with no net
            // change in the active session count.
            self.archive.update(cx, |archive, cx| archive.refresh(cx));
            // Close the active tab last so its fallback is a surviving neighbor.
            let active = self.state(cx).active;
            for key in missing
                .iter()
                .copied()
                .filter(|&k| k != active)
                .chain(missing.get(&active).copied())
            {
                if let Some(mut tab) = self.tabs.get(&key).map(|view| view.as_mut(cx)) {
                    tab.cancel_loading();
                    tab.loading.behind = false;
                }
                self.retire_tab(key, window, cx);
            }
            for key in self.tabs.keys().copied().collect::<Vec<_>>() {
                if let Some(tab) = self.tab(key, cx)
                    && tab.session.is_some()
                    && !missing.contains(&key)
                {
                    self.tabs[&key].update(cx, |tab, cx| {
                        if tab.archive.is_some()
                            && tab
                                .session
                                .as_deref()
                                .and_then(|id| self.model.read(cx).session(id))
                                .is_some_and(|s| s.archive.is_none())
                        {
                            tab.set_archive(None, &self.submissions, cx);
                        }
                        tab.archive_restore = None;
                        tab.retain_stop(
                            tab.session
                                .as_deref()
                                .and_then(|id| self.model.read(cx).session(id)),
                            &self.model.read(cx).snapshot.epoch,
                            self.model.read(cx).snapshot.sequence,
                        );
                        if let Some(history) = tab.history.as_mut() {
                            // Never offer Stop from an old roster during recovery,
                            // including if the replacement transcript fails.
                            history.tasks.accept(None);
                        }
                        tab.list.reset(0);
                    });

                    self.tabs[&key].update(cx, |tab, cx| tab.load(window, cx));
                }
            }
        } else if was_offline {
            for view in self.tabs.values() {
                view.update(cx, |tab, cx| tab.resume_incomplete_history(window, cx));
            }
        }
        self.sync_branches(window, cx);
        self.sync_surface(window, cx);
        if reload_history {
            // A panel reopened by sync_surface already started a fresh read.
            for reader in
                std::iter::once(&self.inspector).chain(self.other_panel.as_ref().map(|p| &p.view))
            {
                reader.update(cx, |view, cx| view.resume_task_page(window, cx));
            }
            // A subscription gap can conceal the final workspace update.
            self.refresh_workspace_views(|_| true, window, cx);
        }
        self.sync_import(window, cx);
    }
}

#[cfg(test)]
mod tests {
    use super::{Duration, Instant, Recovery};

    #[test]
    fn only_a_stable_subscription_restores_the_fast_retry() {
        let mut retry = Recovery::default();
        let now = Instant::now();
        for seconds in [2, 4, 8, 16, 30, 30] {
            assert_eq!(retry.backoff.delay(), Duration::from_secs(seconds));
            assert!(retry.begin());
            assert!(!retry.begin(), "manual and timed retries raced");
            retry.connecting = false;
            if seconds == 4 {
                // One successful subscription followed by another gap.
                retry.backoff.subscribed = Some(now);
                retry.backoff.gap(now + Duration::from_secs(1));
            }
        }
        retry.backoff.subscribed = Some(now);
        retry.backoff.gap(now + Duration::from_secs(31));
        assert_eq!(retry.backoff.delay(), Duration::from_secs(2));
    }
}
