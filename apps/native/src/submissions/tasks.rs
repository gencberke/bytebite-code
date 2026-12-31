//! The same task can be stopped from multiple surfaces. Keep a click pending
//! until both the receipt and the corresponding event batch have arrived.
use bytebite_code_contracts::CommandReceipt;
use std::collections::HashMap;

struct Pending {
    session: String,
    task: String,
    through: Option<u32>,
}

#[derive(Default)]
pub struct TaskStops(HashMap<String, Pending>);

impl TaskStops {
    pub fn pending(&self, session: &str, task: &str) -> bool {
        self.0
            .values()
            .any(|p| p.session == session && p.task == task)
    }

    pub fn begin(&mut self, token: &str, session: &str, task: &str) -> bool {
        if self.pending(session, task) {
            return false;
        }
        self.0.insert(
            token.into(),
            Pending {
                session: session.into(),
                task: task.into(),
                through: None,
            },
        );
        true
    }

    pub fn refused(&mut self, token: &str) {
        self.0.remove(token);
    }

    pub fn receipt(
        &mut self,
        token: &str,
        result: &Result<CommandReceipt, String>,
        through: u32,
        observed: u32,
    ) {
        let Some(stop) = self.0.get_mut(token) else {
            return;
        };
        if through > observed && matches!(result, Ok(r) if r.accepted && r.command_id == token) {
            stop.through = Some(through);
        } else {
            self.refused(token);
        }
    }

    pub fn observed(&mut self, sequence: u32) -> bool {
        let before = self.0.len();
        self.0
            .retain(|_, stop| stop.through.is_none_or(|end| end > sequence));
        self.0.len() != before
    }
}

#[cfg(test)]
mod tests {
    use super::{CommandReceipt, TaskStops};

    #[test]
    fn stop_cannot_be_repeated_from_another_panel_before_the_event_arrives() {
        let mut stops = TaskStops::default();
        assert!(stops.begin("first", "session", "worker"));
        assert!(!stops.begin("reopen", "session", "worker"));
        assert!(stops.begin("other", "session", "sibling"));
        let receipt = CommandReceipt {
            provider_profile_id: None,
            project_id: None,
            command_id: "first".into(),
            session_id: Some("session".into()),
            turn_id: None,
            accepted: true,
            error: None,
            archive_blocker: None,
            refusal: None,
        };
        stops.receipt("first", &Ok(receipt), 12, 10);
        stops.observed(11);
        assert!(!stops.begin("again", "session", "worker"));
        stops.observed(12);
        assert!(!stops.pending("session", "worker"));
        assert!(!stops.begin("duplicate", "session", "sibling"));
        stops.refused("other");
        assert!(stops.begin("retry", "session", "sibling"));
    }
}
