use super::*;
use async_trait::async_trait;
use bytebite_code_contracts::{ApprovalRequest, Command, TurnStatus};
use bytebite_code_provider::{ProviderRuntime, TurnEnd};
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
    StoppedBeforePrompt(RuntimeGeneration),
    StopTask(String),
}

#[derive(Default)]
struct Script {
    wire: Mutex<Vec<Wire>>,
    hold_close: AtomicBool,
    release_close: Notify,
    exits: Mutex<HashMap<RuntimeGeneration, Arc<Notify>>>,
    hosts: Mutex<Vec<Arc<AtomicBool>>>,
    /// A Turn with the text `held settings` waits after its settings until
    /// the test releases it.
    settings_reached: Notify,
    release_settings: Notify,
    finish_task_turn: Notify,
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
    fn caps_quiet_runtimes(&self) -> bool {
        true
    }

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
            background: None,
            generation,
            script: self.0.clone(),
            exit,
        }))
    }
}

struct Connection {
    background: Option<BackgroundChannel>,
    generation: RuntimeGeneration,
    script: Arc<Script>,
    exit: Arc<Notify>,
}

#[async_trait]
impl ProviderRuntime for Connection {
    fn set_background_channel(&mut self, channel: BackgroundChannel) {
        self.background = Some(channel);
    }

    async fn apply_followup_settings(
        &mut self,
        request: &TurnRequest,
        _controls: &mut mpsc::UnboundedReceiver<ProviderControl>,
        _events: &mpsc::UnboundedSender<ProviderEvent>,
    ) -> Result<bytebite_code_provider::execution::FollowupSettings, String> {
        if request.text == "held settings" {
            self.script.settings_reached.notify_one();
            self.script.release_settings.notified().await;
        }
        Ok(bytebite_code_provider::execution::FollowupSettings::Ready)
    }

    /// As OpenCode's runtime does when earlier work outlives its Turns: the
    /// Stop ends it and the runtime closes.
    fn stopped_before_prompt(&mut self, _: &mpsc::UnboundedSender<ProviderEvent>) -> TurnEnd {
        self.script
            .record(Wire::StoppedBeforePrompt(self.generation));
        TurnEnd::closing(Outcome::Interrupted)
    }

