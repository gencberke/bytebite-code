use super::*;
use async_trait::async_trait;
use std::sync::{Condvar, mpsc as std_mpsc};
use tokio::time::{Duration, timeout};

#[derive(Clone)]
struct CompletedProvider;

#[async_trait]
impl Provider for CompletedProvider {
    fn for_turn(&self) -> Arc<dyn Provider> {
        Arc::new(self.clone())
    }

    async fn open_runtime(
        &self,
        launch: bytebite_code_provider::RuntimeLaunch,
        _: &tokio::sync::mpsc::UnboundedSender<bytebite_code_provider::protocol::ProviderEvent>,
    ) -> Result<Box<dyn bytebite_code_provider::ProviderRuntime + '_>, String> {
        Ok(
            bytebite_code_provider_test_support::execution::scripted_runtime(
                launch,
                move |_, _, events| async move {
                    events
                        .send(ProviderEvent::ConversationConfirmed {
                            reference: "conversation".into(),
                        })
                        .unwrap();
                    events
                        .send(ProviderEvent::Terminal {
                            outcome: Outcome::Completed,
                        })
                        .unwrap();
                    Ok(())
                },
            ),
        )
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn shutdown_waits_for_queue_kick_before_releasing_store() {
    let directory = tempfile::tempdir().unwrap();
    let workspace = tempfile::tempdir().unwrap();
    let engine = Engine::open(
        workspace.path().into(),
        Arc::new(CompletedProvider),
        directory.path().into(),
    );
    let gate = Arc::new((Mutex::new(false), Condvar::new()));
    let (entered_tx, entered_rx) = std_mpsc::channel();
    *engine.0.queue_start_hook.lock().unwrap() = Some(Arc::new({
        let gate = gate.clone();
        move || {
            entered_tx.send(()).unwrap();
            let (released, ready) = &*gate;
            let mut released = released.lock().unwrap();
            while !*released {
                released = ready.wait(released).unwrap();
            }
        }
    }));
    let first = engine.dispatch(Command::StartSession {
        command_id: "first".into(),
        text: "first".into(),
        expected_draft_revision: None,
    });
    assert!(first.accepted);
    tokio::task::spawn_blocking(move || entered_rx.recv_timeout(Duration::from_secs(5)).unwrap())
        .await
        .unwrap();
    *engine.0.queue_start_hook.lock().unwrap() = None;
    let mut first_shutdown = tokio::spawn({
        let engine = engine.clone();
        async move { engine.shutdown().await }
    });
    let mut second_shutdown = tokio::spawn({
        let engine = engine.clone();
        async move { engine.shutdown().await }
    });
    let first_early = timeout(Duration::from_millis(150), &mut first_shutdown)
        .await
        .is_ok();
    let second_early = timeout(Duration::from_millis(150), &mut second_shutdown)
        .await
        .is_ok();
    let (released, ready) = &*gate;
    *released.lock().unwrap() = true;
    ready.notify_all();
    if !first_early {
        timeout(Duration::from_secs(5), first_shutdown)
            .await
            .unwrap()
            .unwrap();
    }
    if !second_early {
        timeout(Duration::from_secs(5), second_shutdown)
            .await
            .unwrap()
            .unwrap();
    }
    assert!(
        !first_early && !second_early,
        "a shutdown returned while a queue kick still owned the store"
    );
    drop(engine);
    let reopened = Engine::open(
        workspace.path().into(),
        Arc::new(CompletedProvider),
        directory.path().into(),
    );
    assert_eq!(reopened.snapshot().storage.unwrap().error, None);
    assert!(
        reopened
            .detail(first.session_id.as_deref().unwrap())
            .is_ok()
    );
    reopened.shutdown().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn quit_does_not_wait_for_a_queue_head_stalled_on_its_folder() {
    let directory = tempfile::tempdir().unwrap();
    let workspace = tempfile::tempdir().unwrap();
    let engine = Engine::open(
        workspace.path().canonicalize().unwrap(),
        Arc::new(CompletedProvider),
        directory.path().into(),
    );
    let first = engine.dispatch(Command::StartSession {
        command_id: "first".into(),
        text: "first".into(),
        expected_draft_revision: None,
    });
    assert!(first.accepted, "{:?}", first.error);
    let session = first.session_id.unwrap();
    timeout(Duration::from_secs(5), async {
        while engine.detail(&session).unwrap().session.turns[0]
            .status
            .is_active()
        {
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    })
    .await
    .unwrap();
    // The queued head's folder check never returns until the test ends.
    let (entered, stalled) = std_mpsc::channel();
    let (release, blocked) = std_mpsc::channel::<()>();
    let blocked = Arc::new(Mutex::new(blocked));
    *engine.0.admission_folder_hook.lock().unwrap() = Some(Arc::new(move || {
        let _ = entered.send(());
        let _ = blocked
            .lock()
            .unwrap()
            .recv_timeout(Duration::from_secs(20));
    }));
    let model_selection = engine.detail(&session).unwrap().session.turns[0]
        .model_selection
        .clone();
    let queued = engine.dispatch(Command::QueueMessage {
        stopping_turn_id: None,
        command_id: "queue".into(),
        session_id: session.clone(),
        text: "queued".into(),
        model_selection,
    });
    assert!(queued.accepted, "{:?}", queued.error);
    tokio::task::spawn_blocking(move || stalled.recv_timeout(Duration::from_secs(5)).unwrap())
        .await
        .unwrap();
    let finished = timeout(
        Duration::from_secs(5),
        engine.shutdown_within(Duration::from_millis(500)),
    )
    .await
    .expect("shutdown gives up at its limit");
    drop(release);
    assert!(finished, "Quit waited for the stalled folder check");
}

/// One worker, which the caller blocks: the check still runs on this runtime.
#[tokio::test(flavor = "multi_thread", worker_threads = 1)]
async fn a_version_check_starts_no_runtime_of_its_own() {
    let directory = tempfile::tempdir().unwrap();
    let workspace = tempfile::tempdir().unwrap();
    let engine = Engine::open(
        workspace.path().canonicalize().unwrap(),
        Arc::new(CompletedProvider),
        directory.path().into(),
    );
    let first = engine.dispatch(Command::StartSession {
        command_id: "first".into(),
        text: "first".into(),
        expected_draft_revision: None,
    });
    let session = first.session_id.unwrap();
    timeout(Duration::from_secs(5), async {
        while engine.detail(&session).unwrap().session.turns[0]
            .status
            .is_active()
            || engine
                .read_session_control(&session)
                .unwrap()
                .runtime_present
        {
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    })
    .await
    .unwrap();
    let (checked, checks) = std_mpsc::channel();
    let checked = Mutex::new(checked);
    *engine.0.admission_folder_hook.lock().unwrap() = Some(Arc::new(move || {
        let runtime = tokio::runtime::Handle::current().id();
        let _ = checked.lock().unwrap().send(runtime);
    }));
    let caller = engine.clone();
    let sent = timeout(
        Duration::from_secs(5),
        tokio::spawn(async move {
            caller.dispatch(Command::SendMessage {
                command_id: "second".into(),
                session_id: session,
                text: "second".into(),
            })
        }),
    )
    .await
    .expect("the check waited for the worker its caller holds")
    .unwrap();
    assert!(sent.accepted, "{:?}", sent.error);
    let here = tokio::runtime::Handle::current().id();
    assert_eq!(checks.try_iter().collect::<Vec<_>>(), [here, here]);
    engine.shutdown().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn queueing_on_a_profile_with_a_stalled_folder_leaves_the_engine_free() {
    let directory = tempfile::tempdir().unwrap();
    let workspace = tempfile::tempdir().unwrap();
    let home = tempfile::tempdir().unwrap();
    let home_path = home.path().canonicalize().unwrap();
    let registry = ProviderRegistry::new("default", Arc::new(CompletedProvider))
        .unwrap()
        .with_named_provider_factory(|_| Arc::new(CompletedProvider));
    let engine = Engine::open_with_registry(
        workspace.path().canonicalize().unwrap(),
        registry,
        directory.path().into(),
    );
    let add = engine.dispatch(Command::AddProviderProfile {
        command_id: "add-profile".into(),
        config: ProviderProfileConfig {
            driver: ProviderDriver::Codex,
            display_name: "Named".into(),
            config_home: home_path.to_string_lossy().into_owned(),
            executable_path: None,
        },
    });
    assert!(add.accepted, "{add:?}");
    let profile = engine.subscribe().snapshot.provider_profiles.remove(0);
    let select = engine.dispatch(Command::SelectProvider {
        command_id: "select-profile".into(),
        provider_instance: profile.provider_instance.clone(),
    });
    assert!(select.accepted, "{select:?}");
    let first = engine.dispatch(Command::StartSession {
        command_id: "first".into(),
        text: "first".into(),
        expected_draft_revision: None,
    });
    assert!(first.accepted, "{:?}", first.error);
    let session = first.session_id.unwrap();
    timeout(Duration::from_secs(5), async {
        while engine.detail(&session).unwrap().session.turns[0]
            .status
            .is_active()
            || engine
                .read_session_control(&session)
                .unwrap()
                .runtime_present
        {
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    })
    .await
    .unwrap();
    assert_eq!(
        engine.detail(&session).unwrap().session.provider_instance,
        profile.provider_instance
    );

    // Every read of the profile folder now stalls until the test ends.
    let (release, blocked) = std_mpsc::channel::<()>();
    let blocked = Arc::new(Mutex::new(blocked));
    directory_identity::stall_folder(
        &home_path,
        Arc::new(move || {
            let _ = blocked
                .lock()
                .unwrap()
                .recv_timeout(Duration::from_secs(20));
        }),
    );
    let model_selection = engine.detail(&session).unwrap().session.turns[0]
        .model_selection
        .clone();
    let queued = tokio::task::spawn_blocking({
        let engine = engine.clone();
        let session = session.clone();
        move || {
            engine.dispatch(Command::QueueMessage {
                stopping_turn_id: None,
                command_id: "queue".into(),
                session_id: session,
                text: "queued".into(),
                model_selection,
            })
        }
    });
    let free = timeout(Duration::from_secs(2), async {
        let receipt = queued.await.unwrap();
        assert!(receipt.accepted, "{receipt:?}");
        engine.detail(&session).unwrap()
    })
    .await;
    directory_identity::release_folder(&home_path);
    drop(release);
    free.expect("queueing waited on the stalled profile folder under the engine lock");
    engine.shutdown().await;
}

#[tokio::test]
async fn app_restart_reserves_idle_engine_only_after_installer_finishes() {
    let directory = tempfile::tempdir().unwrap();
    let workspace = tempfile::tempdir().unwrap();
    let engine = Engine::open(
        workspace.path().into(),
        Arc::new(CompletedProvider),
        directory.path().into(),
    );
    let (done, receiver) = tokio::sync::watch::channel(false);
    engine
        .0
        .state
        .lock()
        .unwrap()
        .maintenance
        .jobs
        .push(receiver);
    assert!(!engine.reserve_idle_shutdown());
    done.send(true).unwrap();
    let saved = engine.dispatch(Command::SaveSetting {
        command_id: "change-channel".into(),
        setting: Setting {
            key: "bytebite.appUpdateChannel".into(),
            value: "stable".into(),
        },
    });
    assert!(saved.accepted, "{saved:?}");
    // The user changed channels while the package was being verified.
    assert!(!engine.reserve_idle_restart(Some("beta")));
    assert!(!engine.reserve_idle_restart(None));
    assert!(engine.reserve_idle_restart(Some("stable")));
    assert!(!engine.reserve_idle_shutdown());
    engine.shutdown().await;
    assert!(engine.release_history_for_restart());
    let reopened = Engine::open(
        workspace.path().into(),
        Arc::new(CompletedProvider),
        directory.path().into(),
    );
    assert_eq!(reopened.snapshot().storage.unwrap().error, None);
    reopened.shutdown().await;
}
