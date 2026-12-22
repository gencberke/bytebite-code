//! Which `result` frame settles this Turn, and the reply a result alone can carry.
//!
//! Each Turn's user message carries a fresh prompt uuid. Newer Claude Code
//! versions echo it on the frames of the turn it started; older ones echo
//! nothing. A result is this Turn's unless the frame itself proves otherwise.
//! Follows T3 Code `bbdc7dc`, `ClaudeAdapterV2.ts` (`isClaudeResultForOtherTurn`
//! and the result-text fallback).

use serde_json::Value;
use uuid::Uuid;

#[derive(Debug, PartialEq, Eq)]
pub enum Owner {
    Turn,
    /// Same conversation, another prompt: a background task notification or
    /// a prompt this Turn did not send.
    OtherPrompt,
    /// A result naming a different conversation than the one verified at init.
    OtherConversation,
}

pub struct Prompt {
    uuid: String,
    /// Steers this Turn took in: frames echoing them are this Turn's too.
    steers: Vec<String>,
}

impl Prompt {
    pub fn new() -> Self {
        Self::from_uuid(Uuid::new_v4().to_string())
    }

    pub(super) fn from_uuid(uuid: String) -> Self {
        Self {
            uuid,
            steers: Vec::new(),
        }
    }

    /// The Turn took in the steer `uuid`.
    pub fn adopt(&mut self, uuid: String) {
        self.steers.push(uuid);
    }

    pub fn uuid(&self) -> &str {
        &self.uuid
    }

    pub fn is_echoed_by(&self, frame: &Value) -> bool {
        echoed(frame).contains(&self.uuid.as_str())
            || (frame["type"] == "command_lifecycle"
                && frame["command_uuid"].as_str() == Some(&self.uuid))
    }

    pub fn owner(&self, result: &Value, conversation: &str, echoes: bool) -> Owner {
        if result["session_id"]
            .as_str()
            .is_some_and(|session| session != conversation)
        {
            return Owner::OtherConversation;
        }
        let echoed = echoed(result);
        if !echoed.is_empty() {
            return if echoed.contains(&self.uuid.as_str())
                || self
                    .steers
                    .iter()
                    .any(|steer| echoed.contains(&steer.as_str()))
            {
                Owner::Turn
            } else {
                Owner::OtherPrompt
            };
        }
        let origin = &result["origin"];
        if origin["kind"] == "task-notification"
            && origin["producer"] == "session-task"
            && origin["runId"].as_str().is_some_and(|id| !id.is_empty())
        {
            return Owner::OtherPrompt;
        }
        match result["origin"]["kind"].as_str() {
            None | Some("human") => Owner::Turn,
            Some(_) if echoes => Owner::OtherPrompt,
            // A task notification that ran no model turn cannot be this prompt's answer.
            Some("task-notification") if result["num_turns"] == 0 => Owner::OtherPrompt,
            // Without echo support, a non-human origin alone does not prove another prompt.
            Some(_) => Owner::Turn,
        }
    }
}

pub fn has_prompt_echo(frame: &Value) -> bool {
    !echoed(frame).is_empty()
}

pub fn task_notification(frame: &Value) -> bool {
    frame["origin"]["kind"] == "task-notification"
}

/// A task envelope without any model work. Only checked for a pending wake.
pub fn empty_notification(frame: &Value) -> bool {
    frame["subtype"] == "success"
        && frame["is_error"] != true
        && !interrupted(frame)
        && failure(frame).is_none()
        && task_notification(frame)
        && frame.get("local_command").is_none_or(Value::is_null)
        && frame["result"]
            .as_str()
            .is_none_or(|text| text.trim().is_empty())
        && frame["num_turns"].as_u64().unwrap_or_default() == 0
}

fn echoed(frame: &Value) -> Vec<&str> {
    match frame["user_message_uuids"].as_array() {
        Some(uuids) => uuids.iter().filter_map(Value::as_str).collect(),
        None => frame["user_message_uuid"].as_str().into_iter().collect(),
    }
}