    async fn send_turn(
        &mut self,
        request: TurnRequest,
        controls: &mut mpsc::UnboundedReceiver<ProviderControl>,
        events: &mpsc::UnboundedSender<ProviderEvent>,
    ) -> Result<Option<TurnEnd>, String> {
        if request.text == "background" {
            use bytebite_code_provider::background_task::{BackgroundEvent, DescribedTask};
            for event in [
                BackgroundEvent::Observed(DescribedTask {
                    id: "job".into(),
                    item_reference: None,
                    kind: bytebite_code_contracts::BackgroundTaskKind::Command,
                    label: "job".into(),
                    output_while_running: true,
                }),
                BackgroundEvent::Ended {
                    id: "job".into(),
                    exit_code: Some(0),
                    stopped: false,
                    request_continuation: false,
                },
            ] {
                events
                    .send(ProviderEvent::BackgroundTask { event })
                    .unwrap();
            }
        }
        if request.text == "chatty job" {
            use bytebite_code_provider::background_task::{BackgroundEvent, DescribedTask};
            let report = |event| {
                events
                    .send(ProviderEvent::BackgroundTask { event })
                    .unwrap()
            };
            report(BackgroundEvent::Observed(DescribedTask {
                id: "job".into(),
                item_reference: None,
                kind: bytebite_code_contracts::BackgroundTaskKind::Command,
                label: "job".into(),
                output_while_running: false,
            }));
            let (events, script) = (events.clone(), self.script.clone());
            tokio::spawn(async move {
                script.finish_task_turn.notified().await;
                for n in 0..320 {
                    let event = BackgroundEvent::Output {
                        id: "job".into(),
                        text: format!("line {n}\n"),
                        replace: false,
                        provider_dropped: 0,
                    };
                    let _ = events.send(ProviderEvent::BackgroundTask { event });
                }
            });
        }
        let task_turn = request.text == "task controls";
        let busy = request.text == "busy";
        self.script
            .record(Wire::Prompt(self.generation, request.text));
        if task_turn {
            // Consume real controls without acknowledging them. Drain all
            // queued stops before settling so duplicate requests are visible.
            loop {
                tokio::select! {
                    biased;
                    control = BackgroundChannel::recv(&mut self.background) => {
                        if let bytebite_code_provider::background_task::BackgroundControl::Stop(id) = control {
                            self.script.record(Wire::StopTask(id));
                        }
                    }
                    _ = self.script.finish_task_turn.notified() => break,
                    _ = controls.recv() => return Ok(None),
                }
            }
        }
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
async fn time_the_computer_slept_counts_toward_a_quiet_attachments_deadline() {
    let workspace = tempfile::tempdir().unwrap();
    let (engine, script) = fixture(workspace.path());
    let session = start(&engine, "first");
    completed(&engine, &session, 0).await;
    let first = script.generation("first");
    tokio::task::yield_now().await;
    assert!(!script.saw(Wire::Closing(first)));
    {
        // The wall clock went on for the whole period, the monotonic one did not.
        let mut state = engine.0.lock_state().unwrap();
        let attachment = state.runtime_mut(&session).unwrap().attachment.as_mut();
        let attachment = attachment.unwrap();
        attachment.quiet_since.as_mut().unwrap().0.wall -= QUIET_LIMIT;
        attachment.wake.notify_one();
    }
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

// A Turn's own Requests expire at settlement. Seed a Session with a pending
// Request after settlement to reach the pin policy before tasks are tracked.
fn pin_with_pending_request(engine: &Engine, pinned: &str) {
    let mut state = engine.0.lock_state().unwrap();
    let session = &state.sessions[pinned];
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
        child_item_id: None,
        child_title: None,
    };
    assert!(engine.transition(
        &mut state,
        vec![
            EntityUpdate::RequestChanged {
                session_id: pinned.into(),
                request
            },
            EntityUpdate::SessionChanged { session: summary },
        ],
        None,
        true
    ));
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
    pin_with_pending_request(&engine, &pinned);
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

#[cfg(target_os = "macos")]
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn refused_or_missing_settings_acknowledgement_fails_before_prompt_on_a_pinned_claude() {
    use bytebite_code_claude::ClaudeProvider;
    use bytebite_code_contracts::{InteractionMode, ItemKind, WorkModes};
    use std::{fs, os::unix::fs::PermissionsExt};

    async fn check(behavior: &str, reason: &str) {
        let root = tempfile::tempdir().unwrap();
        let quote = |path: &Path| format!("'{}'", path.to_string_lossy().replace('\'', "'\\''"));
        let peer = std::path::PathBuf::from(
            std::env::var_os("BYTEBITE_CODE_TEST_CLAUDE").expect("stage scripted Claude first"),
        );
        let executable = root.path().join("claude");
        fs::write(&executable, format!(
            "#!/bin/sh\nexport BYTEBITE_CODE_CLAUDE_CONTROL_DIR={}\nexport BYTEBITE_CODE_CLAUDE_SCENARIO=resume\nexec {} \"$@\"\n",
            quote(root.path()), quote(&peer),
        )).unwrap();
        fs::set_permissions(&executable, fs::Permissions::from_mode(0o755)).unwrap();
        let engine = Engine::new(
            root.path().into(),
            Arc::new(ClaudeProvider::new(executable)),
        );
        engine.start_provider_checks();
        until(|| {
            engine
                .snapshot()
                .draft
                .is_some_and(|draft| !draft.checking && draft.selection.is_some())
        })
        .await;
        let session = start(&engine, "first");
        completed(&engine, &session, 0).await;
        pin_with_pending_request(&engine, &session);

        fs::write(root.path().join("settings-response"), behavior).unwrap();
        let receipt = engine.dispatch(Command::ConfigureWorkModes {
            command_id: "change-permission".into(),
            session_id: Some(session.clone()),
            expected_draft_revision: None,
            expected_provider_instance: engine
                .detail(&session)
                .unwrap()
                .session
                .provider_instance
                .clone(),
            modes: WorkModes {
                runtime_mode: "auto".into(),
                interaction_mode: InteractionMode::Default,
            },
        });
        assert!(receipt.accepted, "{receipt:?}");
        follow(&engine, &session, "should stay only in history");
        tokio::time::timeout(Duration::from_secs(23), async {
            loop {
                if engine.detail(&session).is_ok_and(|detail| {
                    detail
                        .session
                        .turns
                        .get(1)
                        .is_some_and(|turn| !turn.status.is_active())
                }) {
                    break;
                }
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
        })
        .await
        .unwrap();

        let saved = engine.detail(&session).unwrap().session;
        let failed = &saved.turns[1];
        assert_eq!(failed.status, TurnStatus::Failed, "{:?}", failed.error);
        let error = failed.error.as_deref().unwrap();
        assert!(
            error.contains("Claude permission mode mismatch") && error.contains(reason),
            "{error}"
        );
        assert!(saved.items.iter().any(|item| item.turn_id == failed.id
            && item.kind == ItemKind::UserMessage
            && item.text == "should stay only in history"));
        assert_eq!(saved.requests[0].status, RequestStatus::Pending);
        let wire: Vec<serde_json::Value> = fs::read_to_string(root.path().join("turn-wire.jsonl"))
            .unwrap()
            .lines()
            .map(|line| serde_json::from_str(line).unwrap())
            .collect();
        assert_eq!(wire[0]["event"], "prompt");
        assert_eq!(wire[1]["event"], "settings-request");
        assert_eq!(wire[1]["request"]["subtype"], "set_permission_mode");
        let events: Vec<_> = wire
            .iter()
            .map(|entry| entry["event"].as_str().unwrap())
            .collect();
        if behavior == "refuse" {
            assert_eq!(events, ["prompt", "settings-request", "settings-refused"]);
        } else {
            assert_eq!(events, ["prompt", "settings-request"]);
        }
        let pid = wire[0]["pid"].as_u64().unwrap().try_into().unwrap();
        assert!(bytebite_code_provider_test_support::liveness::process_alive(pid));
        engine.shutdown().await;
    }
    tokio::join!(check("refuse", "refused"), check("timeout", "timed out"));
}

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
        launch: bytebite_code_provider::execution::SharedRuntimeLaunch,
    ) -> Result<Arc<dyn bytebite_code_provider::execution::SharedProviderRuntime>, String> {
        self.0.record(Wire::Launch(launch.generation));
        let exited = Arc::new(AtomicBool::new(false));
        self.0.hosts.lock().unwrap().push(exited.clone());
        Ok(Arc::new(Host(launch.generation, self.0.clone(), exited)))
    }

    async fn open_runtime(
        &self,
        _: RuntimeLaunch,
        _: &mpsc::UnboundedSender<ProviderEvent>,
    ) -> Result<Box<dyn ProviderRuntime + '_>, String> {
        panic!("a shared provider must launch through its host")
    }
}

struct Host(RuntimeGeneration, Arc<Script>, Arc<AtomicBool>);

#[async_trait]
impl bytebite_code_provider::execution::SharedProviderRuntime for Host {
    fn is_closed(&self) -> bool {
        self.2.load(Ordering::SeqCst)
    }

