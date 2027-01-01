//! GEN-223: an account added with only a name gets an app-owned directory and signs in from the app.
use async_trait::async_trait;
use bytebite_code_contracts::{
    Command, ModelInfo, ProviderAvailability, ProviderCapabilities, ProviderCheck, ProviderDriver,
    ProviderProfileConfig,
};
use bytebite_code_engine::{Engine, LocalTarget, ProviderRegistry};
use bytebite_code_provider::{
    Provider, ProviderDescriptor, RuntimeRegistry, sign_in::SignInRequest,
};
use std::{
    path::PathBuf,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
};
use tokio::{
    sync::Notify,
    time::{Duration, sleep, timeout},
};

#[derive(Default)]
struct Account {
    missing: AtomicBool,
    signed_in: AtomicBool,
    fail: AtomicBool,
    panic: AtomicBool,
    hold_runtime: AtomicBool,
    runtime: Mutex<Option<Arc<dyn RuntimeRegistry>>>,
    finish: Notify,
    cancelling: AtomicBool,
    cleanup: Notify,
    cleaned: AtomicBool,
    ended: AtomicBool,
    emails: Mutex<Vec<Option<String>>>,
}

#[derive(Clone)]
struct Peer(Arc<Account>);

#[async_trait]
impl Provider for Peer {
    fn for_turn(&self) -> Arc<dyn Provider> {
        Arc::new(self.clone())
    }
    fn descriptor(&self) -> ProviderDescriptor {
        ProviderDescriptor {
            name: "Codex".into(),
            requires_setup: true,
            runtime_mode: "test".into(),
            capabilities: ProviderCapabilities::default(),
        }
    }
    async fn inspect(
        &self,
        _: PathBuf,
        _: Option<Arc<dyn RuntimeRegistry>>,
    ) -> Result<ProviderAvailability, String> {
        if !self.0.signed_in.load(Ordering::SeqCst) {
            return Err(
                "Codex is not signed in. Sign in from Settings → Providers, then retry setup."
                    .into(),
            );
        }
        Ok(ProviderAvailability {
            executable: "codex".into(),
            title_unavailable_reason: None,
            version: "1".into(),
            compatibility: Default::default(),
            models: vec![ModelInfo {
                id: "m".into(),
                label: "m".into(),
                efforts: vec![],
                default_effort: String::new(),
                is_default: true,
                modes: vec![],
                source: None,
            }],
        })
    }
    async fn inspect_with_version(
        &self,
        workspace: PathBuf,
        registry: Option<Arc<dyn RuntimeRegistry>>,
        _: &mut Option<String>,
    ) -> Result<ProviderAvailability, bytebite_code_provider::InspectionError> {
        if self.0.missing.load(Ordering::SeqCst) {
            return Err(bytebite_code_provider::InspectionError::missing("No CLI"));
        }
        self.inspect(workspace, registry).await.map_err(Into::into)
    }
    async fn install(
        &self,
        registry: Arc<dyn RuntimeRegistry>,
        cancel: tokio::sync::oneshot::Receiver<()>,
    ) -> Result<(), String> {
        tokio::select! {
            _ = self.0.finish.notified() => {
                self.0.missing.store(false, Ordering::SeqCst);
                Ok(())
            }
            _ = cancel => {
                let refused = registry.authorize_start(&mut || Ok(())).is_err();
                self.0.cancelling.store(refused, Ordering::SeqCst);
                Err("Cancelled".into())
            }
        }
    }
    async fn sign_in(&self, mut request: SignInRequest) -> Result<(), String> {
        struct Login<'a>(&'a AtomicBool);
        impl Drop for Login<'_> {
            fn drop(&mut self) {
                self.0.store(true, Ordering::SeqCst);
            }
        }
        let _login = Login(&self.0.ended);
        self.0.emails.lock().unwrap().push(request.email.clone());
        if self.0.fail.load(Ordering::SeqCst) {
            return Err("The browser sign-in was declined.".into());
        }
        (request.on_url)("https://example.test/sign-in".into());
        if self.0.panic.load(Ordering::SeqCst) {
            panic!("the scripted sign-in panicked");
        }
        if self.0.hold_runtime.load(Ordering::SeqCst) {
            let registry = request.registry.unwrap();
            registry.store("login", "scripted")?;
            *self.0.runtime.lock().unwrap() = Some(registry);
        }
        tokio::select! {
            _ = self.0.finish.notified() => {
                self.0.signed_in.store(true, Ordering::SeqCst);
                Ok(())
            }
            _ = &mut request.cancel => {
                self.0.cancelling.store(true, Ordering::SeqCst);
                self.0.cleanup.notified().await;
                self.0.cleaned.store(true, Ordering::SeqCst);
                Err("Sign-in cancelled.".into())
            },
        }
    }
    async fn open_runtime(
        &self,
        _: bytebite_code_provider::RuntimeLaunch,
        _: &tokio::sync::mpsc::UnboundedSender<bytebite_code_provider::protocol::ProviderEvent>,
    ) -> Result<Box<dyn bytebite_code_provider::ProviderRuntime + '_>, String> {
        unreachable!("no work is started")
    }
}

