//! The two dispatch lanes and the event stream arrive independently. Track
//! the furthest acknowledged change without keeping commands or replaying work.
use super::*;

#[derive(Default)]
pub(super) struct Recovery {
    acknowledged: u32,
    connecting: bool,
}

impl Recovery {
    pub(super) fn acknowledge(&mut self, through: u32) {
        self.acknowledged = self.acknowledged.max(through);
    }

    pub(super) fn connecting(&self) -> bool {
        self.connecting
    }

    fn missing(&self, sequence: u32) -> bool {
        self.acknowledged > sequence
    }

    fn begin(&mut self) -> bool {
        if self.connecting {
            return false;
        }
        self.connecting = true;
        // One attempt covers all receipts observed before subscribe. A
        // later receipt can race the new snapshot and belongs to its stream.
        self.acknowledged = 0;
        true
    }
}

impl Desktop {
    pub(super) fn listen(events: Receiver<Delivery>, window: &Window, cx: &mut Cx) -> Task<()> {
        cx.spawn_in(window, async move |this, cx| {
            let mut previous_snapshot = false;
            while let Ok(delivery) = events.recv().await {
                let offline = matches!(&delivery, Delivery::Offline(_));
                let snapshot = matches!(&delivery, Delivery::Reconnected(_));
                if this
                    .update_in(cx, |this, window, cx| match delivery {
                        Delivery::Reconnected(model) => {
                            let unchanged = previous_snapshot
                                && this.model.snapshot.epoch == model.snapshot.epoch
                                && this.model.snapshot.sequence == model.snapshot.sequence;
                            this.replace_snapshot(*model, !unchanged, window, cx)
                        }
                        Delivery::Events(events) => this.apply(events, window, cx),
                        Delivery::Offline(error) => {
                            this.online = false;
                            let error = this.disconnect_import(error);
                            this.sync_usage_watch(cx);
                            this.retain_inherited();
                            this.inspector.update(cx, |view, cx| view.hide(cx));
                            this.sync_other_panel(true, window, cx);
                            this.notifications.disconnected();
                            this.notice = Some(error);
                            if this.recovery.missing(this.model.snapshot.sequence) {
                                this.reconnect(window, cx);
                            }
                            cx.notify();
                        }
                    })
                    .is_err()
                    || offline
                {
                    break;
                }
                previous_snapshot = snapshot;
            }
        })
    }

    pub(super) fn reconnect(&mut self, window: &mut Window, cx: &mut Cx) {
        if self.online || self.closing() || !self.recovery.begin() {
            return;
        }
        cx.notify();
        let engine = self.host.engine.clone();
        let task = tokio::task::spawn_blocking(move || Connection::start(engine));
        cx.spawn_in(window, async move |this, cx| {
            let result = task.await;
            let _ = this.update_in(cx, |this, window, cx| {
                this.recovery.connecting = false;
                if this.closing() {
                    return;
                }
                match result {
                    Ok(Ok((connection, model, events))) => {
                        this._connection = connection;
                        this._receive = Self::listen(events, window, cx);
                        this.replace_snapshot(model, true, window, cx);
                        this.flush_selection(cx);
                    }
                    _ => {
                        this.notice = Some(
                            "Could not reconnect. Check the session before retrying an action."
                                .into(),
                        )
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn replace_snapshot(
        &mut self,
        model: Model,
        reload_history: bool,
        window: &mut Window,
        cx: &mut Cx,
    ) {
        // A subscription gap does not cancel an interrupt in the local
        // engine. Hold duplicate clicks until its normal deadline or rejection.
        if self.model.snapshot.epoch != model.snapshot.epoch {
            self.stops.clear();
            self.recovery.acknowledged = 0;
        }
        self.responses.reconnect(&model.snapshot.epoch);

        self.notifications.connected(&model);
        if self.model.snapshot.epoch == model.snapshot.epoch
            && let Some(next) = &model.snapshot.draft
        {
            self.reconcile_branch(next);
        }
        self.model = model;
        self.awake.sync(&self.model.settings, &self.model.snapshot);
        self.connect_panels(cx);
        self.notice = None;
        self.online = true;
        self.sync_configuration(cx);
        self.pages.clear();
        self.rebuild_sidebar();
        // A second identical snapshot can carry fresher settings, but a
        // second transcript read would supersede a perfectly usable one.
        if reload_history {
            for key in self.tabs.keys().copied().collect::<Vec<_>>() {
                if let Some(tab) = self.tabs.get_mut(&key)
                    && tab.session.is_some()
                {
                    if tab.archive.is_some()
                        && tab
                            .session
                            .as_deref()
                            .and_then(|id| self.model.session(id))
                            .is_some_and(|s| s.archive.is_none())
                    {
                        tab.archive = None;
                    }
                    tab.archive_restore = None;
                    tab.retain_stop(
                        tab.session.as_deref().and_then(|id| self.model.session(id)),
                        &self.model.snapshot.epoch,
                        self.model.snapshot.sequence,
                    );
                    tab.list.reset(0);
                    self.load(key, None, window, cx);
                }
            }
        }
        self.sync_branches(window, cx);
        self.sync_surface(window, cx);
        self.sync_import(window, cx);
    }
}

#[cfg(test)]
mod tests {
    use super::Recovery;

    #[test]
    fn two_lanes_and_a_manual_retry_share_one_subscription() {
        let mut recovery = Recovery::default();
        recovery.acknowledge(107);
        recovery.acknowledge(103);
        assert!(recovery.missing(104));
        assert!(recovery.begin());
        recovery.acknowledge(112);
        assert!(!recovery.begin());
        recovery.connecting = false;
        assert!(recovery.missing(110));
        assert!(!recovery.missing(112));
        assert!(recovery.begin());
        recovery.connecting = false;
        assert!(!recovery.missing(110), "same receipt retried twice");
    }
}