    async fn open_attachment(
        &self,
        launch: RuntimeLaunch,
        events: &mpsc::UnboundedSender<ProviderEvent>,
    ) -> Result<Box<dyn ProviderRuntime>, String> {
        if launch.conversation_reference.is_none() {
            events
                .send(ProviderEvent::ConversationConfirmed {
                    reference: super::super::id(),
                })
                .unwrap();
        }
        Ok(Box::new(Connection {
            background: None,
            generation: launch.generation,
            script: self.1.clone(),
            exit: Arc::new(Notify::new()),
        }))
    }

    async fn wait_for_exit(&self) {
        // Delay the exit notification even after the host stops accepting work.
        pending().await
    }

    async fn close(&self) -> Result<(), String> {
        self.1.record(Wire::Closed(self.0));
        Ok(())
    }
}

#[tokio::test(start_paused = true)]
async fn a_followup_after_shared_process_loss_does_not_wait_for_the_idle_reader() {
    let workspace = tempfile::tempdir().unwrap();
    let script = Arc::new(Script::default());
    let engine = Engine::new(
        workspace.path().into(),
        Arc::new(SharedPeer(script.clone())),
    );
    let session = start(&engine, "first");
    completed(&engine, &session, 0).await;
    let sibling = start(&engine, "sibling");
    completed(&engine, &sibling, 0).await;
    let first = script.generation("first");
    let other = script.generation("sibling");
    let reference = engine
        .detail(&session)
        .unwrap()
        .session
        .provider_conversation_reference;

    // Neither idle reader has seen EOF. Stop one follow-up during cleanup.
    script.hold_close.store(true, Ordering::SeqCst);
    script.hosts.lock().unwrap()[0].store(true, Ordering::SeqCst);
    follow(&engine, &session, "second");
    follow(&engine, &sibling, "cancelled");
    until(|| script.saw(Wire::Closing(first)) && script.saw(Wire::Closing(other))).await;
    let turn = engine
        .read_session_control(&sibling)
        .unwrap()
        .latest_turn
        .unwrap();
    let receipt = engine.dispatch(Command::Interrupt {
        command_id: "stop".into(),
        session_id: sibling.clone(),
        turn_id: turn.id,
    });
    assert!(receipt.accepted, "{receipt:?}");
    script.hold_close.store(false, Ordering::SeqCst);
    script.release_close.notify_waiters();
    completed(&engine, &session, 1).await;
    until(|| {
        engine
            .read_session_control(&sibling)
            .unwrap()
            .latest_turn
            .unwrap()
            .status
            == TurnStatus::Interrupted
    })
    .await;
    let second = script.generation("second");
    assert_ne!(
        first, second,
        "the dead attachment must not get another prompt"
    );
    let detail = engine.detail(&session).unwrap().session;
    assert_eq!(detail.provider_conversation_reference, reference);
    assert_eq!(detail.turns.len(), 2);
    engine.shutdown().await;
    let wire = script.wire.lock().unwrap();
    assert_eq!(script.hosts.lock().unwrap().len(), 2);
    let prompts: Vec<_> = wire
        .iter()
        .filter_map(|event| match event {
            Wire::Prompt(_, text) => Some(text.as_str()),
            _ => None,
        })
        .collect();
    assert_eq!(prompts, ["first", "sibling", "second"]);
}

#[tokio::test(start_paused = true)]
async fn the_shared_host_expires_only_after_its_last_attachment_and_its_own_idle_period() {
    let workspace = tempfile::tempdir().unwrap();
    let script = Arc::new(Script::default());
    let engine = Engine::new(
        workspace.path().into(),
        Arc::new(SharedPeer(script.clone())),
    );
    let host = || {
        let launches: Vec<_> = script
            .wire
            .lock()
            .unwrap()
            .iter()
            .filter_map(|entry| {
                if let Wire::Launch(generation) = entry {
                    Some(*generation)
                } else {
                    None
                }
            })
            .collect();
        assert_eq!(launches.len(), 1);
        launches[0]
    };
    let mut generations = Vec::new();
    for n in 0..7 {
        let prompt = format!("session {n}");
        let session = start(&engine, &prompt);
        completed(&engine, &session, 0).await;
        generations.push(script.generation(&prompt));
    }
    let physical = host();
    assert!(
        generations
            .iter()
            .all(|attachment| *attachment != physical && !script.saw(Wire::Closed(*attachment)))
    );

    tokio::task::yield_now().await;
    advance(QUIET_LIMIT).await;
    until(|| generations.iter().all(|id| script.saw(Wire::Closed(*id)))).await;
    // Ensure drop of the last reservation has set the host's idle timer.
    until(|| engine.0.lock_state().unwrap().runtimes().next().is_none()).await;
    assert!(!script.saw(Wire::Closed(physical)));
    advance(QUIET_LIMIT - Duration::from_secs(1)).await;

    let another = start(&engine, "later Session");
    completed(&engine, &another, 0).await;
    assert_eq!(host(), physical);
    let fresh = script.generation("later Session");
    tokio::task::yield_now().await;
    advance(QUIET_LIMIT).await;
    until(|| script.saw(Wire::Closed(fresh))).await;
    until(|| engine.0.lock_state().unwrap().runtimes().next().is_none()).await;
    assert!(!script.saw(Wire::Closed(physical)));
    advance(QUIET_LIMIT).await;
    until(|| script.saw(Wire::Closed(physical))).await;
    engine.shutdown().await;
}

#[tokio::test(start_paused = true)]
async fn final_output_timeout_starts_idle_eviction() {
    let workspace = tempfile::tempdir().unwrap();
    let (engine, script) = fixture(workspace.path());
    let session = start(&engine, "background");
    completed(&engine, &session, 0).await;
    let generation = script.generation("background");
    assert!(engine.0.lock_state().unwrap().task_pinned(&session));
    tokio::task::yield_now().await;
    advance(Duration::from_secs(2)).await;
    until(|| !engine.0.lock_state().unwrap().task_pinned(&session)).await;
    advance(QUIET_LIMIT - Duration::from_millis(1)).await;
    assert!(!script.saw(Wire::Closing(generation)));
    advance(Duration::from_millis(1)).await;
    until(|| script.saw(Wire::Closed(generation))).await;
    engine.shutdown().await;
}

/// A Stop that lands after a reused attachment applied its settings and
/// before the prompt was written reaches the runtime, which may end work
/// left from earlier Turns and close (OpenCode, D-76). Before, the engine
/// settled the Turn alone and that work ran on (GEN-302, fifth outside
/// review).
#[tokio::test(start_paused = true)]
async fn a_stop_after_the_settings_reaches_the_runtime_before_any_prompt() {
    let workspace = tempfile::tempdir().unwrap();
    let (engine, script) = fixture(workspace.path());
    let session = start(&engine, "first");
    completed(&engine, &session, 0).await;
    let first = script.generation("first");
    follow(&engine, &session, "held settings");
    script.settings_reached.notified().await;
    let turn = engine
        .read_session_control(&session)
        .unwrap()
        .latest_turn
        .unwrap();
    assert_eq!(turn.position, 1);
    let receipt = engine.dispatch(Command::Interrupt {
        command_id: "stop".into(),
        session_id: session.clone(),
        turn_id: turn.id,
    });
    assert!(receipt.accepted, "{receipt:?}");
    script.release_settings.notify_one();
    until(|| script.saw(Wire::Closed(first))).await;
    assert!(script.saw(Wire::StoppedBeforePrompt(first)));
    assert!(
        !script
            .wire
            .lock()
            .unwrap()
            .iter()
            .any(|wire| matches!(wire, Wire::Prompt(_, text) if text == "held settings"))
    );
    until(|| {
        engine.read_session_control(&session).is_ok_and(|control| {
            control
                .latest_turn
                .is_some_and(|turn| turn.position == 1 && turn.status == TurnStatus::Interrupted)
        })
    })
    .await;
    engine.shutdown().await;
}

/// The runtime a Stop before the prompt closes is never counted among the
/// quiet ones: with the cap already reached, it would otherwise evict a
/// healthy quiet runtime as it settled (GEN-302, sixth outside review).
#[tokio::test(start_paused = true)]
async fn a_runtime_its_stop_closes_before_the_prompt_evicts_no_quiet_one() {
    let workspace = tempfile::tempdir().unwrap();
    let (engine, script) = fixture(workspace.path());
    let mut quiet = vec![];
    for text in ["quiet-1", "quiet-2", "quiet-3", "quiet-4"] {
        let session = start(&engine, text);
        completed(&engine, &session, 0).await;
        quiet.push(text);
    }
    let session = start(&engine, "first");
    completed(&engine, &session, 0).await;
    let first = script.generation("first");
    follow(&engine, &session, "held settings");
    script.settings_reached.notified().await;
    // Five quiet runtimes again, the cap, while the stopped one works.
    let fifth = start(&engine, "quiet-5");
    completed(&engine, &fifth, 0).await;
    quiet.push("quiet-5");
    let turn = engine
        .read_session_control(&session)
        .unwrap()
        .latest_turn
        .unwrap();
    let receipt = engine.dispatch(Command::Interrupt {
        command_id: "stop".into(),
        session_id: session.clone(),
        turn_id: turn.id,
    });
    assert!(receipt.accepted, "{receipt:?}");
    script.release_settings.notify_one();
    until(|| script.saw(Wire::Closed(first))).await;
    for text in quiet {
        assert!(
            !script.saw(Wire::Closing(script.generation(text))),
            "{text} was evicted"
        );
    }
    engine.shutdown().await;
}

mod background_stop {
    use super::*;
    use bytebite_code_contracts::{BackgroundTaskKind, BackgroundTaskState as Status};
    use bytebite_code_provider::background_task::{BackgroundEvent, DescribedTask};

