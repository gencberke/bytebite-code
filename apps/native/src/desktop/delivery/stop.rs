//! An interrupt receipt acknowledges the command, not the turn transition.
//! Hold the click at window scope until the engine takes over or the caller's
//! five-second timer expires. Every timer and refusal owns one command id.
use bytebite_code_contracts::{CommandReceipt, TurnOverview, TurnStatus};
use std::{collections::HashMap, time::Duration};

pub const ACK_TIMEOUT: Duration = Duration::from_secs(5);

struct Pending {
    turn: String,
    position: u32,
    token: String,
}

#[derive(Default)]
pub struct Stops(HashMap<String, Pending>);

impl Stops {
    pub fn begin(&mut self, session: &str, turn: &TurnOverview, token: &str) -> bool {
        if session.is_empty()
            || token.is_empty()
            || turn.id.is_empty()
            || turn.session_id != session
            || turn.status != TurnStatus::Working
            || self
                .0
                .get(session)
                .is_some_and(|old| old.turn == turn.id || old.position > turn.position)
            || self.0.values().any(|old| old.token == token)
        {
            return false;
        }
        self.0.insert(
            session.into(),
            Pending {
                turn: turn.id.clone(),
                position: turn.position,
                token: token.into(),
            },
        );
        true
    }

    /// Capture this once when proposing Queue, before attachment preparation.
    /// A previously persisted command keeps its original target.
    pub fn stopping_turn_id(&self, session: &str, turn: &TurnOverview) -> Option<String> {
        (turn.session_id == session
            && (turn.status == TurnStatus::Stopping
                || (turn.status == TurnStatus::Working
                    && self.0.get(session).is_some_and(|p| p.turn == turn.id))))
        .then(|| turn.id.clone())
    }

    pub fn observe(&mut self, session: &str, turn: &TurnOverview) {
        if turn.session_id == session
            && self.0.get(session).is_some_and(|pending| {
                turn.position > pending.position
                    || (turn.id == pending.turn && turn.status != TurnStatus::Working)
            })
        {
            self.remove(session);
        }
    }

    /// Return whether the local hold was released. The caller still owns the
    /// usual error display. A delayed receipt must never recreate a hold.
    pub fn receipt(&mut self, token: &str, result: &Result<CommandReceipt, String>) -> bool {
        match result {
            Ok(receipt) if receipt.command_id != token || receipt.accepted => false,
            _ => self.release(token),
        }
    }

    pub fn release(&mut self, token: &str) -> bool {
        let before = self.0.len();
        self.0.retain(|_, pending| pending.token != token);
        self.0.len() != before
    }

    pub fn remove(&mut self, session: &str) {
        self.0.remove(session);
    }

    pub fn clear(&mut self) {
        self.0.clear();
    }
}

