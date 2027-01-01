//! Where the context of the provider was replaced. The saved words of such a
//! notice never change, so it is drawn from its state.
use super::*;
use bytebite_code_contracts::{Compaction, CompactionState, CompactionTrigger};

/// Codex reports a compaction inside a Turn as an ordinary notice.
pub(super) fn inline(item: &HistoryItem) -> bool {
    item.kind == ItemKind::Notice
        && item.child_item_id.is_none()
        && item.compaction.is_none()
        && item.completed
        && item.text.complete
        && item.text.preview == "Context compacted"
}

/// The notice says how the Turn ended, failure and stop included.
pub(super) fn tells_outcome(turn: &TurnOverview, items: &[HistoryItem]) -> bool {
    turn.compaction.is_some()
        && items
            .iter()
            .chain(&turn.opening_notice)
            .any(|item| item.compaction.is_some())
}

fn count(tokens: u32) -> String {
    let digits = tokens.to_string();
    let mut text = String::with_capacity(digits.len() + 3);
    for (index, digit) in digits.chars().enumerate() {
        if index > 0 && (digits.len() - index).is_multiple_of(3) {
            text.push(',');
        }
        text.push(digit);
    }
    text
}

fn words(compaction: &Compaction) -> String {
    use CompactionTrigger::*;
    let lead = match (compaction.state, compaction.trigger) {
        (CompactionState::Running, OnReturn) => "Compacting context before sending",
        (CompactionState::Running, _) => "Compacting context",
        (CompactionState::Stopped, _) => "Context compaction stopped",
        (CompactionState::Failed, _) => "Context compaction failed",
        (CompactionState::Completed, BeforeCacheExpires) => "Context compacted while you were away",
        (CompactionState::Completed, OnReturn) => "Context compacted before sending",
        (CompactionState::Completed, Manual) => "Context compacted",
    };
    match (compaction.tokens_before, compaction.tokens_after) {
        (Some(before), Some(after)) if compaction.state == CompactionState::Completed => {
            format!("{lead} · {} → {} tokens", count(before), count(after))
        }
        _ => lead.to_owned(),
    }
}

fn divider(content: AnyElement, p: Palette) -> Div {
    let rule = || div().h(px(1.)).min_w(px(16.)).flex_1().bg(p.border);
    row()
        .w_full()
        .min_h(px(28.))
        .gap(px(8.))
        .px(px(4.))
        .text_size(px((p.ui_size - 2.).max(10.)))
        .text_color(faint(p))
        .child(rule())
        .child(mark("chevron-down-up", 14., faint(p)))
        .child(div().min_w_0().text_center().child(content))
        .child(rule())
}

pub(super) fn inline_notice(p: Palette) -> AnyElement {
    divider("Context compacted".into_any_element(), p).into_any_element()
}

impl Conversation {
    pub(super) fn compaction_notice(
        &self,
        item: &HistoryItem,
        compaction: &Compaction,
        window: &mut Window,
        cx: &mut ViewCx,
    ) -> AnyElement {
        let p = transcript(Palette::current(cx));
        let id = format!("compaction-{}-{}", self.key, item.id);
        if compaction.state == CompactionState::Failed {
            return self.failed_compaction(id, compaction, p, window, cx);
        }
        let running = compaction.state == CompactionState::Running;
        // One that was seen at work announces how it settles. Reading old
        // history announces nothing.
        let seen = window.use_keyed_state(format!("seen-{id}"), cx, |_, _| running);
        let words = words(compaction);
        // The line of a Turn that the user started already counts.
        let content = if running && compaction.trigger.is_automatic() {
            line::counted(
                format!("clock-{id}"),
                format!("{words} · "),
                item.created_at_ms,
                line::Room::Right,
                faint(p),
                window,
                cx,
            )
            .into_any_element()
        } else {
            words.clone().into_any_element()
        };
        divider(content, p)
            .id(id)
            .when(*seen.read(cx), |el| el.role(Role::Status).aria_label(words))
            .into_any_element()
    }

    fn failed_compaction(
        &self,
        id: String,
        compaction: &Compaction,
        p: Palette,
        window: &mut Window,
        cx: &mut ViewCx,
    ) -> AnyElement {
        let title = words(compaction);
        let reason = compaction.failure.clone().filter(|text| !text.is_empty());
        let details = compaction
            .failure_detail
            .as_deref()
            .filter(|text| !text.is_empty());
        let mut body = fill().flex().flex_col().gap(px(8.)).child(
            column()
                .gap(px(2.))
                .child(
                    div()
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(p.foreground)
                        .child(title.clone()),
                )
                .children(reason.map(|reason| div().text_color(faint(p)).child(reason))),
        );
        if let Some(details) = details {
            body = body.child(self.raw_details(format!("details-{id}"), details, p, window, cx));
        }
        row()
            .id(id)
            .role(Role::Alert)
            .aria_label(title)
            .w_full()
            .items_start()
            .gap(px(12.))
            .p(px(12.))
            .rounded(px(12.))
            .border_1()
            .border_color(p.danger.opacity(0.3))
            .bg(p.danger.opacity(0.05))
            .text_size(px(p.ui_size))
            .line_height(relative(1.5))
            .child(mark("exclamation-mark-circle", 16., p.danger).mt(px(2.)))
            .child(body)
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::{Compaction, CompactionState, CompactionTrigger, words};

    #[test]
    fn a_notice_says_how_the_compaction_stands() {
        use CompactionState::*;
        use CompactionTrigger::*;
        let notice = |trigger, state, after| {
            words(&Compaction {
                state,
                tokens_before: Some(29_516),
                tokens_after: after,
                ..Compaction::running(trigger)
            })
        };
        assert_eq!(notice(Manual, Running, None), "Compacting context");
        assert_eq!(
            notice(OnReturn, Running, None),
            "Compacting context before sending"
        );
        assert_eq!(
            notice(Manual, Completed, Some(9_196)),
            "Context compacted · 29,516 → 9,196 tokens"
        );
        assert_eq!(
            notice(BeforeCacheExpires, Completed, None),
            "Context compacted while you were away"
        );
        assert_eq!(
            notice(OnReturn, Stopped, Some(1)),
            "Context compaction stopped"
        );
    }
}
