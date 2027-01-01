//! The agent endpoint credential's lifecycle against the real engine: issued
//! when an attachment opens, accepted for its own Session only, and gone on
//! every path that ends the attachment (GEN-300). The scripted peers name
//! this test process as their runtime's root process, and calls arrive on
//! connections it holds.
use super::agent_credentials::{TestEndpoint, this_process};
use super::*;
use async_trait::async_trait;
use bytebite_code_contracts::{Command, TurnStatus};
use bytebite_code_provider::execution::RuntimeReuseKey;
use bytebite_code_provider::{AgentEndpointGrant, ProviderRuntime, TurnEnd};
use std::collections::HashMap;
use std::path::Path;
use std::sync::Mutex;
use tokio::sync::Notify;
use tokio::time::Duration;
use {
    bytebite_code_contracts::agent_calls::{AgentCall, AgentCallFailure, AgentReply},
    std::{future::pending, net::SocketAddr},
    tokio::time::advance,
};

static ENDPOINT: std::sync::LazyLock<TestEndpoint> = std::sync::LazyLock::new(TestEndpoint::bind);

#[derive(Default)]
struct Script {
    /// Each attachment's generation, first prompt and grant, in launch order.
    launches: Mutex<Vec<(RuntimeGeneration, String, Option<AgentEndpointGrant>)>>,
    prompts: Mutex<Vec<(RuntimeGeneration, String)>>,
    exits: Mutex<HashMap<RuntimeGeneration, Arc<Notify>>>,
    closed: Mutex<Vec<RuntimeGeneration>>,
    /// Teardowns that began; with `hold_close` set they wait for `release_close`.
    closing: Mutex<Vec<RuntimeGeneration>>,
    hold_close: std::sync::atomic::AtomicBool,
    release_close: Notify,
}

impl Script {
    fn launch(&self, prompt: &str) -> (RuntimeGeneration, Option<AgentEndpointGrant>) {
        let generation = self
            .prompts
            .lock()
            .unwrap()
            .iter()
            .find(|(_, text)| text == prompt)
            .map(|(generation, _)| *generation)
            .expect("peer received prompt");
        let launches = self.launches.lock().unwrap();
        let (_, _, grant) = launches
            .iter()
            .find(|(launched, ..)| *launched == generation)
            .expect("attachment launched");
        (generation, grant.clone())
    }

    fn launch_count(&self) -> usize {
        self.launches.lock().unwrap().len()
    }

    fn lose(&self, generation: RuntimeGeneration) {
        self.exits.lock().unwrap()[&generation].notify_one();
    }

    fn closed(&self, generation: RuntimeGeneration) -> bool {
        self.closed.lock().unwrap().contains(&generation)
    }

    fn closing(&self, generation: RuntimeGeneration) -> bool {
        self.closing.lock().unwrap().contains(&generation)
    }

    fn hold_close(&self, hold: bool) {
        self.hold_close
            .store(hold, std::sync::atomic::Ordering::SeqCst);
        if !hold {
            self.release_close.notify_waiters();
        }
    }

    fn connect(
        self: &Arc<Self>,
        launch: RuntimeLaunch,
        events: &mpsc::UnboundedSender<ProviderEvent>,
    ) -> Box<dyn ProviderRuntime> {
        if launch.conversation_reference.is_none() {
            events
                .send(ProviderEvent::ConversationConfirmed { reference: id() })
                .unwrap();
        }
        if let Some(grant) = &launch.agent_endpoint {
            grant.origin.bind(this_process());
        }
        let exit = Arc::new(Notify::new());
        self.exits
            .lock()
            .unwrap()
            .insert(launch.generation, exit.clone());
        self.launches.lock().unwrap().push((
            launch.generation,
            String::new(),
            launch.agent_endpoint,
        ));
        Box::new(Connection {
            generation: launch.generation,
            script: self.clone(),
            exit,
        })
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
        Ok(self.0.connect(launch, events))
    }
}

