//! One window owns both engine watches. The event stream can disconnect while
//! the local engine is still running, so stopping must not depend on that stream.
use super::{LocalSettings, id};
use bytebite_code_contracts::Command;
use tokio::sync::watch;

#[derive(Clone, Copy)]
pub enum UsageView {
    Limits,
    Resources,
    Both,
}

#[derive(Clone, Copy, Default, PartialEq, Eq)]
struct Demand {
    limits: bool,
    resources: bool,
}

impl Demand {
    fn for_views(
        visible: bool,
        online: bool,
        popover: Option<UsageView>,
        settings_limits: bool,
    ) -> Self {
        if !visible || !online {
            return Self::default();
        }
        Self {
            limits: settings_limits || matches!(popover, Some(UsageView::Limits | UsageView::Both)),
            resources: matches!(popover, Some(UsageView::Resources | UsageView::Both)),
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

/// The window holds the only sender. Dropping it balances any active watches.
pub struct UsageWatch {
    demand: watch::Sender<Demand>,
}

impl LocalSettings {
    pub fn watch_usage(&self) -> UsageWatch {
        let engine = self.engine.clone();
        UsageWatch::with(move |command| {
            engine.dispatch(command);
        })
    }
}

impl UsageWatch {
    fn with(dispatch: impl Fn(Command) + Clone + Send + 'static) -> Self {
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
        Self { demand }
    }

    pub fn update(
        &self,
        visible: bool,
        online: bool,
        popover: Option<UsageView>,
        settings_limits: bool,
    ) {
        let next = Demand::for_views(visible, online, popover, settings_limits);
        self.demand.send_if_modified(|current| {
            if *current == next {
                return false;
            }
            *current = next;
            true
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[tokio::test]
    async fn overlapping_limit_views_share_one_watch_and_release_it_on_window_drop() {
        let (tx, events) = async_channel::unbounded();
        let state = UsageWatch::with(move |command| {
            tx.try_send(match command {
                Command::WatchUsageLimits { watching: true, .. } => "start",
                Command::WatchUsageLimits {
                    watching: false, ..
                } => "stop",
                Command::OpenUsageLimits { .. } => "open",
                Command::WatchResourceUsage { watching: true, .. } => "resources on",
                Command::WatchResourceUsage {
                    watching: false, ..
                } => "resources off",
                _ => panic!("unexpected usage command"),
            })
            .unwrap();
        });
        let next = || async {
            tokio::time::timeout(Duration::from_secs(2), events.recv())
                .await
                .unwrap()
                .unwrap()
        };
        state.update(true, true, Some(UsageView::Limits), false);
        assert_eq!(next().await, "start");
        assert_eq!(next().await, "open");
        // Hovering the gauge must not close or reopen an existing limits view.
        state.update(true, true, Some(UsageView::Both), false);
        assert_eq!(next().await, "resources on");
        state.update(true, true, Some(UsageView::Limits), true);
        assert_eq!(next().await, "resources off");
        state.update(true, true, None, true);
        state.update(false, true, None, true);
        assert_eq!(next().await, "stop");
        state.update(true, false, None, true);
        state.update(true, true, None, true);
        assert_eq!(next().await, "start");
        assert_eq!(next().await, "open");
        drop(state);
        assert_eq!(next().await, "stop");
    }

    #[tokio::test]
    async fn dismissal_during_watch_start_balances_without_opening_the_provider() {
        let (tx, events) = async_channel::unbounded();
        let (release, resume) = async_channel::bounded(1);
        let watch = UsageWatch::with(move |command| {
            let starting = matches!(command, Command::WatchUsageLimits { watching: true, .. });
            tx.try_send(command).unwrap();
            if starting {
                // Hold the worker between entering WatchUsageLimits and
                // rechecking demand before OpenUsageLimits.
                resume.recv_blocking().unwrap();
            }
        });
        let next = || async {
            tokio::time::timeout(Duration::from_secs(2), events.recv())
                .await
                .unwrap()
                .unwrap()
        };
        watch.update(true, true, Some(UsageView::Limits), false);
        assert!(matches!(
            next().await,
            Command::WatchUsageLimits { watching: true, .. }
        ));
        watch.update(true, true, None, false);
        release.try_send(()).unwrap();
        assert!(matches!(
            next().await,
            Command::WatchUsageLimits {
                watching: false,
                ..
            }
        ));
        drop(watch);
        assert!(
            tokio::time::timeout(Duration::from_secs(2), events.recv())
                .await
                .unwrap()
                .is_err()
        );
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
            let popover = showing.then_some(UsageView::Resources);
            let next = Demand::for_views(visible, online, popover, false);
            active.transition(next, |command| match command {
                Command::WatchResourceUsage { watching, .. } => watches.push(watching),
                _ => panic!("resources must not trigger provider reads"),
            });
            active = next;
        }
        assert_eq!(watches, [true, false, true, false]);
    }
}
