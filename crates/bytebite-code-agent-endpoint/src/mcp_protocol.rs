//! MCP's JSON-RPC over one request and one JSON response: `initialize`,
//! `ping`, `tools/list` and `tools/call`, notifications answered `202`, and
//! the tool definitions the model sees.
use crate::AgentCallHandler;
use crate::request_checks::{Reply, closing, json_reply, status, unauthorized};
use bytebite_code_contracts::agent_calls::{
    AGENT_MESSAGE_CHARACTERS, AGENT_READ_MAX_LIMIT, AGENT_TITLE_CHARACTERS, AGENT_WAITED_TASKS,
    AgentCall, AgentCallError, AgentCallFailure, AgentErrorCode,
};
use bytes::Bytes;
use hyper::StatusCode;
use serde_json::{Value, json};

/// The name providers see for this server.
pub(crate) const SERVER_NAME: &str = "bytebite-code";

/// Protocol versions answered as asked, oldest first; anything else gets the newest.
const PROTOCOL_VERSIONS: [&str; 4] = ["2024-11-05", "2025-03-26", "2025-06-18", "2025-11-25"];

/// Answer one request whose credential the handler has already accepted.
pub(crate) async fn respond<H: AgentCallHandler>(
    handler: &H,
    caller: &H::Caller,
    body: &[u8],
) -> Reply {
    let message: Option<Value> = serde_json::from_slice(body).ok();
    let method = message
        .as_ref()
        .and_then(|message| message.get("method"))
        .and_then(Value::as_str);
    let (Some(message), Some(method)) = (message.as_ref(), method) else {
        let code = if message.is_some() { -32600 } else { -32700 };
        let text = if message.is_some() {
            "Invalid request"
        } else {
            "Parse error"
        };
        return rpc(StatusCode::BAD_REQUEST, Value::Null, Err((code, text)));
    };
    let Some(id) = message.get("id").cloned() else {
        // A notification runs nothing, even one naming `tools/call`: only a
        // request with an id can carry a call and its answer.
        return status(StatusCode::ACCEPTED);
    };
    let tool = (method == "tools/call")
        .then(|| tool_call(&message["params"]))
        .flatten();
    // The answer, with the attachment check: the tool call itself, or the
    // credential alone for the protocol's own requests.
    let accepted = handler
        .handle(caller, tool.as_ref().and_then(|tool| tool.clone().ok()))
        .await;
    let answer = match accepted {
        Err(AgentCallFailure::InvalidCredential) => return closing(unauthorized()),
        Err(AgentCallFailure::Refused(error)) => Err(error),
        Ok(reply) => Ok(reply),
    };
    let result = match method {
        "initialize" => {
            let introduction = match &answer {
                Ok(_) => handler.introduction(caller).await,
                Err(_) => None,
            };
            Ok(initialize(&message["params"], introduction))
        }
        "ping" => Ok(json!({})),
        "tools/list" => Ok(json!({ "tools": tools() })),
        "tools/call" => Ok(match (tool, answer) {
            (Some(Ok(call)), Ok(Some(reply))) => {
                let mut content = serde_json::to_value(reply).unwrap_or(Value::Null);
                // `task_wait` reports what waits itself.
                if !matches!(call, AgentCall::TaskWait(_))
                    && let Some(pending) = handler.pending(caller).await
                    && let Some(fields) = content.as_object_mut()
                {
                    fields.insert(
                        "pending".into(),
                        serde_json::to_value(pending).unwrap_or(Value::Null),
                    );
                }
                tool_result(content, false)
            }
            (Some(Err(error)), _) | (_, Err(error)) => tool_result(json!({ "error": error }), true),
            _ => tool_result(
                json!({ "error": invalid("Name a tool from tools/list.") }),
                true,
            ),
        }),
        _ => Err((-32601, "Method not found")),
    };
    rpc(StatusCode::OK, id, result)
}