/// One process whose Sessions each hold their own attachment, as Codex does.
#[derive(Clone)]
struct SharedPeer(Arc<Script>);

#[async_trait]
impl Provider for SharedPeer {
    fn for_turn(&self) -> Arc<dyn Provider> {
        Arc::new(self.clone())
    }

    fn runtime_reuse_key(&self, _: &RuntimeLaunch) -> Option<RuntimeReuseKey> {
        Some(RuntimeReuseKey::default())
    }

    fn shares_runtime(&self) -> bool {
        true
    }

    async fn open_shared_runtime(
        &self,
        _: bytebite_code_provider::execution::SharedRuntimeLaunch,
    ) -> Result<Arc<dyn bytebite_code_provider::execution::SharedProviderRuntime>, String> {
        Ok(Arc::new(Host(self.0.clone())))
    }

    async fn open_runtime(
        &self,
        _: RuntimeLaunch,
        _: &mpsc::UnboundedSender<ProviderEvent>,
    ) -> Result<Box<dyn ProviderRuntime + '_>, String> {
        panic!("a shared provider must launch through its host")
    }
}

struct Host(Arc<Script>);

#[async_trait]
impl bytebite_code_provider::execution::SharedProviderRuntime for Host {
    fn is_closed(&self) -> bool {
        false
    }

    async fn open_attachment(
        &self,
        launch: RuntimeLaunch,
        events: &mpsc::UnboundedSender<ProviderEvent>,
    ) -> Result<Box<dyn ProviderRuntime>, String> {
        Ok(self.0.connect(launch, events))
    }

    async fn wait_for_exit(&self) {
        pending().await
    }

    async fn close(&self) -> Result<(), String> {
        Ok(())
    }
}

struct Connection {
    generation: RuntimeGeneration,
    script: Arc<Script>,
    exit: Arc<Notify>,
}

#[async_trait]
impl ProviderRuntime for Connection {
    async fn send_turn(
        &mut self,
        request: TurnRequest,
        _: &mut mpsc::UnboundedReceiver<ProviderControl>,
        _: &mpsc::UnboundedSender<ProviderEvent>,
    ) -> Result<Option<TurnEnd>, String> {
        self.script
            .prompts
            .lock()
            .unwrap()
            .push((self.generation, request.text));
        Ok(Some(Outcome::Completed.into()))
    }

    async fn wait_for_exit(&mut self) -> String {
        self.exit.notified().await;
        "scripted peer exited".into()
    }

    async fn close(self: Box<Self>) -> Result<(), String> {
        self.script.closing.lock().unwrap().push(self.generation);
        while self
            .script
            .hold_close
            .load(std::sync::atomic::Ordering::SeqCst)
        {
            self.script.release_close.notified().await;
        }
        self.script.closed.lock().unwrap().push(self.generation);
        Ok(())
    }
}

fn engine_with(workspace: &Path, provider: Arc<dyn Provider>, endpoint: bool) -> Engine {
    let engine = Engine::new(workspace.to_path_buf(), provider);
    if endpoint {
        engine.set_agent_endpoint(ENDPOINT.url.clone());
    }
    engine
}

fn start(engine: &Engine, text: &str) -> String {
    let receipt = engine.dispatch(Command::StartSession {
        command_id: format!("start-{text}"),
        text: text.into(),
        expected_draft_revision: None,
    });
    assert!(receipt.accepted, "{receipt:?}");
    receipt.session_id.unwrap()
}

fn follow(engine: &Engine, session: &str, text: &str) {
    let receipt = engine.dispatch(Command::SendMessage {
        command_id: format!("follow-{text}"),
        session_id: session.into(),
        text: text.into(),
    });
    assert!(receipt.accepted, "{receipt:?}");
}

