//! Pins the "provider is updating" gate on every command it guards today.
//! Each guarded command is refused with the same message, the refusal is
//! saved under its command id, and nothing changes. Stop is not guarded.

use async_trait::async_trait;
use base64::{Engine as _, engine::general_purpose::STANDARD};
use bytebite_code_contracts::{
    AttachedMessageTarget, Command, ModelInfo, ProviderAvailability, ProviderCapabilities,
    ProviderUpdateState, Session, TurnStatus,
};
use bytebite_code_engine::Engine;
use bytebite_code_provider::{
    Provider, ProviderControl, ProviderDescriptor, ProviderRuntime, ProviderVersion, RuntimeLaunch,
    RuntimeRegistry, TurnEnd, TurnRequest,
    execution::RuntimeReuseKey,
    maintenance::ProviderInstallation,
    protocol::{Outcome, ProviderEvent},
};
use std::{
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicU32, Ordering::SeqCst},
    },
};
use tempfile::TempDir;
use tokio::{
    sync::Notify,
    time::{Duration, sleep, timeout},
};

const UPDATING: &str = "This provider is updating. Wait for the update to finish and send again.";

#[derive(Default)]
struct Controls {
    installed: AtomicU32,
    finish_update: Notify,
    runs: AtomicU32,
    closed: AtomicU32,
}

#[derive(Clone)]
struct Peer(Arc<Controls>);

impl Peer {
    fn new() -> Self {
        let controls = Controls::default();
        controls.installed.store(1, SeqCst);
        Self(Arc::new(controls))
    }

    fn provider_version(&self) -> ProviderVersion {
        ProviderVersion {
            version: format!("1.0.{}", self.0.installed.load(SeqCst)),
            compatibility: Default::default(),
        }
    }
}

#[async_trait]
impl ProviderInstallation for Peer {
    fn identity(&self) -> String {
        "gate-peer".into()
    }
    fn command(&self) -> String {
        "installer upgrade gate-peer".into()
    }
    fn can_update(&self) -> bool {
        true
    }
    async fn latest(
        &self,
        _: Option<std::time::Instant>,
        _: Arc<dyn RuntimeRegistry>,
    ) -> Option<String> {
        Some("1.0.2".into())
    }
    async fn update(
        &self,
        _: Arc<dyn RuntimeRegistry>,
        progress: &mut (dyn FnMut(String) + Send),
    ) -> Result<Option<String>, String> {
        progress("Installer started".into());
        self.0.finish_update.notified().await;
        self.0.installed.store(2, SeqCst);
        Ok(None)
    }
}

#[async_trait]
impl Provider for Peer {
    fn for_turn(&self) -> Arc<dyn Provider> {
        Arc::new(self.clone())
    }

    fn runtime_reuse_key(&self, _: &RuntimeLaunch) -> Option<RuntimeReuseKey> {
        Some(RuntimeReuseKey::default())
    }

    fn descriptor(&self) -> ProviderDescriptor {
        ProviderDescriptor {
            name: "Gate peer".into(),
            requires_setup: true,
            runtime_mode: "test".into(),
            capabilities: ProviderCapabilities {
                attachments: true,
                continuation: true,
                interrupt: true,
                steering: true,
                ..Default::default()
            },
        }
    }

    async fn inspect(
        &self,
        _: PathBuf,
        _: Option<Arc<dyn RuntimeRegistry>>,
    ) -> Result<ProviderAvailability, String> {
        Ok(ProviderAvailability {
            executable: "gate-peer".into(),
            title_unavailable_reason: None,
            version: self.provider_version().version,
            compatibility: Default::default(),
            models: vec![ModelInfo {
                id: "model".into(),
                label: "Model".into(),
                efforts: vec!["medium".into()],
                default_effort: "medium".into(),
                is_default: true,
                modes: vec![],
                source: None,
            }],
        })
    }

    async fn installation(
        &self,
        _: Arc<dyn RuntimeRegistry>,
    ) -> Option<Arc<dyn ProviderInstallation>> {
        Some(Arc::new(self.clone()))
    }

    async fn prepare_version_owned(
        self: Arc<Self>,
        _: PathBuf,
        _: Option<Arc<dyn RuntimeRegistry>>,
    ) -> Result<Option<ProviderVersion>, String> {
        Ok(Some(self.provider_version()))
    }

    async fn open_runtime(
        &self,
        launch: RuntimeLaunch,
        events: &tokio::sync::mpsc::UnboundedSender<ProviderEvent>,
    ) -> Result<Box<dyn ProviderRuntime + '_>, String> {
        if launch.conversation_reference.is_none() {
            let _ = events.send(ProviderEvent::ConversationConfirmed {
                reference: "gate-conversation".into(),
            });
        }
        Ok(Box::new(UpdateRuntime(self.0.clone())))
    }
}

struct UpdateRuntime(Arc<Controls>);

