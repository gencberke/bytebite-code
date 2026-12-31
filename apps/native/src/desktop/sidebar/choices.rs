//! Settings and the sidebar edit the same object. Keep showing the last
//! submitted value until both the receipt and the engine projection arrive.
use super::*;

struct Choice {
    token: String,
    value: Value,
    through: Option<u32>,
}

#[derive(Default)]
pub(super) struct Choices {
    pending: Vec<Choice>,
}

impl Choices {
    fn latest(&self) -> Option<&Value> {
        self.pending.last().map(|choice| &choice.value)
    }

    fn observe(&mut self, sequence: u32) -> bool {
        let changed = self
            .pending
            .last()
            .is_some_and(|c| c.through.is_some_and(|n| n <= sequence));
        self.pending
            .retain(|c| c.through.is_none_or(|n| n > sequence));
        changed
    }

    fn receipt(&mut self, token: &str, through: Option<u32>, sequence: u32) -> bool {
        let Some(index) = self.pending.iter().position(|c| c.token == token) else {
            return false;
        };
        if let Some(through) = through {
            self.pending[index].through = Some(through);
            self.observe(sequence)
        } else {
            self.pending.remove(index);
            index == self.pending.len()
        }
    }
}

impl State {
    pub(super) fn preference<'a>(&'a self, model: &'a Model) -> Option<&'a Value> {
        self.choices.latest().or_else(|| model.setting(SIDEBAR))
    }

    pub(in crate::desktop) fn grouping(&self, model: &Model) -> activity::ActivityGrouping {
        activity::grouping_for(self.preference(model))
    }
}

impl Sidebar {
    fn show_sidebar_choice(&mut self, cx: &mut Cx) {
        let choice = self.sidebar_state.choices.latest();
        self.preferences
            .update(cx, |prefs, cx| prefs.pending_sidebar(choice, cx));
        self.rebuild_sidebar(cx);
        cx.notify();
    }

    pub(in crate::desktop) fn sidebar_submitted(
        &mut self,
        token: String,
        value: Value,
        cx: &mut Cx,
    ) {
        self.sidebar_state.choices.pending.push(Choice {
            token,
            value,
            through: None,
        });
        self.show_sidebar_choice(cx);
    }

    pub(in crate::desktop) fn sidebar_receipt(
        &mut self,
        token: &str,
        result: &Result<CommandReceipt, String>,
        through: u32,
        cx: &mut Cx,
    ) {
        let accepted = result
            .as_ref()
            .is_ok_and(|r| r.command_id == token && r.accepted);
        if self.sidebar_state.choices.receipt(
            token,
            accepted.then_some(through),
            self.services.model.read(cx).snapshot.sequence,
        ) {
            self.show_sidebar_choice(cx);
        }
    }

    // A new subscription may have skipped the settings event. An epoch
    // change supersedes all receipts in the previous engine's sequence.
    pub(in crate::desktop) fn observe_sidebar_choices(&mut self, reset: bool, cx: &mut Cx) -> bool {
        let choices = &mut self.sidebar_state.choices;
        let changed = if reset {
            !std::mem::take(&mut choices.pending).is_empty()
        } else {
            choices.observe(self.services.model.read(cx).snapshot.sequence)
        };
        if changed {
            self.preferences
                .update(cx, |prefs, cx| prefs.pending_sidebar(choices.latest(), cx));
        }
        changed
    }
}