fn uuid() -> String {
    uuid::Uuid::new_v4().to_string()
}

async fn wait(mut condition: impl FnMut() -> bool) {
    timeout(Duration::from_secs(5), async {
        while !condition() {
            sleep(Duration::from_millis(5)).await;
        }
    })
    .await
    .unwrap();
}

fn check(engine: &Engine, instance: &str) -> ProviderCheck {
    engine
        .subscribe()
        .snapshot
        .provider_checks
        .into_iter()
        .find(|check| check.provider_instance == instance)
        .unwrap()
}

fn sign_in(
    engine: &Engine,
    instance: &str,
    email: Option<&str>,
) -> bytebite_code_contracts::CommandReceipt {
    engine.dispatch(Command::SignInProvider {
        command_id: uuid(),
        provider_instance: instance.into(),
        email: email.map(Into::into),
    })
}

/// Opens a store whose named profiles all share one fake account, and adds "Work" with no paths.
fn open_with_work(data: &std::path::Path, account: &Arc<Account>) -> (Engine, String) {
    let named = Peer(account.clone());
    let providers = ProviderRegistry::new("default", Arc::new(Peer(Arc::default())))
        .unwrap()
        .with_named_provider_factory(move |_| Arc::new(named.clone()));
    let engine = Engine::open_with_registry(std::env::temp_dir(), providers, data.into());
    let receipt = engine.dispatch(Command::AddProviderProfile {
        command_id: uuid(),
        config: ProviderProfileConfig {
            driver: ProviderDriver::Codex,
            display_name: "Work".into(),
            config_home: String::new(),
            executable_path: None,
        },
    });
    assert!(receipt.accepted, "{receipt:?}");
    let profile = engine.subscribe().snapshot.provider_profiles.remove(0);
    (engine, profile.provider_instance)
}

#[tokio::test]
async fn install_is_exclusive_cancellable_and_rechecks_the_provider() {
    let data = tempfile::tempdir().unwrap();
    let account = Arc::<Account>::default();
    account.missing.store(true, Ordering::SeqCst);
    account.signed_in.store(true, Ordering::SeqCst);
    let registry = ProviderRegistry::new("default", Arc::new(Peer(account.clone()))).unwrap();
    let engine = Engine::open_with_registry(std::env::temp_dir(), registry, data.path().into());
    let install = || {
        engine.dispatch(Command::InstallProvider {
            command_id: uuid(),
            provider_instance: "default".into(),
        })
    };
    engine.start_provider_checks();
    wait(|| check(&engine, "default").error.is_some()).await;
    assert!(install().accepted);
    assert!(check(&engine, "default").install.unwrap().running);
    assert!(!install().accepted);
    assert!(!sign_in(&engine, "default", None).accepted);
    assert!(!engine.reserve_idle_shutdown());
    assert!(
        engine
            .dispatch(Command::CancelProviderInstall {
                command_id: uuid(),
                provider_instance: "default".into()
            })
            .accepted
    );
    wait(|| {
        let current = check(&engine, "default");
        current.install.is_none() && !current.checking && current.error.is_some()
    })
    .await;
    assert!(account.cancelling.load(Ordering::SeqCst));
    assert!(install().accepted);
    account.finish.notify_one();
    wait(|| check(&engine, "default").availability.is_some()).await;
    assert!(!install().accepted);
    assert!(
        engine
            .subscribe()
            .snapshot
            .draft
            .unwrap()
            .selection
            .is_some()
    );
    engine.shutdown().await;
}