async fn until(mut done: impl FnMut() -> bool) {
    let deadline = std::time::Instant::now() + Duration::from_secs(5);
    while !done() {
        assert!(
            std::time::Instant::now() < deadline,
            "engine did not reach the expected state"
        );
        tokio::task::yield_now().await;
    }
}

async fn completed(engine: &Engine, session: &str, position: u32) {
    until(|| {
        engine.read_session_control(session).is_ok_and(|control| {
            control.latest_turn.is_some_and(|turn| {
                turn.position == position && turn.status == TurnStatus::Completed
            })
        })
    })
    .await;
}

fn token(grant: &Option<AgentEndpointGrant>) -> String {
    let grant = grant
        .as_ref()
        .expect("the attachment received a credential");
    assert_eq!(grant.url, ENDPOINT.url);
    grant
        .authorization
        .strip_prefix("Bearer ")
        .expect("a bearer credential")
        .to_string()
}

fn client() -> SocketAddr {
    ENDPOINT.connect()
}

/// One request as the endpoint makes it: the gate, then the answer.
async fn request(
    engine: &Engine,
    token: &str,
    client: SocketAddr,
    call: Option<AgentCall>,
) -> Result<Option<AgentReply>, AgentCallFailure> {
    let accepted = engine
        .accept_agent_credential(token, client)
        .await
        .ok_or(AgentCallFailure::InvalidCredential)?;
    engine.agent_call(&accepted, call).await
}

/// The Session the endpoint would act for with this token, or `None` when it
/// would answer `401`.
async fn caller(engine: &Engine, token: &str) -> Option<String> {
    match request(
        engine,
        token,
        client(),
        Some(AgentCall::Capabilities(Default::default())),
    )
    .await
    {
        Ok(Some(AgentReply::Capabilities(capabilities))) => Some(capabilities.caller.session_id),
        Err(AgentCallFailure::InvalidCredential) => None,
        other => panic!("unexpected answer {other:?}"),
    }
}

async fn refused(engine: &Engine, token: &str) -> bool {
    caller(engine, token).await.is_none()
        && matches!(
            request(engine, token, client(), None).await,
            Err(AgentCallFailure::InvalidCredential)
        )
}

#[tokio::test(start_paused = true)]
async fn each_attachment_carries_its_own_credential_and_a_reused_one_keeps_it() {
    let workspace = tempfile::tempdir().unwrap();
    let script = Arc::new(Script::default());
    let engine = engine_with(workspace.path(), Arc::new(Peer(script.clone())), true);
    let first = start(&engine, "first");
    let second = start(&engine, "second");
    completed(&engine, &first, 0).await;
    completed(&engine, &second, 0).await;
    let first_token = token(&script.launch("first").1);
    let second_token = token(&script.launch("second").1);
    assert_ne!(first_token, second_token);
    assert!(first_token.starts_with(bytebite_code_provider::AGENT_TOKEN_PREFIX));
    assert_eq!(
        caller(&engine, &first_token).await.as_deref(),
        Some(first.as_str())
    );
    assert_eq!(
        caller(&engine, &second_token).await.as_deref(),
        Some(second.as_str())
    );

    // A later Turn on the same attachment opens nothing and keeps the credential.
    follow(&engine, &first, "again");
    completed(&engine, &first, 1).await;
    assert_eq!(script.launch_count(), 2);
    assert_eq!(
        caller(&engine, &first_token).await.as_deref(),
        Some(first.as_str())
    );
    assert!(refused(&engine, "bbc_not-a-credential").await);
    engine.shutdown().await;
}

#[tokio::test(start_paused = true)]
async fn no_credential_is_issued_while_the_endpoint_is_not_running() {
    let workspace = tempfile::tempdir().unwrap();
    let script = Arc::new(Script::default());
    let engine = engine_with(workspace.path(), Arc::new(Peer(script.clone())), false);
    let session = start(&engine, "first");
    completed(&engine, &session, 0).await;
    assert!(script.launch("first").1.is_none());
    assert_eq!(engine.0.agent_credentials.live_credentials(), 0);
    engine.shutdown().await;
}