/// The reply text of a successful result. A local command's summary, such as
/// `/compact` reporting its outcome, is not a reply.
pub fn reply(result: &Value) -> Option<&str> {
    if result["subtype"] != "success"
        || result["is_error"] == true
        || result
            .get("local_command")
            .is_some_and(|value| !value.is_null())
    {
        return None;
    }
    result["result"]
        .as_str()
        .filter(|text| !text.trim().is_empty())
}

/// Whether a successful result positively reports a finished turn rather than
/// one Stop cut short. Older results without `terminal_reason` do not.
pub fn confirmed_completion(result: &Value) -> bool {
    result["subtype"] == "success"
        && result["is_error"] != true
        && result["terminal_reason"] == "completed"
}

pub fn interrupted(result: &Value) -> bool {
    matches!(
        result["terminal_reason"].as_str(),
        Some("aborted_tools" | "aborted_streaming")
    )
}

/// Some provider failures arrive in a success envelope without is_error.
pub fn failure(result: &Value) -> Option<&str> {
    match result["terminal_reason"].as_str() {
        Some("api_error") => Some("Claude stopped after an API error"),
        Some("budget_exhausted") => Some("Claude exhausted the turn's token budget"),
        Some("prompt_too_long" | "blocking_limit") => {
            Some("Claude reached a context or usage limit")
        }
        Some(
            "malformed_tool_use_exhausted"
            | "structured_output_retry_exhausted"
            | "tool_deferred_unavailable"
            | "turn_setup_failed"
            | "rapid_refill_breaker"
            | "image_error"
            | "model_error",
        ) => Some(
            result["result"]
                .as_str()
                .filter(|text| !text.trim().is_empty())
                .unwrap_or("Claude could not complete the turn"),
        ),
        _ if matches!(result["api_error_status"].as_u64(), Some(429 | 529)) => {
            Some("Claude hit an API rate or capacity limit")
        }
        _ => None,
    }
}

