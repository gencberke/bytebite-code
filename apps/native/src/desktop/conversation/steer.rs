//! Guidance that was sent while a Turn worked. The engine saves it as a notice
//! of a status line, a blank line and the words. It reads as the message of the
//! user among the work of that Turn.
use super::*;
use bytebite_code_contracts::SteerStatus;

/// What is left of a steer once the next Turn took it over.
const CONTINUED: &str = "Steering continued in the next turn.";

pub(super) struct Steer<'a> {
    pub(super) status: SteerStatus,
    pub(super) words: &'a str,
}

pub(super) fn split(text: &str) -> Option<Steer<'_>> {
    let (label, words) = text.split_once("\n\n")?;
    let status = match label {
        "Steering submitted" => SteerStatus::Submitting,
        "Steering applied" => SteerStatus::Applied,
        "Steering was refused" => SteerStatus::Rejected,
        "Steering delivery is uncertain" => SteerStatus::Uncertain,
        _ => return None,
    };
    Some(Steer { status, words })
}

pub(super) fn read(item: &HistoryItem) -> Option<Steer<'_>> {
    (item.kind == ItemKind::Notice && item.child_item_id.is_none())
        .then(|| split(&item.text.preview))
        .flatten()
}

/// A notice with a place among the work, or none at all.
pub(super) fn placed(item: &HistoryItem) -> bool {
    item.text.preview == CONTINUED || compaction::inline(item) || read(item).is_some()
}

impl Conversation {
    /// Only the latest steer of a Session keeps the reason of the provider.
    fn steer_reason(&self, item: &HistoryItem, cx: &App) -> Option<String> {
        self.summary(cx)?
            .latest_steer
            .as_deref()
            .filter(|steer| steer.item_id == item.id)?
            .reason
            .clone()
    }

    /// What stands under a message that is on its way or did not arrive.
    pub(super) fn steer_delivery(
        &self,
        item: &HistoryItem,
        status: SteerStatus,
        p: Palette,
        cx: &App,
    ) -> Option<Div> {
        let (label, color) = match status {
            SteerStatus::Applied => return None,
            SteerStatus::Submitting => {
                let waiting = caption("Sending…", p).text_color(faint(p));
                return Some(row().h(px(24.)).child(waiting));
            }
            SteerStatus::Rejected => ("Not delivered", p.danger),
            SteerStatus::Uncertain => ("Delivery uncertain", faint(p)),
        };
        let reason = self
            .steer_reason(item, cx)
            .map_or_else(String::new, |reason| format!(" · {reason}"));
        let marks = [(
            0..label.len(),
            gpui::HighlightStyle {
                color: Some(color),
                ..Default::default()
            },
        )];
        let line = gpui::StyledText::new(format!("{label}{reason}")).with_highlights(marks);
        Some(
            div()
                .max_w(relative(0.8))
                .text_right()
                .text_size(px((p.ui_size - 2.).max(10.)))
                .text_color(faint(p))
                .child(line),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::{SteerStatus, split};

    #[test]
    fn a_steer_is_its_words_and_how_it_arrived() {
        let steer = split("Steering was refused\n\nUse tabs.\n\nAnd test it.").unwrap();
        assert_eq!(steer.status, SteerStatus::Rejected);
        assert_eq!(steer.words, "Use tabs.\n\nAnd test it.");
        // A steer can carry only attachments.
        assert_eq!(split("Steering applied\n\n").unwrap().words, "");
        assert!(split("The model changed.\n\nIt is another one.").is_none());
    }
}