#[tokio::test(start_paused = true)]
async fn losing_the_process_revokes_the_credential() {
    let workspace = tempfile::tempdir().unwrap();
    let script = Arc::new(Script::default());
    let engine = engine_with(workspace.path(), Arc::new(Peer(script.clone())), true);
    let session = start(&engine, "first");
    completed(&engine, &session, 0).await;
    let (generation, grant) = script.launch("first");
    let credential = token(&grant);
    assert!(!refused(&engine, &credential).await);
    script.lose(generation);
    until(|| engine.0.agent_credentials.live_credentials() == 0).await;
    assert!(refused(&engine, &credential).await);
    engine.shutdown().await;
}

#[tokio::test(start_paused = true)]
async fn a_quiet_release_revokes_and_the_next_attachment_gets_a_new_credential() {
    let workspace = tempfile::tempdir().unwrap();
    let script = Arc::new(Script::default());
    let engine = engine_with(workspace.path(), Arc::new(Peer(script.clone())), true);
    let session = start(&engine, "first");
    completed(&engine, &session, 0).await;
    let (generation, grant) = script.launch("first");
    let old = token(&grant);
    tokio::task::yield_now().await;
    advance(provider_runtime::QUIET_LIMIT).await;
    until(|| script.closed(generation)).await;
    until(|| engine.0.agent_credentials.live_credentials() == 0).await;
    assert!(refused(&engine, &old).await);

    follow(&engine, &session, "resumed");
    completed(&engine, &session, 1).await;
    let (resumed, grant) = script.launch("resumed");
    assert_ne!(resumed, generation);
    let new = token(&grant);
    assert_ne!(new, old);
    assert_eq!(
        caller(&engine, &new).await.as_deref(),
        Some(session.as_str())
    );
    assert!(refused(&engine, &old).await);
    engine.shutdown().await;
}

#[tokio::test(start_paused = true)]
async fn quit_revokes_every_credential_and_issues_no_more() {
    let workspace = tempfile::tempdir().unwrap();
    let script = Arc::new(Script::default());
    let engine = engine_with(workspace.path(), Arc::new(Peer(script.clone())), true);
    let first = start(&engine, "first");
    let second = start(&engine, "second");
    completed(&engine, &first, 0).await;
    completed(&engine, &second, 0).await;
    let tokens = [
        token(&script.launch("first").1),
        token(&script.launch("second").1),
    ];
    // Quit begins: revocation does not wait for the runtimes to close.
    let shutdown = engine.shutdown_within(Duration::from_secs(10));
    assert_eq!(engine.0.agent_credentials.live_credentials(), 0);
    for credential in &tokens {
        assert!(refused(&engine, credential).await);
    }
    assert!(shutdown.await);
    engine.set_agent_endpoint(ENDPOINT.url.clone());
    assert!(
        engine
            .0
            .agent_credentials
            .issue(agent_credentials::CallerScope {
                progress_turn: Some("turn".into()),
                session_id: first,
                provider_instance: "default".into(),
                generation: RuntimeGeneration::next(),
            })
            .is_none()
    );
}

#[tokio::test(start_paused = true)]
async fn a_shared_process_revokes_only_the_attachment_that_ended() {
    let workspace = tempfile::tempdir().unwrap();
    let script = Arc::new(Script::default());
    let engine = engine_with(workspace.path(), Arc::new(SharedPeer(script.clone())), true);
    let first = start(&engine, "first");
    let second = start(&engine, "second");
    completed(&engine, &first, 0).await;
    completed(&engine, &second, 0).await;
    let (first_generation, first_grant) = script.launch("first");
    let first_token = token(&first_grant);
    let second_token = token(&script.launch("second").1);
    assert_eq!(
        caller(&engine, &first_token).await.as_deref(),
        Some(first.as_str())
    );
    assert_eq!(
        caller(&engine, &second_token).await.as_deref(),
        Some(second.as_str())
    );

    script.lose(first_generation);
    until(|| engine.0.agent_credentials.live_credentials() == 1).await;
    assert!(refused(&engine, &first_token).await);
    assert_eq!(
        caller(&engine, &second_token).await.as_deref(),
        Some(second.as_str())
    );
    engine.shutdown().await;
}