    struct Jobs {
        engine: Engine,
        script: Arc<Script>,
        session: String,
        generation: RuntimeGeneration,
    }

    impl Jobs {
        async fn start_at(path: &Path) -> Self {
            let (engine, script) = fixture(path);
            Self::start_with(engine, script).await
        }

        async fn start_with(engine: Engine, script: Arc<Script>) -> Self {
            let session = start(&engine, "task controls");
            until(|| {
                script
                    .wire
                    .lock()
                    .unwrap()
                    .iter()
                    .any(|w| matches!(w, Wire::Prompt(_, text) if text == "task controls"))
            })
            .await;
            let generation = script.generation("task controls");
            Self {
                engine,
                script,
                session,
                generation,
            }
        }

        fn report(&self, event: BackgroundEvent) {
            self.engine
                .ingest_background_task(&self.session, None, self.generation, event);
        }

        fn observe(&self, provider_id: &str) -> String {
            self.report(BackgroundEvent::Observed(DescribedTask {
                id: provider_id.into(),
                item_reference: None,
                kind: BackgroundTaskKind::Command,
                label: provider_id.into(),
                output_while_running: false,
            }));
            self.engine
                .read_background_tasks(&self.session)
                .unwrap()
                .tasks
                .into_iter()
                .find(|task| task.label == provider_id)
                .unwrap()
                .id
        }

