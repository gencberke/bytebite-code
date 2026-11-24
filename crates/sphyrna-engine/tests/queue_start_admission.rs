//! Pins how one obstacle meets a direct send and the start of a queue head.
//! A direct send is refused with a receipt; the queue keeps its head and either
//! pauses with a reason or, while the provider updates, waits unpaused.

use async_trait::async_trait;
use sphyrna_contracts::{
    Command, CommandReceipt, ModelInfo, ProviderAvailability, ProviderCapabilities,
    ProviderUpdateState, Session, TurnStatus,
};
use sphyrna_engine::Engine;
use sphyrna_provider::{
    Provider, ProviderDescriptor, ProviderVersion, RuntimeRegistry,
    maintenance::ProviderInstallation,
    protocol::{Outcome, ProviderEvent},
};
use std::{
    path::PathBuf,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, AtomicU32, Ordering::SeqCst},
    },
};
use tempfile::TempDir;
use tokio::{
    sync::Notify,
    task::JoinHandle,
    time::{Duration, sleep, timeout},
};

#[derive(Default)]
struct Controls {
    installed: AtomicU32,
    finish_update: Notify,
    hold_check: AtomicBool,
    check_entered: AtomicBool,
    release_check: Notify,
    release_turn: Notify,
    /// The installed version each provider run was bound to, by message.
    runs: Mutex<Vec<(String, u32)>>,
}

#[derive(Clone)]
struct Peer {
    controls: Arc<Controls>,
    bound: Option<u32>,
}

impl Peer {
    fn new() -> Self {
        let controls = Arc::new(Controls::default());
        controls.installed.store(1, SeqCst);
        Self {
            controls,
            bound: None,
        }
    }

    fn version(&self) -> u32 {
        self.bound
            .unwrap_or_else(|| self.controls.installed.load(SeqCst))
    }

    fn provider_version(&self) -> ProviderVersion {
        ProviderVersion {
            version: format!("1.0.{}", self.version()),
            compatibility: Default::default(),
        }
    }
}

#[async_trait]
impl ProviderInstallation for Peer {
    fn identity(&self) -> String {
        "queue-peer".into()
    }
    fn command(&self) -> String {
        "installer upgrade queue-peer".into()
    }
    fn can_update(&self) -> bool {
        true
    }
    async fn latest(&self, _: bool, _: Arc<dyn RuntimeRegistry>) -> Option<String> {
        Some("1.0.2".into())
    }
    async fn update(
        &self,
        _: Arc<dyn RuntimeRegistry>,
        progress: &mut (dyn FnMut(String) + Send),
    ) -> Result<Option<String>, String> {
        progress("Installer started".into());
        self.controls.finish_update.notified().await;
        self.controls.installed.store(2, SeqCst);
        Ok(None)
    }
}

#[async_trait]
impl Provider for Peer {
    fn for_turn(&self) -> Arc<dyn Provider> {
        Arc::new(Self {
            bound: Some(self.version()),
            ..self.clone()
        })
    }

