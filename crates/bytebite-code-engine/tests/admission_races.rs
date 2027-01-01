//! Pins today's admission revalidation: a send releases the engine while the
//! provider version check runs, then refuses when something it was decided on
//! changed meanwhile. Each refusal is stored under the command id and creates
//! no Session, Turn or Item.

use async_trait::async_trait;
use base64::{Engine as _, engine::general_purpose::STANDARD};
use bytebite_code_contracts::{
    AttachedMessageTarget, Command, CommandReceipt, InteractionMode, ModelInfo, ModelSelection,
    PermissionLevel, ProviderAvailability, ProviderCapabilities, ProviderDriver,
    ProviderProfileConfig, ProviderUpdateState, TurnStatus, WorkModeCatalog, WorkModeInfo,
    WorkModes,
};
use bytebite_code_engine::{Engine, ProviderRegistry};
use bytebite_code_provider::{
    Provider, ProviderDescriptor, ProviderVersion, RuntimeRegistry,
    maintenance::ProviderInstallation,
    protocol::{Outcome, ProviderEvent},
};
use std::{
    path::PathBuf,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, AtomicUsize, Ordering::SeqCst},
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
    hold: AtomicBool,
    entered: AtomicBool,
    release: Notify,
    failure: Mutex<Option<String>>,
    panic: AtomicBool,
    bound_without_attachments: AtomicBool,
    runs: AtomicUsize,
}

/// A scripted provider whose Session-workspace version check can be held.
#[derive(Clone, Default)]
struct Peer {
    controls: Arc<Controls>,
    bound: bool,
}

struct Installer;

#[async_trait]
impl ProviderInstallation for Installer {
    fn identity(&self) -> String {
        "race-peer".into()
    }
    fn command(&self) -> String {
        "installer upgrade race-peer".into()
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
        _: &mut (dyn FnMut(String) + Send),
    ) -> Result<Option<String>, String> {
        Ok(None)
    }
}

fn catalog() -> WorkModeCatalog {
    let mode = |id: &str| WorkModeInfo {
        id: id.into(),
        label: id.into(),
        description: id.into(),
        warning: false,
        level: PermissionLevel::ApprovalRequired,
    };
    WorkModeCatalog {
        plan_runtime_label: None,
        default_modes: WorkModes {
            runtime_mode: "ask".into(),
            interaction_mode: InteractionMode::Default,
        },
        runtime_modes: vec![mode("ask"), mode("auto")],
        supports_plan: false,
    }
}

fn version() -> ProviderVersion {
    ProviderVersion {
        version: "1.0.1".into(),
        compatibility: Default::default(),
    }
}

#[async_trait]
impl Provider for Peer {
    fn for_turn(&self) -> Arc<dyn Provider> {
        Arc::new(Self {
            bound: true,
            ..self.clone()
        })
    }

    fn descriptor(&self) -> ProviderDescriptor {
        ProviderDescriptor {
            name: "Race peer".into(),
            requires_setup: true,
            runtime_mode: "test".into(),
            capabilities: ProviderCapabilities {
                // Only the Turn-bound provider can lose the capability, so the
                // decision admits the attachment and revalidation sees the loss.
                attachments: !(self.bound && self.controls.bound_without_attachments.load(SeqCst)),
                continuation: true,
                ..Default::default()
            },
        }
    }

    fn work_mode_catalog(&self) -> Option<WorkModeCatalog> {
        Some(catalog())
    }

