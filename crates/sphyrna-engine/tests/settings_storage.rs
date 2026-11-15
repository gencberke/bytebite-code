use async_trait::async_trait;
use serde_json::{Value, json};
use sphyrna_contracts::{Command, EngineUpdate, Setting};
use sphyrna_engine::Engine;
use sphyrna_provider::{Provider, ProviderControl, StartRequest, protocol::ProviderEvent};
use std::{path::PathBuf, sync::Arc};
use tokio::sync::mpsc;

#[derive(Clone)]
struct UnusedProvider;

#[async_trait]
impl Provider for UnusedProvider {
    fn for_turn(&self) -> Arc<dyn Provider> {
        panic!("settings must not start provider work")
    }

    async fn run(
        &self,
        _: StartRequest,
        _: mpsc::UnboundedReceiver<ProviderControl>,
        _: mpsc::UnboundedSender<ProviderEvent>,
    ) -> Result<(), String> {
        panic!("settings must not start provider work")
    }
}

fn open(path: PathBuf) -> Engine {
    Engine::open(PathBuf::new(), Arc::new(UnusedProvider), path)
}

fn save(id: &str, key: &str, value: Value) -> Command {
    Command::SaveSetting {
        command_id: id.into(),
        setting: Setting {
            key: key.into(),
            value,
        },
    }
}

fn clear(id: &str, key: &str) -> Command {
    Command::ClearSetting {
        command_id: id.into(),
        key: key.into(),
    }
}

#[test]
fn settings_are_fenced_ordered_durable_and_distinguish_null_from_absence() {
    let dir = tempfile::tempdir().unwrap();
    let engine = open(dir.path().into());
    let mut subscription = engine.subscribe();
    let initial = engine.read_settings().unwrap();
    assert_eq!(initial.sequence, subscription.snapshot.sequence);
    assert!(initial.settings.is_empty());

    let first = save("save-null", "z", Value::Null);
    let receipt = engine.dispatch(first.clone());
    assert!(receipt.accepted);
    let event = subscription.events.try_recv().unwrap();
    assert_eq!(event.sequence, initial.sequence + 1);
    assert_eq!(
        event.update,
        EngineUpdate::SettingChanged {
            setting: Setting {
                key: "z".into(),
                value: Value::Null
            }
        }
    );
    assert!(
        engine
            .dispatch(save("save-object", "a", json!({"nested":[true, 2]})))
            .accepted
    );
    let second = subscription.events.try_recv().unwrap();
    let current = engine.read_settings().unwrap();
    assert_eq!(current.sequence, second.sequence);
    assert_eq!(
        current.settings,
        vec![
            Setting {
                key: "a".into(),
                value: json!({"nested":[true, 2]})
            },
            Setting {
                key: "z".into(),
                value: Value::Null
            },
        ]
    );
    assert_eq!(
        engine.dispatch(save("save-null", "z", json!("replay"))),
        receipt
    );
    assert_eq!(engine.read_settings().unwrap(), current);
    assert!(subscription.events.try_recv().is_err());
    assert!(!engine.dispatch(save("blank", " \t", json!(1))).accepted);
    drop(subscription);
    drop(engine);

    let restored = open(dir.path().into());
    assert_eq!(restored.read_settings().unwrap().settings, current.settings);
    assert_eq!(restored.dispatch(first), receipt);
    let mut subscription = restored.subscribe();
    assert!(restored.dispatch(clear("clear-null", "z")).accepted);
    assert!(matches!(
        subscription.events.try_recv().unwrap().update,
        EngineUpdate::SettingRemoved { key } if key == "z"
    ));
    assert_eq!(
        restored.read_settings().unwrap().settings,
        current.settings[..1]
    );
    drop(subscription);
    drop(restored);
    assert_eq!(
        open(dir.path().into()).read_settings().unwrap().settings,
        current.settings[..1]
    );
}

#[test]
fn failed_setting_writes_rollback_value_and_receipt_before_publication() {
    for clearing in [false, true] {
        let dir = tempfile::tempdir().unwrap();
        let engine = open(dir.path().into());
        assert!(
            engine
                .dispatch(save("initial", "key", json!("before")))
                .accepted
        );
        let original = engine.read_settings().unwrap().settings;
        let db = rusqlite::Connection::open(dir.path().join("history.sqlite3")).unwrap();
        db.execute_batch("CREATE TRIGGER reject_settings_receipt BEFORE INSERT ON receipts WHEN NEW.command_id='retry' BEGIN SELECT RAISE(ABORT,'injected receipt failure'); END;").unwrap();
        let mut subscription = engine.subscribe();
        let command = if clearing {
            clear("retry", "key")
        } else {
            save("retry", "key", json!("after"))
        };
        assert!(!engine.dispatch(command.clone()).accepted);
        assert!(matches!(
            subscription.events.try_recv().unwrap().update,
            EngineUpdate::StorageChanged { storage } if storage.error.is_some()
        ));
        assert!(subscription.events.try_recv().is_err());
        assert_eq!(engine.read_settings().unwrap().settings, original);
        assert!(!engine.dispatch(save("blocked", "other", json!(1))).accepted);
        let value: String = db
            .query_row("SELECT value FROM settings WHERE key='key'", [], |r| {
                r.get(0)
            })
            .unwrap();
        assert_eq!(
            serde_json::from_str::<Value>(&value).unwrap(),
            json!("before")
        );
        let count: u32 = db
            .query_row(
                "SELECT count(*) FROM receipts WHERE command_id='retry'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(count, 0);
        drop(subscription);
        drop(engine);
        db.execute_batch("DROP TRIGGER reject_settings_receipt")
            .unwrap();
        drop(db);
        let restored = open(dir.path().into());
        assert_eq!(restored.read_settings().unwrap().settings, original);
        assert!(restored.dispatch(command).accepted);
        let after = restored.read_settings().unwrap().settings;
        if clearing {
            assert!(after.is_empty());
        } else {
            assert_eq!(after[0].value, json!("after"));
        }
    }
}

#[test]
fn malformed_saved_setting_is_an_error_not_an_empty_result() {
    let dir = tempfile::tempdir().unwrap();
    let engine = open(dir.path().into());
    drop(engine);
    let path = dir.path().join("history.sqlite3");
    let db = rusqlite::Connection::open(&path).unwrap();
    db.execute("INSERT INTO settings VALUES ('key','not-json')", [])
        .unwrap();
    drop(db);
    let before = std::fs::read(&path).unwrap();
    let engine = open(dir.path().into());
    assert!(engine.read_settings().is_err());
    assert!(
        engine
            .subscribe()
            .snapshot
            .storage
            .unwrap()
            .error
            .unwrap()
            .contains("Invalid saved setting")
    );
    drop(engine);
    assert_eq!(std::fs::read(path).unwrap(), before);
}
