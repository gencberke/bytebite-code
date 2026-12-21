use async_trait::async_trait;
use bytebite_code_contracts::{Command, Setting, TurnStatus};
use bytebite_code_engine::{Engine, ErrorLog, ProviderRegistry};
use bytebite_code_provider::{Provider, ProviderDescriptor, RuntimeRegistry};
use std::{path::PathBuf, sync::Arc, time::Duration};
use tokio::time;

const PRIVATE: &str = "fixture-private-prompt-token-and-path";

struct FailingProvider {
    check_only: bool,
}

#[async_trait]
impl Provider for FailingProvider {
    fn descriptor(&self) -> ProviderDescriptor {
        ProviderDescriptor {
            name: if self.check_only { "Claude" } else { "Codex" }.into(),
            requires_setup: self.check_only,
            runtime_mode: "fixture".into(),
            capabilities: Default::default(),
        }
    }

    fn for_turn(&self) -> Arc<dyn Provider> {
        Arc::new(Self {
            check_only: self.check_only,
        })
    }

    async fn inspect(
        &self,
        _: PathBuf,
        _: Option<Arc<dyn RuntimeRegistry>>,
    ) -> Result<bytebite_code_contracts::ProviderAvailability, String> {
        Err(format!("check failed with {PRIVATE}"))
    }

    async fn open_runtime(
        &self,
        launch: bytebite_code_provider::RuntimeLaunch,
        _: &tokio::sync::mpsc::UnboundedSender<bytebite_code_provider::protocol::ProviderEvent>,
    ) -> Result<Box<dyn bytebite_code_provider::ProviderRuntime + '_>, String> {
        Ok(
            bytebite_code_provider_test_support::execution::scripted_runtime(
                launch,
                move |request, _, _| async move {
                    request
                        .runtime_registry
                        .unwrap()
                        .store("unreleased-fixture-runtime", PRIVATE)?;
                    Err(format!("Turn failed with {PRIVATE}"))
                },
            ),
        )
    }

    fn reap_runtime(&self, token: &str) -> Result<(), String> {
        assert_eq!(token, PRIVATE);
        Err(format!("could not reap {token}"))
    }
}

fn providers() -> ProviderRegistry {
    let mut registry =
        ProviderRegistry::new("default", Arc::new(FailingProvider { check_only: false })).unwrap();
    registry
        .register("claude", Arc::new(FailingProvider { check_only: true }))
        .unwrap();
    registry
}

async fn wait(mut ready: impl FnMut() -> bool) {
    time::timeout(Duration::from_secs(5), async {
        while !ready() {
            time::sleep(Duration::from_millis(5)).await;
        }
    })
    .await
    .expect("backend failure did not settle");
}

#[tokio::test]
async fn actual_provider_storage_and_recovery_failures_are_classified_across_reopen() {
    let root = tempfile::tempdir().unwrap();
    let workspace = root.path().join("workspace");
    std::fs::create_dir(&workspace).unwrap();
    let data = root.path().join("data");
    let log = ErrorLog::start(&data).unwrap();
    let engine = Engine::open_with_managed_workspaces_and_errors(
        workspace.clone(),
        providers(),
        data.clone(),
        Some(log.clone()),
    );
    engine.start_provider_checks();
    wait(|| {
        engine
            .subscribe()
            .snapshot
            .provider_checks
            .iter()
            .any(|check| {
                check.provider_instance == "claude"
                    && check
                        .error
                        .as_ref()
                        .is_some_and(|error| error.contains(PRIVATE))
            })
    })
    .await;
    let receipt = engine.dispatch(Command::StartSession {
        command_id: "turn".into(),
        text: PRIVATE.into(),
        expected_draft_revision: None,
    });
    assert!(receipt.accepted, "{receipt:?}");
    let session = receipt.session_id.unwrap();
    wait(|| {
        engine.read_session_control(&session).is_ok_and(|state| {
            !state.runtime_present
                && state
                    .latest_turn
                    .is_some_and(|turn| turn.status == TurnStatus::Failed)
        })
    })
    .await;
    let db = rusqlite::Connection::open(data.join("history.sqlite3")).unwrap();
    db.execute_batch(&format!(
        "CREATE TRIGGER reject_setting BEFORE INSERT ON settings BEGIN SELECT RAISE(ABORT, '{PRIVATE}'); END;"
    ))
    .unwrap();
    let failed = engine.dispatch(Command::SaveSetting {
        command_id: "failed-setting".into(),
        setting: Setting {
            key: "fixture".into(),
            value: serde_json::json!(PRIVATE),
        },
    });
    assert!(!failed.accepted);
    assert!(
        engine
            .subscribe()
            .snapshot
            .storage
            .unwrap()
            .error
            .unwrap()
            .contains(PRIVATE)
    );
    drop(db);
    engine.shutdown().await;
    log.flush().unwrap();
    drop(engine);
    drop(log);

    let log = ErrorLog::start(&data).unwrap();
    let engine = Engine::open_with_managed_workspaces_and_errors(
        workspace,
        providers(),
        data.clone(),
        Some(log.clone()),
    );
    wait(|| {
        engine
            .subscribe()
            .snapshot
            .runtime_recovery_error
            .is_some_and(|error| error.contains(PRIVATE))
    })
    .await;
    let read = log.read().unwrap();
    for text in [
        "[provider.check] Claude check failed",
        "[provider.turn] Codex reported a turn failure",
        "[storage.write]",
        "[provider.recovery]",
    ] {
        assert!(read.content.contains(text), "missing {text:?}");
    }
    assert!(!read.content.contains(PRIVATE));
    assert!(
        !std::fs::read_to_string(read.path)
            .unwrap()
            .contains(PRIVATE)
    );
    assert!(read.warning.is_none());
    engine.shutdown().await;
}

#[test]
fn failed_store_open_can_record_without_a_working_history_database() {
    let data = tempfile::tempdir().unwrap();
    std::fs::write(data.path().join("history.sqlite3"), PRIVATE).unwrap();
    let log = ErrorLog::start(data.path()).unwrap();
    let engine = Engine::open_with_managed_workspaces_and_errors(
        PathBuf::new(),
        providers(),
        data.path().into(),
        Some(log.clone()),
    );
    assert!(engine.read_settings().is_err());
    let view = log.read().unwrap();
    assert!(view.content.contains("[storage.open]"));
    assert!(!view.content.contains(PRIVATE));
    assert_eq!(
        std::fs::read_to_string(data.path().join("history.sqlite3")).unwrap(),
        PRIVATE
    );
}
