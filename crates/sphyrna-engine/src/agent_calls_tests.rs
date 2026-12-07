//! The agent endpoint's tools against the real engine (GEN-300): each call
//! passes the gate and the answer as the endpoint makes them, with scripted
//! peers whose Turns are held working until a test releases them.
use super::agent_credentials::{TestEndpoint, this_process};
use super::*;
use async_trait::async_trait;
use sphyrna_contracts::agent_calls::{
    AGENT_RESULT_BYTES, AgentCall, AgentCallFailure, AgentErrorCode, AgentMessageRole, AgentReply,
    AgentSessionRead, AgentSessionStatus, AgentWait, ReadSessionCall, WaitCall,
};
use sphyrna_contracts::{Command, TurnStatus};
use sphyrna_provider::execution::RuntimeReuseKey;
use sphyrna_provider::{AgentEndpointGrant, ProviderRuntime, TurnEnd};
use std::collections::HashMap;
use std::sync::Mutex;
use std::time::Duration;
use tokio::sync::Notify;

static ENDPOINT: std::sync::LazyLock<TestEndpoint> = std::sync::LazyLock::new(TestEndpoint::bind);

/// A prompt starting with this is held working until released or stopped.
const HOLD: &str = "hold:";

#[derive(Default)]
struct Script {
    grants: Mutex<HashMap<RuntimeGeneration, AgentEndpointGrant>>,
    prompts: Mutex<Vec<(RuntimeGeneration, String)>>,
    releases: Mutex<HashMap<String, Arc<Notify>>>,
}

impl Script {
    fn release_of(&self, prompt: &str) -> Arc<Notify> {
        self.releases
            .lock()
            .unwrap()
            .entry(prompt.to_string())
            .or_default()
            .clone()
    }

    /// Let the held Turn of `prompt` complete.
    fn release(&self, prompt: &str) {
        self.release_of(prompt).notify_one();
    }

    /// The credential of the attachment that received `prompt`.
    fn token(&self, prompt: &str) -> String {
        let generation = self
            .prompts
            .lock()
            .unwrap()
            .iter()
            .find(|(_, text)| text == prompt)
            .map(|(generation, _)| *generation)
            .expect("peer received prompt");
        self.grants.lock().unwrap()[&generation]
            .authorization
            .strip_prefix("Bearer ")
            .expect("a bearer credential")
            .to_string()
    }
}

#[derive(Clone)]
struct Peer(Arc<Script>);

#[async_trait]
impl Provider for Peer {
    fn for_turn(&self) -> Arc<dyn Provider> {
        Arc::new(self.clone())
    }

    fn runtime_reuse_key(&self, _: &RuntimeLaunch) -> Option<RuntimeReuseKey> {
        Some(RuntimeReuseKey::default())
    }

    async fn open_runtime(
        &self,
        launch: RuntimeLaunch,
        events: &mpsc::UnboundedSender<ProviderEvent>,
    ) -> Result<Box<dyn ProviderRuntime + '_>, String> {
        if launch.conversation_reference.is_none() {
            events
                .send(ProviderEvent::ConversationConfirmed { reference: id() })
                .unwrap();
        }
        if let Some(grant) = launch.agent_endpoint {
            grant.origin.bind(this_process());
            self.0
                .grants
                .lock()
                .unwrap()
                .insert(launch.generation, grant);
        }
        Ok(Box::new(Connection {
            generation: launch.generation,
            script: self.0.clone(),
        }))
    }
}

struct Connection {
    generation: RuntimeGeneration,
    script: Arc<Script>,
}

#[async_trait]
impl ProviderRuntime for Connection {
    async fn send_turn(
        &mut self,
        request: TurnRequest,
        controls: &mut mpsc::UnboundedReceiver<ProviderControl>,
        events: &mpsc::UnboundedSender<ProviderEvent>,
    ) -> Result<Option<TurnEnd>, String> {
        self.script
            .prompts
            .lock()
            .unwrap()
            .push((self.generation, request.text.clone()));
        if request.text.starts_with(HOLD) {
            let release = self.script.release_of(&request.text);
            loop {
                tokio::select! {
                    _ = release.notified() => break,
                    control = controls.recv() => match control {
                        Some(ProviderControl::Interrupt) | None => {
                            return Ok(Some(Outcome::Interrupted.into()));
                        }
                        Some(_) => {}
                    },
                }
            }
        }
        let _ = events.send(ProviderEvent::TextCompleted {
            text: format!("reply to {}", request.text),
        });
        Ok(Some(Outcome::Completed.into()))
    }