        fn confirm(&self, provider_id: &str) {
            self.report(BackgroundEvent::StopConfirmed {
                id: provider_id.into(),
                awaits_output: false,
            });
        }

        fn status(&self, task: &str) -> Status {
            self.engine
                .read_background_tasks_for_task(&self.session, task)
                .unwrap()
                .tasks
                .pop()
                .unwrap()
                .state
        }

        fn stop(&self, task: Option<&str>) -> bool {
            let command_id = super::super::super::id();
            let session_id = self.session.clone();
            self.engine
                .dispatch(match task {
                    Some(id) => Command::StopBackgroundTask {
                        command_id,
                        session_id,
                        task_id: id.into(),
                    },
                    None => Command::StopAllBackgroundTasks {
                        command_id,
                        session_id,
                    },
                })
                .accepted
        }

        fn sent(&self, provider_id: &str) -> usize {
            self.script
                .wire
                .lock()
                .unwrap()
                .iter()
                .filter(|event| matches!(event, Wire::StopTask(id) if id == provider_id))
                .count()
        }

        async fn settle(&self) {
            self.script.finish_task_turn.notify_one();
            completed(&self.engine, &self.session, 0).await;
        }
    }

    #[tokio::test(start_paused = true)]
    async fn only_an_unconfirmed_live_task_can_be_retried_individually() {
        let root = tempfile::tempdir().unwrap();
        let jobs = Jobs::start_at(root.path()).await;
        let a = jobs.observe("a");
        let b = jobs.observe("b");
        assert!(jobs.stop(Some(&a)));
        until(|| jobs.sent("a") == 1).await;
        assert!(!jobs.stop(Some(&a)));
        advance(Duration::from_secs(5)).await;
        until(|| jobs.status(&a) == Status::Stopping { timed_out: true }).await;
        assert!(jobs.stop(Some(&a)));
        assert_eq!(jobs.status(&a), Status::Stopping { timed_out: false });
        until(|| jobs.sent("a") == 2).await;
        jobs.confirm("a");
        assert!(!jobs.stop(Some(&a)));
        jobs.settle().await;
        advance(Duration::from_secs(6)).await;
        assert!(!jobs.status(&a).is_live());
        assert_eq!(jobs.sent("a"), 2);
        assert_eq!(jobs.sent("b"), 0);
        assert_eq!(jobs.status(&b), Status::Running);
        jobs.engine.shutdown().await;
    }