#[tokio::test(start_paused = true)]
async fn a_credential_ends_when_teardown_begins_not_when_it_finishes() {
    let workspace = tempfile::tempdir().unwrap();
    let script = Arc::new(Script::default());
    let engine = engine_with(workspace.path(), Arc::new(Peer(script.clone())), true);
    let session = start(&engine, "first");
    completed(&engine, &session, 0).await;
    let (generation, grant) = script.launch("first");
    let credential = token(&grant);
    script.hold_close(true);
    tokio::task::yield_now().await;
    advance(provider_runtime::QUIET_LIMIT).await;
    until(|| script.closing(generation)).await;
    // The provider is still closing, and the credential is already gone.
    assert!(!script.closed(generation));
    assert_eq!(engine.0.agent_credentials.live_credentials(), 0);
    assert!(refused(&engine, &credential).await);
    script.hold_close(false);
    until(|| script.closed(generation)).await;
    engine.shutdown().await;
}

#[tokio::test(start_paused = true)]
async fn a_credential_the_index_still_knows_is_refused_once_its_attachment_is_not_live() {
    let workspace = tempfile::tempdir().unwrap();
    let script = Arc::new(Script::default());
    let engine = engine_with(workspace.path(), Arc::new(Peer(script.clone())), true);
    let session = start(&engine, "first");
    completed(&engine, &session, 0).await;
    let (generation, _) = script.launch("first");
    // Entries the attachment does not own, so only the attachment check in
    // `agent_call` can refuse them.
    let issue = |generation| {
        engine
            .0
            .agent_credentials
            .issue(agent_credentials::CallerScope {
                progress_turn: Some("turn".into()),
                session_id: session.clone(),
                provider_instance: "default".into(),
                generation,
            })
            .unwrap()
    };
    let (stale, _stale_registration) = issue(RuntimeGeneration::next());
    let (current, _current_registration) = issue(generation);
    stale.origin.bind(this_process());
    current.origin.bind(this_process());
    assert!(refused(&engine, &token(&Some(stale))).await);
    let current = token(&Some(current));
    assert_eq!(
        caller(&engine, &current).await.as_deref(),
        Some(session.as_str())
    );

    script.hold_close(true);
    tokio::task::yield_now().await;
    advance(provider_runtime::QUIET_LIMIT).await;
    until(|| script.closing(generation)).await;
    assert!(refused(&engine, &current).await);
    script.hold_close(false);
    engine.shutdown().await;
}