/// The call a `tools/call` names, or the tool error for an unknown name or
/// arguments that do not fit its input schema.
fn tool_call(params: &Value) -> Option<Result<AgentCall, AgentCallError>> {
    let name = params.get("name")?.as_str()?;
    let arguments = match params.get("arguments") {
        None | Some(Value::Null) => json!({}),
        Some(arguments) => arguments.clone(),
    };
    Some(match name {
        "capabilities" => serde_json::from_value(arguments)
            .map(AgentCall::Capabilities)
            .map_err(unfit),
        "read_session" => serde_json::from_value(arguments)
            .map(AgentCall::ReadSession)
            .map_err(unfit),
        "wait" => serde_json::from_value(arguments)
            .map(AgentCall::Wait)
            .map_err(unfit),
        "stop_session" => serde_json::from_value(arguments)
            .map(AgentCall::StopSession)
            .map_err(unfit),
        "start_session" => serde_json::from_value(arguments)
            .map(AgentCall::StartSession)
            .map_err(unfit),
        "send_message" => serde_json::from_value(arguments)
            .map(AgentCall::SendMessage)
            .map_err(unfit),
        "delegate" => serde_json::from_value(arguments)
            .map(AgentCall::Delegate)
            .map_err(unfit),
        "task_status" => serde_json::from_value(arguments)
            .map(AgentCall::TaskStatus)
            .map_err(unfit),
        "task_cancel" => serde_json::from_value(arguments)
            .map(AgentCall::TaskCancel)
            .map_err(unfit),
        "task_answer" => serde_json::from_value(arguments)
            .map(AgentCall::TaskAnswer)
            .map_err(unfit),
        "update_progress" => serde_json::from_value(arguments)
            .map(AgentCall::UpdateProgress)
            .map_err(unfit),
        "task_wait" => serde_json::from_value(arguments)
            .map(AgentCall::TaskWait)
            .map_err(unfit),
        "extensions" => serde_json::from_value(arguments)
            .map(AgentCall::Extensions)
            .map_err(unfit),
        _ => Err(invalid(
            "There is no such tool. Name a tool from tools/list.",
        )),
    })
}

fn unfit(error: serde_json::Error) -> AgentCallError {
    invalid(&format!(
        "The arguments do not fit the tool's input schema: {error}."
    ))
}

fn invalid(message: &str) -> AgentCallError {
    AgentCallError::new(AgentErrorCode::InvalidRequest, message)
}

fn initialize(params: &Value, introduction: Option<String>) -> Value {
    let asked = params.get("protocolVersion").and_then(Value::as_str);
    let version = asked
        .filter(|asked| PROTOCOL_VERSIONS.contains(asked))
        .unwrap_or(PROTOCOL_VERSIONS[PROTOCOL_VERSIONS.len() - 1]);
    let mut result = json!({
        "protocolVersion": version,
        "capabilities": { "tools": { "listChanged": false } },
        "serverInfo": { "name": SERVER_NAME, "version": env!("CARGO_PKG_VERSION") },
    });
    if let Some(introduction) = introduction {
        result["instructions"] = Value::String(introduction);
    }
    result
}

