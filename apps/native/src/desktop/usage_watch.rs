//! Presentation owns window visibility and maps visible readouts to one watch.
use super::*;
use bytebite_code_native_client::local_settings::{UsageView, UsageWatch};

pub(super) struct State {
    pub(super) visible: bool,
    pub(super) active: bool,
    watch: UsageWatch,
    resource_tip: Option<EntityId>,
    pub(super) reading_resources: bool,
    pub(super) awaiting_sample: bool,
    pub(super) closest: Option<(String, bool)>,
    settings_limits: bool,
    clock: Option<(i64, Task<()>)>,
    pub(super) updated: usage::UpdatedNotice,
    updated_timer: Option<(Instant, Task<()>)>,
}

// Leaving the window behind another app is no different from hiding it for
// sampling: neither limits nor resource watches should keep reading.
fn shown_with_focus(visible: bool, active: bool) -> bool {
    visible && active
}

impl State {
    pub(super) fn new(watch: UsageWatch, visible: bool) -> Self {
        Self {
            visible,
            active: true,
            watch,
            resource_tip: None,
            reading_resources: false,
            awaiting_sample: false,
            closest: None,
            settings_limits: false,
            clock: None,
            updated: Default::default(),
            updated_timer: None,
        }
    }
}

impl Desktop {
    // GPUI builds the tooltip after its intent delay and owns the only strong
    // reference. A superseded tooltip can outlive its replacement by a frame.
    pub(super) fn resource_tooltip(owner: WeakEntity<Self>, cx: &mut App) -> AnyView {
        let reader = owner.clone();
        let tip = cx.new(|_| {
            gpui_component::tooltip::Tooltip::element(move |_, cx| {
                reader.upgrade().map_or_else(String::new, |desktop| {
                    usage::label(
                        usage::Panel::Resources,
                        desktop.read(cx).model.read(cx),
                        desktop.read(cx).usage_watch.awaiting_sample,
                    )
                })
            })
        });
        let weak = tip.downgrade();
        cx.defer(move |cx| {
            let Some(tip) = weak.upgrade() else { return };
            let _ = owner.update(cx, |this, cx| {
                let id = tip.entity_id();
                this.usage_watch.resource_tip = Some(id);
                cx.observe_release(&tip, move |this, _, cx| {
                    if this.usage_watch.resource_tip == Some(id) {
                        this.usage_watch.resource_tip = None;
                        this.sync_usage_watch(cx);
                    }
                })
                .detach();
                this.sync_usage_watch(cx);
            });
        });
        tip.into()
    }

    pub(super) fn observe_status_requests(&self, reset: bool, cx: &mut Cx) {
        if reset || self.status_requests.read(cx).has_pending() {
            self.status_requests.update(cx, |requests, cx| {
                if requests.observed(self.model.read(cx).snapshot.sequence, reset) {
                    cx.notify();
                }
            });
        }
    }

    pub(super) fn pause_updated_notice(&mut self) {
        self.usage_watch.updated.pause(Instant::now());
        self.usage_watch.updated_timer = None;
    }

    fn update_visible(&self, window: &Window, cx: &App) -> bool {
        self.submissions.read(cx).online
            && !self.closing()
            && !self.state(cx).onboarding()
            && !self.pages.read(cx).is_expanded()
            && self.state(cx).popover != Some(Popover::Updates)
            && window.is_visible()
            && window.is_window_active()
    }

    pub(super) fn sync_updated_notice(&mut self, window: &Window, cx: &mut Cx) {
        let visible = self.update_visible(window, cx);
        let now = Instant::now();
        let state = &mut self.usage_watch;
        let deadline = state
            .updated
            .observe(&self.model.read(cx).snapshot, visible, now);
        if state.updated_timer.as_ref().map(|(at, _)| *at) == deadline {
            return;
        }
        state.updated_timer = deadline.map(|at| {
            let task = cx.spawn_in(window, async move |desktop, cx| {
                let left = at.saturating_duration_since(Instant::now());
                cx.background_executor().timer(left).await;
                let _ = desktop.update_in(cx, |this, window, cx| {
                    // A new result, focus loss or menu opening can race the timer.
                    // Re-read the current projection before dismissing anything.
                    this.usage_watch.updated_timer = None;
                    let now = Instant::now();
                    let visible = this.update_visible(window, cx);
                    let snapshot = &this.model.read(cx).snapshot;
                    let notice = &mut this.usage_watch.updated;
                    notice.observe(snapshot, visible, now);
                    for id in notice.take_due(now) {
                        let queued = this.status_requests.update(cx, |requests, cx| {
                            let snapshot = &this.model.read(cx).snapshot;
                            let queued = requests.dismiss_success(
                                &snapshot.epoch,
                                &snapshot.provider_updates,
                                &id,
                            );
                            if queued {
                                cx.notify();
                            }
                            queued
                        });
                        if !queued {
                            notice.retry();
                        }
                    }
                    this.sync_updated_notice(window, cx);
                });
            });
            (at, task)
        });
    }

