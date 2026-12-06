//! The agent endpoint over a real loopback socket, with a handler standing in
//! for the engine (GEN-300).
use async_trait::async_trait;
use serde_json::{Value, json};
use sphyrna_agent_endpoint::{AgentCallHandler, AgentEndpoint};
use sphyrna_contracts::agent_calls::{
    AgentCall, AgentCallFailure, AgentCaller, AgentCapabilities, AgentReply,
};
use std::net::SocketAddr;
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;
use tokio::sync::Notify;

const FIRST: &str = "bbc_first";
const SECOND: &str = "bbc_second";

#[derive(Default)]
struct Handler {
    /// Every request that reached the handler: token and whether it carried a call.
    seen: Mutex<Vec<(String, bool)>>,
    /// When set, a tool call waits here, as a slow engine would.
    hold: Option<Arc<Notify>>,
    entered: Notify,
}

#[async_trait]
impl AgentCallHandler for Handler {
    async fn handle(
        &self,
        token: &str,
        _client: SocketAddr,
        call: Option<AgentCall>,
    ) -> Result<Option<AgentReply>, AgentCallFailure> {
        self.seen
            .lock()
            .unwrap()
            .push((token.to_string(), call.is_some()));
        let session = match token {
            FIRST => "session-first",
            SECOND => "session-second",
            _ => return Err(AgentCallFailure::InvalidCredential),
        };
        let Some(AgentCall::Capabilities) = call else {
            return Ok(None);
        };
        if let Some(hold) = &self.hold {
            self.entered.notify_one();
            hold.notified().await;
        }
        Ok(Some(AgentReply::Capabilities(AgentCapabilities {
            caller: AgentCaller {
                session_id: session.into(),
                provider_instance: "default".into(),
                provider: "codex".into(),
                model: None,
                effort: None,
                runtime_mode: None,
                interaction_mode: None,
            },
            providers: vec![],
            wait_max_seconds: 50,
        })))
    }
}

struct Running {
    endpoint: Arc<AgentEndpoint>,
    handler: Arc<Handler>,
    served: tokio::task::JoinHandle<std::io::Result<()>>,
}

fn start(handler: Handler) -> Running {
    let endpoint = Arc::new(AgentEndpoint::bind().unwrap());
    let handler = Arc::new(handler);
    let served = tokio::spawn({
        let endpoint = endpoint.clone();
        let handler = handler.clone();
        async move { endpoint.serve(handler).await }
    });
    Running {
        endpoint,
        handler,
        served,
    }
}

impl Running {
    fn host(&self) -> String {
        self.endpoint
            .url()
            .trim_start_matches("http://")
            .trim_end_matches("/mcp")
            .to_string()
    }

    fn seen(&self) -> Vec<(String, bool)> {
        self.handler.seen.lock().unwrap().clone()
    }

    /// A request with the right Host, the given extra headers and body.
    fn request(&self, method: &str, headers: &[(&str, &str)], body: &str) -> String {
        let mut text = format!(
            "{method} /mcp HTTP/1.1\r\nHost: {}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n",
            self.host(),
            body.len()
        );
        for (name, value) in headers {
            text.push_str(&format!("{name}: {value}\r\n"));
        }
        text.push_str("\r\n");
        text.push_str(body);
        text
    }

    async fn send(&self, raw: &str) -> (u16, String, Option<Value>) {
        let mut stream = TcpStream::connect(self.host()).await.unwrap();
        // An early refusal can close the connection before the body is sent.
        let _ = stream.write_all(raw.as_bytes()).await;
        let mut response = Vec::new();
        let _ = tokio::time::timeout(Duration::from_secs(5), stream.read_to_end(&mut response))
            .await
            .expect("the endpoint answered");
        parse(&response)
    }

    async fn rpc(&self, token: &str, message: Value) -> (u16, String, Option<Value>) {
        let raw = self.request(
            "POST",
            &[("Authorization", &format!("Bearer {token}"))],
            &message.to_string(),
        );
        self.send(&raw).await
    }
}

fn parse(response: &[u8]) -> (u16, String, Option<Value>) {
    let text = String::from_utf8_lossy(response).to_string();
    let (head, body) = text.split_once("\r\n\r\n").unwrap_or((&text, ""));
    let code = head
        .split_whitespace()
        .nth(1)
        .and_then(|code| code.parse().ok())
        .unwrap_or(0);
    (code, head.to_string(), serde_json::from_str(body).ok())
}

