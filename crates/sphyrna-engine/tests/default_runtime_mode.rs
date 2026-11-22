//! GEN-222: new drafts start in the runtime mode (permissions) chosen per provider in Settings.
use async_trait::async_trait;
use serde_json::json;
use sphyrna_contracts::{
    Command, DraftState, InteractionMode, ProviderAvailability, ProviderCapabilities, Setting,
    WorkModeCatalog, WorkModeInfo, WorkModes,
};
use sphyrna_engine::{Engine, ProviderRegistry};
use sphyrna_provider::{
    Provider, ProviderControl, ProviderDescriptor, RuntimeRegistry, StartRequest,
    protocol::ProviderEvent,
};
use std::{path::PathBuf, sync::Arc};
use tokio::sync::mpsc;

const KEY: &str = "general.defaultRuntimeMode";

#[derive(Clone)]
struct Peer(&'static str);

fn mode(id: &str, label: &str) -> WorkModeInfo {
    WorkModeInfo {
        id: id.into(),
        label: label.into(),
        description: String::new(),
        warning: false,
    }
}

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
            default_modes: modes("edits"),
            runtime_modes: vec![
                mode("edits", "Accept edits"),
                mode("full-access", "Full access"),
            ],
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
    async fn run(
        &self,
        _: StartRequest,
        _: mpsc::UnboundedReceiver<ProviderControl>,
        _: mpsc::UnboundedSender<ProviderEvent>,
    ) -> Result<(), String> {
        unreachable!("drafts do not start work")
    }
}

fn open(directory: &std::path::Path, workspace: &std::path::Path) -> Engine {
    let mut registry = ProviderRegistry::new("alpha-id", Arc::new(Peer("alpha"))).unwrap();
    registry
        .register("beta-id", Arc::new(Peer("beta")))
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

fn save(engine: &Engine, value: serde_json::Value) -> sphyrna_contracts::CommandReceipt {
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

fn full() -> (String, String) {
    ("full-access".into(), "Full access".into())
}

fn edits() -> (String, String) {
    ("edits".into(), "Accept edits".into())
}

#[tokio::test]
async fn new_drafts_start_in_the_chosen_runtime_mode_for_their_provider() {
    let directory = tempfile::tempdir().unwrap();
    let workspace = tempfile::tempdir().unwrap();
    let engine = open(directory.path(), workspace.path());
    assert_eq!(
        started_in(&engine),
        edits(),
        "no choice keeps the provider's default"
    );

    // The open, untouched draft follows the new default at once.
    assert!(save(&engine, json!({ "alpha": "full-access" })).accepted);
    assert_eq!(started_in(&engine), full());

    // Another provider without a choice keeps its own default; coming back restores the choice.
    select(&engine, "beta-id");
    assert_eq!(started_in(&engine), edits());
    select(&engine, "alpha-id");
    assert_eq!(started_in(&engine), full());

    // The first draft after a restart starts there too.
    drop(engine);
    let engine = open(directory.path(), workspace.path());
    assert_eq!(started_in(&engine), full());

    // Clearing the setting returns new drafts to the provider's default.
    assert!(
        engine
            .dispatch(Command::ClearSetting {
                command_id: uuid(),
                key: KEY.into(),
            })
            .accepted
    );
    assert_eq!(started_in(&engine), edits());
}

#[tokio::test]
async fn a_mode_chosen_in_the_draft_survives_a_changed_default() {
    let directory = tempfile::tempdir().unwrap();
    let workspace = tempfile::tempdir().unwrap();
    let engine = open(directory.path(), workspace.path());
    assert!(save(&engine, json!({ "alpha": "full-access" })).accepted);

    let receipt = engine.dispatch(Command::ConfigureWorkModes {
        command_id: uuid(),
        expected_provider_instance: "alpha-id".into(),
        expected_draft_revision: Some(draft(&engine).work_mode_revision),
        session_id: None,
        modes: modes("edits"),
    });
    assert!(receipt.accepted, "{receipt:?}");
    // The draft is not in the previous default any more, so the new one leaves it alone.
    assert!(
        save(
            &engine,
            json!({ "alpha": "full-access", "beta": "full-access" })
        )
        .accepted
    );
    assert_eq!(started_in(&engine), edits());
}

#[tokio::test]
async fn an_unusable_choice_starts_in_the_default_and_a_malformed_one_is_refused() {
    let directory = tempfile::tempdir().unwrap();
    let workspace = tempfile::tempdir().unwrap();
    let engine = open(directory.path(), workspace.path());

    let refused = save(&engine, json!("full-access"));
    assert!(!refused.accepted);
    assert_eq!(
        refused.error.as_deref(),
        Some("Default permissions require a runtime mode id per provider")
    );

    // A mode id the catalog does not offer (another provider's, or a removed one) is kept but unused.
    assert!(save(&engine, json!({ "alpha": "read-only" })).accepted);
    assert_eq!(started_in(&engine), edits());
}