    async fn inspect(
        &self,
        _: PathBuf,
        _: Option<Arc<dyn RuntimeRegistry>>,
    ) -> Result<ProviderAvailability, String> {
        Ok(ProviderAvailability {
            executable: "race-peer".into(),
            title_unavailable_reason: None,
            version: "1.0.1".into(),
            compatibility: Default::default(),
            models: vec![ModelInfo {
                id: "model".into(),
                label: "Model".into(),
                efforts: vec!["medium".into(), "high".into()],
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
        Some(Arc::new(Installer))
    }

    async fn prepare_version_owned(
        self: Arc<Self>,
        workspace: PathBuf,
        _: Option<Arc<dyn RuntimeRegistry>>,
    ) -> Result<Option<ProviderVersion>, String> {
        // The installer verifies the version from the temporary directory;
        // only a send's check in a Session workspace is scripted.
        if workspace == std::env::temp_dir() {
            return Ok(Some(version()));
        }
        if self.controls.hold.swap(false, SeqCst) {
            self.controls.entered.store(true, SeqCst);
            self.controls.release.notified().await;
        }
        if self.controls.panic.load(SeqCst) {
            panic!("scripted version check panic");
        }
        if let Some(error) = self.controls.failure.lock().unwrap().clone() {
            return Err(error);
        }
        Ok(Some(version()))
    }

    async fn open_runtime(
        &self,
        launch: bytebite_code_provider::RuntimeLaunch,
        _: &tokio::sync::mpsc::UnboundedSender<bytebite_code_provider::protocol::ProviderEvent>,
    ) -> Result<Box<dyn bytebite_code_provider::ProviderRuntime + '_>, String> {
        Ok(
            bytebite_code_provider_test_support::execution::scripted_runtime(
                launch,
                move |request, _, events| async move {
                    self.controls.runs.fetch_add(1, SeqCst);
                    if request.conversation_reference.is_none() {
                        let _ = events.send(ProviderEvent::ConversationConfirmed {
                            reference: "race-conversation".into(),
                        });
                    }
                    let _ = events.send(ProviderEvent::Terminal {
                        outcome: Outcome::Completed,
                    });
                    Ok(())
                },
            ),
        )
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
        let peer = Peer::default();
        let engine = Engine::open(
            bytebite_code_contracts::path_spelling::canonical(root.path()).unwrap(),
            Arc::new(peer.clone()),
            root.path().join("store"),
        );
        let fixture = Self { root, peer, engine };
        fixture.engine.start_provider_checks();
        fixture.setup_ready().await;
        fixture
    }

    /// A Session opened under a named provider profile.
    async fn open_with_profile(home: &TempDir) -> (Self, String, String) {
        let root = TempDir::new().unwrap();
        let peer = Peer::default();
        let registry = ProviderRegistry::new("default", Arc::new(peer.clone()))
            .unwrap()
            .with_named_provider_factory({
                let peer = peer.clone();
                move |_| Arc::new(peer.clone())
            });
        let engine = Engine::open_with_registry(
            bytebite_code_contracts::path_spelling::canonical(root.path()).unwrap(),
            registry,
            root.path().join("store"),
        );
        let add = engine.dispatch(Command::AddProviderProfile {
            command_id: "add-profile".into(),
            config: profile_config("Named", home),
        });
        assert!(add.accepted, "{add:?}");
        let profile = engine.subscribe().snapshot.provider_profiles.remove(0);
        let select = engine.dispatch(Command::SelectProvider {
            command_id: "select-profile".into(),
            provider_instance: profile.provider_instance.clone(),
        });
        assert!(select.accepted, "{select:?}");
        let fixture = Self { root, peer, engine };
        fixture.setup_ready().await;
        assert_eq!(
            fixture
                .engine
                .subscribe()
                .snapshot
                .draft
                .unwrap()
                .provider_instance,
            profile.provider_instance
        );
        (fixture, profile.id, profile.revision)
    }

    async fn setup_ready(&self) {
        wait(|| {
            self.engine
                .subscribe()
                .snapshot
                .draft
                .is_some_and(|draft| draft.selection.is_some() && !draft.checking)
        })
        .await;
    }

    /// A completed first Turn whose provider conversation is confirmed.
    async fn session(&self) -> String {
        let start = self.engine.dispatch(Command::StartSession {
            command_id: "first".into(),
            text: "first".into(),
            expected_draft_revision: None,
        });
        assert!(start.accepted, "{start:?}");
        let session = start.session_id.unwrap();
        wait(|| {
            let detail = self.engine.detail(&session).unwrap().session;
            detail.turns[0].status == TurnStatus::Completed
                && detail.provider_conversation_reference.is_some()
        })
        .await;
        wait(|| {
            !self
                .engine
                .read_session_control(&session)
                .unwrap()
                .runtime_present
        })
        .await;
        session
    }

    /// Dispatches a send and returns once its version check is held.
    async fn hold(&self, command: Command) -> JoinHandle<CommandReceipt> {
        self.peer.controls.entered.store(false, SeqCst);
        self.peer.controls.hold.store(true, SeqCst);
        let pending = tokio::task::spawn_blocking({
            let engine = self.engine.clone();
            move || engine.dispatch(command)
        });
        wait(|| self.peer.controls.entered.load(SeqCst)).await;
        pending
    }

    async fn release(&self, pending: JoinHandle<CommandReceipt>) -> CommandReceipt {
        self.peer.controls.release.notify_one();
        pending.await.unwrap()
    }

    fn runs(&self) -> usize {
        self.peer.controls.runs.load(SeqCst)
    }

    /// The refusal is exact, saved under the command id, and starts nothing.
    fn assert_refused(&self, command: Command, receipt: &CommandReceipt, message: &str) {
        assert!(!receipt.accepted, "{receipt:?}");
        assert_eq!(receipt.error.as_deref(), Some(message));
        assert_eq!(receipt.turn_id, None);
        assert_eq!(&self.engine.dispatch(command), receipt);
    }

    fn assert_no_new_session(&self, runs_before: usize) {
        assert!(self.engine.subscribe().snapshot.sessions.is_empty());
        assert_eq!(self.runs(), runs_before);
    }

    fn assert_no_new_turn(&self, session: &str, text: &str, runs_before: usize) {
        let detail = self.engine.detail(session).unwrap().session;
        assert_eq!(detail.turns.len(), 1);
        assert!(!detail.items.iter().any(|item| item.text == text));
        assert_eq!(self.runs(), runs_before);
    }
}

fn profile_config(name: &str, home: &TempDir) -> ProviderProfileConfig {
    ProviderProfileConfig {
        driver: ProviderDriver::Codex,
        display_name: name.into(),
        config_home: home.path().to_string_lossy().into_owned(),
        executable_path: None,
    }
}

fn start(id: &str) -> Command {
    Command::StartSession {
        command_id: id.into(),
        text: "not accepted".into(),
        expected_draft_revision: None,
    }
}

fn send(id: &str, session: &str) -> Command {
    Command::SendMessage {
        command_id: id.into(),
        session_id: session.into(),
        text: "not accepted".into(),
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn provider_update_during_the_check_refuses_the_first_message() {
    let fx = Fixture::open().await;
    let update_state = || {
        fx.engine
            .subscribe()
            .snapshot
            .provider_updates
            .entries
            .into_iter()
            .next()
            .map(|entry| entry.state)
    };
    wait(|| update_state() == Some(ProviderUpdateState::Available)).await;
    let command = start("during-update");
    let pending = fx.hold(command.clone()).await;
    let update = fx.engine.dispatch(Command::UpdateProviders {
        command_id: "update".into(),
        provider_instance: None,
    });
    assert!(update.accepted, "{update:?}");
    // The installer finishes before the check returns, so the update gate is
    // open again and only the changed update revision refuses the send.
    wait(|| update_state().is_some_and(|state| state != ProviderUpdateState::Updating)).await;
    let receipt = fx.release(pending).await;
    fx.assert_refused(
        command,
        &receipt,
        "The provider was updated while this message was preparing. Send again.",
    );
    fx.assert_no_new_session(0);
    fx.engine.shutdown().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn work_mode_change_during_the_check_refuses_the_first_message() {
    let fx = Fixture::open().await;
    let command = start("during-work-mode");
    let pending = fx.hold(command.clone()).await;
    let revision = fx
        .engine
        .subscribe()
        .snapshot
        .draft
        .unwrap()
        .work_mode_revision;
    let change = fx.engine.dispatch(Command::ConfigureWorkModes {
        command_id: "auto".into(),
        expected_provider_instance: "default".into(),
        expected_draft_revision: Some(revision),
        session_id: None,
        modes: WorkModes {
            runtime_mode: "auto".into(),
            interaction_mode: InteractionMode::Default,
        },
    });
    assert!(change.accepted, "{change:?}");
    let receipt = fx.release(pending).await;
    fx.assert_refused(
        command,
        &receipt,
        "Work mode changed while checking the provider. Send the message again.",
    );
    fx.assert_no_new_session(0);
    fx.engine.shutdown().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn model_selection_change_during_the_check_refuses_the_followup() {
    let fx = Fixture::open().await;
    let session = fx.session().await;
    let revision = fx.engine.subscribe().snapshot.provider_checks[0]
        .catalog_revision
        .clone()
        .unwrap();
    let command = send("during-model-change", &session);
    let pending = fx.hold(command.clone()).await;
    let change = fx.engine.dispatch(Command::ConfigureSessionModel {
        command_id: "high-effort".into(),
        session_id: session.clone(),
        expected_provider_instance: "default".into(),
        expected_catalog_revision: revision,
        model_selection: ModelSelection {
            provider: "Race peer".into(),
            model: "model".into(),
            effort: Some("high".into()),
            modes: vec![],
        },
    });
    assert!(change.accepted, "{change:?}");
    let receipt = fx.release(pending).await;
    fx.assert_refused(
        command,
        &receipt,
        "Model selection changed while checking the provider. Send the message again.",
    );
    assert_eq!(receipt.session_id.as_deref(), Some(session.as_str()));
    fx.assert_no_new_turn(&session, "not accepted", 1);
    fx.engine.shutdown().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn provider_profile_edit_during_the_check_refuses_the_first_message() {
    let home = TempDir::new().unwrap();
    let (fx, profile_id, revision) = Fixture::open_with_profile(&home).await;
    let command = start("during-profile-edit");
    let pending = fx.hold(command.clone()).await;
    let edit = fx.engine.dispatch(Command::EditProviderProfile {
        command_id: "rename-profile".into(),
        profile_id,
        expected_revision: revision,
        config: profile_config("Renamed", &home),
    });
    assert!(edit.accepted, "{edit:?}");
    // Let the renamed profile's check settle so the draft's model is unchanged.
    fx.setup_ready().await;
    let receipt = fx.release(pending).await;
    fx.assert_refused(
        command,
        &receipt,
        "Provider profile changed while checking its version. Send the message again.",
    );
    fx.assert_no_new_session(0);
    fx.engine.shutdown().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn setup_change_during_the_check_refuses_the_followup() {
    let fx = Fixture::open().await;
    let session = fx.session().await;
    let command = send("during-setup-change", &session);
    let pending = fx.hold(command.clone()).await;
    let _ = fx.engine.dispatch(Command::Configure {
        command_id: "missing-folder".into(),
        workspace: fx
            .root
            .path()
            .join("missing")
            .to_string_lossy()
            .into_owned(),
        model: None,
        effort: None,
        project_id: None,
        modes: vec![],
        provider_instance: None,
    });
    let receipt = fx.release(pending).await;
    fx.assert_refused(
        command,
        &receipt,
        "Provider setup changed while checking its version. Send the message again.",
    );
    fx.assert_no_new_turn(&session, "not accepted", 1);
    fx.engine.shutdown().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn lost_attachment_capability_during_the_check_refuses_the_first_message() {
    let fx = Fixture::open().await;
    let attachment = fx
        .engine
        .prepare_message_attachment_bytes(None, "note.txt", &STANDARD.encode(b"attached text"))
        .unwrap();
    let command = Command::SubmitAttachedMessage {
        skills: None,
        command_id: "attached".into(),
        target: AttachedMessageTarget::Draft {
            expected_draft_revision: None,
        },
        text: "with a file".into(),
        attachment_ids: vec![attachment.id.clone()],
    };
    let pending = fx.hold(command.clone()).await;
    fx.peer
        .controls
        .bound_without_attachments
        .store(true, SeqCst);
    let receipt = fx.release(pending).await;
    fx.assert_refused(command, &receipt, "This provider cannot send attachments.");
    fx.assert_no_new_session(0);
    // The draft attachment is kept for another attempt.
    assert!(
        fx.engine
            .read_draft_attachment(None, &attachment.id)
            .is_ok()
    );
    fx.engine.shutdown().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn failed_version_checks_refuse_a_first_message_and_an_unfinished_check() {
    let fx = Fixture::open().await;
    let session = fx.session().await;

    // A failed check refuses a first message. (A follow-up instead keeps a
    // failed Turn; followup_preflight.rs pins that branch.)
    *fx.peer.controls.failure.lock().unwrap() = Some("scripted version failure".into());
    let command = start("failed-first");
    let receipt = fx.engine.dispatch(command.clone());
    fx.assert_refused(
        command,
        &receipt,
        "Provider version check failed: scripted version failure",
    );
    assert_eq!(fx.engine.subscribe().snapshot.sessions.len(), 1);
    *fx.peer.controls.failure.lock().unwrap() = None;

    // A check that never returns a result refuses even a follow-up.
    fx.peer.controls.panic.store(true, SeqCst);
    let command = send("unfinished-check", &session);
    let receipt = fx.engine.dispatch(command.clone());
    fx.peer.controls.panic.store(false, SeqCst);
    fx.assert_refused(
        command,
        &receipt,
        "Provider version check failed: Provider version check failed unexpectedly",
    );
    fx.assert_no_new_turn(&session, "not accepted", 1);
    fx.engine.shutdown().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn archive_during_the_check_refuses_the_followup_and_keeps_it_archived() {
    let fx = Fixture::open().await;
    let session = fx.session().await;
    let command = send("during-archive", &session);
    let pending = fx.hold(command.clone()).await;
    let archive = fx.engine.dispatch(Command::ArchiveSession {
        command_id: "archive".into(),
        session_id: session.clone(),
    });
    assert!(archive.accepted, "{archive:?}");
    let receipt = fx.release(pending).await;
    // Exactly one outcome commits: the archive, with the Send refused.
    fx.assert_refused(
        command,
        &receipt,
        "This session is archived. Restore it before sending.",
    );
    fx.assert_no_new_turn(&session, "not accepted", 1);
    assert!(fx.engine.subscribe().snapshot.sessions.is_empty());
    fx.engine.shutdown().await;
}
