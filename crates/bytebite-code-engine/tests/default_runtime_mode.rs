//! GEN-222: new drafts start at the permission level chosen once in Settings, each provider in its
//! own runtime mode for that level.
use async_trait::async_trait;
use bytebite_code_contracts::{
    Command, DraftState, InteractionMode, PermissionLevel, ProviderAvailability,
    ProviderCapabilities, Setting, WorkModeCatalog, WorkModeInfo, WorkModes,
};
use bytebite_code_engine::{Engine, ProviderRegistry};
use bytebite_code_provider::{Provider, ProviderDescriptor, RuntimeRegistry};
use serde_json::json;
use std::{path::PathBuf, sync::Arc};

const KEY: &str = "general.defaultRuntimeMode";

/// A fake provider whose catalog names its modes its own way: (id, label, level), default first.
#[derive(Clone)]
struct Peer(
    &'static str,
    &'static [(&'static str, &'static str, PermissionLevel)],
);

/// Alpha offers every level and starts in "auto".
const ALPHA: &[(&str, &str, PermissionLevel)] = &[
    ("auto", "Auto", PermissionLevel::Auto),
    ("ask", "Ask first", PermissionLevel::ApprovalRequired),
    ("read-only", "Read only", PermissionLevel::ReadOnly),
    ("full-access", "Full access", PermissionLevel::FullAccess),
];

/// Beta uses other ids for the same levels, has no approval-required mode and starts in "accept".
const BETA: &[(&str, &str, PermissionLevel)] = &[
    ("accept", "Accept", PermissionLevel::Auto),
    ("all", "Everything", PermissionLevel::FullAccess),
];

fn modes(runtime_mode: &str) -> WorkModes {
    WorkModes {
        runtime_mode: runtime_mode.into(),
        interaction_mode: InteractionMode::Default,
    }
}

#[async_trait]
impl Provider for Peer {
    fn for_turn(&self) -> Arc<dyn Provider> {
        Arc::new(self.clone())
    }
    fn descriptor(&self) -> ProviderDescriptor {
        ProviderDescriptor {
            name: self.0.into(),
            requires_setup: true,
            runtime_mode: "test".into(),
            capabilities: ProviderCapabilities::default(),
        }
    }
    fn work_mode_catalog(&self) -> Option<WorkModeCatalog> {
        Some(WorkModeCatalog {
            plan_runtime_label: None,
            default_modes: modes(self.1[0].0),
            runtime_modes: self
                .1
                .iter()
                .map(|&(id, label, level)| WorkModeInfo {
                    id: id.into(),
                    label: label.into(),
                    description: String::new(),
                    warning: false,
                    level,
                })
                .collect(),
            supports_plan: true,
        })
    }
    async fn inspect(
        &self,
        _: PathBuf,
        _: Option<Arc<dyn RuntimeRegistry>>,
    ) -> Result<ProviderAvailability, String> {
        Err("not needed".into())
    }
    async fn open_runtime(
        &self,
        _: bytebite_code_provider::RuntimeLaunch,
        _: &tokio::sync::mpsc::UnboundedSender<bytebite_code_provider::protocol::ProviderEvent>,
    ) -> Result<Box<dyn bytebite_code_provider::ProviderRuntime + '_>, String> {
        unreachable!("drafts do not start work")
    }
}

fn open(directory: &std::path::Path, workspace: &std::path::Path) -> Engine {
    let mut registry = ProviderRegistry::new("alpha-id", Arc::new(Peer("alpha", ALPHA))).unwrap();
    registry
        .register("beta-id", Arc::new(Peer("beta", BETA)))
        .unwrap();
    Engine::open_with_registry(workspace.into(), registry, directory.into())
}

fn uuid() -> String {
    uuid::Uuid::new_v4().to_string()
}

fn draft(engine: &Engine) -> DraftState {
    engine.subscribe().snapshot.draft.unwrap()
}

fn started_in(engine: &Engine) -> (String, String) {
    let draft = draft(engine);
    (draft.work_modes.unwrap().runtime_mode, draft.runtime_mode)
}

fn save(engine: &Engine, value: serde_json::Value) -> bytebite_code_contracts::CommandReceipt {
    engine.dispatch(Command::SaveSetting {
        command_id: uuid(),
        setting: Setting {
            key: KEY.into(),
            value,
        },
    })
}

fn select(engine: &Engine, instance: &str) {
    let receipt = engine.dispatch(Command::SelectProvider {
        command_id: uuid(),
        provider_instance: instance.into(),
    });
    assert!(receipt.accepted, "{receipt:?}");
}

fn clear(engine: &Engine) {
    let receipt = engine.dispatch(Command::ClearSetting {
        command_id: uuid(),
        key: KEY.into(),
    });
    assert!(receipt.accepted, "{receipt:?}");
}