    async fn wait_for_exit(&mut self) -> String {
        std::future::pending().await
    }

    async fn close(self: Box<Self>) -> Result<(), String> {
        Ok(())
    }
}

struct Fixture {
    engine: Engine,
    script: Arc<Script>,
    _workspace: tempfile::TempDir,
}

fn fixture() -> Fixture {
    let workspace = tempfile::tempdir().unwrap();
    let script = Arc::new(Script::default());
    let engine = Engine::new(
        workspace.path().to_path_buf(),
        Arc::new(Peer(script.clone())),
    );
    engine.set_agent_endpoint(ENDPOINT.url.clone());
    Fixture {
        engine,
        script,
        _workspace: workspace,
    }
}

impl Fixture {
    fn start(&self, text: &str) -> String {
        let receipt = self.engine.dispatch(Command::StartSession {
            command_id: id(),
            text: text.into(),
            expected_draft_revision: None,
        });
        assert!(receipt.accepted, "{receipt:?}");
        receipt.session_id.unwrap()
    }

    fn follow(&self, session: &str, text: &str) {
        let receipt = self.engine.dispatch(Command::SendMessage {
            command_id: id(),
            session_id: session.into(),
            text: text.into(),
        });
        assert!(receipt.accepted, "{receipt:?}");
    }

    /// A Session started with `text` whose credential has reached the peer.
    async fn session(&self, text: &str) -> (String, String) {
        let session = self.start(text);
        until(|| {
            self.script
                .prompts
                .lock()
                .unwrap()
                .iter()
                .any(|(_, prompt)| prompt == text)
        })
        .await;
        (session, self.script.token(text))
    }

    async fn settled(&self, session: &str, position: u32) {
        until(|| {
            self.engine
                .read_session_control(session)
                .is_ok_and(|control| {
                    control
                        .latest_turn
                        .is_some_and(|turn| turn.position == position && !turn.status.is_active())
                })
        })
        .await;
    }

    fn latest_status(&self, session: &str) -> TurnStatus {
        self.engine
            .read_session_control(session)
            .unwrap()
            .latest_turn
            .unwrap()
            .status
    }

    /// One request as the endpoint makes it: the gate, then the answer.
    async fn call(
        &self,
        token: &str,
        call: AgentCall,
    ) -> Result<Option<AgentReply>, AgentCallFailure> {
        let accepted = self
            .engine
            .accept_agent_credential(token, ENDPOINT.connect())
            .await
            .ok_or(AgentCallFailure::InvalidCredential)?;
        self.engine.agent_call(&accepted, Some(call)).await
    }

    async fn read(&self, token: &str, read: ReadSessionCall) -> AgentSessionRead {
        match self.call(token, AgentCall::ReadSession(read)).await {
            Ok(Some(AgentReply::ReadSession(reply))) => *reply,
            other => panic!("unexpected answer {other:?}"),
        }
    }

    async fn wait(&self, token: &str, wait: WaitCall) -> Result<AgentWait, AgentCallFailure> {
        match self.call(token, AgentCall::Wait(wait)).await {
            Ok(Some(AgentReply::Wait(reply))) => Ok(reply),
            Ok(other) => panic!("unexpected answer {other:?}"),
            Err(failure) => Err(failure),
        }
    }
}

async fn until(mut done: impl FnMut() -> bool) {
    let deadline = std::time::Instant::now() + Duration::from_secs(5);
    while !done() {
        assert!(
            std::time::Instant::now() < deadline,
            "engine did not reach the expected state"
        );
        tokio::time::sleep(Duration::from_millis(2)).await;
    }
}

fn read_call(session: &str, after: Option<String>, limit: Option<u32>) -> ReadSessionCall {
    ReadSessionCall {
        session_id: session.into(),
        after,
        limit,
    }
}

fn wait_call(session: &str, turn: Option<&str>, seconds: Option<u32>) -> WaitCall {
    WaitCall {
        session_id: session.into(),
        turn_id: turn.map(str::to_owned),
        timeout_seconds: seconds,
    }
}

fn code(failure: Result<impl std::fmt::Debug, AgentCallFailure>) -> AgentErrorCode {
    match failure {
        Err(AgentCallFailure::Refused(error)) => error.code,
        other => panic!("expected a refusal, got {other:?}"),
    }
}

fn result_bytes(value: &impl serde::Serialize) -> usize {
    serde_json::to_vec(value).unwrap().len()
}

