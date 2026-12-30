//! Presentation owns window visibility and maps visible readouts to one watch.
use super::*;
use bytebite_code_native_client::local_settings::{UsageView, UsageWatch};

pub(super) struct State {
    pub(super) visible: bool,
    watch: UsageWatch,
    resource_tip: Option<EntityId>,
    pub(super) reading_resources: bool,
    pub(super) closest: Option<(String, bool)>,
    settings_limits: bool,
    clock: Option<(i64, Task<()>)>,
}

impl State {
    pub(super) fn new(watch: UsageWatch, visible: bool) -> Self {
        Self {
            visible,
            watch,
            resource_tip: None,
            reading_resources: false,
            closest: None,
            settings_limits: false,
            clock: None,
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
                    usage::label(usage::Panel::Resources, &desktop.read(cx).model)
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

    pub(super) fn sync_usage_watch(&mut self, cx: &mut Cx) {
        let resources =
            self.popover == Some(Popover::Resources) || self.usage_watch.resource_tip.is_some();
        let view = match (self.popover == Some(Popover::Usage), resources) {
            (true, true) => Some(UsageView::Both),
            (true, false) => Some(UsageView::Limits),
            (false, true) => Some(UsageView::Resources),
            (false, false) => None,
        };
        let online = self.online && !self.closing();
        let reading = self.usage_watch.visible && online && resources;
        if reading && !self.usage_watch.reading_resources {
            // Do not present the last closed generation as a current sample.
            self.model.resources = None;
        }
        self.usage_watch.reading_resources = reading;
        self.usage_watch.watch.update(
            self.usage_watch.visible,
            online,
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