fn started(id: &str, label: &str) -> (String, String) {
    (id.into(), label.into())
}

#[tokio::test]
async fn one_default_starts_every_provider_in_its_own_mode_for_that_level() {
    let directory = tempfile::tempdir().unwrap();
    let workspace = tempfile::tempdir().unwrap();
    let engine = open(directory.path(), workspace.path());
    assert_eq!(
        started_in(&engine),
        started("auto", "Auto"),
        "no choice keeps the provider's default"
    );

    // The open, untouched draft follows the new default at once.
    assert!(save(&engine, json!("read-only")).accepted);
    assert_eq!(started_in(&engine), started("read-only", "Read only"));
    assert!(save(&engine, json!("auto")).accepted);
    assert_eq!(started_in(&engine), started("auto", "Auto"));
    assert!(save(&engine, json!("full-access")).accepted);
    assert_eq!(started_in(&engine), started("full-access", "Full access"));

    // The same value starts another provider in its own full-access mode.
    select(&engine, "beta-id");
    assert_eq!(started_in(&engine), started("all", "Everything"));

    // A level a provider does not offer leaves it in its default; one that has it moves there.
    assert!(save(&engine, json!("approval-required")).accepted);
    assert_eq!(started_in(&engine), started("accept", "Accept"));
    select(&engine, "alpha-id");
    assert_eq!(started_in(&engine), started("ask", "Ask first"));

    // The first draft after a restart starts there too.
    drop(engine);
    let engine = open(directory.path(), workspace.path());
    assert_eq!(started_in(&engine), started("ask", "Ask first"));

    // Clearing the setting returns new drafts to each provider's default.
    clear(&engine);
    assert_eq!(started_in(&engine), started("auto", "Auto"));
    select(&engine, "beta-id");
    assert_eq!(started_in(&engine), started("accept", "Accept"));
}

#[tokio::test]
async fn a_mode_chosen_in_the_draft_survives_a_changed_default() {
    let directory = tempfile::tempdir().unwrap();
    let workspace = tempfile::tempdir().unwrap();
    let engine = open(directory.path(), workspace.path());
    assert!(save(&engine, json!("full-access")).accepted);

    let receipt = engine.dispatch(Command::ConfigureWorkModes {
        command_id: uuid(),
        expected_provider_instance: "alpha-id".into(),
        expected_draft_revision: Some(draft(&engine).work_mode_revision),
        session_id: None,
        modes: modes("auto"),
    });
    assert!(receipt.accepted, "{receipt:?}");
    // The draft is not in the previous default any more, so the new one leaves it alone.
    assert!(save(&engine, json!("approval-required")).accepted);
    assert_eq!(started_in(&engine), started("auto", "Auto"));
}

#[tokio::test]
async fn legacy_edit_permission_does_not_opt_into_native_review() {
    let directory = tempfile::tempdir().unwrap();
    let workspace = tempfile::tempdir().unwrap();
    drop(open(directory.path(), workspace.path()));
    let db = rusqlite::Connection::open(directory.path().join("history.sqlite3")).unwrap();
    db.execute(
        "INSERT INTO settings VALUES (?1, ?2) ON CONFLICT(key) DO UPDATE SET value=excluded.value",
        [KEY, r#""auto-accept-edits""#],
    )
    .unwrap();
    drop(db);
    let engine = open(directory.path(), workspace.path());
    assert_eq!(started_in(&engine), started("ask", "Ask first"));
}

#[tokio::test]
async fn a_malformed_value_is_refused_and_an_earlier_per_provider_value_reads_as_no_choice() {
    let directory = tempfile::tempdir().unwrap();
    let workspace = tempfile::tempdir().unwrap();
    let engine = open(directory.path(), workspace.path());

    for value in [
        json!("auto-accept-edits"),
        json!({ "alpha": "full-access" }),
        json!(null),
    ] {
        let refused = save(&engine, value);
        assert!(!refused.accepted);
        assert_eq!(
            refused.error.as_deref(),
            Some("Default permissions require read-only, approval-required, auto or full-access")
        );
    }
    assert_eq!(started_in(&engine), started("auto", "Auto"));

    // A store written by the earlier per-provider setting opens and starts in the defaults.
    drop(engine);
    let db = rusqlite::Connection::open(directory.path().join("history.sqlite3")).unwrap();
    db.execute(
        "INSERT INTO settings VALUES (?1, ?2) ON CONFLICT(key) DO UPDATE SET value=excluded.value",
        [KEY, r#"{"alpha":"full-access","beta":"all"}"#],
    )
    .unwrap();
    drop(db);
    let engine = open(directory.path(), workspace.path());
    assert_eq!(started_in(&engine), started("auto", "Auto"));
    select(&engine, "beta-id");
    assert_eq!(started_in(&engine), started("accept", "Accept"));
}