/// The refusal is logged once for the credential, in the local error log's
/// own words, and an accepted request logs nothing.
#[tokio::test(start_paused = true)]
async fn a_credential_is_refused_on_a_connection_its_runtime_does_not_hold() {
    // Its own listener, so no other test's connection is accepted in between.
    let endpoint = TestEndpoint::bind();
    let workspace = tempfile::tempdir().unwrap();
    let data = tempfile::tempdir().unwrap();
    let log = ErrorLog::start(data.path()).unwrap();
    let script = Arc::new(Script::default());
    let engine = Engine::initialize(
        workspace.path().to_path_buf(),
        ProviderRegistry::new("default", Arc::new(Peer(script.clone()))).unwrap(),
        HistoryStore::memory(),
        None,
        None,
        Some(log.clone()),
    );
    engine.set_agent_endpoint(endpoint.url.clone());
    let refusals = || {
        log.flush().unwrap();
        log.read()
            .unwrap()
            .content
            .matches("[host.agent_credential]")
            .count()
    };
    let session = start(&engine, "first");
    completed(&engine, &session, 0).await;
    let grant = script.launch("first").1.unwrap();
    let credential = grant.authorization.strip_prefix("Bearer ").unwrap();

    // The runtime's root process (this one) is accepted at the gate and answered.
    let own = endpoint.connect();
    assert!(matches!(
        request(&engine, credential, own, Some(AgentCall::Capabilities(Default::default()))).await,
        Ok(Some(AgentReply::Capabilities(reply))) if reply.caller.session_id == session
    ));

    assert_eq!(refusals(), 0);

    // Another process presenting the same live credential gets a plain 401,
    // each time, and the log says so once.
    let (foreign, _other) = endpoint.connect_from_another_process();
    for _ in 0..2 {
        assert!(
            engine
                .accept_agent_credential(credential, foreign)
                .await
                .is_none()
        );
    }
    assert_eq!(refusals(), 1);
    let view = log.read().unwrap().content;
    assert!(
        view.contains("could not trace to that agent, so it was refused"),
        "{view}"
    );
    assert!(!view.contains(credential), "{view}");
    engine.shutdown().await;
}

/// The gate reads the runtime's sockets once per request; the answer only
/// checks that the credential is still live, so a revocation between the two,
/// such as while the body arrives, still refuses the call.
#[tokio::test(start_paused = true)]
async fn a_credential_revoked_after_the_gate_accepted_it_is_refused_by_the_answer() {
    let workspace = tempfile::tempdir().unwrap();
    let script = Arc::new(Script::default());
    let engine = engine_with(workspace.path(), Arc::new(Peer(script.clone())), true);
    let session = start(&engine, "first");
    completed(&engine, &session, 0).await;
    let credential = token(&script.launch("first").1);
    let accepted = engine
        .accept_agent_credential(&credential, client())
        .await
        .expect("accepted at the gate");
    engine.stop_agent_endpoint();
    for call in [None, Some(AgentCall::Capabilities(Default::default()))] {
        assert!(matches!(
            engine.agent_call(&accepted, call).await,
            Err(AgentCallFailure::InvalidCredential)
        ));
    }
    engine.shutdown().await;
}

/// An adapter withdraws a credential when the provider refuses the server
/// entry carrying it; a request the gate accepted just before is refused by
/// the answer too (GEN-300, second outside review item 7).
#[tokio::test(start_paused = true)]
async fn a_credential_withdrawn_after_the_gate_accepted_it_is_refused_by_the_answer() {
    let workspace = tempfile::tempdir().unwrap();
    let script = Arc::new(Script::default());
    let engine = engine_with(workspace.path(), Arc::new(Peer(script.clone())), true);
    let session = start(&engine, "first");
    completed(&engine, &session, 0).await;
    let grant = script.launch("first").1;
    let credential = token(&grant);
    let accepted = engine
        .accept_agent_credential(&credential, client())
        .await
        .expect("accepted at the gate");
    grant.unwrap().origin.withdraw();
    for call in [None, Some(AgentCall::Capabilities(Default::default()))] {
        assert!(matches!(
            engine.agent_call(&accepted, call).await,
            Err(AgentCallFailure::InvalidCredential)
        ));
    }
    assert!(refused(&engine, &credential).await);
    engine.shutdown().await;
}