    pub(super) fn sync_usage_watch(&mut self, cx: &mut Cx) {
        let shown = shown_with_focus(self.usage_watch.visible, self.usage_watch.active);
        if !shown
            || !self.submissions.read(cx).online
            || self.closing()
            || self.state(cx).popover == Some(Popover::Updates)
        {
            self.pause_updated_notice();
        }
        let resources = self.state(cx).popover == Some(Popover::Resources)
            || self.usage_watch.resource_tip.is_some();
        let view = match (self.state(cx).popover == Some(Popover::Usage), resources) {
            (true, true) => Some(UsageView::Both),
            (true, false) => Some(UsageView::Limits),
            (false, true) => Some(UsageView::Resources),
            (false, false) => None,
        };
        let online = self.submissions.read(cx).online && !self.closing();
        let reading = shown && online && resources;
        if reading && !self.usage_watch.reading_resources {
            // Do not present the last closed generation as a current sample.
            self.usage_watch.awaiting_sample = true;
        }
        self.usage_watch.reading_resources = reading;
        self.usage_watch.watch.update(
            shown,
            online,
            view,
            self.state(cx).settings && self.preferences.read(cx).showing_limits(),
        );
        self.sync_usage_clock(false, cx);
    }

    // A display deadline never opens a provider or changes the watch.
    fn sync_usage_clock(&mut self, tick: bool, cx: &mut Cx) {
        if !shown_with_focus(self.usage_watch.visible, self.usage_watch.active)
            || self.closing()
            || self.state(cx).onboarding()
        {
            self.usage_watch.clock = None;
            self.usage_watch.settings_limits = false;
            return;
        }
        let settings = self.state(cx).settings && self.preferences.read(cx).showing_limits();
        let entered = settings && !self.usage_watch.settings_limits;
        self.usage_watch.settings_limits = settings;
        let popup = self.state(cx).popover == Some(Popover::Usage);
        let cards = settings || popup;
        if !cards && self.model.read(cx).snapshot.usage_limits.is_empty() {
            if self.usage_watch.closest.take().is_some() {
                cx.notify();
            }
            self.usage_watch.clock = None;
            return;
        }
        let now = chrono::Utc::now().timestamp_millis();
        let limits = usage::UsageView::at(self.model.read(cx), now);
        let deadline = limits.deadline(now, cards);
        let closest = limits.closest();
        // Snapshot changes already refresh Settings. Only reproject on entry
        // and time changes, since Preferences notifications also reach us.
        let previous = self.usage_watch.clock.as_ref().map(|(at, _)| *at);
        let due = tick || previous.is_some_and(|at| at <= now);
        if closest != self.usage_watch.closest || (due && popup) {
            self.usage_watch.closest = closest;
            cx.notify();
        }
        if settings && (due || entered) {
            self.preferences
                .update(cx, |prefs, cx| prefs.display_limits(limits, cx));
        }
        if previous == deadline {
            return;
        }
        self.usage_watch.clock = deadline.map(|at| {
            let task = cx.spawn(async move |desktop, cx| {
                let delay = at
                    .saturating_sub(chrono::Utc::now().timestamp_millis())
                    .max(1);
                cx.background_executor()
                    .timer(Duration::from_millis(delay as u64))
                    .await;
                let _ = desktop.update(cx, |this, cx| {
                    this.usage_watch.clock = None;
                    this.sync_usage_clock(true, cx);
                });
            });
            (at, task)
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[::core::prelude::v1::test]
    fn leaving_a_visible_window_stops_watch_and_clock_sampling() {
        assert!(shown_with_focus(true, true));
        assert!(!shown_with_focus(true, false));
        assert!(!shown_with_focus(false, true));
        assert!(!shown_with_focus(false, false));
    }
}