#[tokio::test]
async fn read_session_pages_the_messages_and_keeps_each_result_within_its_bound() {
    let fixture = fixture();
    let (_, token) = fixture.session("caller").await;
    let long = format!("first {}", "x".repeat(9_000));
    let target = fixture.start(&long);
    fixture.settled(&target, 0).await;
    for (position, text) in ["second", "third"].into_iter().enumerate() {
        fixture.follow(&target, text);
        fixture.settled(&target, position as u32 + 1).await;
    }

    let mut messages = Vec::new();
    let mut after = None;
    loop {
        let page = fixture
            .read(&token, read_call(&target, after, Some(4)))
            .await;
        assert!(result_bytes(&page) <= AGENT_RESULT_BYTES);
        assert_eq!(page.status, AgentSessionStatus::Idle);
        assert_eq!(page.active_turn, None);
        assert_eq!(
            page.latest_settled_turn.unwrap().status,
            TurnStatus::Completed
        );
        assert!(!page.messages.is_empty() && page.messages.len() <= 4);
        messages.extend(page.messages);
        match page.next {
            Some(next) => after = Some(next),
            None => break,
        }
    }
    let texts: Vec<_> = messages
        .iter()
        .map(|message| {
            (
                message.role,
                message.text.chars().count(),
                message.truncated,
            )
        })
        .collect();
    assert_eq!(
        texts,
        [
            (AgentMessageRole::User, 4_000, true),
            (AgentMessageRole::Assistant, 4_000, true),
            (AgentMessageRole::User, 6, false),
            (AgentMessageRole::Assistant, 15, false),
            (AgentMessageRole::User, 5, false),
            (AgentMessageRole::Assistant, 14, false),
        ]
    );
    assert!(long.starts_with(&messages[0].text));

    // Text that grows when written as JSON is cut to the bound as well.
    let escaped = fixture.start(&"\u{1}".repeat(5_000));
    fixture.settled(&escaped, 0).await;
    let page = fixture
        .read(&token, read_call(&escaped, None, Some(50)))
        .await;
    assert!(result_bytes(&page) <= AGENT_RESULT_BYTES);
    assert_eq!(page.messages.len(), 1);
    assert!(page.messages[0].truncated);
    let rest = fixture
        .read(&token, read_call(&escaped, page.next, None))
        .await;
    assert_eq!(rest.messages.len(), 1);
    assert_eq!(rest.messages[0].role, AgentMessageRole::Assistant);
    assert_eq!(rest.next, None);

    assert_eq!(
        code(
            fixture
                .call(
                    &token,
                    AgentCall::ReadSession(read_call("nope", None, None))
                )
                .await
        ),
        AgentErrorCode::SessionNotFound
    );
    for bad in [
        read_call(&target, Some("x".into()), None),
        read_call(&target, None, Some(51)),
    ] {
        assert_eq!(
            code(fixture.call(&token, AgentCall::ReadSession(bad)).await),
            AgentErrorCode::InvalidRequest
        );
    }
}

#[tokio::test]
async fn read_session_reports_a_running_session_and_its_active_turn() {
    let fixture = fixture();
    let (_, token) = fixture.session("caller").await;
    let (target, _) = fixture.session("hold:target").await;
    let page = fixture.read(&token, read_call(&target, None, None)).await;
    assert_eq!(page.status, AgentSessionStatus::Running);
    assert_eq!(page.active_turn.unwrap().status, TurnStatus::Working);
    assert_eq!(page.latest_settled_turn, None);
    assert_eq!(page.messages.len(), 1);
    assert_eq!(page.messages[0].role, AgentMessageRole::User);
    fixture.script.release("hold:target");
}

#[tokio::test]
async fn wait_returns_when_the_turn_settles_with_its_final_reply() {
    let fixture = fixture();
    let (_, token) = fixture.session("caller").await;
    let (target, _) = fixture.session("hold:target").await;
    let script = fixture.script.clone();
    let release = tokio::spawn(async move {
        tokio::time::sleep(Duration::from_millis(100)).await;
        script.release("hold:target");
    });
    let wait = fixture
        .wait(&token, wait_call(&target, None, Some(10)))
        .await
        .unwrap();
    release.await.unwrap();
    assert!(wait.settled && !wait.timed_out, "{wait:?}");
    assert_eq!(wait.status, TurnStatus::Completed);
    assert_eq!(wait.final_reply.as_deref(), Some("reply to hold:target"));
    assert_eq!(wait.open_requests, 0);
}

