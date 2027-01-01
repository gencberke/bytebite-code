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
    fn descriptor(&self) -> bytebite_code_provider::ProviderDescriptor {
        bytebite_code_provider::ProviderDescriptor {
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
                modes: vec![],
                source: None,
            }],
        })
    }
    async fn open_runtime(
        &self,
        launch: bytebite_code_provider::RuntimeLaunch,
        _: &tokio::sync::mpsc::UnboundedSender<ProviderEvent>,
    ) -> Result<Box<dyn bytebite_code_provider::ProviderRuntime + '_>, String> {
        Ok(
            bytebite_code_provider_test_support::execution::scripted_runtime(
                launch,
                move |_, _, events| async move {
                    let _ = events.send(ProviderEvent::Terminal {
                        outcome: Outcome::Completed,
                    });
                    Ok(())
                },
            ),
        )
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
        launch: bytebite_code_provider::RuntimeLaunch,
        _: &tokio::sync::mpsc::UnboundedSender<ProviderEvent>,
    ) -> Result<Box<dyn bytebite_code_provider::ProviderRuntime + '_>, String> {
        Ok(
            bytebite_code_provider_test_support::execution::scripted_runtime(
                launch,
                move |_, _, events| async move {
                    let _ = events.send(ProviderEvent::Terminal {
                        outcome: Outcome::Completed,
                    });
                    Ok(())
                },
            ),
        )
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

/// The folder as the engine resolves a chosen folder (`path_spelling`).
fn canonical(directory: &tempfile::TempDir) -> PathBuf {
    bytebite_code_contracts::path_spelling::canonical(directory.path()).unwrap()
}