#[tokio::test]
async fn a_name_only_account_gets_a_private_app_owned_directory() {
    let data = tempfile::tempdir().unwrap();
    let (engine, _) = open_with_work(data.path(), &Arc::default());
    let profile = engine.subscribe().snapshot.provider_profiles.remove(0);
    let expected = bytebite_code_contracts::path_spelling::canonical(data.path())
        .unwrap()
        .join("providers")
        .join(&profile.id);
    assert_eq!(PathBuf::from(&profile.config_home), expected);
    assert!(expected.is_dir());
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = std::fs::metadata(&expected).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o700);
    }
    engine.shutdown().await;
}

#[tokio::test]
async fn sign_in_shows_its_address_runs_once_and_a_finished_one_rechecks_the_account() {
    let data = tempfile::tempdir().unwrap();
    let account = Arc::<Account>::default();
    let (engine, instance) = open_with_work(data.path(), &account);
    wait(|| {
        let check = check(&engine, &instance);
        !check.checking && check.error.is_some()
    })
    .await;

    assert!(sign_in(&engine, &instance, Some("me@example.test")).accepted);
    wait(|| {
        check(&engine, &instance)
            .sign_in
            .is_some_and(|s| s.running && s.url.as_deref() == Some("https://example.test/sign-in"))
    })
    .await;
    assert_eq!(
        account.emails.lock().unwrap().as_slice(),
        [Some("me@example.test".to_string())]
    );
    let second = sign_in(&engine, &instance, None);
    assert_eq!(
        second.error.as_deref(),
        Some("A sign-in is already running for this provider")
    );

    account.finish.notify_one();
    wait(|| {
        let check = check(&engine, &instance);
        check.sign_in.is_none() && !check.checking && check.availability.is_some()
    })
    .await;
    assert_eq!(check(&engine, &instance).error, None);
    engine.shutdown().await;
}

#[tokio::test]
async fn a_cancelled_sign_in_clears_and_a_failed_one_keeps_its_reason() {
    let data = tempfile::tempdir().unwrap();
    let account = Arc::<Account>::default();
    let (engine, instance) = open_with_work(data.path(), &account);

    assert!(sign_in(&engine, &instance, None).accepted);
    wait(|| {
        check(&engine, &instance)
            .sign_in
            .is_some_and(|s| s.url.is_some())
    })
    .await;
    assert!(
        engine
            .dispatch(Command::CancelProviderSignIn {
                command_id: uuid(),
                provider_instance: instance.clone(),
            })
            .accepted
    );
    wait(|| account.cancelling.load(Ordering::SeqCst)).await;
    assert!(!sign_in(&engine, &instance, None).accepted);
    account.cleanup.notify_one();
    wait(|| check(&engine, &instance).sign_in.is_none()).await;
    assert!(!account.signed_in.load(Ordering::SeqCst));

    account.fail.store(true, Ordering::SeqCst);
    assert!(sign_in(&engine, &instance, None).accepted);
    wait(|| {
        check(&engine, &instance).sign_in.is_some_and(|s| {
            !s.running && s.error.as_deref() == Some("The browser sign-in was declined.")
        })
    })
    .await;
    // A failed sign-in can be tried again.
    account.fail.store(false, Ordering::SeqCst);
    assert!(sign_in(&engine, &instance, None).accepted);
    account.cleanup.notify_one();
    engine.shutdown().await;
}

#[tokio::test]
async fn signing_in_the_selected_account_refreshes_the_draft() {
    let data = tempfile::tempdir().unwrap();
    let account = Arc::<Account>::default();
    let registry = ProviderRegistry::new("default", Arc::new(Peer(account.clone()))).unwrap();
    let engine = Engine::open_with_registry(std::env::temp_dir(), registry, data.path().into());
    engine.start_provider_checks();
    wait(|| engine.subscribe().snapshot.draft.unwrap().error.is_some()).await;
    assert!(sign_in(&engine, "default", None).accepted);
    let removal = engine.dispatch(Command::RemoveProvider {
        command_id: uuid(),
        provider_instance: "default".into(),
    });
    assert!(removal.error.unwrap().contains("sign-in"));
    account.finish.notify_one();
    wait(|| check(&engine, "default").availability.is_some()).await;
    let draft = engine.subscribe().snapshot.draft.unwrap();
    assert_eq!(draft.error, None);
    assert_eq!(draft.selection.unwrap().model, "m");
    engine.shutdown().await;
}