#[tokio::test]
async fn wait_returns_at_its_deadline_and_leaves_the_work_running() {
    let fixture = fixture();
    let (_, token) = fixture.session("caller").await;
    let (target, _) = fixture.session("hold:target").await;
    let started = tokio::time::Instant::now();
    let wait = fixture
        .wait(&token, wait_call(&target, None, Some(1)))
        .await
        .unwrap();
    assert!(started.elapsed() >= Duration::from_secs(1));
    assert!(wait.timed_out && !wait.settled, "{wait:?}");
    assert_eq!(wait.status, TurnStatus::Working);
    assert_eq!(wait.final_reply, None);
    assert_eq!(fixture.latest_status(&target), TurnStatus::Working);
    fixture.script.release("hold:target");
    fixture.settled(&target, 0).await;
}

#[tokio::test]
async fn wait_on_an_idle_session_returns_at_once_and_refuses_bad_targets() {
    let fixture = fixture();
    let (caller, token) = fixture.session("caller").await;
    let target = fixture.start("target");
    fixture.settled(&target, 0).await;
    let started = tokio::time::Instant::now();
    let wait = fixture
        .wait(&token, wait_call(&target, None, None))
        .await
        .unwrap();
    assert!(started.elapsed() < Duration::from_secs(1));
    assert!(wait.settled && !wait.timed_out);
    assert_eq!(wait.final_reply.as_deref(), Some("reply to target"));

    assert_eq!(
        code(fixture.wait(&token, wait_call(&caller, None, None)).await),
        AgentErrorCode::InvalidRequest
    );
    assert_eq!(
        code(
            fixture
                .wait(&token, wait_call(&target, Some("nope"), None))
                .await
        ),
        AgentErrorCode::TurnNotFound
    );
    assert_eq!(
        code(fixture.wait(&token, wait_call("nope", None, None)).await),
        AgentErrorCode::SessionNotFound
    );
    assert_eq!(
        code(
            fixture
                .wait(&token, wait_call(&target, None, Some(51)))
                .await
        ),
        AgentErrorCode::InvalidRequest
    );
}

/// A wait that falls more than the broadcast's capacity behind misses the
/// change that settled its Turn; it reads again rather than waiting on.
#[tokio::test]
async fn wait_reads_again_after_falling_behind_the_events() {
    let fixture = fixture();
    let (_, token) = fixture.session("caller").await;
    let (target, _) = fixture.session("hold:target").await;
    let other = fixture.start("other");
    fixture.settled(&other, 0).await;
    let mut wait = Box::pin(fixture.wait(&token, wait_call(&target, None, Some(50))));
    // Polled until it has read the Turn working and waits for events.
    assert!(
        tokio::time::timeout(Duration::from_millis(300), &mut wait)
            .await
            .is_err()
    );
    // Not polled while its Turn settles and many later events pass it by.
    fixture.script.release("hold:target");
    fixture.settled(&target, 0).await;
    for round in 0..SUBSCRIPTION_CAPACITY + 10 {
        let receipt = fixture.engine.dispatch(Command::PinSession {
            command_id: id(),
            session_id: other.clone(),
            pinned: round % 2 == 0,
        });
        assert!(receipt.accepted);
    }
    let wait = tokio::time::timeout(Duration::from_secs(5), wait)
        .await
        .expect("the wait read again after falling behind")
        .unwrap();
    assert!(wait.settled && !wait.timed_out, "{wait:?}");
}

/// Dropping a wait, as the endpoint does when its client goes away, lets go
/// of everything it held and leaves the target's work as it was.
#[tokio::test]
async fn a_dropped_wait_holds_nothing() {
    let fixture = fixture();
    let (_, token) = fixture.session("caller").await;
    let (target, _) = fixture.session("hold:target").await;
    let subscribers = fixture.engine.0.updates.receiver_count();
    let mut wait = Box::pin(fixture.wait(&token, wait_call(&target, None, Some(50))));
    assert!(
        tokio::time::timeout(Duration::from_millis(300), &mut wait)
            .await
            .is_err()
    );
    assert_eq!(fixture.engine.0.updates.receiver_count(), subscribers + 1);
    drop(wait);
    assert_eq!(fixture.engine.0.updates.receiver_count(), subscribers);
    assert_eq!(fixture.latest_status(&target), TurnStatus::Working);
    fixture.script.release("hold:target");
    fixture.settled(&target, 0).await;
}
