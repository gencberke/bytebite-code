use super::*;
use async_trait::async_trait;
use sphyrna_contracts::{ApprovalRequest, Command, TurnStatus};
use sphyrna_provider::{ProviderRuntime, TurnEnd};
use std::{
    collections::HashMap,
    path::Path,
    sync::{
        Mutex,
        atomic::{AtomicBool, Ordering},
    },
};
use tokio::time::advance;

#[derive(Debug, PartialEq)]
enum Wire {
    Launch(RuntimeGeneration),
    Prompt(RuntimeGeneration, String),
    Closing(RuntimeGeneration),
    Closed(RuntimeGeneration),
}

#[derive(Default)]
struct Script {
    wire: Mutex<Vec<Wire>>,
    hold_close: AtomicBool,
    release_close: Notify,
    exits: Mutex<HashMap<RuntimeGeneration, Arc<Notify>>>,
}

impl Script {
    fn record(&self, wire: Wire) {
        self.wire.lock().unwrap().push(wire);
    }

    fn saw(&self, wire: Wire) -> bool {
        self.wire.lock().unwrap().contains(&wire)
    }

    fn generation(&self, text: &str) -> RuntimeGeneration {
        self.wire
            .lock()
            .unwrap()
            .iter()
            .find_map(|entry| match entry {
                Wire::Prompt(generation, prompt) if prompt == text => Some(*generation),
                _ => None,
            })
            .expect("peer received prompt")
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
        Some(RuntimeReuseKey {
            executable: None,
            model_selection: None,
            work_modes: None,
        })
    }

    async fn open_runtime(
        &self,
        launch: RuntimeLaunch,
        events: &mpsc::UnboundedSender<ProviderEvent>,
    ) -> Result<Box<dyn ProviderRuntime + '_>, String> {
        let generation = launch.generation;
        self.0.record(Wire::Launch(generation));
        if launch.conversation_reference.is_none() {
            events
                .send(ProviderEvent::ConversationConfirmed {
                    reference: super::super::id(),
                })
                .unwrap();
        }
        let exit = Arc::new(Notify::new());
        self.0
            .exits
            .lock()
            .unwrap()
            .insert(generation, exit.clone());
        Ok(Box::new(Connection {
            generation,
            script: self.0.clone(),
            exit,
        }))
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
        controls: &mut mpsc::UnboundedReceiver<ProviderControl>,
        _: &mpsc::UnboundedSender<ProviderEvent>,
    ) -> Result<Option<TurnEnd>, String> {
        let busy = request.text == "busy";
        self.script
            .record(Wire::Prompt(self.generation, request.text));
        if busy {
            assert!(matches!(
                controls.recv().await,
                Some(ProviderControl::Shutdown)
            ));
            return Ok(None);
        }
        Ok(Some(Outcome::Completed.into()))
    }

    async fn wait_for_exit(&mut self) -> String {
        self.exit.notified().await;
        "scripted peer exited".into()
    }

    async fn close(self: Box<Self>) -> Result<(), String> {
        self.script.record(Wire::Closing(self.generation));
        while self.script.hold_close.load(Ordering::SeqCst) {
            self.script.release_close.notified().await;
        }
        self.script.record(Wire::Closed(self.generation));
        Ok(())
    }
}

