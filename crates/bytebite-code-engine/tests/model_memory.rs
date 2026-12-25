use async_trait::async_trait;
use bytebite_code_contracts::{
    Command, ModelInfo, ModelSelection, ProviderAvailability, ProviderCapabilities,
};
use bytebite_code_engine::{Engine, ProviderRegistry};
use bytebite_code_provider::{Provider, ProviderDescriptor, RuntimeRegistry};
use std::{path::PathBuf, sync::Arc};
use tokio::time::{Duration, sleep, timeout};

#[derive(Clone)]
struct Peer {
    name: &'static str,
    /// Whether the catalog still offers the `deep` model.
    deep: bool,
    /// Whether the catalog leads with `plain`, a model that offers no effort,
    /// as OpenCode's do until a Session reports their efforts.
    plain: bool,
}

fn model(id: &str, efforts: &[&str], default_effort: &str, is_default: bool) -> ModelInfo {
    ModelInfo {
        id: id.into(),
        label: id.into(),
        efforts: efforts.iter().map(|effort| (*effort).into()).collect(),
        default_effort: default_effort.into(),
        is_default,
    }
}

#[async_trait]
impl Provider for Peer {
    fn for_turn(&self) -> Arc<dyn Provider> {
        Arc::new(self.clone())
    }
    fn descriptor(&self) -> ProviderDescriptor {
        ProviderDescriptor {
            name: self.name.into(),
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
        let mut models = vec![model(
            "fast",
            &["low", "medium", "high"],
            "medium",
            !self.plain,
        )];
        if self.plain {
            models.insert(0, model("plain", &[], "", true));
        }
        if self.deep {
            models.push(model("deep", &["medium", "high"], "high", false));
        }
        Ok(ProviderAvailability {
            executable: self.name.into(),
            title_unavailable_reason: None,
            version: "1".into(),
            compatibility: Default::default(),
            models,
        })
    }
    async fn open_runtime(
        &self,
        _: bytebite_code_provider::RuntimeLaunch,
        _: &tokio::sync::mpsc::UnboundedSender<bytebite_code_provider::protocol::ProviderEvent>,
    ) -> Result<Box<dyn bytebite_code_provider::ProviderRuntime + '_>, String> {
        unreachable!("drafts do not start work")
    }
}

fn open(directory: &std::path::Path, workspace: &std::path::Path, deep: bool) -> Engine {
    open_catalog(directory, workspace, deep, false)
}