#[async_trait]
impl ProviderRuntime for UpdateRuntime {
    async fn send_turn(
        &mut self,
        request: TurnRequest,
        controls: &mut tokio::sync::mpsc::UnboundedReceiver<ProviderControl>,
        events: &tokio::sync::mpsc::UnboundedSender<ProviderEvent>,
    ) -> Result<Option<TurnEnd>, String> {
        self.0.runs.fetch_add(1, SeqCst);
        if request.text != "hold" {
            return Ok(Some(Outcome::Completed.into()));
        }
        // Observed provider work makes a crashed Turn eligible to continue.
        let _ = events.send(ProviderEvent::Text {
            text: "working".into(),
        });
        let _ = events.send(ProviderEvent::SteeringReady);
        while let Some(control) = controls.recv().await {
            match control {
                ProviderControl::Interrupt => return Ok(Some(Outcome::Interrupted.into())),
                ProviderControl::Shutdown => break,
                _ => {}
            }
        }
        Ok(None)
    }

    async fn close(self: Box<Self>) -> Result<(), String> {
        self.0.closed.fetch_add(1, SeqCst);
        Ok(())
    }
}

async fn wait(mut condition: impl FnMut() -> bool) {
    timeout(Duration::from_secs(5), async {
        while !condition() {
            sleep(Duration::from_millis(5)).await;
        }
    })
    .await
    .expect("fixture deadline");
}

fn open(root: &Path, peer: &Peer) -> Engine {
    let engine = Engine::open(
        bytebite_code_contracts::path_spelling::canonical(root).unwrap(),
        Arc::new(peer.clone()),
        root.join("store"),
    );
    engine.start_provider_checks();
    engine
}

fn update_state(engine: &Engine) -> Option<(ProviderUpdateState, Option<String>)> {
    engine
        .subscribe()
        .snapshot
        .provider_updates
        .entries
        .into_iter()
        .next()
        .map(|entry| (entry.state, entry.output))
}

/// Starts the update and returns once the installer itself is running.
async fn start_update(engine: &Engine) {
    wait(|| update_state(engine).is_some_and(|(state, _)| state == ProviderUpdateState::Available))
        .await;
    let update = engine.dispatch(Command::UpdateProviders {
        command_id: "update".into(),
        provider_instance: None,
    });
    assert!(update.accepted, "{update:?}");
    wait(|| {
        update_state(engine)
            == Some((
                ProviderUpdateState::Updating,
                Some("Installer started".into()),
            ))
    })
    .await;
}

fn assert_gated(engine: &Engine, name: &str, command: Command) {
    let receipt = engine.dispatch(command.clone());
    assert!(!receipt.accepted, "{name}: {receipt:?}");
    assert_eq!(receipt.error.as_deref(), Some(UPDATING), "{name}");
    assert_eq!(receipt.turn_id, None, "{name}");
    // Even this temporary refusal is saved under the command id.
    assert_eq!(engine.dispatch(command), receipt, "{name}");
}

