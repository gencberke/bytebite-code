//! One observer per wire connection, including a shared Codex host. Observe
//! already decoded frames before routing. No reparse, formatting or I/O here.
use crate::{JsonlReadFailure, JsonlWriteFailure};
use bytebite_code_provider::{
    RuntimeRegistry,
    diagnostics::{Agent, Event, Frame, Record, Sink},
};
use serde_json::Value;
use std::sync::atomic::{AtomicU64, Ordering};

pub struct Communication {
    sink: Option<Sink>,
    agent: Agent,
    connection: u64,
    sequence: u64,
}

impl Communication {
    pub fn new(registry: Option<&dyn RuntimeRegistry>, agent: Agent) -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(1);
        Self {
            sink: registry.and_then(|r| r.diagnostic_sink()),
            agent,
            connection: NEXT.fetch_add(1, Ordering::Relaxed),
            sequence: 0,
        }
    }

    pub fn record(&mut self, event: Event) {
        if let Some(sink) = &self.sink {
            self.sequence = self.sequence.saturating_add(1);
            sink(Record {
                agent: self.agent,
                connection: self.connection,
                sequence: self.sequence,
                event,
            });
        }
    }

    pub fn frame(&mut self, value: &Value, direction: fn(Frame) -> Event) {
        if let Some(frame) = self.classify(value) {
            let event = match direction(frame) {
                // Claude uses a user envelope for tool replies and echoes. Only an
                // outbound user envelope is evidence that a prompt was queued.
                Event::Received(Frame::Prompt) if matches!(self.agent, Agent::Claude) => {
                    let reply = value.get("tool_use_result").is_some()
                        || value
                            .pointer("/message/content/0/type")
                            .and_then(Value::as_str)
                            == Some("tool_result");
                    Event::Received(if reply {
                        Frame::Reply
                    } else {
                        Frame::Notification
                    })
                }
                event => event,
            };
            self.record(event);
        }
    }

    pub fn read_failure(&mut self, failure: &JsonlReadFailure) {
        self.record(match failure {
            JsonlReadFailure::Io(_) => Event::ReadFailed,
            JsonlReadFailure::Closed => Event::OutputClosed,
            JsonlReadFailure::Oversized => Event::OversizedOutput,
        });
    }

    pub fn write_failure(&mut self, failure: &JsonlWriteFailure) {
        self.record(match failure {
            JsonlWriteFailure::Encode(_) => Event::EncodeFailed,
            JsonlWriteFailure::TimedOut => Event::WriteTimedOut,
            JsonlWriteFailure::Oversized => Event::OversizedInput,
            JsonlWriteFailure::Io(_) => Event::WriteFailed,
        });
    }

    pub fn classify(&self, frame: &Value) -> Option<Frame> {
        self.sink.as_ref()?;
        let text = |key: &str| frame.get(key).and_then(Value::as_str);
        if matches!(self.agent, Agent::Claude) && text("type") == Some("result") {
            // A success envelope can carry a failure or an explicit interruption.
            // Keep this list aligned with Claude prompt_result::failure/interrupted.
            let reason = text("terminal_reason");
            return Some(match reason {
                Some("aborted_tools" | "aborted_streaming") => Frame::Interrupted,
                Some(
                    "api_error"
                    | "budget_exhausted"
                    | "prompt_too_long"
                    | "blocking_limit"
                    | "malformed_tool_use_exhausted"
                    | "structured_output_retry_exhausted"
                    | "tool_deferred_unavailable"
                    | "turn_setup_failed"
                    | "rapid_refill_breaker"
                    | "image_error"
                    | "model_error",
                ) => Frame::Failed,
                _ if frame["is_error"] == true
                    || text("subtype").is_some_and(|kind| kind.starts_with("error_"))
                    || matches!(frame["api_error_status"].as_u64(), Some(429 | 529)) =>
                {
                    Frame::Failed
                }
                Some("completed") if text("subtype") == Some("success") => Frame::Completed,
                _ => Frame::Unknown,
            });
        }
        if frame.get("error").is_some_and(|error| !error.is_null()) {
            return Some(Frame::Refusal);
        }
        if matches!(
            self.agent,
            Agent::OpenCode | Agent::Antigravity | Agent::OtherAcp
        ) && let Some(reason) = frame.pointer("/result/stopReason")
        {
            return Some(match reason.as_str() {
                Some("end_turn" | "max_tokens" | "max_turn_requests") => Frame::Completed,
                Some("cancelled") => Frame::Interrupted,
                Some("refusal") => Frame::Refusal,
                _ => Frame::Unknown,
            });
        }
        if let Some(method) = text("method") {
            return Some(match method {
                "initialize" | "initialized" => Frame::Initialize,
                "thread/start" | "session/new" => Frame::Start,
                "thread/resume" | "session/load" => Frame::Resume,
                "turn/start" | "turn/steer" | "session/prompt" => Frame::Prompt,
                "turn/interrupt" | "session/cancel" => Frame::Cancel,
                "error" => match frame.pointer("/params/willRetry").and_then(Value::as_bool) {
                    Some(true) => Frame::Retrying,
                    Some(false) => Frame::Failed,
                    None => Frame::Unknown,
                },
                "turn/completed" => {
                    match frame.pointer("/params/turn/status").and_then(Value::as_str) {
                        Some("failed") => Frame::Failed,
                        Some("interrupted") => Frame::Interrupted,
                        Some("completed") => Frame::Completed,
                        _ => Frame::Unknown,
                    }
                }
                "turn/diff/updated" | "turn/plan/updated" | "thread/tokenUsage/updated" => {
                    return None;
                }
                "session/update"
                    if matches!(
                        frame
                            .pointer("/params/update/sessionUpdate")
                            .and_then(Value::as_str),
                        Some(
                            "agent_message_chunk"
                                | "user_message_chunk"
                                | "agent_thought_chunk"
                                | "tool_call_update"
                        )
                    ) =>
                {
                    return None;
                }
                _ if method.ends_with("delta") || method.ends_with("Delta") => return None,
                _ if frame.get("id").is_some() => Frame::Request,
                _ => Frame::Notification,
            });
        }
        Some(match text("type") {
            Some("stream_event") => return None,
            Some("system")
                if matches!(text("subtype"), Some("thinking_tokens" | "task_progress")) =>
            {
                return None;
            }
            Some("user") => Frame::Prompt,
            Some("control_request") => Frame::Request,
            Some("control_response")
                if frame.pointer("/response/subtype").and_then(Value::as_str) == Some("error") =>
            {
                Frame::Refusal
            }
            Some("control_response") => Frame::Reply,
            Some("assistant" | "system") => Frame::Notification,
            _ if frame.get("result").is_some() => Frame::Reply,
            _ => Frame::Unknown,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::sync::{Arc, Mutex};

    #[test]
    fn communication_reports_only_explicit_terminal_outcomes_and_prompt_direction() {
        let rows = Arc::new(Mutex::new(Vec::new()));
        let captured = rows.clone();
        let mut observer = Communication::new(None, Agent::Claude);
        observer.sink = Some(Arc::new(move |row| captured.lock().unwrap().push(row)));
        observer.frame(&json!({"type":"user"}), Event::Queued);
        observer.frame(
            &json!({"type":"user","message":{"content":[{"type":"tool_result"}]}}),
            Event::Received,
        );
        observer.frame(
            &json!({"type":"system","subtype":"task_progress"}),
            Event::Received,
        );
        let mut expected = vec![json!({"queued":"prompt"}), json!({"received":"reply"})];
        for (reason, expected_class) in [
            ("api_error", "failed"),
            ("budget_exhausted", "failed"),
            ("aborted_tools", "interrupted"),
            ("aborted_streaming", "interrupted"),
            ("completed", "completed"),
            ("unrecognized", "unknown"),
        ] {
            observer.frame(&json!({"type":"result","subtype":"success","is_error":false,"terminal_reason":reason}), Event::Received);
            expected.push(json!({"received":expected_class}));
        }
        for agent in [Agent::Antigravity, Agent::OpenCode] {
            observer.agent = agent;
            for (reason, expected_class) in [
                ("refusal", "refusal"),
                ("cancelled", "interrupted"),
                ("end_turn", "completed"),
                ("max_tokens", "completed"),
                ("max_turn_requests", "completed"),
                ("future", "unknown"),
            ] {
                observer.frame(
                    &json!({"id":1,"result":{"stopReason":reason}}),
                    Event::Received,
                );
                expected.push(json!({"received":expected_class}));
            }
        }
        observer.agent = Agent::Codex;
        for (status, expected_class) in [
            (json!("completed"), "completed"),
            (json!("failed"), "failed"),
            (json!("interrupted"), "interrupted"),
            (json!("new-status"), "unknown"),
            (Value::Null, "unknown"),
        ] {
            observer.frame(
                &json!({"method":"turn/completed","params":{"turn":{"status":status}}}),
                Event::Received,
            );
            expected.push(json!({"received":expected_class}));
        }
        let actual: Vec<_> = rows
            .lock()
            .unwrap()
            .iter()
            .map(|row| json!(row.event))
            .collect();
        assert_eq!(actual, expected);
    }

    #[test]
    fn communication_omits_secrets_unknown_wire_names_and_stream_chunks() {
        struct Registry(Sink);
        impl RuntimeRegistry for Registry {
            fn diagnostic_sink(&self) -> Option<Sink> {
                Some(self.0.clone())
            }
            fn store(&self, _: &str, _: &str) -> Result<(), String> {
                unreachable!()
            }
            fn remove(&self, _: &str) -> Result<(), String> {
                unreachable!()
            }
        }
        let rows = Arc::new(Mutex::new(Vec::new()));
        let captured = rows.clone();
        let registry: Arc<dyn RuntimeRegistry> = Arc::new(Registry(Arc::new(move |row| {
            captured.lock().unwrap().push(row)
        })));
        let mut enabled = Communication::new(Some(registry.as_ref()), Agent::OpenCode);
        let mut disabled = Communication::new(None, Agent::OpenCode);
        let secret = "sensitive-fixture";
        let prompt = json!({"id": secret, "method": "session/prompt", "params": {"text": secret, "headers": {"authorization": secret}}});
        for observer in [&mut disabled, &mut enabled] {
            observer.frame(&prompt, Event::Queued);
            observer.frame(&json!({"method": "session/update", "params": {"update": {"sessionUpdate": "agent_message_chunk","content":secret}}}), Event::Received);
            observer.frame(&json!({"method": "session/update", "params": {"update": {"sessionUpdate": "user_message_chunk","content":secret}}}), Event::Received);
            observer.frame(
                &json!({"method": "turn/plan/updated","params":{"plan":secret}}),
                Event::Received,
            );
            observer.frame(&json!({"method": secret, "id": secret}), Event::Received);
            observer.frame(
                &json!({"error":{"message":secret,"data":{"token":secret}}}),
                Event::Received,
            );
            observer.write_failure(&JsonlWriteFailure::Io(std::io::Error::other(secret)));
        }
        assert_eq!(prompt["params"]["text"], secret);
        let records = serde_json::to_value(&*rows.lock().unwrap()).unwrap();
        assert!(!records.to_string().contains(secret));
        assert_eq!(records.as_array().unwrap().len(), 4);
        assert_eq!(records[0]["event"]["queued"], "prompt");
        assert_eq!(records[1]["event"]["received"], "request");
        assert_eq!(records[2]["event"]["received"], "refusal");
        assert_eq!(records[3]["event"], "writeFailed");
        assert_eq!(records[3]["sequence"], 4);
    }
}
