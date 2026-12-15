//! GEN-223: an account added with only a name gets an app-owned directory and signs in from the app.
use async_trait::async_trait;
use bytebite_code_contracts::{
    Command, ModelInfo, ProviderAvailability, ProviderCapabilities, ProviderCheck, ProviderDriver,
    ProviderProfileConfig,
};
use bytebite_code_engine::{Engine, ProviderRegistry};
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
    signed_in: AtomicBool,
    fail: AtomicBool,
    finish: Notify,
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
            }],
        })
    }
    async fn sign_in(&self, mut request: SignInRequest) -> Result<(), String> {
        self.0.emails.lock().unwrap().push(request.email.clone());
        if self.0.fail.load(Ordering::SeqCst) {
            return Err("The browser sign-in was declined.".into());
        }
        (request.on_url)("https://example.test/sign-in".into());
        tokio::select! {
            _ = self.0.finish.notified() => {
                self.0.signed_in.store(true, Ordering::SeqCst);
                Ok(())
            }
            _ = &mut request.cancel => Err("Sign-in cancelled.".into()),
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
async fn a_name_only_account_gets_a_private_app_owned_directory() {
    let data = tempfile::tempdir().unwrap();
    let (engine, _) = open_with_work(data.path(), &Arc::default());
    let profile = engine.subscribe().snapshot.provider_profiles.remove(0);
    let expected = data
        .path()
        .canonicalize()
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
    engine.shutdown().await;
}
