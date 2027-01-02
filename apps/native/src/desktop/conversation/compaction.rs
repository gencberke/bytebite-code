//! Where the context of the provider was replaced. The saved words of such a
//! notice never change, so it is drawn from its state.
use super::*;
use bytebite_code_contracts::{Compaction, CompactionState, CompactionTrigger};
use notices::{Said, Tone, toned};

/// Where the provider's own compaction inside a Turn stands. Histories saved
/// before the state existed hold Codex's as an ordinary completed notice.
fn inline_state(item: &HistoryItem) -> Option<CompactionState> {
    if item.kind != ItemKind::Notice || item.child_item_id.is_some() || item.compaction.is_some() {
        return None;
    }
    item.inline_compaction.or_else(|| {
        (item.completed && item.text.complete && item.text.preview == "Context compacted")
            .then_some(CompactionState::Completed)
    })
}

pub(super) fn inline(item: &HistoryItem) -> bool {
    inline_state(item).is_some()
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

impl Conversation {
    /// The provider's own compaction inside a Turn, whose line already counts.
    pub(super) fn inline_compaction(
        &self,
        item: &HistoryItem,
        window: &mut Window,
        cx: &mut ViewCx,
    ) -> Option<AnyElement> {
        let compaction = Compaction {
            state: inline_state(item)?,
            ..Compaction::running(CompactionTrigger::Manual)
        };
        Some(self.compaction_notice(item, &compaction, window, cx))
    }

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
        let details = details.map(|details| {
            self.raw_details(format!("details-{id}"), details, p, window, cx)
                .into_any_element()
        });
        let said = Said {
            body: reason.map(IntoElement::into_any_element),
            actions: vec![],
            details,
        };
        toned(id, Tone::Error, title, said, p).into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::{Compaction, CompactionState, CompactionTrigger, HistoryItem, inline_state, words};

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

    #[test]
    fn a_compaction_inside_a_turn_is_read_from_its_state_or_its_old_words() {
        let notice = |text: &str, more: serde_json::Value| -> HistoryItem {
            let mut item = serde_json::json!({
                "id": "i", "sessionId": "s", "turnId": "t", "position": 1, "kind": "notice",
                "completed": true, "createdAtMs": 0.0, "work": null,
                "text": {"preview": text, "complete": true, "byteLength": "0",
                    "textRef": {"id": "text", "revision": "1"}}
            });
            let item_fields = item.as_object_mut().unwrap();
            item_fields.extend(more.as_object().unwrap().clone());
            serde_json::from_value(item).unwrap()
        };
        let state = |text, more| inline_state(&notice(text, more));
        // A running one has no saved words yet.
        assert_eq!(
            state(
                "",
                serde_json::json!({"completed": false, "inlineCompaction": "running"})
            ),
            Some(CompactionState::Running)
        );
        assert_eq!(
            state("", serde_json::json!({"inlineCompaction": "stopped"})),
            Some(CompactionState::Stopped)
        );
        assert_eq!(
            state("Context compacted", serde_json::json!({})),
            Some(CompactionState::Completed)
        );
        assert_eq!(state("Model switched", serde_json::json!({})), None);
        // A subagent's stays in that subagent's own work.
        assert_eq!(
            state(
                "Context compacted",
                serde_json::json!({"childItemId": "child"})
            ),
            None
        );
    }
}