    fn descriptor(&self) -> ProviderDescriptor {
        ProviderDescriptor {
            name: "Queue peer".into(),
            requires_setup: true,
            runtime_mode: "test".into(),
            capabilities: ProviderCapabilities {
                continuation: true,
                interrupt: true,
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
            executable: "queue-peer".into(),
            title_unavailable_reason: None,
            version: self.provider_version().version,
            compatibility: Default::default(),
            models: vec![ModelInfo {
                id: "model".into(),
                label: "Model".into(),
                efforts: vec!["medium".into()],
                default_effort: "medium".into(),
                is_default: true,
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
        workspace: PathBuf,
        _: Option<Arc<dyn RuntimeRegistry>>,
    ) -> Result<Option<ProviderVersion>, String> {
        // The installer verifies from the temporary directory and is never held.
        if workspace != std::env::temp_dir() && self.controls.hold_check.swap(false, SeqCst) {
            self.controls.check_entered.store(true, SeqCst);
            self.controls.release_check.notified().await;
        }
        Ok(Some(self.provider_version()))
    }

    async fn open_runtime(
        &self,
        launch: sphyrna_provider::RuntimeLaunch,
        _: &tokio::sync::mpsc::UnboundedSender<sphyrna_provider::protocol::ProviderEvent>,
    ) -> Result<Box<dyn sphyrna_provider::ProviderRuntime + '_>, String> {
        Ok(sphyrna_provider_test_support::execution::scripted_runtime(
            launch,
            move |request, mut controls, events| async move {
                self.controls
                    .runs
                    .lock()
                    .unwrap()
                    .push((request.text.clone(), self.version()));
                if request.conversation_reference.is_none() {
                    let _ = events.send(ProviderEvent::ConversationConfirmed {
                        reference: "queue-conversation".into(),
                    });
                }
                if request.text == "hold" {
                    tokio::select! {
                        _ = controls.recv() => return Ok(()),
                        _ = self.controls.release_turn.notified() => {}
                    }
                }
                let _ = events.send(ProviderEvent::Terminal {
                    outcome: Outcome::Completed,
                });
                Ok(())
            },
        ))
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

struct Fixture {
    root: TempDir,
    peer: Peer,
    engine: Engine,
}

impl Fixture {
    async fn open() -> Self {
        let root = TempDir::new().unwrap();
        let peer = Peer::new();
        let engine = Engine::open(
            root.path().canonicalize().unwrap(),
            Arc::new(peer.clone()),
            root.path().join("store"),
        );
        engine.start_provider_checks();
        let fixture = Self { root, peer, engine };
        wait(|| {
            fixture
                .engine
                .subscribe()
                .snapshot
                .draft
                .is_some_and(|draft| draft.selection.is_some() && !draft.checking)
        })
        .await;
        fixture
    }

    fn start(&self, id: &str, text: &str) -> String {
        let start = self.engine.dispatch(Command::StartSession {
            command_id: id.into(),
            text: text.into(),
            expected_draft_revision: None,
        });
        assert!(start.accepted, "{start:?}");
        start.session_id.unwrap()
    }

    /// A Session whose first Turn completed and whose runtime is gone.
    async fn idle_session(&self, id: &str) -> String {
        let session = self.start(id, id);
        wait(|| {
            self.detail(&session).turns[0].status == TurnStatus::Completed
                && !self
                    .engine
                    .read_session_control(&session)
                    .unwrap()
                    .runtime_present
        })
        .await;
        session
    }

    fn detail(&self, session: &str) -> Session {
        self.engine.detail(session).unwrap().session
    }

    fn dispatch_accepted(&self, command: Command) -> CommandReceipt {
        let receipt = self.engine.dispatch(command);
        assert!(receipt.accepted, "{receipt:?}");
        receipt
    }

    fn enqueue(&self, session: &str, text: &str) {
        let selection = self.detail(session).turns[0].model_selection.clone();
        self.dispatch_accepted(Command::QueueMessage {
            command_id: format!("queue {text}"),
            session_id: session.into(),
            text: text.into(),
            model_selection: selection,
        });
    }

    fn pause(&self, session: &str) {
        self.dispatch_accepted(Command::PauseQueue {
            command_id: format!("pause {session}"),
            session_id: session.into(),
        });
    }

    fn resume(&self, id: &str, session: &str) {
        self.dispatch_accepted(Command::ResumeQueue {
            command_id: id.into(),
            session_id: session.into(),
        });
    }

    async fn hold_check(&self, command: Command) -> JoinHandle<CommandReceipt> {
        self.arm_check();
        let pending = tokio::task::spawn_blocking({
            let engine = self.engine.clone();
            move || engine.dispatch(command)
        });
        self.check_held().await;
        pending
    }

    fn arm_check(&self) {
        self.peer.controls.check_entered.store(false, SeqCst);
        self.peer.controls.hold_check.store(true, SeqCst);
    }

    async fn check_held(&self) {
        wait(|| self.peer.controls.check_entered.load(SeqCst)).await;
    }

    fn change_setup(&self, id: &str) {
        let _ = self.engine.dispatch(Command::Configure {
            command_id: id.into(),
            workspace: self.root.path().join(id).to_string_lossy().into_owned(),
            model: None,
            effort: None,
            project_id: None,
        });
    }

    /// The direct send is refused, the refusal is saved, and no Turn is added.
    fn assert_send_refused(&self, command: Command, receipt: &CommandReceipt, message: &str) {
        assert!(!receipt.accepted, "{receipt:?}");
        assert_eq!(receipt.error.as_deref(), Some(message));
        assert_eq!(receipt.turn_id, None);
        assert_eq!(&self.engine.dispatch(command.clone()), receipt);
        let Command::SendMessage { session_id, .. } = command else {
            unreachable!("direct sends only");
        };
        assert_eq!(self.detail(&session_id).turns.len(), 1);
    }

    /// The queue paused with this reason and kept its head without a Turn.
    async fn assert_queue_paused(&self, session: &str, head: &str, reason: &str) {
        wait(|| self.detail(session).queue.paused).await;
        let detail = self.detail(session);
        assert_eq!(detail.queue.pause_reason.as_deref(), Some(reason));
        assert_eq!(detail.queue.entries.len(), 1);
        assert_eq!(detail.queue.entries[0].text, head);
        assert_eq!(detail.turns.len(), 1);
    }
}

fn send(id: &str, session: &str) -> Command {
    Command::SendMessage {
        command_id: id.into(),
        session_id: session.into(),
        text: "direct".into(),
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_busy_workspace_refuses_the_direct_send_and_pauses_the_queue_head() {
    let fx = Fixture::open().await;
    let direct = fx.idle_session("direct-session").await;
    let queued = fx.idle_session("queued-session").await;
    let busy = fx.start("busy", "hold");
    wait(|| fx.peer.controls.runs.lock().unwrap().len() == 3).await;

    let command = send("direct", &direct);
    let receipt = fx.engine.dispatch(command.clone());
    fx.assert_send_refused(
        command,
        &receipt,
        "Another Turn is active or cleaning up in this workspace.",
    );

    fx.enqueue(&queued, "queued");
    fx.assert_queue_paused(
        &queued,
        "queued",
        "Another Turn is active or cleaning up in this workspace.",
    )
    .await;

    // Freeing the workspace does not restart the queue; that takes Resume.
    fx.peer.controls.release_turn.notify_one();
    wait(|| {
        fx.detail(&busy).turns[0].status == TurnStatus::Completed
            && !fx
                .engine
                .read_session_control(&busy)
                .unwrap()
                .runtime_present
    })
    .await;
    assert!(fx.detail(&queued).queue.paused);
    fx.resume("resume", &queued);
    wait(|| {
        let detail = fx.detail(&queued);
        detail.turns.len() == 2 && detail.turns[1].status == TurnStatus::Completed
    })
    .await;
    fx.engine.shutdown().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn an_updating_provider_refuses_the_direct_send_and_holds_the_queue_head_unpaused() {
    let fx = Fixture::open().await;
    let direct = fx.idle_session("direct-session").await;
    let queued = fx.idle_session("queued-session").await;
    fx.pause(&queued);
    fx.enqueue(&queued, "queued");
    let update_state = || {
        fx.engine
            .subscribe()
            .snapshot
            .provider_updates
            .entries
            .into_iter()
            .next()
            .filter(|entry| entry.output.as_deref() == Some("Installer started"))
            .map(|entry| entry.state)
    };
    wait(|| {
        !fx.engine
            .subscribe()
            .snapshot
            .provider_updates
            .entries
            .is_empty()
    })
    .await;
    fx.dispatch_accepted(Command::UpdateProviders {
        command_id: "update".into(),
        provider_instance: None,
    });
    wait(|| update_state() == Some(ProviderUpdateState::Updating)).await;

    let command = send("direct", &direct);
    let receipt = fx.engine.dispatch(command.clone());
    fx.assert_send_refused(
        command,
        &receipt,
        "This provider is updating. Wait for the update to finish and send again.",
    );

    // Resume is not refused; the head waits without a pause reason.
    fx.resume("resume", &queued);
    let detail = fx.detail(&queued);
    assert!(!detail.queue.paused);
    assert_eq!(detail.queue.pause_reason, None);
    assert_eq!(detail.queue.entries[0].text, "queued");

    fx.peer.controls.finish_update.notify_one();
    wait(|| {
        let detail = fx.detail(&queued);
        detail.queue.paused || (detail.turns.len() == 2 && !detail.turns[1].status.is_active())
    })
    .await;
    // The head started only after the update: it ran on the new version.
    let runs = fx.peer.controls.runs.lock().unwrap().clone();
    assert_eq!(runs.last(), Some(&("queued".to_string(), 2)));
    let detail = fx.detail(&queued);
    assert!(detail.queue.entries.is_empty() && !detail.queue.paused);
    assert_eq!(detail.turns[1].status, TurnStatus::Completed);
    assert_eq!(runs.iter().filter(|(text, _)| text == "queued").count(), 1);
    assert_eq!(fx.detail(&direct).turns.len(), 1);
    fx.engine.shutdown().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_setup_change_during_the_check_refuses_the_direct_send_and_pauses_the_queue_head() {
    let fx = Fixture::open().await;
    let direct = fx.idle_session("direct-session").await;
    let queued = fx.idle_session("queued-session").await;
    fx.pause(&queued);
    fx.enqueue(&queued, "queued");

    let command = send("direct", &direct);
    let pending = fx.hold_check(command.clone()).await;
    fx.change_setup("first-missing-folder");
    fx.peer.controls.release_check.notify_one();
    let receipt = pending.await.unwrap();
    fx.assert_send_refused(
        command,
        &receipt,
        "Provider setup changed while checking its version. Send the message again.",
    );

    fx.arm_check();
    fx.resume("resume", &queued);
    fx.check_held().await;
    fx.change_setup("second-missing-folder");
    fx.peer.controls.release_check.notify_one();
    fx.assert_queue_paused(
        &queued,
        "queued",
        "Provider setup changed while checking its version.",
    )
    .await;
    fx.engine.shutdown().await;
}
