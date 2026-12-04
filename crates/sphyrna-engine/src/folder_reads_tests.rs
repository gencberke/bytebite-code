//! A folder on a stalled mount holds only the work that reads it (GEN-157):
//! every other command still gets the engine state lock.
use super::*;
use async_trait::async_trait;
use std::sync::mpsc as std_mpsc;
use tokio::time::{Duration, timeout};

/// A provider that needs setup, so the engine keeps a draft and checks it.
#[derive(Clone)]
struct SetupProvider;

#[async_trait]
impl Provider for SetupProvider {
    fn for_turn(&self) -> Arc<dyn Provider> {
        Arc::new(self.clone())
    }
    fn descriptor(&self) -> sphyrna_provider::ProviderDescriptor {
        sphyrna_provider::ProviderDescriptor {
            name: "Codex".into(),
            requires_setup: true,
            runtime_mode: "mode".into(),
            capabilities: Default::default(),
        }
    }
    async fn inspect(
        &self,
        _workspace: PathBuf,
        _registry: Option<Arc<dyn RuntimeRegistry>>,
    ) -> Result<ProviderAvailability, String> {
        Ok(ProviderAvailability {
            executable: "/usr/bin/true".into(),
            title_unavailable_reason: None,
            version: "1".into(),
            compatibility: Default::default(),
            models: vec![ModelInfo {
                id: "model".into(),
                label: "model".into(),
                efforts: vec!["medium".into()],
                default_effort: "medium".into(),
                is_default: true,
            }],
        })
    }
    async fn open_runtime(
        &self,
        launch: sphyrna_provider::RuntimeLaunch,
        _: &tokio::sync::mpsc::UnboundedSender<ProviderEvent>,
    ) -> Result<Box<dyn sphyrna_provider::ProviderRuntime + '_>, String> {
        Ok(sphyrna_provider_test_support::execution::scripted_runtime(
            launch,
            move |_, _, events| async move {
                let _ = events.send(ProviderEvent::Terminal {
                    outcome: Outcome::Completed,
                });
                Ok(())
            },
        ))
    }
}

/// A provider with no setup: the engine starts a first message in its fixture folder.
#[derive(Clone)]
struct PlainProvider;

#[async_trait]
impl Provider for PlainProvider {
    fn for_turn(&self) -> Arc<dyn Provider> {
        Arc::new(self.clone())
    }
    async fn open_runtime(
        &self,
        launch: sphyrna_provider::RuntimeLaunch,
        _: &tokio::sync::mpsc::UnboundedSender<ProviderEvent>,
    ) -> Result<Box<dyn sphyrna_provider::ProviderRuntime + '_>, String> {
        Ok(sphyrna_provider_test_support::execution::scripted_runtime(
            launch,
            move |_, _, events| async move {
                let _ = events.send(ProviderEvent::Terminal {
                    outcome: Outcome::Completed,
                });
                Ok(())
            },
        ))
    }
}

/// Every read of `path` stalls until the returned sender is used or dropped.
/// The receiver reports that a read has started.
fn stall(path: &Path) -> (std_mpsc::Sender<()>, std_mpsc::Receiver<()>) {
    let (release, blocked) = std_mpsc::channel::<()>();
    let (entered, reading) = std_mpsc::channel::<()>();
    let blocked = Mutex::new(blocked);
    let entered = Mutex::new(entered);
    directory_identity::stall_folder(
        path,
        Arc::new(move || {
            let _ = entered.lock().unwrap().send(());
            let _ = blocked
                .lock()
                .unwrap()
                .recv_timeout(Duration::from_secs(20));
        }),
    );
    (release, reading)
}

fn unstall(path: &Path) {
    directory_identity::release_folder(path);
}

/// Runs `command` while `path` stalls and checks that another command is
/// answered meanwhile; then lets the read finish and returns its receipt.
async fn command_while_stalled(engine: &Engine, path: &Path, command: Command) -> CommandReceipt {
    let (release, reading) = stall(path);
    let stalled = tokio::task::spawn_blocking({
        let engine = engine.clone();
        move || engine.dispatch(command)
    });
    reading
        .recv_timeout(Duration::from_secs(5))
        .expect("the command reads the stalled folder");
    let other = tokio::task::spawn_blocking({
        let engine = engine.clone();
        move || {
            engine.dispatch(Command::SelectSession {
                command_id: id(),
                session_id: None,
            })
        }
    });
    let free = timeout(Duration::from_secs(2), other).await;
    unstall(path);
    drop(release);
    let receipt = stalled.await.unwrap();
    let selected = free.expect("another command waited for the stalled folder");
    assert!(selected.unwrap().accepted);
    receipt
}

