use super::SessionView;
use bytebite_code_contracts::{RemoteQueueAction as Change, TurnStatus};

pub fn complete<'a>(ids: impl Iterator<Item = &'a str>, editable: Option<&[String]>) -> bool {
    editable
        .is_some_and(|allowed| !allowed.is_empty() && ids.eq(allowed.iter().map(String::as_str)))
}

pub fn allowed(view: &SessionView, action: &Change) -> bool {
    let summary = &view.control.summary;
    let (id, original) = match action {
        Change::Resume => {
            return summary.queue.paused
                && complete(
                    summary.queue.entries.iter().map(|e| e.id.as_str()),
                    view.editable.as_deref(),
                )
                && summary.latest_turn_status != TurnStatus::Stopping;
        }
        Change::Edit {
            entry_id,
            expected_text,
            text,
        } => {
            if text.trim().is_empty() || text.len() > 65536 || text == expected_text {
                return false;
            }
            (entry_id, expected_text)
        }
        Change::Steer {
            entry_id,
            expected_text,
        } => {
            let Some(turn) = &view.control.latest_turn else {
                return false;
            };
            if turn.status != TurnStatus::Working
                || summary.steering_unavailable == Some(true)
                || summary.steerable_turn_id.as_deref() != Some(turn.id.as_str())
            {
                return false;
            }
            (entry_id, expected_text)
        }
        Change::Remove {
            entry_id,
            expected_text,
        } => (entry_id, expected_text),
    };
    view.editable.as_ref().is_some_and(|ids| ids.contains(id))
        && summary
            .queue
            .entries
            .iter()
            .any(|e| &e.id == id && &e.text == original)
}

#[cfg(test)]
mod tests {
    use super::complete;
    #[test]
    fn resume_requires_host_confirmation_for_every_visible_entry() {
        let ids = ["one", "two"];
        assert!(!complete(ids.into_iter(), None));
        assert!(!complete(ids.into_iter(), Some(&["one".into()])));
        assert!(!complete(
            ids.into_iter(),
            Some(&["one".into(), "other".into()])
        ));
        assert!(complete(
            ids.into_iter(),
            Some(&["one".into(), "two".into()])
        ));
    }
}