fn open_catalog(
    directory: &std::path::Path,
    workspace: &std::path::Path,
    deep: bool,
    plain: bool,
) -> Engine {
    let mut registry = ProviderRegistry::new(
        "alpha-id",
        Arc::new(Peer {
            name: "alpha",
            deep,
            plain,
        }),
    )
    .unwrap();
    registry
        .register(
            "beta-id",
            Arc::new(Peer {
                name: "beta",
                deep,
                plain,
            }),
        )
        .unwrap();
    Engine::open_with_registry(workspace.into(), registry, directory.into())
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

/// Waits for the draft's provider check to settle and returns its selection as (model, effort).
async fn settled(engine: &Engine) -> (String, Option<String>) {
    wait(|| {
        engine
            .subscribe()
            .snapshot
            .draft
            .is_some_and(|draft| !draft.checking && draft.selection.is_some())
    })
    .await;
    let ModelSelection { model, effort, .. } = engine
        .subscribe()
        .snapshot
        .draft
        .unwrap()
        .selection
        .unwrap();
    (model, effort)
}

fn choose(engine: &Engine, workspace: &std::path::Path, model: Option<&str>, effort: Option<&str>) {
    let receipt = configure(engine, workspace, model, effort);
    assert!(receipt.accepted, "{receipt:?}");
}

fn configure(
    engine: &Engine,
    workspace: &std::path::Path,
    model: Option<&str>,
    effort: Option<&str>,
) -> bytebite_code_contracts::CommandReceipt {
    engine.dispatch(Command::Configure {
        command_id: uuid(),
        workspace: workspace.to_string_lossy().into(),
        project_id: None,
        model: model.map(Into::into),
        effort: effort.map(Into::into),
    })
}

fn select_provider(engine: &Engine, instance: &str) {
    let receipt = engine.dispatch(Command::SelectProvider {
        command_id: uuid(),
        provider_instance: instance.into(),
    });
    assert!(receipt.accepted, "{receipt:?}");
}

fn uuid() -> String {
    uuid::Uuid::new_v4().to_string()
}

fn pair(model: &str, effort: &str) -> (String, Option<String>) {
    (model.into(), Some(effort.into()))
}

#[tokio::test]
async fn a_new_draft_starts_with_the_last_model_and_each_models_last_effort() {
    let directory = tempfile::tempdir().unwrap();
    let workspace = tempfile::tempdir().unwrap();
    let other = tempfile::tempdir().unwrap();
    let engine = open(directory.path(), workspace.path(), true);

    choose(&engine, workspace.path(), None, None);
    assert_eq!(settled(&engine).await, pair("fast", "medium"));

    // Each model keeps its own last effort.
    choose(&engine, workspace.path(), Some("fast"), Some("high"));
    choose(&engine, workspace.path(), Some("deep"), None);
    assert_eq!(settled(&engine).await, pair("deep", "high"));
    choose(&engine, workspace.path(), Some("deep"), Some("medium"));
    choose(&engine, workspace.path(), Some("fast"), None);
    assert_eq!(settled(&engine).await, pair("fast", "high"));
    choose(&engine, workspace.path(), Some("deep"), None);
    assert_eq!(settled(&engine).await, pair("deep", "medium"));

    // Another harness starts from its own memory, and switching back restores this one.
    select_provider(&engine, "beta-id");
    assert_eq!(settled(&engine).await, pair("fast", "medium"));
    select_provider(&engine, "alpha-id");
    assert_eq!(settled(&engine).await, pair("deep", "medium"));

    // A new target, as when a new chat opens or the project changes, keeps the choice.
    choose(&engine, other.path(), None, None);
    assert_eq!(settled(&engine).await, pair("deep", "medium"));
    engine.shutdown().await;
    drop(engine);

    // The memory survives a restart; a model the catalog dropped falls back to the default
    // model, which still opens with its own last effort.
    let engine = open(directory.path(), workspace.path(), true);
    choose(&engine, workspace.path(), None, None);
    assert_eq!(settled(&engine).await, pair("deep", "medium"));
    engine.shutdown().await;
    drop(engine);
    let engine = open(directory.path(), workspace.path(), false);
    choose(&engine, workspace.path(), None, None);
    assert_eq!(settled(&engine).await, pair("fast", "high"));
    engine.shutdown().await;
}

/// A model sent together with another target is that Project's default or its last used model,
/// so opening such a draft leaves the user's own choice alone.
#[tokio::test]
async fn a_model_that_comes_with_another_target_is_used_but_not_remembered() {
    let directory = tempfile::tempdir().unwrap();
    let workspace = tempfile::tempdir().unwrap();
    let other = tempfile::tempdir().unwrap();
    let engine = open(directory.path(), workspace.path(), true);
    choose(&engine, workspace.path(), None, None);
    settled(&engine).await;
    choose(&engine, workspace.path(), Some("deep"), Some("medium"));

    choose(&engine, other.path(), Some("fast"), None);
    assert_eq!(settled(&engine).await, pair("fast", "medium"));
    engine.shutdown().await;
    drop(engine);

    let engine = open(directory.path(), workspace.path(), true);
    choose(&engine, workspace.path(), None, None);
    assert_eq!(settled(&engine).await, pair("deep", "medium"));

    // Choosing a model in place is the user's own choice.
    choose(&engine, workspace.path(), Some("fast"), None);
    engine.shutdown().await;
    drop(engine);
    let engine = open(directory.path(), workspace.path(), true);
    choose(&engine, workspace.path(), None, None);
    assert_eq!(settled(&engine).await, pair("fast", "medium"));
    engine.shutdown().await;
}

/// OpenCode's models offer no effort until a Session reports one (GEN-302): such a model is
/// chosen without an effort, from the provider check and by hand, an effort named for it is
/// refused, and it is remembered like any other model.
#[tokio::test]
async fn a_model_without_efforts_is_chosen_without_one_and_remembered() {
    let directory = tempfile::tempdir().unwrap();
    let workspace = tempfile::tempdir().unwrap();
    let engine = open_catalog(directory.path(), workspace.path(), false, true);

    // The check's own default selection.
    choose(&engine, workspace.path(), None, None);
    assert_eq!(settled(&engine).await, ("plain".into(), None));

    choose(&engine, workspace.path(), Some("fast"), Some("high"));
    assert_eq!(settled(&engine).await, pair("fast", "high"));
    let receipt = configure(&engine, workspace.path(), Some("plain"), Some("high"));
    assert_eq!(
        receipt.error.as_deref(),
        Some("Choose a supported reasoning effort")
    );
    choose(&engine, workspace.path(), Some("plain"), None);
    assert_eq!(settled(&engine).await, ("plain".into(), None));
    engine.shutdown().await;
    drop(engine);

    let engine = open_catalog(directory.path(), workspace.path(), false, true);
    choose(&engine, workspace.path(), None, None);
    assert_eq!(settled(&engine).await, ("plain".into(), None));
    choose(&engine, workspace.path(), Some("fast"), None);
    assert_eq!(settled(&engine).await, pair("fast", "high"));
    engine.shutdown().await;
}
