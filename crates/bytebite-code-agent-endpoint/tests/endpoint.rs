//! The agent endpoint over a real loopback socket, with a handler standing in
//! for the engine (GEN-300).
use async_trait::async_trait;
use bytebite_code_agent_endpoint::{AgentCallHandler, AgentEndpoint, EndpointLimits};
use bytebite_code_contracts::agent_calls::{
    AgentAdmissionReason, AgentCall, AgentCallError, AgentCallFailure, AgentCaller,
    AgentCapabilities, AgentDecision, AgentDelegationLimits, AgentErrorCode, AgentPending,
    AgentQuestionAnswer, AgentReply, AgentSendMode, AgentTaskRole, TaskAnswerCall, TaskWaitCall,
    WaitCall,
};
use serde_json::{Value, json};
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
    /// Every token the gate was asked about.
    admitted: Mutex<Vec<String>>,
    /// Every request that reached the answer: token and whether it carried a call.
    seen: Mutex<Vec<(String, bool)>>,
    /// When set, a tool call waits here, as a slow engine would.
    hold: Option<Arc<Notify>>,
    entered: Notify,
    /// When set, the gate waits here, as a slow origin lookup would.
    hold_gate: Option<Arc<Notify>>,
    at_gate: Notify,
    /// Every tool call that reached the answer.
    calls: Mutex<Vec<AgentCall>>,
    /// Told when a held call's future is dropped.
    dropped: Arc<Notify>,
}

/// Tells its `Notify` when the future holding it is dropped.
struct OnDrop(Arc<Notify>);

impl Drop for OnDrop {
    fn drop(&mut self) {
        self.0.notify_one();
    }
}

#[async_trait]
impl AgentCallHandler for Handler {
    type Caller = String;

    async fn accept(&self, token: &str, _client: SocketAddr) -> Option<String> {
        self.admitted.lock().unwrap().push(token.to_string());
        if let Some(hold) = &self.hold_gate {
            self.at_gate.notify_one();
            hold.notified().await;
        }
        (token == FIRST || token == SECOND).then(|| token.to_string())
    }

    async fn handle(
        &self,
        token: &String,
        call: Option<AgentCall>,
    ) -> Result<Option<AgentReply>, AgentCallFailure> {
        self.seen
            .lock()
            .unwrap()
            .push((token.clone(), call.is_some()));
        let session = match token.as_str() {
            FIRST => "session-first",
            SECOND => "session-second",
            _ => return Err(AgentCallFailure::InvalidCredential),
        };
        let Some(call) = call else {
            return Ok(None);
        };
        self.calls.lock().unwrap().push(call.clone());
        if let Some(hold) = &self.hold {
            let _dropped = OnDrop(self.dropped.clone());
            self.entered.notify_one();
            hold.notified().await;
        }
        // A wait names the error code its answer should be.
        if let AgentCall::Wait(WaitCall { session_id, .. }) = &call {
            let code: AgentErrorCode =
                serde_json::from_value(json!(session_id)).expect("a test names an error code");
            return Err(AgentCallFailure::Refused(AgentCallError {
                code,
                message: "refused".into(),
                retryable: code == AgentErrorCode::EndpointError,
                reason: (code == AgentErrorCode::NotAdmitted)
                    .then_some(AgentAdmissionReason::ProviderUpdating),
            }));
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
            delegation: AgentDelegationLimits {
                can_delegate: true,
                depth: 0,
                max_depth: 1,
                running_tasks: 0,
                max_running_tasks: 8,
            },
        })))
    }

    async fn introduction(&self, token: &String) -> Option<String> {
        (token == SECOND).then(|| "You are session-second.".to_string())
    }

    async fn pending(&self, token: &String) -> Option<AgentPending> {
        (token == SECOND).then(|| AgentPending {
            ended_task_ids: vec!["task-ended".into()],
            asking_task_ids: vec![],
            next: "Call task_wait: it returns these at once.".into(),
        })
    }
}