/// A credential an agent echoes or a command prints can stream across deltas,
/// which the adapters' per-frame scrubbing cannot see: the engine removes it as
/// each live Item assembles, for assistant text, reasoning and command output
/// alike. Adapters then complete those Items with the raw text they
/// accumulated (Antigravity's reply and reasoning, Codex's command output and
/// reasoning), which the engine scrubs too, so nothing whole reaches history
/// (GEN-300, outside review item 5 and the second review's item 2).
#[test]
fn a_credential_split_across_deltas_never_reaches_a_live_item_or_history() {
    use bytebite_code_contracts::{ItemKind, WorkItem, WorkStatus};
    use bytebite_code_provider::protocol::{Outcome, ProviderEvent};
    let (_dir, engine, session, turn_id) = super::history_paging_tests::live_engine_fixture();
    let mut events = engine.subscribe().events;
    let credential = format!("bbc_{}", &"Ab9-_".repeat(9)[..43]);
    let text = format!("Connected with Bearer {credential}. Done.");
    // Split inside the prefix, twice inside the body, and right after it.
    let cuts = [24, 26, 40, 60, 69, text.len()];
    let mut from = 0;
    for to in cuts {
        let piece = text[from..to].to_string();
        from = to;
        for kind in [ItemKind::AssistantMessage, ItemKind::Reasoning] {
            engine.ingest(
                &session,
                &turn_id,
                ProviderEvent::ItemDelta {
                    reference: format!("{kind:?}"),
                    item_kind: kind,
                    text: piece.clone(),
                },
            );
        }
        engine.ingest(
            &session,
            &turn_id,
            ProviderEvent::OutputDelta {
                reference: "command".into(),
                text: piece.clone(),
                trim_start_bytes: 0,
            },
        );
        engine.ingest(&session, &turn_id, ProviderEvent::Text { text: piece });
    }
    let expected = "Connected with Bearer bbc_[redacted]. Done.";
    let live_contents = || {
        let state = engine.0.state.lock().unwrap();
        let live = &state.sessions[&session];
        let contents: Vec<_> = live
            .detail
            .items
            .iter()
            .filter(|item| item.turn_id == turn_id && item.kind != ItemKind::UserMessage)
            .map(|item| match live.live_outputs.get(&item.id) {
                Some(tail) => tail.slice(0, tail.len()),
                None => item
                    .work
                    .as_ref()
                    .filter(|work| !work.output.is_empty())
                    .map_or_else(|| item.text.clone(), |work| work.output.clone()),
            })
            .collect::<Vec<_>>();
        contents
    };
    let contents = live_contents();
    assert_eq!(contents.len(), 4, "{contents:?}");
    // Running output keeps its length, which the adapter's trims count on.
    let running = expected.replace(
        "bbc_[redacted]",
        &format!("{:<1$}", "bbc_[redacted]", credential.len()),
    );
    assert_eq!(running.len(), text.len());
    assert_eq!(contents.iter().filter(|c| **c == expected).count(), 3);
    assert!(contents.contains(&running), "{contents:?}");
    // A client that grows the open reply ends with the whole clean body, not
    // with the short preview an Item update would leave it.
    let mut bodies = HashMap::<String, String>::new();
    while let Ok(event) = events.try_recv() {
        match event.update {
            EngineUpdate::ItemChanged { item, .. } if item.work.is_none() => {
                assert!(bodies.insert(item.id.clone(), String::new()).is_none());
            }
            EngineUpdate::ContentAppended {
                item_id,
                field: bytebite_code_contracts::ContentField::Text,
                fragment,
                trim_start_bytes,
                value,
                ..
            } => {
                let body = bodies.get_mut(&item_id).unwrap();
                body.push_str(&fragment);
                body.drain(..trim_start_bytes as usize);
                assert_eq!(value.byte_length, body.len().to_string());
                assert!(!body.contains(&credential));
            }
            _ => {}
        }
    }
    assert_eq!(bodies.len(), 3);
    assert!(bodies.values().all(|body| body == expected), "{bodies:?}");
    // Each Item completes with the raw text its adapter accumulated.
    for kind in [ItemKind::AssistantMessage, ItemKind::Reasoning] {
        engine.ingest(
            &session,
            &turn_id,
            ProviderEvent::ItemUpdated {
                completed: true,
                reference: format!("{kind:?}"),
                item_kind: kind,
                text: text.clone(),
                work: None,
            },
        );
    }
    engine.ingest(
        &session,
        &turn_id,
        ProviderEvent::ItemUpdated {
            completed: true,
            reference: "command".into(),
            item_kind: ItemKind::CommandExecution,
            text: String::new(),
            work: Some(WorkItem {
                title: "Command".into(),
                status: WorkStatus::Succeeded,
                output: text.clone(),
                output_dropped_bytes: 0,
                action: None,
                changes: vec![],
            }),
        },
    );
    engine.ingest(
        &session,
        &turn_id,
        ProviderEvent::TextCompleted { text: text.clone() },
    );
    // Completed Items leave live state; the Session's detail shows them.
    let detail = engine.detail(&session).unwrap().session;
    let contents: Vec<_> = detail
        .items
        .iter()
        .filter(|item| item.turn_id == turn_id && item.kind != ItemKind::UserMessage)
        .map(|item| {
            item.work
                .as_ref()
                .filter(|work| !work.output.is_empty())
                .map_or_else(|| item.text.clone(), |work| work.output.clone())
        })
        .collect();
    assert_eq!(contents.len(), 4, "{contents:?}");
    for content in contents {
        assert_eq!(content, expected);
    }
    engine.ingest(
        &session,
        &turn_id,
        ProviderEvent::Terminal {
            outcome: Outcome::Completed,
        },
    );
    let saved = serde_json::to_string(&engine.detail(&session).unwrap().session).unwrap();
    assert!(!saved.contains(&credential), "{saved}");
    assert!(saved.contains(expected), "{saved}");
}