/// A retry retains its durable target. Never rewrite an earlier Queue into
/// the paused Queue or allow an old Steer to race the interrupt.
pub(super) fn can_submit(
    command: &bytebite_code_contracts::Command,
    session: &str,
    turn: &str,
) -> bool {
    use bytebite_code_contracts::{AttachedMessageTarget, Command};
    match command {
        Command::QueueMessage {
            session_id,
            stopping_turn_id,
            ..
        }
        | Command::SubmitAttachedMessage {
            target:
                AttachedMessageTarget::Queue {
                    session_id,
                    stopping_turn_id,
                    ..
                },
            ..
        } => session_id == session && stopping_turn_id.as_deref() == Some(turn),
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn working(session: &str, position: u32) -> TurnOverview {
        let text = json!({"preview":"","complete":true,"byteLength":"0","textRef":{"id":"model","revision":"1"}});
        serde_json::from_value(json!({
            "id":format!("turn-{position}"),"sessionId":session,"position":position,
            "origin":"user","status":"working","startedAtMs":1,
            "modelProvider":text,"modelId":text,"runtimeMode":text,
            "itemCount":1,"requestCount":0,"noticeCount":0,"planCount":0,
            "hasUnfinishedContent":true,"hasUnfinishedMessageContent":true
        }))
        .unwrap()
    }

    fn receipt(token: &str, accepted: bool) -> Result<CommandReceipt, String> {
        Ok(serde_json::from_value(json!({"commandId":token,"accepted":accepted})).unwrap())
    }

    #[test]
    fn reopening_a_working_turn_after_acceptance_still_queues_for_the_same_stop() {
        let mut stops = Stops::default();
        assert!(stops.begin("a", &working("a", 1), "first"));
        stops.receipt("first", &receipt("first", true));
        let mut opened = working("a", 1);
        assert!(!stops.begin("a", &opened, "again"));
        let captured = stops.stopping_turn_id("a", &opened);
        assert_eq!(captured.as_deref(), Some("turn-1"));
        opened.status = TurnStatus::Stopping;
        stops.observe("a", &opened);
        stops.release("first");
        assert_eq!(stops.stopping_turn_id("a", &opened), captured);
        assert!(!stops.begin("a", &opened, "again"));
        opened.status = TurnStatus::Completed;
        stops.observe("a", &opened);
        assert_eq!(stops.stopping_turn_id("a", &opened), None);
        assert_eq!(captured.as_deref(), Some("turn-1"));
    }

    #[test]
    fn terminal_before_receipt_and_old_timer_cannot_release_a_new_turn() {
        let mut stops = Stops::default();
        let mut old = working("a", 1);
        assert!(stops.begin("a", &old, "old"));
        old.status = TurnStatus::Completed;
        stops.observe("a", &old);
        let next = working("a", 2);
        assert_eq!(stops.stopping_turn_id("a", &next), None);
        assert!(stops.begin("a", &next, "new"));
        stops.observe("a", &old);
        assert!(!stops.receipt("old", &receipt("old", false)));
        assert!(!stops.release("old"));
        assert!(!stops.begin("a", &next, "duplicate"));
    }

    #[test]
    fn retry_after_timeout_or_refusal_is_independent_of_other_sessions() {
        let mut stops = Stops::default();
        let a = working("a", 1);
        let b = working("b", 1);
        assert!(stops.begin("a", &a, "timeout"));
        assert_eq!(stops.stopping_turn_id("b", &b), None);
        assert!(!stops.begin("b", &a, "wrong-session"));
        assert!(stops.begin("b", &b, "other"));
        assert!(stops.release("timeout"));
        assert!(stops.begin("a", &a, "retry"));
        assert!(!stops.receipt("timeout", &receipt("timeout", true)));
        assert!(!stops.begin("a", &a, "duplicate"));
        assert!(stops.receipt("retry", &receipt("retry", false)));
        assert!(stops.begin("a", &a, "last"));
        assert!(stops.receipt("last", &Err("offline".into())));
        assert!(!stops.begin("b", &b, "duplicate"));
        stops.clear();
        assert!(stops.begin("b", &b, "reconnected"));
    }

    #[test]
    fn a_pending_stop_only_accepts_a_queue_bound_to_that_turn() {
        use bytebite_code_contracts::{AttachedMessageTarget, Command};
        let op = |turn: Option<&str>| {
            serde_json::from_value::<Command>(json!({
            "kind":"queueMessage","commandId":"cmd","sessionId":"s","text":"later","stoppingTurnId":turn,
            "modelSelection":{"provider":"example","model":"test"}
        })).unwrap()
        };
        assert!(!can_submit(&op(None), "s", "t"));
        assert!(!can_submit(&op(Some("old")), "s", "t"));
        let paused = op(Some("t"));
        assert!(can_submit(&paused, "s", "t"));
        let Command::QueueMessage {
            model_selection,
            session_id,
            stopping_turn_id,
            ..
        } = paused
        else {
            unreachable!()
        };
        let file = Command::SubmitAttachedMessage {
            command_id: "file".into(),
            text: "later".into(),
            attachment_ids: vec!["a".into()],
            skills: None,
            target: AttachedMessageTarget::Queue {
                model_selection,
                session_id,
                stopping_turn_id,
            },
        };
        assert!(can_submit(&file, "s", "t"));
        assert!(!can_submit(&file, "other", "t"));
        assert!(!can_submit(&file, "s", "next"));
    }
}