fn call(id: u64, name: &str) -> Value {
    json!({"jsonrpc": "2.0", "id": id, "method": "tools/call", "params": {"name": name, "arguments": {}}})
}

#[tokio::test]
async fn requests_that_are_not_from_a_local_client_are_refused_before_the_credential() {
    let running = start(Handler::default());
    let body = call(1, "capabilities").to_string();
    let bearer = format!("Bearer {FIRST}");
    let wrong_host = running
        .request("POST", &[("Authorization", &bearer)], &body)
        .replace(
            &format!("Host: {}", running.host()),
            "Host: evil.example:80",
        );
    assert_eq!(running.send(&wrong_host).await.0, 403);
    let with_origin = running.request(
        "POST",
        &[("Authorization", &bearer), ("Origin", "http://127.0.0.1")],
        &body,
    );
    assert_eq!(running.send(&with_origin).await.0, 403);
    let wrong_path = running
        .request("POST", &[("Authorization", &bearer)], &body)
        .replace("POST /mcp", "POST /other");
    assert_eq!(running.send(&wrong_path).await.0, 404);
    // Antigravity sends GET without a credential and carries on after 405.
    let (code, head, _) = running.send(&running.request("GET", &[], "")).await;
    assert_eq!(code, 405);
    assert!(head.to_ascii_lowercase().contains("allow: post"), "{head}");
    assert_eq!(
        running.send(&running.request("DELETE", &[], "")).await.0,
        405
    );
    assert!(running.seen().is_empty());
}

