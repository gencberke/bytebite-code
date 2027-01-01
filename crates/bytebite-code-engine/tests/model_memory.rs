use async_trait::async_trait;
use bytebite_code_contracts::{
    Command, HiddenModels, ModelInfo, ModelMode, ModelSelection, ProviderAvailability,
    ProviderCapabilities,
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
        modes: vec![],
        source: None,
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
            let mut deep = model("deep", &["medium", "high", "persistent"], "high", false);
            deep.modes = vec![ModelMode::Fast];
            models.push(deep);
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
        modes: vec![],
        provider_instance: None,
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

/// D-106: a mode and Persistent spend more, so a new draft never starts with them.
#[tokio::test]
async fn a_mode_and_the_persistent_effort_last_while_their_model_does_and_are_not_remembered() {
    let directory = tempfile::tempdir().unwrap();
    let workspace = tempfile::tempdir().unwrap();
    let other = tempfile::tempdir().unwrap();
    let engine = open(directory.path(), workspace.path(), true);
    choose(&engine, workspace.path(), None, None);
    settled(&engine).await;
    let with_fast = |model: &str, effort: Option<&str>, provider: Option<&str>| {
        engine.dispatch(Command::Configure {
            command_id: uuid(),
            workspace: workspace.path().to_string_lossy().into(),
            project_id: None,
            model: Some(model.into()),
            effort: effort.map(Into::into),
            modes: vec![ModelMode::Fast],
            provider_instance: provider.map(Into::into),
        })
    };
    let modes = || {
        let draft = engine.subscribe().snapshot.draft.unwrap();
        draft.selection.unwrap().modes
    };
    choose(&engine, workspace.path(), Some("deep"), Some("medium"));
    assert!(with_fast("deep", Some("persistent"), None).accepted);
    assert_eq!(settled(&engine).await, pair("deep", "persistent"));
    assert_eq!(modes(), [ModelMode::Fast]);
    // The same draft in another folder is still the same choice.
    choose(&engine, other.path(), None, None);
    assert_eq!(settled(&engine).await, pair("deep", "persistent"));
    assert_eq!(modes(), [ModelMode::Fast]);

    choose(&engine, other.path(), Some("fast"), None);
    assert!(modes().is_empty());
    choose(&engine, other.path(), Some("deep"), None);
    assert_eq!(settled(&engine).await, pair("deep", "medium"));
    assert!(modes().is_empty());

    // Another provider's model and mode arrive in one step; one it cannot run
    // leaves the draft where it is.
    select_provider(&engine, "beta-id");
    settled(&engine).await;
    select_provider(&engine, "alpha-id");
    assert!(!with_fast("fast", None, Some("beta-id")).accepted);
    assert_eq!(settled(&engine).await, pair("deep", "medium"));
    assert!(with_fast("deep", None, Some("beta-id")).accepted);
    let draft = engine.subscribe().snapshot.draft.unwrap();
    assert_eq!((draft.provider.as_str(), draft.checking), ("beta", false));
    assert_eq!(modes(), [ModelMode::Fast]);
    engine.shutdown().await;
}

/// D-106: hiding takes a model out of what the app picks by itself, while a
/// Project's default or a draft that names it goes on.
#[tokio::test]
async fn a_hidden_model_is_not_picked_by_itself_but_still_runs_when_named() {
    let directory = tempfile::tempdir().unwrap();
    let workspace = tempfile::tempdir().unwrap();
    let engine = open(directory.path(), workspace.path(), true);
    choose(&engine, workspace.path(), None, None);
    settled(&engine).await;
    choose(&engine, workspace.path(), Some("deep"), None);
    let hide = |ids: &[&str]| {
        let hidden = HiddenModels {
            models: ids.iter().map(|id| id.to_string()).collect(),
            ..Default::default()
        };
        let saved = engine.dispatch(Command::SaveSetting {
            command_id: uuid(),
            setting: hidden.setting("alpha-id"),
        });
        assert!(saved.accepted, "{saved:?}");
    };
    hide(&["deep"]);
    assert_eq!(settled(&engine).await, pair("deep", "high"));
    // The draft keeps it where it is, but does not take it to another folder.
    let other = tempfile::tempdir().unwrap();
    choose(&engine, other.path(), None, None);
    assert_eq!(settled(&engine).await, pair("fast", "medium"));
    select_provider(&engine, "beta-id");
    select_provider(&engine, "alpha-id");
    assert_eq!(settled(&engine).await, pair("fast", "medium"));
    choose(&engine, workspace.path(), Some("deep"), None);
    assert_eq!(settled(&engine).await, pair("deep", "high"));
    // With nothing shown, the last choice is better than no model.
    hide(&["deep", "fast"]);
    select_provider(&engine, "beta-id");
    select_provider(&engine, "alpha-id");
    assert_eq!(settled(&engine).await, pair("deep", "high"));
    engine.shutdown().await;
}