#[tokio::test]
async fn a_profile_keeps_its_sign_in_controls_until_cleanup_finishes() {
    let data = tempfile::tempdir().unwrap();
    let account = Arc::<Account>::default();
    let (engine, instance) = open_with_work(data.path(), &account);
    let profile = engine.subscribe().snapshot.provider_profiles.remove(0);
    assert!(sign_in(&engine, &instance, None).accepted);
    wait(|| {
        check(&engine, &instance)
            .sign_in
            .is_some_and(|s| s.url.is_some())
    })
    .await;
    let edit = engine.dispatch(Command::EditProviderProfile {
        command_id: uuid(),
        profile_id: profile.id.clone(),
        expected_revision: profile.revision.clone(),
        config: ProviderProfileConfig {
            driver: profile.driver,
            display_name: "Renamed".into(),
            config_home: profile.config_home,
            executable_path: None,
        },
    });
    assert!(!edit.accepted);
    let remove = || {
        engine.dispatch(Command::RemoveProviderProfile {
            command_id: uuid(),
            profile_id: profile.id.clone(),
            expected_revision: profile.revision.clone(),
        })
    };
    assert!(!remove().accepted);
    assert!(check(&engine, &instance).sign_in.unwrap().url.is_some());
    assert!(
        engine
            .dispatch(Command::CancelProviderSignIn {
                command_id: uuid(),
                provider_instance: instance.clone(),
            })
            .accepted
    );
    wait(|| account.cancelling.load(Ordering::SeqCst)).await;
    assert!(!remove().accepted);
    account.cleanup.notify_one();
    wait(|| check(&engine, &instance).sign_in.is_none()).await;
    assert!(remove().accepted);
    engine.shutdown().await;
}

#[tokio::test]
async fn a_panicking_sign_in_reports_failure_and_allows_retry() {
    let data = tempfile::tempdir().unwrap();
    let account = Arc::<Account>::default();
    let (engine, instance) = open_with_work(data.path(), &account);
    account.panic.store(true, Ordering::SeqCst);
    assert!(sign_in(&engine, &instance, None).accepted);
    wait(|| account.ended.load(Ordering::SeqCst)).await;
    let failed = check(&engine, &instance).sign_in.unwrap();
    assert!(!failed.running);
    assert!(failed.error.is_some());
    assert!(failed.url.is_none());
    account.panic.store(false, Ordering::SeqCst);
    assert!(sign_in(&engine, &instance, None).accepted);
    account.finish.notify_one();
    wait(|| check(&engine, &instance).availability.is_some()).await;
    engine.shutdown().await;
}

#[tokio::test]
async fn cancel_ends_a_stalled_sign_in_but_guards_the_profile_until_its_job_exits() {
    let data = tempfile::tempdir().unwrap();
    let account = Arc::<Account>::default();
    let (engine, instance) = open_with_work(data.path(), &account);
    let profile = engine.subscribe().snapshot.provider_profiles.remove(0);
    account.hold_runtime.store(true, Ordering::SeqCst);
    assert!(sign_in(&engine, &instance, None).accepted);
    wait(|| account.runtime.lock().unwrap().is_some()).await;
    assert!(
        engine
            .dispatch(Command::CancelProviderSignIn {
                command_id: uuid(),
                provider_instance: instance.clone(),
            })
            .accepted
    );
    wait(|| account.cancelling.load(Ordering::SeqCst)).await;
    tokio::time::pause();
    wait(|| account.ended.load(Ordering::SeqCst)).await;
    let remove = || {
        engine.dispatch(Command::RemoveProviderProfile {
            command_id: uuid(),
            profile_id: profile.id.clone(),
            expected_revision: profile.revision.clone(),
        })
    };
    assert!(!remove().accepted);
    assert!(!sign_in(&engine, &instance, None).accepted);
    account
        .runtime
        .lock()
        .unwrap()
        .take()
        .unwrap()
        .remove("login")
        .unwrap();
    wait(|| check(&engine, &instance).sign_in.is_none()).await;
    tokio::time::resume();
    assert!(remove().accepted);
    engine.shutdown().await;
}