    #[tokio::test(start_paused = true)]
    async fn repeated_stop_all_keeps_the_original_deadline_and_wire_request() {
        let root = tempfile::tempdir().unwrap();
        let jobs = Jobs::start_at(root.path()).await;
        let a = jobs.observe("a");
        assert!(jobs.stop(None));
        until(|| jobs.sent("a") == 1).await;
        advance(Duration::from_secs(4)).await;
        assert!(jobs.stop(None));
        jobs.settle().await;
        assert_eq!(jobs.sent("a"), 1);
        assert_eq!(jobs.status(&a), Status::Stopping { timed_out: false });
        advance(Duration::from_secs(1)).await;
        until(|| jobs.script.saw(Wire::Closed(jobs.generation))).await;
        jobs.engine.shutdown().await;
    }

    #[tokio::test(start_paused = true)]
    async fn promotion_to_stop_all_waits_for_each_unconfirmed_task() {
        let root = tempfile::tempdir().unwrap();
        let jobs = Jobs::start_at(root.path()).await;
        let a = jobs.observe("a");
        let b = jobs.observe("b");
        assert!(jobs.stop(Some(&a)));
        until(|| jobs.sent("a") == 1).await;
        advance(Duration::from_secs(4)).await;
        assert!(jobs.stop(None));
        until(|| jobs.sent("b") == 1).await;
        jobs.settle().await;
        assert_eq!(jobs.sent("a"), 1);
        advance(Duration::from_secs(1)).await;
        until(|| jobs.status(&a) == Status::Stopping { timed_out: true }).await;
        assert_eq!(jobs.status(&b), Status::Stopping { timed_out: false });
        assert!(!jobs.script.saw(Wire::Closing(jobs.generation)));
        jobs.confirm("a");
        advance(Duration::from_secs(4)).await;
        until(|| jobs.script.saw(Wire::Closed(jobs.generation))).await;
        jobs.engine.shutdown().await;
    }

