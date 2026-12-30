//! Presentation owns window visibility and maps the two relevant surfaces.
use super::*;
use bytebite_code_native_client::local_settings::{UsageView, UsageWatch};

pub(super) struct State {
    pub(super) visible: bool,
    watch: UsageWatch,
    pub(super) closest: Option<(String, bool)>,
    settings_limits: bool,
    clock: Option<(i64, Task<()>)>,
}

impl State {
    pub(super) fn new(watch: UsageWatch, visible: bool) -> Self {
        Self {
            visible,
            watch,
            closest: None,
            settings_limits: false,
            clock: None,
        }
    }
}

impl Desktop {
    pub(super) fn sync_usage_watch(&mut self, cx: &mut Cx) {
        let view = match self.popover.as_ref() {
            Some(Popover::Usage) => Some(UsageView::Limits),
            Some(Popover::Resources) => Some(UsageView::Resources),
            _ => None,
        };
        self.usage_watch.watch.update(
            self.usage_watch.visible,
            self.online && !self.closing(),
            view,
            self.settings && self.preferences.read(cx).showing_limits(),
        );
        self.sync_usage_clock(false, cx);
    }

    // A display deadline never opens a provider or changes the watch.
    fn sync_usage_clock(&mut self, tick: bool, cx: &mut Cx) {
        if !self.usage_watch.visible || self.closing() || self.onboarding() {
            self.usage_watch.clock = None;
            self.usage_watch.settings_limits = false;
            return;
        }
        let settings = self.settings && self.preferences.read(cx).showing_limits();
        let entered = settings && !self.usage_watch.settings_limits;
        self.usage_watch.settings_limits = settings;
        let popup = self.popover == Some(Popover::Usage);
        let cards = settings || popup;
        if !cards && self.model.snapshot.usage_limits.is_empty() {
            if self.usage_watch.closest.take().is_some() {
                cx.notify();
            }
            self.usage_watch.clock = None;
            return;
        }
        let now = chrono::Utc::now().timestamp_millis();
        let limits = usage::UsageView::at(&self.model, now);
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