#[tokio::test]
async fn a_missing_or_unknown_credential_gets_401_and_nothing_else() {
    let running = start(Handler::default());
    let body = call(1, "capabilities").to_string();
    let (code, head, reply) = running.send(&running.request("POST", &[], &body)).await;
    assert_eq!(code, 401);
    assert!(head.contains(r#"Bearer error="invalid_token""#), "{head}");
    assert_eq!(reply, Some(json!({"error": "invalid_credential"})));
    let basic = running.request("POST", &[("Authorization", "Basic abc")], &body);
    assert_eq!(running.send(&basic).await.0, 401);
    let (code, _, reply) = running.rpc("bbc_unknown", call(2, "capabilities")).await;
    assert_eq!(code, 401);
    assert_eq!(reply, Some(json!({"error": "invalid_credential"})));
    // The protocol's own requests need the credential too.
    let (code, ..) = running
        .rpc(
            "bbc_unknown",
            json!({"jsonrpc": "2.0", "id": 3, "method": "tools/list"}),
        )
        .await;
    assert_eq!(code, 401);
    assert_eq!(
        running.seen(),
        [
            ("bbc_unknown".to_string(), true),
            ("bbc_unknown".to_string(), false)
        ]
    );
}

#[tokio::test]
async fn an_oversized_body_gets_413_without_reaching_the_handler() {
    let running = start(Handler::default());
    let bearer = format!("Bearer {FIRST}");
    // Declared too long: refused from the header alone.
    let declared = running
        .request("POST", &[("Authorization", &bearer)], "{}")
        .replace("Content-Length: 2", "Content-Length: 1048577");
    assert_eq!(running.send(&declared).await.0, 413);
    // Sent in chunks with no declared length: refused once it passes the limit.
    let chunk = "x".repeat(64 * 1024);
    let mut chunked = format!(
        "POST /mcp HTTP/1.1\r\nHost: {}\r\nAuthorization: {bearer}\r\nTransfer-Encoding: chunked\r\nConnection: close\r\n\r\n",
        running.host()
    );
    for _ in 0..17 {
        chunked.push_str(&format!("{:x}\r\n{chunk}\r\n", chunk.len()));
    }
    chunked.push_str("0\r\n\r\n");
    assert_eq!(running.send(&chunked).await.0, 413);
    assert!(running.seen().is_empty());
}

#[tokio::test]
async fn two_credentials_are_answered_as_two_callers() {
    let running = start(Handler::default());
    for (token, session) in [(FIRST, "session-first"), (SECOND, "session-second")] {
        let (code, _, reply) = running.rpc(token, call(7, "capabilities")).await;
        assert_eq!(code, 200);
        let reply = reply.unwrap();
        assert_eq!(reply["id"], 7);
        let result = &reply["result"];
        assert_eq!(result["structuredContent"]["caller"]["session_id"], session);
        assert_eq!(result.get("isError"), None);
        let text: Value =
            serde_json::from_str(result["content"][0]["text"].as_str().unwrap()).unwrap();
        assert_eq!(text, result["structuredContent"]);
    }
}

#[tokio::test]
async fn the_protocol_requests_are_answered_for_an_accepted_credential() {
    let running = start(Handler::default());
    let (code, _, reply) = running
        .rpc(
            FIRST,
            json!({"jsonrpc": "2.0", "id": 1, "method": "initialize",
                   "params": {"protocolVersion": "2025-06-18", "capabilities": {}}}),
        )
        .await;
    assert_eq!(code, 200);
    let result = &reply.unwrap()["result"];
    assert_eq!(result["protocolVersion"], "2025-06-18");
    assert_eq!(result["serverInfo"]["name"], "bytebite-code");
    let (_, _, reply) = running
        .rpc(
            FIRST,
            json!({"jsonrpc": "2.0", "id": 2, "method": "initialize",
                   "params": {"protocolVersion": "2099-01-01"}}),
        )
        .await;
    assert_eq!(reply.unwrap()["result"]["protocolVersion"], "2025-11-25");

    let (code, head, reply) = running
        .rpc(
            FIRST,
            json!({"jsonrpc": "2.0", "method": "notifications/initialized"}),
        )
        .await;
    assert_eq!(code, 202, "{head}");
    assert_eq!(reply, None);

    let (_, _, reply) = running
        .rpc(
            FIRST,
            json!({"jsonrpc": "2.0", "id": 3, "method": "tools/list"}),
        )
        .await;
    let tools = reply.unwrap()["result"]["tools"].clone();
    assert_eq!(tools[0]["name"], "capabilities");

    let (_, _, reply) = running
        .rpc(FIRST, json!({"jsonrpc": "2.0", "id": 4, "method": "ping"}))
        .await;
    assert_eq!(reply.unwrap()["result"], json!({}));

    let (code, _, reply) = running
        .rpc(
            FIRST,
            json!({"jsonrpc": "2.0", "id": 5, "method": "server/discover"}),
        )
        .await;
    assert_eq!(code, 200);
    assert_eq!(reply.unwrap()["error"]["code"], -32601);

    let (_, _, reply) = running.rpc(FIRST, call(6, "no_such_tool")).await;
    let result = &reply.unwrap()["result"];
    assert_eq!(result["isError"], true);
    assert_eq!(
        result["structuredContent"]["error"]["code"],
        "invalid_request"
    );

    let raw = running.request(
        "POST",
        &[("Authorization", &format!("Bearer {FIRST}"))],
        "{not json",
    );
    let (code, _, reply) = running.send(&raw).await;
    assert_eq!(code, 400);
    assert_eq!(reply.unwrap()["error"]["code"], -32700);
}

#[tokio::test]
async fn close_drops_calls_in_flight_and_refuses_new_connections() {
    let hold = Arc::new(Notify::new());
    let running = start(Handler {
        hold: Some(hold.clone()),
        ..Handler::default()
    });
    let host = running.host();
    let raw = running.request(
        "POST",
        &[("Authorization", &format!("Bearer {FIRST}"))],
        &call(1, "capabilities").to_string(),
    );
    let mut stream = TcpStream::connect(&host).await.unwrap();
    stream.write_all(raw.as_bytes()).await.unwrap();
    running.handler.entered.notified().await;

    running.endpoint.close();
    tokio::time::timeout(Duration::from_secs(5), running.served)
        .await
        .expect("serving ended after close")
        .unwrap()
        .unwrap();
    // The held call was dropped: the connection ends with no response.
    let mut response = Vec::new();
    let read = tokio::time::timeout(Duration::from_secs(5), stream.read_to_end(&mut response))
        .await
        .expect("the dropped connection closed");
    assert!(read.is_err() || response.is_empty(), "{response:?}");
    assert!(TcpStream::connect(&host).await.is_err());
}