fn fixture(workspace: &Path) -> (Engine, Arc<Script>) {
    let script = Arc::new(Script::default());
    (
        Engine::new(workspace.to_path_buf(), Arc::new(Peer(script.clone()))),
        script,
    )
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
            "scripted peer did not reach expected state"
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

#[tokio::test(start_paused = true)]
async fn a_send_at_the_idle_boundary_reuses_the_attachment_and_restarts_its_deadline() {
    let workspace = tempfile::tempdir().unwrap();
    let (engine, script) = fixture(workspace.path());
    let session = start(&engine, "first");
    completed(&engine, &session, 0).await;
    let first = script.generation("first");
    assert!(
        !engine
            .read_session_control(&session)
            .unwrap()
            .runtime_present
    );
    advance(QUIET_LIMIT - Duration::from_nanos(1)).await;
    assert!(!script.saw(Wire::Closing(first)));

    // Admission takes the lock first, before the old timer can close it.
    follow(&engine, &session, "second");
    advance(Duration::from_nanos(1)).await;
    completed(&engine, &session, 1).await;
    assert_eq!(script.generation("second"), first);
    assert!(!script.saw(Wire::Closing(first)));

    advance(QUIET_LIMIT).await;
    until(|| script.saw(Wire::Closed(first))).await;
    engine.shutdown().await;
}

#[tokio::test(start_paused = true)]
async fn a_send_at_the_idle_boundary_waits_if_close_won() {
    let workspace = tempfile::tempdir().unwrap();
    let (engine, script) = fixture(workspace.path());
    let session = start(&engine, "first");
    completed(&engine, &session, 0).await;
    let first = script.generation("first");
    let reference = engine
        .detail(&session)
        .unwrap()
        .session
        .provider_conversation_reference;
    script.hold_close.store(true, Ordering::SeqCst);
    advance(QUIET_LIMIT).await;
    until(|| script.saw(Wire::Closing(first))).await;
    assert!(
        engine
            .read_session_control(&session)
            .unwrap()
            .runtime_present
    );

    follow(&engine, &session, "second");
    assert_eq!(
        engine
            .read_session_control(&session)
            .unwrap()
            .latest_turn
            .unwrap()
            .status,
        TurnStatus::Working
    );
    assert_eq!(
        script.wire.lock().unwrap().as_slice(),
        [
            Wire::Launch(first),
            Wire::Prompt(first, "first".into()),
            Wire::Closing(first),
        ]
    );

    script.hold_close.store(false, Ordering::SeqCst);
    script.release_close.notify_one();
    completed(&engine, &session, 1).await;
    let second = script.generation("second");
    assert_ne!(first, second);
    assert_eq!(
        &script.wire.lock().unwrap()[3..],
        [
            Wire::Closed(first),
            Wire::Launch(second),
            Wire::Prompt(second, "second".into()),
        ]
    );
    assert_eq!(
        engine
            .detail(&session)
            .unwrap()
            .session
            .provider_conversation_reference,
        reference
    );
    engine.shutdown().await;
}

#[tokio::test(start_paused = true)]
async fn the_cap_evicts_the_least_recently_used_quiet_runtime_and_skips_busy_and_pinned() {
    let workspace = tempfile::tempdir().unwrap();
    let script = Arc::new(Script::default());
    let engine = Engine::open_with_managed_workspaces(
        Default::default(),
        super::super::ProviderRegistry::new("default", Arc::new(Peer(script.clone()))).unwrap(),
        workspace.path().to_path_buf(),
    );

    let pinned = start(&engine, "pinned");
    completed(&engine, &pinned, 0).await;
    // Slice 3 expires a Turn's own Requests at settlement. Seed a Session
    // with a pending Request after settlement to exercise the pin policy.
    {
        let mut state = engine.0.lock_state().unwrap();
        let session = &state.sessions[&pinned];
        let mut summary = session.summary.clone();
        summary.pending_requests = 1;
        let request = ApprovalRequest {
            id: "pending".into(),
            turn_id: session.detail.turns.last().unwrap().id.clone(),
            provider_reference: "pending".into(),
            item_id: None,
            question: None,
            title: "Pending approval".into(),
            subject: String::new(),
            is_command: false,
            reason: String::new(),
            scope: String::new(),
            details: String::new(),
            options: vec![],
            status: RequestStatus::Pending,
            selected_option: None,
            response_submitted: false,
            uncertain: false,
        };
        assert!(engine.transition(
            &mut state,
            vec![
                EntityUpdate::RequestChanged {
                    session_id: pinned.clone(),
                    request
                },
                EntityUpdate::SessionChanged { session: summary },
            ],
            None,
            true
        ));
    }
    let busy = start(&engine, "busy");

    let oldest = start(&engine, "oldest");
    completed(&engine, &oldest, 0).await;
    let evicted = start(&engine, "evicted");
    completed(&engine, &evicted, 0).await;
    for text in ["quiet-3", "quiet-4", "quiet-5"] {
        let session = start(&engine, text);
        completed(&engine, &session, 0).await;
    }
    // Revisiting the oldest attachment makes the next oldest the LRU.
    follow(&engine, &oldest, "revisited");
    completed(&engine, &oldest, 1).await;
    let sixth = start(&engine, "quiet-6");
    completed(&engine, &sixth, 0).await;
    let first_close = script.generation("evicted");
    until(|| script.saw(Wire::Closed(first_close))).await;
    assert_eq!(script.generation("oldest"), script.generation("revisited"));
    assert_eq!(
        script
            .wire
            .lock()
            .unwrap()
            .iter()
            .filter(|entry| { matches!(entry, Wire::Closing(_)) })
            .count(),
        1
    );
    assert!(
        engine
            .read_session_control(&busy)
            .unwrap()
            .latest_turn
            .unwrap()
            .status
            .is_active()
    );

    advance(QUIET_LIMIT).await;
    until(|| script.saw(Wire::Closed(script.generation("quiet-6")))).await;
    assert!(!script.saw(Wire::Closing(script.generation("pinned"))));
    assert!(!script.saw(Wire::Closing(script.generation("busy"))));
    assert_eq!(
        engine
            .read_session_control(&pinned)
            .unwrap()
            .pending_requests
            .len(),
        1
    );
    // An actual exit ends a pinned attachment, without altering its Turn.
    let generation = script.generation("pinned");
    script.exits.lock().unwrap()[&generation].notify_one();
    until(|| script.saw(Wire::Closed(generation))).await;
    let saved = engine.detail(&pinned).unwrap().session;
    assert_eq!(saved.turns.len(), 1);
    assert_eq!(saved.turns[0].status, TurnStatus::Completed);
    assert_eq!(saved.requests[0].status, RequestStatus::Expired);
    engine.shutdown().await;
}