fn canonical(directory: &tempfile::TempDir) -> PathBuf {
    directory.path().canonicalize().unwrap()
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn adding_a_project_in_a_stalled_folder_holds_only_that_command() {
    let store = tempfile::tempdir().unwrap();
    let workspace = tempfile::tempdir().unwrap();
    let folder = tempfile::tempdir().unwrap();
    let engine = Engine::open(
        canonical(&workspace),
        Arc::new(PlainProvider),
        store.path().into(),
    );
    let receipt = command_while_stalled(
        &engine,
        &canonical(&folder),
        Command::AddProject {
            command_id: "add".into(),
            folder: canonical(&folder).to_string_lossy().into_owned(),
        },
    )
    .await;
    assert!(receipt.accepted, "{receipt:?}");
    engine.shutdown().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn choosing_a_stalled_draft_folder_holds_only_that_command() {
    let store = tempfile::tempdir().unwrap();
    let workspace = tempfile::tempdir().unwrap();
    let folder = tempfile::tempdir().unwrap();
    let engine = Engine::open(
        canonical(&workspace),
        Arc::new(SetupProvider),
        store.path().into(),
    );
    let receipt = command_while_stalled(
        &engine,
        &canonical(&folder),
        Command::Configure {
            command_id: "configure".into(),
            workspace: canonical(&folder).to_string_lossy().into_owned(),
            model: None,
            effort: None,
            project_id: None,
        },
    )
    .await;
    assert!(receipt.accepted, "{receipt:?}");
    let draft = engine.subscribe().snapshot.draft.unwrap();
    assert_eq!(draft.workspace, canonical(&folder).to_string_lossy());
    engine.shutdown().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_first_message_in_a_stalled_folder_holds_only_that_command() {
    let store = tempfile::tempdir().unwrap();
    let workspace = tempfile::tempdir().unwrap();
    let engine = Engine::open(
        canonical(&workspace),
        Arc::new(PlainProvider),
        store.path().into(),
    );
    let receipt = command_while_stalled(
        &engine,
        &canonical(&workspace),
        Command::StartSession {
            command_id: "first".into(),
            text: "first".into(),
            expected_draft_revision: None,
        },
    )
    .await;
    assert!(receipt.accepted, "{receipt:?}");
    let session = engine.detail(&receipt.session_id.unwrap()).unwrap().session;
    assert_eq!(session.workspace, canonical(&workspace).to_string_lossy());
    engine.shutdown().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn starting_checks_for_a_draft_in_a_stalled_folder_holds_only_that_check() {
    let store = tempfile::tempdir().unwrap();
    let workspace = tempfile::tempdir().unwrap();
    let engine = Engine::open(
        canonical(&workspace),
        Arc::new(SetupProvider),
        store.path().into(),
    );
    let (release, reading) = stall(&canonical(&workspace));
    let starting = tokio::task::spawn_blocking({
        let engine = engine.clone();
        move || engine.start_provider_checks()
    });
    reading
        .recv_timeout(Duration::from_secs(5))
        .expect("the check reads the stalled draft folder");
    let other = tokio::task::spawn_blocking({
        let engine = engine.clone();
        move || {
            engine.dispatch(Command::SelectSession {
                command_id: "select".into(),
                session_id: None,
            })
        }
    });
    let free = timeout(Duration::from_secs(2), other).await;
    unstall(&canonical(&workspace));
    drop(release);
    starting.await.unwrap();
    assert!(
        free.expect("a command waited for the stalled draft folder")
            .unwrap()
            .accepted
    );
    // The check resumes once the folder answers and fills the draft.
    timeout(Duration::from_secs(5), async {
        while engine
            .subscribe()
            .snapshot
            .draft
            .is_none_or(|draft| draft.checking || draft.selection.is_none())
        {
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    })
    .await
    .expect("the draft check finished after the folder answered");
    engine.shutdown().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn checking_a_profile_in_a_stalled_folder_holds_only_that_check() {
    let store = tempfile::tempdir().unwrap();
    let workspace = tempfile::tempdir().unwrap();
    let home = tempfile::tempdir().unwrap();
    let registry = ProviderRegistry::new("default", Arc::new(SetupProvider))
        .unwrap()
        .with_named_provider_factory(|_| Arc::new(SetupProvider));
    let engine = Engine::open_with_registry(canonical(&workspace), registry, store.path().into());
    let add = engine.dispatch(Command::AddProviderProfile {
        command_id: "add-profile".into(),
        config: ProviderProfileConfig {
            driver: ProviderDriver::Codex,
            display_name: "Named".into(),
            config_home: canonical(&home).to_string_lossy().into_owned(),
            executable_path: None,
        },
    });
    assert!(add.accepted, "{add:?}");
    let instance = engine
        .subscribe()
        .snapshot
        .provider_profiles
        .remove(0)
        .provider_instance;
    let checked = |engine: &Engine| {
        engine
            .subscribe()
            .snapshot
            .provider_checks
            .into_iter()
            .find(|check| check.provider_instance == instance)
            .is_some_and(|check| !check.checking)
    };
    let receipt = command_while_stalled(
        &engine,
        &canonical(&home),
        Command::RecheckProvider {
            command_id: "recheck".into(),
            provider_instance: instance.clone(),
        },
    )
    .await;
    assert!(receipt.accepted, "{receipt:?}");
    timeout(Duration::from_secs(5), async {
        while !checked(&engine) {
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    })
    .await
    .expect("the profile check finished after the folder answered");
    engine.shutdown().await;
}