struct Running {
    endpoint: Arc<AgentEndpoint>,
    handler: Arc<Handler>,
    served: tokio::task::JoinHandle<std::io::Result<()>>,
}

fn start(handler: Handler) -> Running {
    start_with(handler, EndpointLimits::default())
}

fn start_with(handler: Handler, limits: EndpointLimits) -> Running {
    let endpoint = Arc::new(AgentEndpoint::bind_with(limits).unwrap());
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

    fn admitted(&self) -> Vec<String> {
        self.handler.admitted.lock().unwrap().clone()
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
    // Refused at the gate: nothing reached the answer.
    assert_eq!(running.admitted(), ["bbc_unknown", "bbc_unknown"]);
    assert!(running.seen().is_empty());
}

// Open defect on Windows (W3): a refusal closes the connection with the unread body
// still queued, Windows resets it, and the client loses the 401 (reads WSAECONNABORTED).
#[cfg(unix)]
#[tokio::test]
async fn an_oversized_body_is_refused_after_the_credential_and_never_reaches_the_handler() {
    // One rule for declared and chunked bodies alike: the credential first
    // (401 without one), then the size (413), before any call is made.
    let running = start(Handler::default());
    let bearer = format!("Bearer {FIRST}");
    let declared = |headers: &[(&str, &str)]| {
        running
            .request("POST", headers, "{}")
            .replace("Content-Length: 2", "Content-Length: 1048577")
    };
    assert_eq!(running.send(&declared(&[])).await.0, 401);
    assert_eq!(
        running
            .send(&declared(&[("Authorization", &bearer)]))
            .await
            .0,
        413
    );
    let chunk = "x".repeat(64 * 1024);
    let chunked = |authorization: &str| {
        let mut text = format!(
            "POST /mcp HTTP/1.1\r\nHost: {}\r\n{authorization}Transfer-Encoding: chunked\r\nConnection: close\r\n\r\n",
            running.host()
        );
        for _ in 0..17 {
            text.push_str(&format!("{:x}\r\n{chunk}\r\n", chunk.len()));
        }
        text.push_str("0\r\n\r\n");
        text
    };
    assert_eq!(running.send(&chunked("")).await.0, 401);
    let authorized = format!("Authorization: {bearer}\r\n");
    assert_eq!(running.send(&chunked(&authorized)).await.0, 413);
    assert!(running.seen().is_empty());
}

#[tokio::test]
async fn an_unknown_credential_is_refused_before_its_body_is_read() {
    let running = start(Handler::default());
    // A body is declared but never sent: only a refusal from the headers
    // alone can answer before the body read limit.
    let raw = running
        .request("POST", &[("Authorization", "Bearer bbc_unknown")], "")
        .replace("Content-Length: 0", "Content-Length: 100000");
    let started = std::time::Instant::now();
    let (code, head, _) = running.send(&raw).await;
    assert_eq!(code, 401);
    assert!(started.elapsed() < Duration::from_secs(5));
    assert!(
        head.to_ascii_lowercase().contains("connection: close"),
        "{head}"
    );
    assert_eq!(running.admitted(), ["bbc_unknown"]);
    assert!(running.seen().is_empty());
}

#[tokio::test]
async fn a_stalled_body_is_dropped_after_the_body_read_limit() {
    let running = start_with(
        Handler::default(),
        EndpointLimits {
            body_read: Duration::from_millis(200),
            ..EndpointLimits::default()
        },
    );
    let raw = running
        .request(
            "POST",
            &[("Authorization", &format!("Bearer {FIRST}"))],
            "{\"jsonrpc\"",
        )
        .replace("Content-Length: 10", "Content-Length: 100");
    let (code, head, _) = running.send(&raw).await;
    assert_eq!(code, 408, "{head}");
    assert!(running.seen().is_empty());
}

#[tokio::test]
async fn admitted_connections_over_the_cap_keep_their_slots_and_new_clients_wait() {
    let hold = Arc::new(Notify::new());
    let running = start_with(
        Handler {
            hold: Some(hold.clone()),
            ..Handler::default()
        },
        EndpointLimits {
            connections: 1,
            ..EndpointLimits::default()
        },
    );
    let raw = running.request(
        "POST",
        &[("Authorization", &format!("Bearer {FIRST}"))],
        &call(1, "capabilities").to_string(),
    );
    // The only slot, held by an admitted agent whose call is still running.
    let mut holder = TcpStream::connect(running.host()).await.unwrap();
    holder.write_all(raw.as_bytes()).await.unwrap();
    running.handler.entered.notified().await;
    let mut waiting = TcpStream::connect(running.host()).await.unwrap();
    waiting.write_all(raw.as_bytes()).await.unwrap();
    let mut response = Vec::new();
    let early = tokio::time::timeout(
        Duration::from_millis(300),
        waiting.read_to_end(&mut response),
    )
    .await;
    assert!(early.is_err(), "answered over the cap: {response:?}");
    // The holder finishes and closes; the waiting client is answered then.
    hold.notify_one();
    let mut held = Vec::new();
    holder.read_to_end(&mut held).await.unwrap();
    assert_eq!(parse(&held).0, 200);
    running.handler.entered.notified().await;
    hold.notify_one();
    tokio::time::timeout(Duration::from_secs(5), waiting.read_to_end(&mut response))
        .await
        .expect("answered once the slot freed")
        .unwrap();
    assert_eq!(parse(&response).0, 200);
}

/// Connections that never present an admitted credential cannot keep an agent
/// waiting: a new client takes the slot of the oldest of them (GEN-309).
#[tokio::test]
async fn clients_without_a_credential_cannot_keep_an_agent_out() {
    let running = start_with(
        Handler::default(),
        EndpointLimits {
            connections: 2,
            ..EndpointLimits::default()
        },
    );
    // Every slot, held by clients that trickle their headers and never finish.
    let mut stalled = Vec::new();
    for _ in 0..2 {
        let mut stream = TcpStream::connect(running.host()).await.unwrap();
        stream.write_all(b"POST /mcp HTTP/1.1\r\n").await.unwrap();
        stalled.push(stream);
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    let (code, _, reply) = tokio::time::timeout(
        Duration::from_secs(2),
        running.rpc(FIRST, call(1, "capabilities")),
    )
    .await
    .expect("the agent is answered without waiting for a slot");
    assert_eq!(code, 200);
    assert!(reply.is_some());
    // The oldest stalled connection gave up its slot; the newer one still waits.
    let mut byte = [0; 1];
    let oldest = tokio::time::timeout(Duration::from_secs(1), stalled[0].read(&mut byte))
        .await
        .expect("the oldest stalled connection was closed");
    assert!(matches!(oldest, Ok(0) | Err(_)), "{oldest:?}");
    let newer = tokio::time::timeout(Duration::from_millis(300), stalled[1].read(&mut byte)).await;
    assert!(newer.is_err(), "the newer stalled connection stays open");
}

/// Under normal load no slot is ever short, yet finished connections still
/// leave the listener's list: it stays bounded by the open ones however many
/// clients came and went (GEN-309, second outside review item 3).
#[tokio::test]
async fn finished_connections_leave_the_list_as_new_clients_arrive() {
    let running = start(Handler::default());
    for id in 0..200 {
        let (code, _, _) = running.rpc(FIRST, call(id, "capabilities")).await;
        assert_eq!(code, 200);
    }
    let tracked = running.endpoint.tracked_connections();
    assert!(tracked < 10, "{tracked} connections kept after 200 closed");
}

/// A new client never closes a connection whose first request is still at
/// the gate: an agent's own new connection keeps its slot (GEN-309).
#[tokio::test]
async fn a_connection_at_the_gate_keeps_its_slot_when_a_new_client_arrives() {
    let hold = Arc::new(Notify::new());
    let running = start_with(
        Handler {
            hold_gate: Some(hold.clone()),
            ..Handler::default()
        },
        EndpointLimits {
            connections: 1,
            fresh_grace: Duration::ZERO,
            ..EndpointLimits::default()
        },
    );
    let raw = running.request(
        "POST",
        &[("Authorization", &format!("Bearer {FIRST}"))],
        &call(1, "capabilities").to_string(),
    );
    let mut agent = TcpStream::connect(running.host()).await.unwrap();
    agent.write_all(raw.as_bytes()).await.unwrap();
    running.handler.at_gate.notified().await;
    // A client without a credential arrives while every slot is taken.
    let _newcomer = TcpStream::connect(running.host()).await.unwrap();
    tokio::time::sleep(Duration::from_millis(200)).await;
    hold.notify_one();
    let mut response = Vec::new();
    tokio::time::timeout(Duration::from_secs(5), agent.read_to_end(&mut response))
        .await
        .expect("the agent was answered")
        .unwrap();
    assert_eq!(parse(&response).0, 200, "{response:?}");
}

/// A connection younger than the grace keeps its slot, so an agent's request,
/// which follows its connection at once, reaches the gate first (GEN-309).
#[tokio::test]
async fn a_new_connection_keeps_its_slot_for_the_grace() {
    let running = start_with(
        Handler::default(),
        EndpointLimits {
            connections: 1,
            fresh_grace: Duration::from_millis(500),
            ..EndpointLimits::default()
        },
    );
    let mut fresh = TcpStream::connect(running.host()).await.unwrap();
    let started = std::time::Instant::now();
    let (code, ..) = tokio::time::timeout(
        Duration::from_secs(5),
        running.rpc(FIRST, call(1, "capabilities")),
    )
    .await
    .expect("answered once the grace passed");
    assert_eq!(code, 200);
    assert!(
        started.elapsed() >= Duration::from_millis(400),
        "took the slot after {:?}",
        started.elapsed()
    );
    let mut byte = [0; 1];
    let gone = tokio::time::timeout(Duration::from_secs(1), fresh.read(&mut byte))
        .await
        .expect("the connection past its grace was closed");
    assert!(matches!(gone, Ok(0) | Err(_)), "{gone:?}");
}

/// An admitted connection kept alive between calls, as an agent's HTTP
/// client keeps it, gives its slot to a new client once idle past its
/// grace, rather than keeping every new agent out until the header read
/// limit (sixth outside review).
#[tokio::test]
async fn an_idle_kept_alive_connection_gives_its_slot_to_a_new_client() {
    let running = start_with(
        Handler::default(),
        EndpointLimits {
            connections: 1,
            idle_grace: Duration::from_millis(300),
            ..EndpointLimits::default()
        },
    );
    let body = call(1, "capabilities").to_string();
    let kept = format!(
        "POST /mcp HTTP/1.1\r\nHost: {}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nAuthorization: Bearer {FIRST}\r\n\r\n{body}",
        running.host(),
        body.len()
    );
    let mut idle = TcpStream::connect(running.host()).await.unwrap();
    idle.write_all(kept.as_bytes()).await.unwrap();
    // Its answer, read without waiting for the connection to close.
    let mut answer = Vec::new();
    let mut chunk = [0; 4096];
    while !String::from_utf8_lossy(&answer).contains("\"result\"") {
        let read = tokio::time::timeout(Duration::from_secs(5), idle.read(&mut chunk))
            .await
            .expect("answered")
            .unwrap();
        assert!(read > 0, "closed after one call");
        answer.extend_from_slice(&chunk[..read]);
    }
    assert_eq!(parse(&answer).0, 200);

    let started = std::time::Instant::now();
    let (code, ..) = tokio::time::timeout(
        Duration::from_secs(5),
        running.rpc(FIRST, call(2, "capabilities")),
    )
    .await
    .expect("answered once the idle connection's grace passed");
    assert_eq!(code, 200);
    assert!(
        started.elapsed() >= Duration::from_millis(200),
        "took the slot after {:?}",
        started.elapsed()
    );
    let gone = tokio::time::timeout(Duration::from_secs(1), idle.read(&mut chunk))
        .await
        .expect("the idle connection was closed");
    assert!(matches!(gone, Ok(0) | Err(_)), "{gone:?}");
}

/// While every slot holds an admitted connection, a new client waits for at
/// most the header read limit and is then closed unanswered (GEN-309).
#[tokio::test]
async fn a_client_waiting_for_an_admitted_slot_is_closed_after_the_header_limit() {
    let hold = Arc::new(Notify::new());
    let running = start_with(
        Handler {
            hold: Some(hold.clone()),
            ..Handler::default()
        },
        EndpointLimits {
            connections: 1,
            header_read: Duration::from_millis(500),
            ..EndpointLimits::default()
        },
    );
    let raw = running.request(
        "POST",
        &[("Authorization", &format!("Bearer {FIRST}"))],
        &call(1, "capabilities").to_string(),
    );
    let mut holder = TcpStream::connect(running.host()).await.unwrap();
    holder.write_all(raw.as_bytes()).await.unwrap();
    running.handler.entered.notified().await;
    let mut waiting = TcpStream::connect(running.host()).await.unwrap();
    waiting.write_all(raw.as_bytes()).await.unwrap();
    let mut response = Vec::new();
    let closed = tokio::time::timeout(Duration::from_secs(3), waiting.read_to_end(&mut response))
        .await
        .expect("the waiting client was closed");
    assert!(
        closed.is_err() || response.is_empty(),
        "answered over the cap: {response:?}"
    );
    // The admitted call is still served.
    hold.notify_one();
    let mut held = Vec::new();
    holder.read_to_end(&mut held).await.unwrap();
    assert_eq!(parse(&held).0, 200);
}

#[tokio::test]
async fn a_tools_call_without_an_id_runs_nothing() {
    let running = start(Handler::default());
    let (code, _, reply) = running
        .rpc(
            FIRST,
            json!({"jsonrpc": "2.0", "method": "tools/call", "params": {"name": "capabilities"}}),
        )
        .await;
    assert_eq!(code, 202);
    assert_eq!(reply, None);
    assert!(running.seen().is_empty(), "{:?}", running.seen());
}

#[tokio::test]
async fn duplicate_host_or_authorization_headers_are_refused() {
    let running = start(Handler::default());
    let body = call(1, "capabilities").to_string();
    let bearer = format!("Bearer {FIRST}");
    let two_hosts = running.request(
        "POST",
        &[("Authorization", &bearer), ("Host", "evil.example")],
        &body,
    );
    assert_eq!(running.send(&two_hosts).await.0, 403);
    let two_credentials = running.request(
        "POST",
        &[
            ("Authorization", &bearer),
            ("Authorization", "Bearer bbc_second"),
        ],
        &body,
    );
    assert_eq!(running.send(&two_credentials).await.0, 401);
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

/// What waits for a caller's agent rides in the reply of any tool but
/// `task_wait`, which reports it itself, and never in a refusal.
#[tokio::test]
async fn a_tools_reply_names_what_waits_for_its_caller() {
    let running = start(Handler::default());
    let pending = |reply: Option<Value>| {
        reply.unwrap()["result"]["structuredContent"]
            .get("pending")
            .cloned()
    };
    let (_, _, reply) = running.rpc(FIRST, call(1, "capabilities")).await;
    assert_eq!(pending(reply), None);
    let (_, _, reply) = running.rpc(SECOND, call(1, "capabilities")).await;
    let result = reply.clone().unwrap()["result"].clone();
    assert_eq!(
        pending(reply),
        Some(json!({"ended_task_ids": ["task-ended"],
                    "next": "Call task_wait: it returns these at once."}))
    );
    let text: Value = serde_json::from_str(result["content"][0]["text"].as_str().unwrap()).unwrap();
    assert_eq!(text, result["structuredContent"]);
    let (_, _, reply) = running.rpc(SECOND, call(2, "task_wait")).await;
    assert_eq!(pending(reply), None);
    let refused = json!({"jsonrpc": "2.0", "id": 3, "method": "tools/call",
        "params": {"name": "wait", "arguments": {"session_id": "session_not_found"}}});
    let (_, _, reply) = running.rpc(SECOND, refused).await;
    let result = &reply.unwrap()["result"];
    assert_eq!(result["isError"], true);
    assert_eq!(result["structuredContent"].get("pending"), None);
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
    assert_eq!(result.get("instructions"), None);
    // Each caller is told where it runs in its own words.
    let (_, _, reply) = running
        .rpc(
            SECOND,
            json!({"jsonrpc": "2.0", "id": 1, "method": "initialize",
                   "params": {"protocolVersion": "2025-06-18", "capabilities": {}}}),
        )
        .await;
    assert_eq!(
        reply.unwrap()["result"]["instructions"],
        "You are session-second."
    );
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
    let names: Vec<_> = tools
        .as_array()
        .unwrap()
        .iter()
        .map(|tool| tool["name"].as_str().unwrap().to_string())
        .collect();
    assert_eq!(
        names,
        [
            "capabilities",
            "read_session",
            "wait",
            "stop_session",
            "start_session",
            "send_message",
            "delegate",
            "task_status",
            "task_cancel",
            "task_answer",
            "task_wait",
            "update_progress"
        ]
    );
    // The two tools a delegation always needs are in the prompt from the
    // start where the provider would otherwise have the model look them up.
    let loaded: Vec<_> = tools
        .as_array()
        .unwrap()
        .iter()
        .filter(|tool| tool["_meta"]["anthropic/alwaysLoad"] == true)
        .map(|tool| tool["name"].as_str().unwrap())
        .collect();
    assert_eq!(loaded, ["delegate", "task_wait"]);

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
    // The held call was dropped, holding nothing: the connection ends with
    // no response.
    tokio::time::timeout(Duration::from_secs(5), running.handler.dropped.notified())
        .await
        .expect("the call in flight was dropped when the endpoint closed");
    let mut response = Vec::new();
    let read = tokio::time::timeout(Duration::from_secs(5), stream.read_to_end(&mut response))
        .await
        .expect("the dropped connection closed");
    assert!(read.is_err() || response.is_empty(), "{response:?}");
    assert!(TcpStream::connect(&host).await.is_err());
}

/// A provider that stops a call closes its connection; the call's future is
/// dropped then, which is how a `wait` learns to end and let go (GEN-300).
#[tokio::test]
async fn a_client_that_goes_away_drops_its_call() {
    let hold = Arc::new(Notify::new());
    let running = start(Handler {
        hold: Some(hold.clone()),
        ..Handler::default()
    });
    let raw = running.request(
        "POST",
        &[("Authorization", &format!("Bearer {FIRST}"))],
        &call(1, "capabilities").to_string(),
    );
    let mut stream = TcpStream::connect(running.host()).await.unwrap();
    stream.write_all(raw.as_bytes()).await.unwrap();
    running.handler.entered.notified().await;
    drop(stream);
    tokio::time::timeout(Duration::from_secs(5), running.handler.dropped.notified())
        .await
        .expect("the call was dropped when its client went away");
}

fn tool_call(id: u64, name: &str, arguments: Value) -> Value {
    json!({"jsonrpc": "2.0", "id": id, "method": "tools/call",
           "params": {"name": name, "arguments": arguments}})
}

#[tokio::test]
async fn every_refusal_is_a_tool_error_with_its_code() {
    let running = start(Handler::default());
    for code in [
        "invalid_request",
        "caller_not_active",
        "session_not_found",
        "turn_not_found",
        "provider_unavailable",
        "model_unavailable",
        "permission_escalation_denied",
        "not_admitted",
        "request_conflict",
        "no_active_turn",
        "endpoint_error",
        "session_archived",
        "not_steerable",
    ] {
        let (status, _, reply) = running
            .rpc(FIRST, tool_call(1, "wait", json!({"session_id": code})))
            .await;
        assert_eq!(status, 200);
        let result = &reply.unwrap()["result"];
        assert_eq!(result["isError"], true, "{code}");
        let error = &result["structuredContent"]["error"];
        assert_eq!(error["code"], code);
        assert_eq!(error["retryable"], code == "endpoint_error");
        if code == "not_admitted" {
            assert_eq!(error["reason"], "provider_updating");
        } else {
            assert_eq!(error.get("reason"), None);
        }
        let text: Value =
            serde_json::from_str(result["content"][0]["text"].as_str().unwrap()).unwrap();
        assert_eq!(text, result["structuredContent"]);
    }
}

#[tokio::test]
async fn capabilities_accepts_a_catalog_page_and_rejects_invalid_offsets() {
    let running = start(Handler::default());
    let (_, _, reply) = running
        .rpc(
            FIRST,
            tool_call(
                1,
                "capabilities",
                json!({"provider_instance":"second","model_offset":8}),
            ),
        )
        .await;
    assert_eq!(reply.unwrap()["result"].get("isError"), None);
    let (_, _, reply) = running
        .rpc(
            FIRST,
            tool_call(2, "capabilities", json!({"model_offset":-1})),
        )
        .await;
    assert_eq!(reply.unwrap()["result"]["isError"], true);
    let calls = running.handler.calls.lock().unwrap();
    assert!(
        matches!(calls.as_slice(), [AgentCall::Capabilities(query)] if query.provider_instance.as_deref()==Some("second") && query.model_offset==Some(8))
    );
}

#[tokio::test]
async fn tool_arguments_reach_the_handler_and_unfit_ones_are_refused_before_it() {
    let running = start(Handler::default());
    let (_, _, reply) = running
        .rpc(
            FIRST,
            tool_call(
                1,
                "read_session",
                json!({"session_id": "s", "after": "4", "limit": 5}),
            ),
        )
        .await;
    assert_eq!(reply.unwrap()["result"].get("isError"), None);
    let (_, _, reply) = running
        .rpc(
            FIRST,
            tool_call(
                1,
                "send_message",
                json!({"session_id": "t", "message": "Hello", "mode": "steer", "request_id": "r"}),
            ),
        )
        .await;
    assert_eq!(reply.unwrap()["result"].get("isError"), None);
    let (_, _, reply) = running
        .rpc(
            FIRST,
            tool_call(
                1,
                "delegate",
                json!({"brief": "Review it", "role": "review", "title": "Review", "request_id": "d", "wait": true}),
            ),
        )
        .await;
    assert_eq!(reply.unwrap()["result"].get("isError"), None);
    for name in ["task_status", "task_cancel"] {
        let (_, _, reply) = running
            .rpc(FIRST, tool_call(1, name, json!({"task_id": "k"})))
            .await;
        assert_eq!(reply.unwrap()["result"].get("isError"), None);
    }
    for arguments in [
        json!({"task_id": "k", "request_id": "q", "answers": [{"question_id": "a", "option_ids": ["o"]}, {"question_id": "b", "text": "Mine"}]}),
        json!({"task_id": "k", "request_id": "p", "decision": "deny"}),
    ] {
        let (_, _, reply) = running
            .rpc(FIRST, tool_call(1, "task_answer", arguments))
            .await;
        assert_eq!(reply.unwrap()["result"].get("isError"), None);
    }
    let (_, _, reply) = running
        .rpc(
            FIRST,
            tool_call(
                1,
                "task_wait",
                json!({"task_ids": ["k"], "timeout_seconds": 5, "all": true}),
            ),
        )
        .await;
    assert_eq!(reply.unwrap()["result"].get("isError"), None);
    let (_, _, reply) = running
        .rpc(
            FIRST,
            tool_call(1, "task_wait", json!({"acknowledge": ["k"]})),
        )
        .await;
    assert_eq!(reply.unwrap()["result"].get("isError"), None);
    for (name, arguments) in [
        ("read_session", json!({})),
        ("read_session", json!({"session_id": "s", "extra": true})),
        ("wait", json!({"session_id": 7})),
        ("send_message", json!({"session_id": "t"})),
        (
            "send_message",
            json!({"session_id": "t", "message": "Hello", "mode": "now"}),
        ),
        ("delegate", json!({"title": "No brief"})),
        ("delegate", json!({"brief": "b", "role": "boss"})),
        ("task_status", json!({})),
        ("task_wait", json!({"task_ids": "k"})),
        ("task_wait", json!({"timeout_seconds": 5, "until": "ended"})),
        ("task_cancel", json!({"task_id": "k", "reason": "done"})),
        ("task_answer", json!({"task_id": "k", "decision": "allow"})),
        (
            "task_answer",
            json!({"task_id": "k", "request_id": "p", "decision": "always"}),
        ),
        (
            "task_answer",
            json!({"task_id": "k", "request_id": "q", "answers": [{"question_id": "a", "choice": "o"}]}),
        ),
    ] {
        let (_, _, reply) = running.rpc(FIRST, tool_call(2, name, arguments)).await;
        let result = &reply.unwrap()["result"];
        assert_eq!(result["isError"], true);
        assert_eq!(
            result["structuredContent"]["error"]["code"],
            "invalid_request"
        );
    }
    let calls = running.handler.calls.lock().unwrap().clone();
    assert_eq!(calls.len(), 9, "{calls:?}");
    assert!(matches!(
        &calls[0],
        AgentCall::ReadSession(read) if read.session_id == "s"
            && read.after.as_deref() == Some("4") && read.limit == Some(5)
    ));
    assert!(matches!(
        &calls[1],
        AgentCall::SendMessage(send) if send.session_id == "t" && send.message == "Hello"
            && send.mode == Some(AgentSendMode::Steer) && send.request_id.as_deref() == Some("r")
    ));
    assert!(matches!(
        &calls[2],
        AgentCall::Delegate(delegate) if delegate.brief == "Review it"
            && delegate.role == Some(AgentTaskRole::Review)
            && delegate.title.as_deref() == Some("Review") && delegate.request_id.as_deref() == Some("d")
            && delegate.wait
    ));
    assert!(matches!(&calls[3], AgentCall::TaskStatus(task) if task.task_id == "k"));
    assert!(matches!(&calls[4], AgentCall::TaskCancel(task) if task.task_id == "k"));
    assert_eq!(
        calls[5],
        AgentCall::TaskAnswer(TaskAnswerCall {
            task_id: "k".into(),
            request_id: "q".into(),
            decision: None,
            answers: Some(vec![
                AgentQuestionAnswer {
                    question_id: "a".into(),
                    option_ids: vec!["o".into()],
                    text: String::new(),
                },
                AgentQuestionAnswer {
                    question_id: "b".into(),
                    option_ids: vec![],
                    text: "Mine".into(),
                },
            ]),
        })
    );
    assert!(matches!(
        &calls[6],
        AgentCall::TaskAnswer(answer) if answer.request_id == "p"
            && answer.decision == Some(AgentDecision::Deny) && answer.answers.is_none()
    ));
    assert_eq!(
        calls[8],
        AgentCall::TaskWait(TaskWaitCall {
            acknowledge: Some(vec!["k".into()]),
            task_ids: None,
            timeout_seconds: None,
            all: false,
        })
    );
    assert_eq!(
        calls[7],
        AgentCall::TaskWait(TaskWaitCall {
            acknowledge: None,
            task_ids: Some(vec!["k".into()]),
            timeout_seconds: Some(5),
            all: true,
        })
    );
}
