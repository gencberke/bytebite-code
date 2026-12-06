//! MCP's JSON-RPC over one request and one JSON response: `initialize`,
//! `ping`, `tools/list` and `tools/call`, notifications answered `202`, and
//! the tool definitions the model sees.
use crate::AgentCallHandler;
use crate::request_checks::{Reply, closing, json_reply, status, unauthorized};
use bytes::Bytes;
use hyper::StatusCode;
use serde_json::{Value, json};
use sphyrna_contracts::agent_calls::{AgentCall, AgentCallError, AgentCallFailure, AgentErrorCode};
use std::net::SocketAddr;

/// The name providers see for this server.
pub(crate) const SERVER_NAME: &str = "bytebite-code";

/// Protocol versions answered as asked, oldest first; anything else gets the newest.
const PROTOCOL_VERSIONS: [&str; 4] = ["2024-11-05", "2025-03-26", "2025-06-18", "2025-11-25"];

/// Answer one request whose credential the handler has already admitted.
pub(crate) async fn respond(
    handler: &dyn AgentCallHandler,
    token: &str,
    client: SocketAddr,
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
    // The full acceptance, with the attachment check: the tool call itself,
    // or the credential alone for the protocol's own requests.
    let accepted = handler
        .handle(
            token,
            client,
            tool.as_ref().and_then(|tool| tool.clone().ok()),
        )
        .await;
    let answer = match accepted {
        Err(AgentCallFailure::InvalidCredential) => return closing(unauthorized()),
        Err(AgentCallFailure::Refused(error)) => Err(error),
        Ok(reply) => Ok(reply),
    };
    let result = match method {
        "initialize" => Ok(initialize(&message["params"])),
        "ping" => Ok(json!({})),
        "tools/list" => Ok(json!({ "tools": tools() })),
        "tools/call" => Ok(match (tool, answer) {
            (Some(Ok(_)), Ok(Some(reply))) => {
                let content = serde_json::to_value(reply).unwrap_or(Value::Null);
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

/// The call a `tools/call` names, or the tool error for an unknown name.
fn tool_call(params: &Value) -> Option<Result<AgentCall, AgentCallError>> {
    let name = params.get("name")?.as_str()?;
    Some(match name {
        "capabilities" => Ok(AgentCall::Capabilities),
        _ => Err(invalid(
            "There is no such tool. Name a tool from tools/list.",
        )),
    })
}

fn invalid(message: &str) -> AgentCallError {
    AgentCallError {
        code: AgentErrorCode::InvalidRequest,
        message: message.into(),
        retryable: false,
    }
}

fn initialize(params: &Value) -> Value {
    let asked = params.get("protocolVersion").and_then(Value::as_str);
    let version = asked
        .filter(|asked| PROTOCOL_VERSIONS.contains(asked))
        .unwrap_or(PROTOCOL_VERSIONS[PROTOCOL_VERSIONS.len() - 1]);
    json!({
        "protocolVersion": version,
        "capabilities": { "tools": { "listChanged": false } },
        "serverInfo": { "name": SERVER_NAME, "version": env!("CARGO_PKG_VERSION") },
    })
}

fn tools() -> Value {
    json!([{
        "name": "capabilities",
        "description": "Who you are to ByteBite Code, and which providers and models can run work.",
        "inputSchema": { "type": "object", "properties": {}, "additionalProperties": false },
    }])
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