    #[tokio::test(start_paused = true)]
    async fn an_explicit_stop_all_can_retry_after_timeout_during_a_turn() {
        let root = tempfile::tempdir().unwrap();
        let jobs = Jobs::start_at(root.path()).await;
        let a = jobs.observe("a");
        assert!(jobs.stop(None));
        until(|| jobs.sent("a") == 1).await;
        let b = jobs.observe("b");
        assert!(
            !jobs.stop(None),
            "a duplicate must not widen a pending stop"
        );
        advance(Duration::from_secs(5)).await;
        until(|| jobs.status(&a) == Status::Stopping { timed_out: true }).await;
        assert_eq!(jobs.sent("b"), 0);
        assert!(jobs.stop(None));
        until(|| jobs.sent("a") == 2 && jobs.sent("b") == 1).await;
        assert_eq!(jobs.status(&b), Status::Stopping { timed_out: false });
        jobs.settle().await;
        advance(Duration::from_secs(5)).await;
        until(|| jobs.script.saw(Wire::Closed(jobs.generation))).await;
        jobs.engine.shutdown().await;
    }

    #[tokio::test(start_paused = true)]
    async fn a_late_task_is_not_covered_by_a_timed_out_stop_all() {
        for original_ended in [true, false] {
            let root = tempfile::tempdir().unwrap();
            let jobs = Jobs::start_at(root.path()).await;
            let a = jobs.observe("a");
            assert!(jobs.stop(None));
            until(|| jobs.sent("a") == 1).await;
            advance(Duration::from_secs(5)).await;
            until(|| jobs.status(&a) == Status::Stopping { timed_out: true }).await;
            if original_ended {
                jobs.confirm("a");
            }
            let b = jobs.observe("b");
            jobs.settle().await;
            advance(Duration::from_secs(6)).await;
            assert_eq!(jobs.status(&b), Status::Running);
            assert_eq!(jobs.sent("b"), 0);
            assert!(
                jobs.stop(Some(&b)),
                "the new task must still have a live attachment"
            );
            jobs.engine.shutdown().await;
        }
    }

    #[tokio::test]
    async fn added_output_leaves_the_saved_tail_in_place_and_reads_as_one_record() {
        let root = tempfile::tempdir().unwrap();
        let script = Arc::new(Script::default());
        let provider = || Arc::new(Peer(script.clone()));
        let store = root.path().join("store");
        let engine = Engine::open(root.path().into(), provider(), store.clone());
        let jobs = Jobs::start_with(engine, script.clone()).await;
        let task = jobs.observe("server");
        let output = |text: String, replace| {
            jobs.report(BackgroundEvent::Output {
                id: "server".into(),
                text,
                replace,
                provider_dropped: 0,
            });
        };
        let read = |engine: &Engine| {
            engine
                .read_background_task_output(&jobs.session, &task)
                .unwrap()
        };
        let revision = |engine: &Engine| {
            engine
                .read_background_tasks(&jobs.session)
                .unwrap()
                .tasks
                .remove(0)
                .output_revision
        };
        let limit = bytebite_code_provider::background_task::OUTPUT_TAIL_BYTES;
        let mut printed = "é".repeat(limit / 2);
        output(printed.clone(), false);
        let meter = super::super::super::commit_meter::CommitMeter::start(&jobs.engine);
        for n in 0..1000 {
            let line = format!("{n:079}\n");
            printed.push_str(&line);
            output(line, false);
        }
        let work = meter.take();
        println!("1000 lines of output {work:?}");
        assert_eq!(
            work.commits, 1000,
            "each line is durable before it is shown"
        );
        // 70,000 pages when each line wrote the whole tail again.
        assert!(work.pages < 9_000, "{work:?}");
        drop(meter);

        let kept = &printed[printed.ceil_char_boundary(printed.len() - limit)..];
        let saved = read(&jobs.engine);
        assert!(saved.tail == kept, "the tail is what one record would hold");
        assert_eq!(
            saved.dropped_bytes,
            (printed.len() - kept.len()).to_string()
        );
        assert_eq!(saved.revision, revision(&jobs.engine));

        // A lost process keeps every line it showed, in a store that restarts.
        let copy = root.path().join("copy");
        std::fs::create_dir(&copy).unwrap();
        rusqlite::Connection::open(store.join("history.sqlite3"))
            .unwrap()
            .execute(
                "VACUUM INTO ?1",
                [copy.join("history.sqlite3").to_str().unwrap()],
            )
            .unwrap();
        let reopened = Engine::open(root.path().into(), provider(), copy);
        assert!(read(&reopened) == saved);
        reopened.shutdown().await;

        output("replaced".into(), true);
        output(" and added".into(), false);
        let last = read(&jobs.engine);
        assert_eq!(last.tail, "replaced and added");
        assert_eq!(last.revision, revision(&jobs.engine));
        jobs.report(BackgroundEvent::Ended {
            id: "server".into(),
            exit_code: Some(0),
            stopped: false,
            request_continuation: false,
        });
        output(" late".into(), false);
        assert_eq!(read(&jobs.engine).tail, "replaced and added late");
        jobs.engine.shutdown().await;
    }