#[tokio::test]
async fn a_sign_in_that_leaves_an_owned_job_requires_recovery_before_profile_changes() {
    let data = tempfile::tempdir().unwrap();
    let account = Arc::<Account>::default();
    let (engine, instance) = open_with_work(data.path(), &account);
    let profile = engine.subscribe().snapshot.provider_profiles.remove(0);
    account.hold_runtime.store(true, Ordering::SeqCst);
    assert!(sign_in(&engine, &instance, None).accepted);
    wait(|| account.runtime.lock().unwrap().is_some()).await;
    account.runtime.lock().unwrap().take();
    account.finish.notify_one();
    wait(|| {
        account.ended.load(Ordering::SeqCst)
            && engine.subscribe().snapshot.runtime_recovery_error.is_some()
    })
    .await;
    assert!(
        !engine
            .dispatch(Command::RemoveProviderProfile {
                command_id: uuid(),
                profile_id: profile.id,
                expected_revision: profile.revision,
            })
            .accepted
    );
    let failed = check(&engine, &instance).sign_in.unwrap();
    assert!(!failed.running);
    assert!(failed.error.unwrap().contains("Restart"));
    engine.shutdown().await;
}

#[tokio::test]
async fn quit_cancels_a_browser_sign_in_and_waits_for_cleanup() {
    let data = tempfile::tempdir().unwrap();
    let account = Arc::<Account>::default();
    let (engine, instance) = open_with_work(data.path(), &account);
    assert!(sign_in(&engine, &instance, None).accepted);
    wait(|| {
        check(&engine, &instance)
            .sign_in
            .is_some_and(|s| s.url.is_some())
    })
    .await;
    let shutdown = tokio::spawn(engine.shutdown_within(Duration::from_secs(5)));
    wait(|| shutdown.is_finished() || account.cancelling.load(Ordering::SeqCst)).await;
    assert!(account.cancelling.load(Ordering::SeqCst));
    assert!(!shutdown.is_finished());
    account.cleanup.notify_one();
    assert!(shutdown.await.unwrap());
    assert!(account.cleaned.load(Ordering::SeqCst));
}

#[tokio::test]
async fn quit_ends_a_stalled_sign_in_before_the_host_deadline() {
    let data = tempfile::tempdir().unwrap();
    let account = Arc::<Account>::default();
    let (engine, instance) = open_with_work(data.path(), &account);
    assert!(sign_in(&engine, &instance, None).accepted);
    wait(|| {
        check(&engine, &instance)
            .sign_in
            .is_some_and(|s| s.url.is_some())
    })
    .await;
    // Never release cleanup. Quit must stop the task before the host gives up.
    tokio::time::pause();
    assert!(engine.shutdown_within(Duration::from_secs(5)).await);
    assert!(account.cancelling.load(Ordering::SeqCst));
    assert!(account.ended.load(Ordering::SeqCst));
}

#[tokio::test]
async fn queued_local_sign_in_cannot_launch_an_edited_executable() {
    let data = tempfile::tempdir().unwrap();
    let account = Arc::<Account>::default();
    let (engine, instance) = open_with_work(data.path(), &account);
    wait(|| check(&engine, &instance).error.is_some()).await;
    let before = engine.subscribe().snapshot;
    let original = &before.provider_profiles[0];
    let target = |snapshot: &bytebite_code_contracts::Snapshot| {
        let check = snapshot
            .provider_checks
            .iter()
            .find(|c| c.provider_instance == instance)
            .unwrap();
        LocalTarget::sign_in(&snapshot.epoch, check, snapshot.provider_profiles.first())
    };
    let request = || Command::SignInProvider {
        command_id: uuid(),
        provider_instance: instance.clone(),
        email: Some("person@example.test".into()),
    };
    let edit = engine.dispatch(Command::EditProviderProfile {
        command_id: uuid(),
        profile_id: original.id.clone(),
        expected_revision: original.revision.clone(),
        config: ProviderProfileConfig {
            driver: original.driver,
            display_name: original.display_name.clone(),
            config_home: original.config_home.clone(),
            executable_path: Some(
                data.path()
                    .join("another-cli")
                    .to_string_lossy()
                    .into_owned(),
            ),
        },
    });
    assert!(edit.accepted, "{edit:?}");
    wait(|| check(&engine, &instance).error.is_some()).await;
    let after = engine.subscribe().snapshot;
    assert_eq!(after.provider_profiles[0].provider_instance, instance);
    let stale = engine.dispatch_current(request(), &target(&before));
    assert!(
        !stale.accepted,
        "an earlier sign-in must not use a changed executable"
    );
    assert!(account.emails.lock().unwrap().is_empty());
    let fresh = engine.dispatch_current(request(), &target(&after));
    assert!(fresh.accepted, "{fresh:?}");
    account.finish.notify_one();
    wait(|| check(&engine, &instance).availability.is_some()).await;
    assert_eq!(account.emails.lock().unwrap().len(), 1);
    engine.shutdown().await;
}