/// An adapter trims its capped output by the bytes it sent. Removing a
/// credential must not move what those trims cut, or a valid one lands inside
/// a character and stops all live work.
#[test]
fn a_trim_after_a_removed_credential_cuts_what_the_adapter_cut() {
    use bytebite_code_contracts::{ItemKind, WorkItem, WorkStatus};
    use bytebite_code_provider::protocol::ProviderEvent;
    let (_dir, engine, session, turn_id) = super::history_paging_tests::live_engine_fixture();
    let credential = format!("bbc_{}", &"Ab9-_".repeat(9)[..43]);
    let marker = format!("{:<1$}", "bbc_[redacted]", credential.len());
    let live = || {
        let state = engine.0.state.lock().unwrap();
        assert!(!Engine::storage_failed(&state));
        let outputs = &state.sessions[&session].live_outputs;
        assert_eq!(outputs.len(), 1);
        outputs.values().next().unwrap().materialize()
    };
    let delta = |text: &str, trim_start_bytes: u32| {
        engine.ingest(
            &session,
            &turn_id,
            ProviderEvent::OutputDelta {
                reference: "command".into(),
                text: text.into(),
                trim_start_bytes,
            },
        );
    };
    delta(&credential[..20], 0);
    delta(&format!("{}\u{1f642}", &credential[20..]), 0);
    assert_eq!(live(), format!("{marker}\u{1f642}"));
    delta("fifteen letters", 15);
    assert_eq!(live(), format!("{}\u{1f642}fifteen letters", &marker[15..]));
    // The delta that completes a credential can also cut into it.
    delta(&credential[..20], 0);
    let cut = (marker.len() - 15 + "\u{1f642}fifteen letters".len() + 30) as u32;
    delta(&format!("{}\u{1f642}", &credential[20..]), cut);
    assert_eq!(live(), format!("{}\u{1f642}", &marker[30..]));
    // An update of the running command repeats the adapter's own raw text.
    engine.ingest(
        &session,
        &turn_id,
        ProviderEvent::ItemUpdated {
            completed: false,
            reference: "command".into(),
            item_kind: ItemKind::CommandExecution,
            text: String::new(),
            work: Some(WorkItem {
                title: "Command".into(),
                status: WorkStatus::Running,
                output: format!("{credential}\u{1f642}"),
                output_dropped_bytes: 0,
                action: None,
                changes: vec![],
            }),
        },
    );
    delta("end", credential.len() as u32);
    assert_eq!(live(), "\u{1f642}end");
}