    #[tokio::test]
    async fn a_live_fragment_is_shown_without_the_blocking_path() {
        use bytebite_code_contracts::ItemKind;
        use bytebite_code_provider::agent_endpoint::AGENT_TOKEN_BODY_LEN;
        let root = tempfile::tempdir().unwrap();
        let jobs = Jobs::start_at(root.path()).await;
        let turn = jobs
            .engine
            .read_session_control(&jobs.session)
            .unwrap()
            .latest_turn
            .unwrap()
            .id;
        let text = |text: &str| ProviderEvent::Text { text: text.into() };
        let live = |events| {
            jobs.engine
                .ingest_live(&jobs.session, &turn, jobs.generation, events)
        };
        let slow = |events: Vec<ProviderEvent>| {
            for event in events {
                jobs.engine
                    .ingest_for_runtime(&jobs.session, &turn, Some(jobs.generation), event);
            }
        };
        let shown = || {
            let state = jobs.engine.0.lock_state().unwrap();
            state.sessions[&jobs.session]
                .detail
                .items
                .iter()
                .find(|item| item.kind == ItemKind::AssistantMessage)
                .map(|item| item.text.clone())
        };
        // The first fragment creates its Item, which is history.
        let rest = live(vec![text("One")]);
        assert_eq!(rest.len(), 1);
        slow(rest);
        assert!(live(vec![text(" two"), text(" three")]).is_empty());
        assert_eq!(shown().unwrap(), "One two three");

        // Whatever is not live text stops it there, in order.
        let secret = format!(
            "{}{}",
            bytebite_code_provider::AGENT_TOKEN_PREFIX,
            "k".repeat(AGENT_TOKEN_BODY_LEN)
        );
        let (head, tail) = secret.split_at(12);
        let rest = live(vec![text(head), text(tail), text(" end")]);
        assert_eq!(rest.len(), 2, "removing a credential rewrites the Item");
        slow(rest);
        let reply = shown().unwrap();
        assert!(
            reply.starts_with("One two three") && reply.ends_with(" end"),
            "{reply}"
        );
        assert!(!reply.contains(tail), "{reply}");
        {
            let _busy = jobs.engine.0.lock_state().unwrap();
            assert_eq!(live(vec![text("busy")]).len(), 1);
        }
        jobs.settle().await;
        assert_eq!(live(vec![text("late")]).len(), 1);
        jobs.engine.shutdown().await;
    }

    #[tokio::test]
    async fn a_burst_between_turns_is_saved_in_batches_and_in_order() {
        let root = tempfile::tempdir().unwrap();
        let (engine, script) = fixture(root.path());
        let session = start(&engine, "chatty job");
        completed(&engine, &session, 0).await;
        let task = engine
            .read_background_tasks(&session)
            .unwrap()
            .tasks
            .remove(0);
        let mut events = engine.subscribe().events;
        script.finish_task_turn.notify_one();
        let expected: String = (0..320).map(|n| format!("line {n}\n")).collect();
        until(|| {
            engine
                .read_background_task_output(&session, &task.id)
                .unwrap()
                .tail
                .len()
                == expected.len()
        })
        .await;
        let saved = engine
            .read_background_task_output(&session, &task.id)
            .unwrap();
        assert_eq!(saved.tail, expected);
        // A poll that has seen this revision reads no output, even damaged.
        let after =
            |seen: &str| engine.read_background_task_output_after(&session, &task.id, Some(seen));
        assert_eq!(after("older").unwrap().unwrap().tail, expected);
        let edit = |sql: &str| {
            let state = engine.0.lock_state().unwrap();
            let store = state.store.as_ref().unwrap();
            store.connection.execute(sql, []).unwrap();
        };
        edit("UPDATE background_tasks SET output='damaged'||output");
        assert!(after(&saved.revision).unwrap().is_none());
        edit("UPDATE background_tasks SET output=substr(output,8)");
        let commits = std::iter::from_fn(|| events.try_recv().ok()).count();
        assert_eq!(commits, 10, "one for each batch of 32 lines");
        engine.shutdown().await;
    }
}