/// Waits up to five seconds for `done` to hold.
async fn eventually(what: &str, mut done: impl FnMut() -> bool) {
    timeout(Duration::from_secs(5), async {
        while !done() {
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    })
    .await
    .unwrap_or_else(|_| panic!("{what}"));
}

fn check_of(engine: &Engine, instance: &str) -> ProviderCheck {
    engine
        .subscribe()
        .snapshot
        .provider_checks
        .into_iter()
        .find(|check| check.provider_instance == instance)
        .unwrap()
}

fn draft_of(engine: &Engine) -> DraftState {
    engine.subscribe().snapshot.draft.unwrap()
}

/// An engine whose primary instance and named profiles need setup.
fn engine_with_profiles(store: &tempfile::TempDir, workspace: &tempfile::TempDir) -> Engine {
    let registry = ProviderRegistry::new("default", Arc::new(SetupProvider))
        .unwrap()
        .with_named_provider_factory(|_| Arc::new(SetupProvider));
    Engine::open_with_registry(canonical(workspace), registry, store.path().into())
}

/// Adds a named profile in `home` and waits for its first check to finish, so
/// a later stall of `home` holds only the work a test starts.
async fn add_profile(engine: &Engine, home: &Path) -> String {
    let add = engine.dispatch(Command::AddProviderProfile {
        command_id: id(),
        config: ProviderProfileConfig {
            driver: ProviderDriver::Codex,
            display_name: "Named".into(),
            config_home: home.to_string_lossy().into_owned(),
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
    eventually("the profile's first check finished", || {
        !check_of(engine, &instance).checking
    })
    .await;
    instance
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
            modes: vec![],
            provider_instance: None,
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

/// A provider whose native home is a configured folder, resolved as the
/// adapters resolve theirs.
#[derive(Clone)]
struct HomeProvider(PathBuf);

#[async_trait]
impl Provider for HomeProvider {
    fn for_turn(&self) -> Arc<dyn Provider> {
        Arc::new(self.clone())
    }
    fn configuration_directory(&self, workspace: &Path) -> Option<PathBuf> {
        bytebite_code_runtime::configuration_directory(
            Some(&self.0),
            "BYTEBITE_CODE_TEST_UNSET_HOME",
            ".unset",
            workspace,
        )
    }
    async fn open_runtime(
        &self,
        launch: bytebite_code_provider::RuntimeLaunch,
        _: &tokio::sync::mpsc::UnboundedSender<ProviderEvent>,
    ) -> Result<Box<dyn bytebite_code_provider::ProviderRuntime + '_>, String> {
        Ok(
            bytebite_code_provider_test_support::execution::scripted_runtime(
                launch,
                move |_, _, events| async move {
                    let _ = events.send(ProviderEvent::Terminal {
                        outcome: Outcome::Completed,
                    });
                    Ok(())
                },
            ),
        )
    }
}

/// A Session keeps its folder and its provider's home in the spelling the app
/// shows and hands on: the folder it names, never in Windows' verbatim form
/// (`\\?\C:\…`), which no provider reports a path in.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_session_keeps_its_folder_and_provider_home_in_plain_spelling() {
    let store = tempfile::tempdir().unwrap();
    let workspace = tempfile::tempdir().unwrap();
    let home = tempfile::tempdir().unwrap();
    let engine = Engine::open(
        workspace.path().into(),
        Arc::new(HomeProvider(home.path().into())),
        store.path().into(),
    );
    let receipt = engine.dispatch(Command::StartSession {
        command_id: "first".into(),
        text: "first".into(),
        expected_draft_revision: None,
    });
    assert!(receipt.accepted, "{receipt:?}");
    let session = engine.detail(&receipt.session_id.unwrap()).unwrap().session;
    let stored_home = session.provider_config_home.expect("the provider's home");
    for (stored, folder) in [
        (Path::new(&session.workspace), workspace.path()),
        (stored_home.as_path(), home.path()),
    ] {
        assert!(
            !stored.to_string_lossy().starts_with(r"\\?\"),
            "{}",
            stored.display()
        );
        assert_eq!(
            std::fs::canonicalize(stored).unwrap(),
            std::fs::canonicalize(folder).unwrap()
        );
    }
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
    let engine = engine_with_profiles(&store, &workspace);
    let instance = add_profile(&engine, &canonical(&home)).await;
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
    eventually(
        "the profile check finished after the folder answered",
        || !check_of(&engine, &instance).checking,
    )
    .await;
    engine.shutdown().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn selecting_a_profile_in_a_stalled_folder_answers_without_reading_it() {
    let store = tempfile::tempdir().unwrap();
    let workspace = tempfile::tempdir().unwrap();
    let home = tempfile::tempdir().unwrap();
    let engine = engine_with_profiles(&store, &workspace);
    let instance = add_profile(&engine, &canonical(&home)).await;
    let (release, _reading) = stall(&canonical(&home));
    let select = tokio::task::spawn_blocking({
        let engine = engine.clone();
        let instance = instance.clone();
        move || {
            engine.dispatch(Command::SelectProvider {
                command_id: "select-profile".into(),
                provider_instance: instance,
            })
        }
    });
    let answered = timeout(Duration::from_secs(2), select).await;
    unstall(&canonical(&home));
    drop(release);
    let receipt = answered
        .expect("selecting the profile waited for its stalled folder")
        .unwrap();
    assert!(receipt.accepted, "{receipt:?}");
    assert_eq!(draft_of(&engine).provider_instance, instance);
    engine.shutdown().await;
}

/// Dispatches `command` while `path` stalls and returns its receipt, failing
/// when the command waits for the stalled folder.
async fn dispatch_without_reading(
    engine: &Engine,
    path: &Path,
    command: Command,
) -> CommandReceipt {
    let (release, _reading) = stall(path);
    let dispatched = tokio::task::spawn_blocking({
        let engine = engine.clone();
        move || engine.dispatch(command)
    });
    let answered = timeout(Duration::from_secs(2), dispatched).await;
    unstall(path);
    drop(release);
    answered
        .expect("the command waited for the stalled folder")
        .unwrap()
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_repeated_first_message_answers_its_saved_receipt_without_reading_its_folder() {
    let store = tempfile::tempdir().unwrap();
    let workspace = tempfile::tempdir().unwrap();
    let engine = Engine::open(
        canonical(&workspace),
        Arc::new(PlainProvider),
        store.path().into(),
    );
    let first = Command::StartSession {
        command_id: "first".into(),
        text: "first".into(),
        expected_draft_revision: None,
    };
    let accepted = engine.dispatch(first.clone());
    assert!(accepted.accepted, "{accepted:?}");
    let repeated = dispatch_without_reading(&engine, &canonical(&workspace), first).await;
    assert_eq!(repeated, accepted);
    engine.shutdown().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_command_after_shutdown_is_refused_without_reading_its_folder() {
    let store = tempfile::tempdir().unwrap();
    let workspace = tempfile::tempdir().unwrap();
    let folder = tempfile::tempdir().unwrap();
    let engine = Engine::open(
        canonical(&workspace),
        Arc::new(PlainProvider),
        store.path().into(),
    );
    engine.shutdown().await;
    let receipt = dispatch_without_reading(
        &engine,
        &canonical(&folder),
        Command::AddProject {
            command_id: "late".into(),
            folder: canonical(&folder).to_string_lossy().into_owned(),
        },
    )
    .await;
    assert!(!receipt.accepted, "{receipt:?}");
}

/// A provider whose installer offers a newer release and holds the update
/// until the test lets it finish. Counts its checks.
#[derive(Clone, Default)]
struct UpdatablePeer {
    inspections: Arc<std::sync::atomic::AtomicU32>,
    update_gate: Arc<tokio::sync::Notify>,
}

#[async_trait]
impl Provider for UpdatablePeer {
    fn for_turn(&self) -> Arc<dyn Provider> {
        Arc::new(self.clone())
    }
    fn descriptor(&self) -> bytebite_code_provider::ProviderDescriptor {
        SetupProvider.descriptor()
    }
    fn prepare_version(&self) -> Result<Option<bytebite_code_provider::ProviderVersion>, String> {
        Ok(Some(bytebite_code_provider::ProviderVersion {
            version: "1.0.1".into(),
            compatibility: Default::default(),
        }))
    }
    async fn inspect(
        &self,
        workspace: PathBuf,
        registry: Option<Arc<dyn RuntimeRegistry>>,
    ) -> Result<ProviderAvailability, String> {
        self.inspections
            .fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        let mut availability = SetupProvider.inspect(workspace, registry).await?;
        availability.version = "1.0.1".into();
        Ok(availability)
    }
    async fn installation(
        &self,
        _: Arc<dyn RuntimeRegistry>,
    ) -> Option<Arc<dyn bytebite_code_provider::maintenance::ProviderInstallation>> {
        Some(Arc::new(self.clone()))
    }
    async fn open_runtime(
        &self,
        _: bytebite_code_provider::RuntimeLaunch,
        _: &tokio::sync::mpsc::UnboundedSender<ProviderEvent>,
    ) -> Result<Box<dyn bytebite_code_provider::ProviderRuntime + '_>, String> {
        Err("This test provider runs no Turns".into())
    }
}

#[async_trait]
impl bytebite_code_provider::maintenance::ProviderInstallation for UpdatablePeer {
    fn identity(&self) -> String {
        "peer".into()
    }
    fn command(&self) -> String {
        "peer upgrade".into()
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
        self.update_gate.notified().await;
        Ok(None)
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn an_update_stops_a_check_still_reading_its_draft_folder() {
    let store = tempfile::tempdir().unwrap();
    let workspace = tempfile::tempdir().unwrap();
    let peer = UpdatablePeer::default();
    let mut registry = ProviderRegistry::new("default", Arc::new(peer.clone())).unwrap();
    registry.register("second", Arc::new(peer.clone())).unwrap();
    let engine = Engine::open_with_registry(canonical(&workspace), registry, store.path().into());
    engine.start_provider_checks();
    // A shared install is eligible only after both instances are known.
    eventually("both instances share an eligible installer", || {
        engine
            .subscribe()
            .snapshot
            .provider_updates
            .entries
            .iter()
            .filter(|entry| {
                entry.state == ProviderUpdateState::Available && entry.manual_command.is_none()
            })
            .count()
            == 2
    })
    .await;
    let (release, reading) = stall(&canonical(&workspace));
    engine.start_unchecked_instance(&mut engine.0.lock_state().unwrap(), "default".into());
    reading
        .recv_timeout(Duration::from_secs(5))
        .expect("the next check reads the stalled draft folder");
    let update = engine.dispatch(Command::UpdateProviders {
        command_id: "update".into(),
        provider_instance: Some("second".into()),
    });
    assert!(update.accepted, "{update:?}");
    let check_stopped = !check_of(&engine, "default").checking;
    let draft_stopped = !draft_of(&engine).checking;
    unstall(&canonical(&workspace));
    drop(release);
    // Once its folder answers, a stopped check must not inspect the
    // provider its installer is replacing.
    tokio::time::sleep(Duration::from_millis(200)).await;
    let inspections = peer.inspections.load(std::sync::atomic::Ordering::SeqCst);
    peer.update_gate.notify_one();
    engine.shutdown().await;
    assert!(check_stopped, "the update left the draft's check running");
    assert!(draft_stopped, "the update left the draft waiting");
    assert_eq!(inspections, 2, "a check inspected the provider mid-update");
}

/// A setup provider whose checks each wait for a permit from the test.
#[derive(Clone)]
struct GatedProvider {
    permits: Arc<tokio::sync::Semaphore>,
}

impl Default for GatedProvider {
    fn default() -> Self {
        Self {
            permits: Arc::new(tokio::sync::Semaphore::new(0)),
        }
    }
}

#[async_trait]
impl Provider for GatedProvider {
    fn for_turn(&self) -> Arc<dyn Provider> {
        Arc::new(self.clone())
    }
    fn descriptor(&self) -> bytebite_code_provider::ProviderDescriptor {
        SetupProvider.descriptor()
    }
    async fn inspect(
        &self,
        workspace: PathBuf,
        registry: Option<Arc<dyn RuntimeRegistry>>,
    ) -> Result<ProviderAvailability, String> {
        self.permits.acquire().await.unwrap().forget();
        SetupProvider.inspect(workspace, registry).await
    }
    async fn open_runtime(
        &self,
        _: bytebite_code_provider::RuntimeLaunch,
        _: &tokio::sync::mpsc::UnboundedSender<ProviderEvent>,
    ) -> Result<Box<dyn bytebite_code_provider::ProviderRuntime + '_>, String> {
        Err("This test provider runs no Turns".into())
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_draft_waiting_on_a_check_gets_its_answer_after_moving_to_another_folder() {
    let store = tempfile::tempdir().unwrap();
    let workspace = tempfile::tempdir().unwrap();
    let other = tempfile::tempdir().unwrap();
    let gated = GatedProvider::default();
    let mut registry = ProviderRegistry::new("default", Arc::new(SetupProvider)).unwrap();
    registry
        .register("second", Arc::new(gated.clone()))
        .unwrap();
    let engine = Engine::open_with_registry(canonical(&workspace), registry, store.path().into());
    // A check of the other instance runs while the draft is elsewhere; the
    // draft then switches to that instance and waits for the running check.
    let recheck = engine.dispatch(Command::RecheckProvider {
        command_id: "recheck".into(),
        provider_instance: "second".into(),
    });
    assert!(recheck.accepted, "{recheck:?}");
    let select = engine.dispatch(Command::SelectProvider {
        command_id: "select".into(),
        provider_instance: "second".into(),
    });
    assert!(select.accepted, "{select:?}");
    assert!(draft_of(&engine).checking);
    // The check finishes and reads the draft's folder; meanwhile the draft
    // moves to another folder.
    let (release, reading) = stall(&canonical(&workspace));
    gated.permits.add_permits(1);
    reading
        .recv_timeout(Duration::from_secs(5))
        .expect("the finished check reads the draft's folder");
    let configure = engine.dispatch(Command::Configure {
        command_id: "configure".into(),
        workspace: canonical(&other).to_string_lossy().into_owned(),
        model: None,
        effort: None,
        project_id: None,
        modes: vec![],
        provider_instance: None,
    });
    assert!(configure.accepted, "{configure:?}");
    unstall(&canonical(&workspace));
    drop(release);
    eventually("the waiting draft got the check's answer", || {
        let draft = draft_of(&engine);
        !draft.checking && draft.selection.is_some()
    })
    .await;
    assert_eq!(
        draft_of(&engine).workspace,
        canonical(&other).to_string_lossy()
    );
    engine.shutdown().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_draft_waiting_on_a_profile_check_learns_that_its_folder_changed() {
    let store = tempfile::tempdir().unwrap();
    let workspace = tempfile::tempdir().unwrap();
    let home = tempfile::tempdir().unwrap();
    let home_path = canonical(&home);
    let engine = engine_with_profiles(&store, &workspace);
    let instance = add_profile(&engine, &home_path).await;
    // The profile's check reads its stalled folder while the draft, still on
    // the primary instance, switches to the profile and waits for that check.
    let (release, reading) = stall(&home_path);
    let recheck = engine.dispatch(Command::RecheckProvider {
        command_id: "recheck".into(),
        provider_instance: instance.clone(),
    });
    assert!(recheck.accepted, "{recheck:?}");
    reading
        .recv_timeout(Duration::from_secs(5))
        .expect("the check reads the profile folder");
    let select = engine.dispatch(Command::SelectProvider {
        command_id: "select".into(),
        provider_instance: instance.clone(),
    });
    assert!(select.accepted, "{select:?}");
    assert!(draft_of(&engine).checking);
    std::fs::remove_dir(&home_path).unwrap();
    unstall(&home_path);
    drop(release);
    eventually("the waiting draft learned the check's outcome", || {
        !draft_of(&engine).checking
    })
    .await;
    let draft = draft_of(&engine);
    assert_eq!(draft.provider_instance, instance);
    assert!(
        draft
            .error
            .is_some_and(|error| error.contains("configuration directory")),
        "the draft does not explain the changed profile folder"
    );
    engine.shutdown().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_draft_returning_to_a_provider_mid_check_gets_that_checks_answer() {
    let store = tempfile::tempdir().unwrap();
    let workspace = tempfile::tempdir().unwrap();
    let gated = GatedProvider::default();
    let mut registry = ProviderRegistry::new("default", Arc::new(SetupProvider)).unwrap();
    registry
        .register("second", Arc::new(gated.clone()))
        .unwrap();
    let engine = Engine::open_with_registry(canonical(&workspace), registry, store.path().into());
    // Selecting the instance starts its draft check; the draft leaves and
    // comes back while that check still runs.
    for instance in ["second", "default", "second"] {
        let select = engine.dispatch(Command::SelectProvider {
            command_id: id(),
            provider_instance: instance.into(),
        });
        assert!(select.accepted, "{select:?}");
    }
    assert!(draft_of(&engine).checking);
    gated.permits.add_permits(1);
    eventually("the returning draft got the running check's answer", || {
        let draft = draft_of(&engine);
        !draft.checking && draft.selection.is_some()
    })
    .await;
    engine.shutdown().await;
}

/// A setup provider that reads plan usage limits: one session window.
#[derive(Clone)]
struct UsageProvider;

fn usage_window(id: &str, used_percent: f64) -> UsageWindow {
    UsageWindow {
        id: id.into(),
        kind: if id == "weekly" {
            UsageWindowKind::Weekly
        } else {
            UsageWindowKind::Session
        },
        scope: None,
        used_percent,
        resets_at_ms: None,
        window_duration_mins: None,
    }
}

#[async_trait]
impl Provider for UsageProvider {
    fn for_turn(&self) -> Arc<dyn Provider> {
        Arc::new(self.clone())
    }
    fn descriptor(&self) -> bytebite_code_provider::ProviderDescriptor {
        SetupProvider.descriptor()
    }
    async fn inspect(
        &self,
        workspace: PathBuf,
        registry: Option<Arc<dyn RuntimeRegistry>>,
    ) -> Result<ProviderAvailability, String> {
        SetupProvider.inspect(workspace, registry).await
    }
    fn reads_usage_limits(&self) -> bool {
        true
    }
    async fn read_usage_limits(
        &self,
        _: PathBuf,
        _: Option<Arc<dyn RuntimeRegistry>>,
    ) -> Result<UsageLimitsReport, String> {
        Ok(UsageLimitsReport {
            plan: None,
            windows: vec![usage_window("primary", 10.0)],
            unavailable: None,
        })
    }
    async fn open_runtime(
        &self,
        _: bytebite_code_provider::RuntimeLaunch,
        _: &tokio::sync::mpsc::UnboundedSender<ProviderEvent>,
    ) -> Result<Box<dyn bytebite_code_provider::ProviderRuntime + '_>, String> {
        Err("This test provider runs no Turns".into())
    }
}

fn usage_of(engine: &Engine, instance: &str) -> Option<ProviderUsageLimits> {
    engine
        .subscribe()
        .snapshot
        .usage_limits
        .into_iter()
        .find(|limits| limits.provider_instance == instance)
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_usage_read_skipped_for_a_changed_profile_folder_keeps_live_usage() {
    usage_read_during_live_update(true, None).await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_successful_usage_read_cannot_replace_a_newer_turn_update() {
    usage_read_during_live_update(false, None).await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_usage_read_cannot_replace_a_turn_confirmation_of_the_current_limits() {
    usage_read_during_live_update(false, Some(40.0)).await;
}

async fn usage_read_during_live_update(change_folder: bool, prior_weekly: Option<f64>) {
    let store = tempfile::tempdir().unwrap();
    let workspace = tempfile::tempdir().unwrap();
    let home = tempfile::tempdir().unwrap();
    let home_path = canonical(&home);
    let registry = ProviderRegistry::new("default", Arc::new(SetupProvider))
        .unwrap()
        .with_named_provider_factory(|_| Arc::new(UsageProvider));
    let engine = Engine::open_with_registry(canonical(&workspace), registry, store.path().into());
    let instance = add_profile(&engine, &home_path).await;
    eventually("the first usage read finished", || {
        usage_of(&engine, &instance).is_some_and(|limits| !limits.reading)
    })
    .await;
    if let Some(used) = prior_weekly {
        let mut state = engine.0.lock_state().unwrap();
        engine.apply_usage_update(
            &mut state,
            &instance,
            None,
            vec![usage_window("weekly", used)],
        );
    }
    let prior = usage_of(&engine, &instance).unwrap();
    // A refresh reads the stalled profile folder while a running Turn
    // reports fresh usage. The delayed read may succeed or be skipped.
    let (release, reading) = stall(&home_path);
    let refresh = engine.dispatch(Command::RefreshUsageLimits {
        command_id: "refresh".into(),
        provider_instance: Some(instance.clone()),
    });
    assert!(refresh.accepted, "{refresh:?}");
    reading
        .recv_timeout(Duration::from_secs(5))
        .expect("the usage read checks the profile folder");
    {
        let mut state = engine.0.lock_state().unwrap();
        engine.apply_usage_update(
            &mut state,
            &instance,
            None,
            vec![usage_window("weekly", 40.0)],
        );
    }
    if change_folder {
        std::fs::remove_dir(&home_path).unwrap();
    }
    unstall(&home_path);
    drop(release);
    eventually("the delayed usage read settled", || {
        usage_of(&engine, &instance).is_none_or(|limits| !limits.reading)
    })
    .await;
    let limits = usage_of(&engine, &instance).expect("the live usage was removed");
    assert!(
        limits.windows.iter().any(|window| window.id == "weekly"),
        "the live usage was replaced by the earlier read: {limits:?}"
    );
    if prior_weekly.is_some() {
        assert_eq!(
            limits, prior,
            "a duplicate update should not advance checkedAtMs"
        );
    }
    engine.shutdown().await;
}