fn detail(engine: &Engine, session: &str) -> Session {
    engine.detail(session).unwrap().session
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn every_guarded_command_waits_for_the_update_and_stop_does_not() {
    let root = TempDir::new().unwrap();
    let peer = Peer::new();
    let engine = open(root.path(), &peer);
    wait(|| {
        engine
            .subscribe()
            .snapshot
            .draft
            .is_some_and(|draft| draft.selection.is_some() && !draft.checking)
    })
    .await;

    let start = |id: &str, text: &str| {
        let receipt = engine.dispatch(Command::StartSession {
            command_id: id.into(),
            text: text.into(),
            expected_draft_revision: None,
        });
        assert!(receipt.accepted, "{receipt:?}");
        (receipt.session_id.unwrap(), receipt.turn_id.unwrap())
    };
    let (idle, _) = start("idle", "idle");
    wait(|| {
        detail(&engine, &idle).turns[0].status == TurnStatus::Completed
            && !engine.read_session_control(&idle).unwrap().runtime_present
    })
    .await;
    let (busy, busy_turn) = start("busy", "hold");
    wait(|| {
        engine
            .read_session_control(&busy)
            .unwrap()
            .summary
            .steerable_turn_id
            .is_some()
    })
    .await;
    let selection = detail(&engine, &idle).turns[0].model_selection.clone();
    let queued = engine.dispatch(Command::QueueMessage {
        stopping_turn_id: None,
        command_id: "queued-before-update".into(),
        session_id: busy.clone(),
        text: "queued before the update".into(),
        model_selection: selection.clone(),
    });
    assert!(queued.accepted, "{queued:?}");
    let queued_id = detail(&engine, &busy).queue.entries[0].id.clone();
    let draft_file = engine
        .prepare_message_attachment_bytes(None, "draft.txt", &STANDARD.encode(b"draft"))
        .unwrap();
    let session_file = engine
        .prepare_message_attachment_bytes(Some(&idle), "session.txt", &STANDARD.encode(b"file"))
        .unwrap();

    assert_eq!(peer.0.closed.load(SeqCst), 0, "quiet runtime was retained");
    start_update(&engine).await;
    wait(|| peer.0.closed.load(SeqCst) == 1).await;
    assert!(detail(&engine, &busy).turns[0].status.is_active());
    let sessions_before = engine.subscribe().snapshot.sessions;
    let idle_before = detail(&engine, &idle);
    let busy_before = detail(&engine, &busy);
    let runs_before = peer.0.runs.load(SeqCst);

    let attached =
        |id: &str, target: AttachedMessageTarget, file: &str| Command::SubmitAttachedMessage {
            skills: None,
            command_id: id.into(),
            target,
            text: "with a file".into(),
            attachment_ids: vec![file.into()],
        };
    let guarded = [
        (
            "StartSession",
            Command::StartSession {
                command_id: "start".into(),
                text: "new".into(),
                expected_draft_revision: None,
            },
        ),
        (
            "SubmitAttachedMessage to the draft",
            attached(
                "attached-draft",
                AttachedMessageTarget::Draft {
                    expected_draft_revision: None,
                },
                &draft_file.id,
            ),
        ),
        (
            "SendMessage",
            Command::SendMessage {
                command_id: "send".into(),
                session_id: idle.clone(),
                text: "follow-up".into(),
            },
        ),
        (
            "SubmitAttachedMessage to a Session",
            attached(
                "attached-session",
                AttachedMessageTarget::Session {
                    session_id: idle.clone(),
                },
                &session_file.id,
            ),
        ),
        (
            "QueueMessage",
            Command::QueueMessage {
                stopping_turn_id: None,
                command_id: "queue".into(),
                session_id: idle.clone(),
                text: "queued".into(),
                model_selection: selection.clone(),
            },
        ),
        (
            "SubmitAttachedMessage to a queue",
            attached(
                "attached-queue",
                AttachedMessageTarget::Queue {
                    stopping_turn_id: None,
                    session_id: idle.clone(),
                    model_selection: selection.clone(),
                },
                &session_file.id,
            ),
        ),
        (
            "SteerTurn",
            Command::SteerTurn {
                skills: None,
                command_id: "steer".into(),
                session_id: busy.clone(),
                expected_turn_id: busy_turn.clone(),
                expected_provider_instance: "default".into(),
                text: "guidance".into(),
            },
        ),
        (
            "SteerQueuedMessage",
            Command::SteerQueuedMessage {
                command_id: "steer-queued".into(),
                session_id: busy.clone(),
                expected_turn_id: busy_turn.clone(),
                expected_provider_instance: "default".into(),
                message_id: queued_id,
            },
        ),
        (
            "RecheckProvider",
            Command::RecheckProvider {
                command_id: "recheck".into(),
                provider_instance: "default".into(),
            },
        ),
    ];
    for (name, command) in guarded {
        assert_gated(&engine, name, command);
    }
    assert_eq!(engine.subscribe().snapshot.sessions, sessions_before);
    assert_eq!(detail(&engine, &idle), idle_before);
    assert_eq!(detail(&engine, &busy), busy_before);
    assert_eq!(peer.0.runs.load(SeqCst), runs_before);
    assert!(engine.read_draft_attachment(None, &draft_file.id).is_ok());

    // Stop stays available while the provider updates.
    let stop = engine.dispatch(Command::Interrupt {
        command_id: "stop".into(),
        session_id: busy.clone(),
        turn_id: busy_turn,
    });
    assert!(stop.accepted, "{stop:?}");
    wait(|| detail(&engine, &busy).turns[0].status == TurnStatus::Interrupted).await;
    wait(|| peer.0.closed.load(SeqCst) == 2).await;

    peer.0.finish_update.notify_one();
    wait(|| update_state(&engine).is_none_or(|(state, _)| state != ProviderUpdateState::Updating))
        .await;
    engine.shutdown().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn continuing_an_interrupted_turn_waits_for_the_update() {
    let root = TempDir::new().unwrap();
    let peer = Peer::new();
    let engine = open(root.path(), &peer);
    wait(|| {
        engine
            .subscribe()
            .snapshot
            .draft
            .is_some_and(|draft| draft.selection.is_some() && !draft.checking)
    })
    .await;
    let start = engine.dispatch(Command::StartSession {
        command_id: "start".into(),
        text: "hold".into(),
        expected_draft_revision: None,
    });
    assert!(start.accepted, "{start:?}");
    let session = start.session_id.unwrap();
    let turn = start.turn_id.unwrap();
    wait(|| {
        engine
            .read_session_control(&session)
            .unwrap()
            .summary
            .steerable_turn_id
            .is_some()
            && detail(&engine, &session).items.len() >= 2
    })
    .await;
    // The application ends without shutdown while the Turn works.
    drop(engine);

    let engine = open(root.path(), &peer);
    wait(|| {
        engine
            .read_session_control(&session)
            .unwrap()
            .restart_continuation
            .is_some()
    })
    .await;
    start_update(&engine).await;
    assert_gated(
        &engine,
        "ContinueInterruptedTurn",
        Command::ContinueInterruptedTurn {
            command_id: "continue".into(),
            session_id: session.clone(),
            turn_id: turn,
        },
    );
    assert_eq!(detail(&engine, &session).turns.len(), 1);
    assert_eq!(peer.0.runs.load(SeqCst), 1);

    peer.0.finish_update.notify_one();
    wait(|| update_state(&engine).is_none_or(|(state, _)| state != ProviderUpdateState::Updating))
        .await;
    engine.shutdown().await;
}