/// What a failed result says: its errors, a known failure, its own text, or
/// a generic sentence when none of them has visible text.
pub fn failure_message(result: &Value) -> String {
    result["errors"]
        .as_array()
        .map(|errors| {
            errors
                .iter()
                .filter_map(Value::as_str)
                .filter(|text| !text.trim().is_empty())
                .collect::<Vec<_>>()
                .join("; ")
        })
        .filter(|joined| !joined.is_empty())
        .or_else(|| failure(result).map(String::from))
        .or_else(|| {
            result["result"]
                .as_str()
                .filter(|text| !text.trim().is_empty())
                .map(String::from)
        })
        .unwrap_or_else(|| "Claude Turn failed".into())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    const CONVERSATION: &str = "11111111-1111-4111-8111-111111111111";

    fn result(extra: Value) -> Value {
        let mut frame = json!({"type":"result","subtype":"success","is_error":false,
            "session_id":CONVERSATION,"num_turns":1,"result":"Done."});
        frame
            .as_object_mut()
            .unwrap()
            .extend(extra.as_object().unwrap().clone());
        frame
    }

    #[test]
    fn only_empty_task_results_without_local_commands_are_notifications() {
        let mut frame = result(json!({"num_turns":0,"result":""}));
        assert!(!empty_notification(&frame));
        frame["origin"] = json!({"kind":"task-notification"});
        assert!(empty_notification(&frame));
        frame["local_command"] = json!("help");
        assert!(!empty_notification(&frame));
        frame["local_command"] = Value::Null;
        assert!(empty_notification(&frame));
    }

    #[test]
    fn older_results_without_echo_or_origin_belong_to_the_turn() {
        let prompt = Prompt::new();
        assert_eq!(
            prompt.owner(&result(json!({})), CONVERSATION, false),
            Owner::Turn
        );
        let mut frame = result(json!({}));
        frame.as_object_mut().unwrap().remove("session_id");
        assert_eq!(prompt.owner(&frame, CONVERSATION, false), Owner::Turn);
        // A valid prompt's result is not swallowed merely for running no model turn.
        assert_eq!(
            prompt.owner(&result(json!({"num_turns":0})), CONVERSATION, false),
            Owner::Turn
        );
    }

    #[test]
    fn echoes_decide_ownership_when_present() {
        let prompt = Prompt::new();
        let ours = result(json!({"user_message_uuid":prompt.uuid()}));
        assert_eq!(prompt.owner(&ours, CONVERSATION, false), Owner::Turn);
        let listed = result(json!({"user_message_uuids":["other",prompt.uuid()],
            "origin":{"kind":"task-notification"},"num_turns":0}));
        assert_eq!(prompt.owner(&listed, CONVERSATION, false), Owner::Turn);
        let other = result(
            json!({"user_message_uuid":"22222222-2222-4222-8222-222222222222","num_turns":3}),
        );
        assert_eq!(
            prompt.owner(&other, CONVERSATION, false),
            Owner::OtherPrompt
        );
    }

    #[test]
    fn task_notifications_are_foreign_only_with_positive_evidence() {
        let prompt = Prompt::new();
        let idle = result(json!({"origin":{"kind":"task-notification"},"num_turns":0}));
        assert_eq!(prompt.owner(&idle, CONVERSATION, false), Owner::OtherPrompt);
        // Without echo support, a notification-origin result that ran a turn may carry the prompt.
        let ran = result(json!({"origin":{"kind":"task-notification"},"num_turns":2}));
        assert_eq!(prompt.owner(&ran, CONVERSATION, false), Owner::Turn);
        let echoes = prompt.is_echoed_by(
            &json!({"type":"command_lifecycle","command_uuid":prompt.uuid(),
            "state":"started"}),
        );
        assert_eq!(prompt.owner(&ran, CONVERSATION, echoes), Owner::OtherPrompt);
        assert_eq!(
            prompt.owner(
                &result(json!({"origin":{"kind":"human"}})),
                CONVERSATION,
                echoes
            ),
            Owner::Turn
        );
    }

    #[test]
    fn another_conversation_is_reported() {
        let prompt = Prompt::new();
        let frame = result(json!({"session_id":"33333333-3333-4333-8333-333333333333",
            "user_message_uuid":prompt.uuid()}));
        assert_eq!(
            prompt.owner(&frame, CONVERSATION, false),
            Owner::OtherConversation
        );
    }

    #[test]
    fn only_successful_non_command_results_carry_a_reply() {
        assert_eq!(reply(&result(json!({}))), Some("Done."));
        assert_eq!(reply(&result(json!({"is_error":true}))), None);
        assert_eq!(
            reply(&result(json!({"subtype":"error_during_execution"}))),
            None
        );
        assert_eq!(reply(&result(json!({"local_command":"compact"}))), None);
        assert_eq!(reply(&result(json!({"result":"  "}))), None);
        assert_eq!(reply(&result(json!({"local_command":null}))), Some("Done."));
    }

    #[test]
    fn completion_is_confirmed_only_by_a_completed_terminal_reason() {
        assert!(confirmed_completion(&result(
            json!({"terminal_reason":"completed"})
        )));
        assert!(!confirmed_completion(&result(json!({}))));
        assert!(!confirmed_completion(&result(
            json!({"terminal_reason":"aborted_streaming"})
        )));
        assert!(!confirmed_completion(&result(
            json!({"terminal_reason":"completed","is_error":true})
        )));
    }

    #[test]
    fn a_failure_without_visible_text_says_the_turn_failed() {
        let failed = result(json!({"subtype":"error_during_execution","is_error":true,
            "result":"  \n "}));
        assert_eq!(failure_message(&failed), "Claude Turn failed");
        let explained = result(json!({"subtype":"error_during_execution","is_error":true,
            "result":"Out of credits"}));
        assert_eq!(failure_message(&explained), "Out of credits");
    }
}
