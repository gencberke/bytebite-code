//! Presentation owns window visibility and maps the two relevant surfaces.
use super::*;
use bytebite_code_native_client::local_settings::{UsageView, UsageWatch};

pub(super) struct State {
    pub(super) visible: bool,
    watch: UsageWatch,
}

impl State {
    pub(super) fn new(watch: UsageWatch, visible: bool) -> Self {
        Self { visible, watch }
    }
}

impl Desktop {
    pub(super) fn sync_usage_watch(&self, cx: &Cx) {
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
    }
}
