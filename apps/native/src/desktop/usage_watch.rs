//! One window owns both engine watches. The event stream can disconnect while
//! the local engine is still running, so stopping must not depend on that stream.
use super::*;
use bytebite_code_engine::Engine;
use tokio::sync::watch;

#[derive(Clone, Copy, Default, PartialEq, Eq)]
struct Demand {
    limits: bool,
    resources: bool,
}

impl Demand {
    fn for_views(
        visible: bool,
        online: bool,
        popover: Option<&Popover>,
        settings_limits: bool,
    ) -> Self {
        if !visible || !online {
            return Self::default();
        }
        Self {
            limits: settings_limits || matches!(popover, Some(Popover::Usage)),
            resources: matches!(popover, Some(Popover::Resources)),
        }
    }

    fn transition(self, next: Self, mut send: impl FnMut(Command)) {
        if self.resources != next.resources {
            send(Command::WatchResourceUsage {
                command_id: id(),
                watching: next.resources,
            });
        }
        if self.limits != next.limits {
            send(Command::WatchUsageLimits {
                command_id: id(),
                watching: next.limits,
            });
            if next.limits {
                send(Command::OpenUsageLimits { command_id: id() });
            }
        }
    }
}

pub(super) struct State {
    pub(super) visible: bool,
    demand: watch::Sender<Demand>,
}

impl State {
    pub(super) fn new(engine: Engine, visible: bool) -> Self {
        Self::with(visible, move |command| {
            engine.dispatch(command);
        })
    }

    fn with(visible: bool, dispatch: impl Fn(Command) + Clone + Send + 'static) -> Self {
        let (demand, mut changes) = watch::channel(Demand::default());
        // Serialize these idempotent local commands separately from the bounded
        // user command queue. A full queue must not lose an unsubscribe. Read the
        // latest demand after entering the blocking pool, not at enqueue time.
        tokio::spawn(async move {
            let mut active = Demand::default();
            loop {
                let closed = changes.changed().await.is_err();
                let send = dispatch.clone();
                let latest = changes.clone();
                let Ok(next) = tokio::task::spawn_blocking(move || {
                    let mut next = if closed || latest.has_changed().is_err() {
                        Demand::default()
                    } else {
                        *latest.borrow()
                    };
                    active.transition(next, |command| {
                        // Do not initiate a provider read for a view dismissed
                        // while the engine was handling the watch change.
                        if matches!(command, Command::OpenUsageLimits { .. })
                            && (latest.has_changed().is_err() || !latest.borrow().limits)
                        {
                            // Balance the start so a rapid reopen also gets
                            // its initial read, even if changes coalesce.
                            send(Command::WatchUsageLimits {
                                command_id: id(),
                                watching: false,
                            });
                            next.limits = false;
                            return;
                        }
                        send(command);
                    });
                    next
                })
                .await
                else {
                    break;
                };
                if closed {
                    break;
                }
                active = next;
            }
        });
        Self { visible, demand }
    }

    fn update(&self, online: bool, popover: Option<&Popover>, settings_limits: bool) {
        let next = Demand::for_views(self.visible, online, popover, settings_limits);
        self.demand.send_if_modified(|current| {
            if *current == next {
                return false;
            }
            *current = next;
            true
        });
    }
}

impl Desktop {
    pub(super) fn sync_usage_watch(&self, cx: &Cx) {
        self.usage_watch.update(
            self.online && !self.closing(),
            self.popover.as_ref(),
            self.settings && self.preferences.read(cx).showing_limits(),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn overlapping_limit_views_share_one_watch_and_release_it_on_window_drop() {
        let (tx, events) = async_channel::unbounded();
        let mut state = State::with(true, move |command| {
            tx.try_send(match command {
                Command::WatchUsageLimits { watching: true, .. } => "start",
                Command::WatchUsageLimits {
                    watching: false, ..
                } => "stop",
                Command::OpenUsageLimits { .. } => "open",
                _ => panic!("unexpected resource command"),
            })
            .unwrap();
        });
        let next = || async {
            tokio::time::timeout(Duration::from_secs(2), events.recv())
                .await
                .unwrap()
                .unwrap()
        };
        state.update(true, Some(&Popover::Usage), false);
        assert_eq!(next().await, "start");
        assert_eq!(next().await, "open");
        state.update(true, Some(&Popover::Usage), true);
        state.update(true, None, true);
        state.visible = false;
        state.update(true, None, true);
        assert_eq!(next().await, "stop");
        state.visible = true;
        state.update(false, None, true);
        state.update(true, None, true);
        assert_eq!(next().await, "start");
        assert_eq!(next().await, "open");
        drop(state);
        assert_eq!(next().await, "stop");
    }

    #[::core::prelude::v1::test]
    fn hiding_then_disconnect_and_dismissal_leave_no_sampler_on_reconnect() {
        let mut active = Demand::default();
        let mut watches = Vec::new();
        for (visible, online, showing) in [
            (true, true, true),
            (false, true, true),
            (true, true, true),
            (true, false, true),
            (true, false, false),
            (true, true, false),
        ] {
            let popover = showing.then_some(Popover::Resources);
            let next = Demand::for_views(visible, online, popover.as_ref(), false);
            active.transition(next, |command| match command {
                Command::WatchResourceUsage { watching, .. } => watches.push(watching),
                _ => panic!("resources must not trigger provider reads"),
            });
            active = next;
        }
        assert_eq!(watches, [true, false, true, false]);
    }
}