/// The tools as the model sees them. Every description and schema is paid
/// for in each provider's context, so they stay short.
///
/// Claude Code keeps a server's tools out of the prompt until the model
/// looks them up, one more model request before the first call. The two
/// tools a delegation always needs are marked to load at once, as Claude
/// Code's own subagent tool is (measured on Haiku: about 530 tokens in each
/// request, against a request and about 2 s at the first use). The other
/// providers ignore the mark; their own lookup has no switch.
fn tools() -> Value {
    let always_loaded = json!({ "anthropic/alwaysLoad": true });
    let session = json!({ "type": "string", "description": "A Session id." });
    let turn = json!({ "type": "string", "description": "A Turn id; default: the active or latest Turn." });
    // The cap is the caller's provider's, as capabilities reports it.
    let timeout =
        json!({ "type": "integer", "minimum": 1, "description": "Capped; see capabilities." });
    let task = json!({
        "type": "object",
        "properties": { "task_id": { "type": "string", "description": "From delegate or a follow-up send_message." } },
        "required": ["task_id"],
        "additionalProperties": false,
    });
    json!([
        {
            "name": "capabilities",
            "description": "Your Session, providers, delegation and wait limits. Specify provider_instance for model efforts and defaults. Follow next_model_offset with that provider for more models.",
            "inputSchema": { "type": "object", "properties": {
                "provider_instance": { "type": "string" },
                "model_offset": { "type": "integer", "minimum": 0, "description": "Requires provider_instance." }
            }, "additionalProperties": false },
        },
        {
            "name": "read_session",
            "description": "A Session's state and its messages, oldest first, a page at a time.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "session_id": session,
                    "after": { "type": "string", "description": "The previous page’s next cursor or the message cursor supplied with a shortened report." },
                    "limit": { "type": "integer", "minimum": 1, "maximum": AGENT_READ_MAX_LIMIT },
                },
                "required": ["session_id"],
                "additionalProperties": false,
            },
        },
        {
            "name": "wait",
            "description": "Wait for another Session's Turn to settle. A timeout leaves the Turn running.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "session_id": session,
                    "turn_id": turn,
                    "timeout_seconds": timeout.clone(),
                },
                "required": ["session_id"],
                "additionalProperties": false,
            },
        },
        {
            "name": "stop_session",
            "description": "Stop another Session's active Turn, as the user's Stop does. task_cancel cancels a delegated task by ID.",
            "inputSchema": {
                "type": "object",
                "properties": { "session_id": session, "turn_id": turn },
                "required": ["session_id"],
                "additionalProperties": false,
            },
        },
        {
            "name": "start_session",
            "description": "Start an independent Session in your project with this first message. It has no delegated task or automatic result delivery. Permissions cannot exceed yours.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "message": { "type": "string", "maxLength": AGENT_MESSAGE_CHARACTERS },
                    "provider_instance": { "type": "string" },
                    "model": { "type": "string" },
                    "effort": { "type": "string", "description": "Optional. See capabilities with provider_instance for choices." },
                    "permission_level": { "type": "string", "description": "A runtime mode from capabilities." },
                    "title": { "type": "string", "maxLength": AGENT_TITLE_CHARACTERS },
                    "request_id": { "type": "string", "description": "Reuse the same ID for retries. Omit it to deduplicate identical calls only within this Turn." },
                },
                "required": ["message"],
                "additionalProperties": false,
            },
        },
        {
            "name": "send_message",
            "description": "Message an existing Session. Auto steers, starts a Turn or queues the message. Starting a Turn on your child after its task ends preserves context and returns a new task_id. A child can address its parent as 'parent'.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "session_id": session,
                    "message": { "type": "string" },
                    "mode": { "type": "string", "enum": ["auto", "queue", "steer"] },
                    "request_id": { "type": "string", "description": "Reuse the same ID for retries. Omit it to deduplicate identical calls only within this Turn." },
                },
                "required": ["session_id", "message"],
                "additionalProperties": false,
            },
        },
        {
            "name": "delegate",
            "description": "Start a child with the brief and optional role. It shares your folder but has no parent history. Include context and separate write ownership. Returns task_id and session_id. By default the call returns immediately. wait: true waits for a result, Request or timeout. The next field describes any required result confirmation.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "brief": { "type": "string" },
                    "provider_instance": { "type": "string" },
                    "model": { "type": "string" },
                    "effort": { "type": "string", "description": "Optional. See capabilities with provider_instance for choices." },
                    "permission_level": { "type": "string", "description": "Use read-only, auto or full-access where offered, no wider than your own. Ask (manual) cannot be delegated." },
                    "title": { "type": "string", "description": "2-4 words in the user's language naming subject and purpose, never just a provider." },
                    "role": { "type": "string", "enum": ["implementation", "research", "review", "design", "test", "general"] },
                    "request_id": { "type": "string", "description": "Reuse the same ID for retries. Omit it to deduplicate identical calls only within this Turn." },
                    "wait": { "type": "boolean" },
                },
                "required": ["brief"],
                "additionalProperties": false,
            },
            "_meta": always_loaded.clone(),
        },
        {
            "name": "task_status",
            "description": "A task you delegated: its status and, once ended, its result. Reading an ended result means it is not sent to you as a message.",
            "inputSchema": task.clone(),
        },
        {
            "name": "task_cancel",
            "description": "Cancel a task you delegated: its child Session stops and its result is not sent to you. An ended task keeps its result.",
            "inputSchema": task,
        },
        {
            "name": "task_answer",
            "description": "Answer your child's open Request using its task_id and request_id from a full notice, wait result or task_status. Leave truncated Requests to the user. Supply answers for a question or a listed decision for an approval (allow only at full access outside Plan). The user can answer first.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "task_id": { "type": "string" },
                    "request_id": { "type": "string" },
                    "decision": { "type": "string", "enum": ["allow", "deny"] },
                    "answers": {
                        "type": "array",
                        "items": {
                            "type": "object",
                            "properties": {
                                "question_id": { "type": "string" },
                                "option_ids": { "type": "array", "items": { "type": "string" } },
                                "text": { "type": "string" },
                            },
                            "required": ["question_id"],
                            "additionalProperties": false,
                        },
                    },
                },
                "required": ["task_id", "request_id"],
                "additionalProperties": false,
            },
        },
        {
            "name": "task_wait",
            "description": "Wait for tasks (default: running or unread) until one ends (all: true waits for all), a child asks a question or the call times out. Permission cards do not end the wait. Use task_answer only within your authority. Leave user-only decisions to the user. When next indicates confirmation is due, a task_wait call with only acknowledge confirms the listed task IDs received from task_wait or delegate this Turn. Unconfirmed results replay.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "acknowledge": { "type": "array", "items": { "type": "string" }, "minItems": 1, "maxItems": AGENT_WAITED_TASKS },
                    "task_ids": { "type": "array", "items": { "type": "string" }, "minItems": 1, "maxItems": AGENT_WAITED_TASKS },
                    "timeout_seconds": timeout,
                    "all": { "type": "boolean" },
                },
                "additionalProperties": false,
            },
            "_meta": always_loaded,
        },
        {
            "name": "update_progress",
            "description": "Show your full checklist for this Turn before starting multi-step work. Resend it as steps change and complete. At most one inProgress. Empty steps clear the list. Skip if using a native task tool or while native subagents run.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "steps": {
                        "type": "array", "maxItems": bytebite_code_contracts::TurnTasks::MAX_STEPS,
                        "items": {
                            "type": "object",
                            "properties": {
                                "text": { "type": "string", "minLength": 1, "maxLength": 512, "description": "Nonblank, at most 512 UTF-8 bytes." },
                                "status": { "type": "string", "enum": ["pending", "inProgress", "completed"] }
                            },
                            "required": ["text", "status"],
                            "additionalProperties": false
                        }
                    }
                },
                "required": ["steps"],
                "additionalProperties": false
            }
        },
        {
            "name": "extensions",
            "description": "List MCP servers across coding agents, or propose adding, switching or removing one. The user approves each change on a card. Never edit agent configuration files instead.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "action": { "type": "string", "enum": ["list", "add_server", "turn_on", "turn_off", "remove"] },
                    "name": { "type": "string", "description": "Short ID to add, or a name from list." },
                    "url": { "type": "string", "description": "add_server: the publisher's documented HTTPS endpoint, without keys." },
                    "harnesses": { "type": "array", "items": { "type": "string" }, "description": "Provider instances. Default: yours to add, all to change." },
                    "reason": { "type": "string", "description": "One sentence for the user, in their language." }
                },
                "required": ["action"],
                "additionalProperties": false
            }
        },
    ])
}

fn tool_result(content: Value, is_error: bool) -> Value {
    let text = content.to_string();
    let mut result = json!({
        "content": [{ "type": "text", "text": text }],
        "structuredContent": content,
    });
    if is_error {
        result["isError"] = Value::Bool(true);
    }
    result
}

fn rpc(code: StatusCode, id: Value, result: Result<Value, (i64, &str)>) -> Reply {
    let body = match result {
        Ok(result) => json!({ "jsonrpc": "2.0", "id": id, "result": result }),
        Err((error, message)) => json!({
            "jsonrpc": "2.0",
            "id": id,
            "error": { "code": error, "message": message },
        }),
    };
    json_reply(code, Bytes::from(body.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn start_session_schema_matches_agent_message_limits() {
        let tools = tools();
        let start = tools
            .as_array()
            .unwrap()
            .iter()
            .find(|tool| tool["name"] == "start_session")
            .unwrap();
        let properties = &start["inputSchema"]["properties"];
        assert_eq!(
            properties["message"]["maxLength"],
            json!(AGENT_MESSAGE_CHARACTERS)
        );
        assert_eq!(
            properties["title"]["maxLength"],
            json!(AGENT_TITLE_CHARACTERS)
        );
    }
}
