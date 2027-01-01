use async_trait::async_trait;
use bytebite_code_contracts::{
    Command, CommandReceipt, ModelInfo, ProviderAvailability, TurnStatus, path_spelling,
};
use bytebite_code_engine::{Engine, ProviderRegistry};
use bytebite_code_provider::{Provider, ProviderDescriptor, ProviderVersion, RuntimeRegistry};
use bytebite_code_provider_test_support::ProcessProvider;
use serde_json::Value;
use std::{
    fs,
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
};
use tempfile::TempDir;
use tokio::time::{Duration, sleep, timeout};

fn process_peer(control: &Path) -> ProcessProvider {
    let executable = std::env::var_os("BYTEBITE_CODE_FAKE_PROVIDER")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("../../target/debug/bytebite-code-fake-provider")
        });
    let mut peer = ProcessProvider::new(executable);
    peer.scenario = "queue".into();
    peer.control_dir = Some(control.into());
    peer
}

fn open_managed(store: &Path, provider: Arc<dyn Provider>) -> Engine {
    Engine::open_with_managed_workspaces(
        PathBuf::new(),
        ProviderRegistry::new("default", provider).unwrap(),
        store.into(),
    )
}

fn first(command_id: &str, text: &str) -> Command {
    Command::StartSession {
        command_id: command_id.into(),
        text: text.into(),
        expected_draft_revision: None,
    }
}

fn followup(session_id: &str, command_id: &str, text: &str) -> Command {
    Command::SendMessage {
        command_id: command_id.into(),
        session_id: session_id.into(),
        text: text.into(),
    }
}

fn accepted_id(receipt: &CommandReceipt) -> &str {
    assert!(receipt.accepted, "{receipt:?}");
    receipt.session_id.as_deref().unwrap()
}

async fn wait(mut ready: impl FnMut() -> bool) {
    timeout(Duration::from_secs(5), async {
        while !ready() {
            sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .expect("timed out waiting for engine state");
}

async fn complete(engine: &Engine, session_id: &str, text: &str, control: &Path) {
    fs::write(control.join(format!("continue-{text}")), "").unwrap();
    wait(|| {
        let control = engine.read_session_control(session_id).unwrap();
        control.summary.latest_turn_status == TurnStatus::Completed && !control.runtime_present
    })
    .await;
}

/// The folder a peer input ran in, canonical like the folders it is compared
/// with (`path_spelling`).
fn cwd(entry: &Value) -> PathBuf {
    path_spelling::canonical(entry["cwd"].as_str().unwrap()).unwrap()
}

fn inputs(control: &Path) -> Vec<Value> {
    fs::read_to_string(control.join("peer.jsonl"))
        .unwrap()
        .lines()
        .map(|line| serde_json::from_str::<Value>(line).unwrap())
        .filter(|entry| entry["stage"] == "input")
        .collect()
}

#[tokio::test]
async fn managed_sessions_keep_distinct_paths_and_resume_the_same_workspace_after_restart() {
    let temp = TempDir::new().unwrap();
    let root = path_spelling::canonical(temp.path()).unwrap();
    let store = root.join("store");
    let scratch = store.join("scratch");
    let old_workspace = root.join("original workspace");
    fs::create_dir(&old_workspace).unwrap();
    fs::write(old_workspace.join("legacy.txt"), "legacy data").unwrap();
    let provider = Arc::new(process_peer(&root));

    let engine = Engine::open(old_workspace.clone(), provider.clone(), store.clone());
    let legacy = engine.dispatch(first("legacy", "Existing session"));
    let legacy_id = accepted_id(&legacy);
    complete(&engine, legacy_id, "Existing session", &root).await;
    let legacy_summary = engine.read_session_control(legacy_id).unwrap().summary;
    engine.shutdown().await;
    drop(engine);

    let engine = open_managed(&store, provider.clone());
    assert!(!scratch.exists());
    let blank = engine.dispatch(first("blank", "  "));
    assert!(!blank.accepted);
    assert!(!scratch.exists());

    let text = "Sketch: A SMALL, safe task next";
    let initial = engine.dispatch(first("first", text));
    let session_id = accepted_id(&initial);
    assert_eq!(engine.dispatch(first("first", text)), initial);
    // The first Turn is still waiting in its own folder when the second starts.
    let second = engine.dispatch(first("second", text));
    let second_id = accepted_id(&second);
    let summary = engine.read_session_control(session_id).unwrap().summary;
    let workspace = PathBuf::from(&summary.workspace);
    let second_workspace = PathBuf::from(
        engine
            .read_session_control(second_id)
            .unwrap()
            .summary
            .workspace,
    );
    assert!(summary.project_id.is_none());
    assert_eq!(workspace.parent(), Some(scratch.as_path()));
    assert_eq!(second_workspace.parent(), workspace.parent());
    assert_ne!(workspace, second_workspace);
    let name = workspace.file_name().unwrap().to_str().unwrap();
    assert!(name.contains("-sketch-a-small-safe-task-"), "{name}");
    assert!(name.ends_with(&session_id[session_id.len() - 8..]));
    assert!(fs::read_dir(&workspace).unwrap().next().is_none());
    assert_eq!(fs::read_dir(&scratch).unwrap().count(), 2);
    fs::write(workspace.join("result.txt"), "work survives").unwrap();
    complete(&engine, session_id, text, &root).await;
    complete(&engine, second_id, text, &root).await;
    let first_summary = engine.read_session_control(session_id).unwrap().summary;
    engine.shutdown().await;
    drop(engine);

    let engine = open_managed(&store, provider.clone());
    assert_eq!(
        engine.read_session_control(session_id).unwrap().summary,
        first_summary
    );
    assert_eq!(
        engine.read_session_control(legacy_id).unwrap().summary,
        legacy_summary
    );
    assert_eq!(engine.dispatch(first("first", text)), initial);
    assert_eq!(inputs(&root).len(), 3);
    let continued = engine.dispatch(followup(session_id, "resume", "Resume original"));
    assert_eq!(accepted_id(&continued), session_id);
    complete(&engine, session_id, "Resume original", &root).await;
    let inputs = inputs(&root);
    assert_eq!(cwd(&inputs[0]), old_workspace);
    assert_eq!(
        inputs[1..3]
            .iter()
            .map(cwd)
            .collect::<std::collections::HashSet<_>>(),
        [workspace.clone(), second_workspace.clone()].into()
    );
    assert_eq!(cwd(&inputs[3]), workspace);
    assert_eq!(
        inputs[3]["conversation_reference"],
        first_summary.provider_conversation_reference.unwrap()
    );

    let moved = workspace.with_extension("moved");
    fs::rename(&workspace, &moved).unwrap();
    let refused = engine.dispatch(followup(session_id, "missing-workspace", "Refuse"));
    assert!(!refused.accepted);
    assert!(refused.error.unwrap().contains(&summary.workspace));
    assert!(engine.detail(session_id).is_ok());
    assert!(!workspace.exists());
    fs::rename(moved, &workspace).unwrap();
    assert!(
        engine
            .dispatch(Command::DeleteSession {
                session_id: session_id.into(),
                remove_worktree: false,
                command_id: "delete".into(),
            })
            .accepted
    );
    engine.shutdown().await;
    drop(engine);

    let engine = open_managed(&store, provider);
    assert!(engine.detail(session_id).is_err());
    assert!(engine.detail(second_id).is_ok());
    assert!(engine.detail(legacy_id).is_ok());
    assert_eq!(
        fs::read_to_string(workspace.join("result.txt")).unwrap(),
        "work survives"
    );
    assert_eq!(
        fs::read_to_string(old_workspace.join("legacy.txt")).unwrap(),
        "legacy data"
    );
    engine.shutdown().await;
}

#[derive(Clone)]
struct SetupPeer {
    process: ProcessProvider,
    check_paths: Arc<Mutex<Vec<PathBuf>>>,
    admission_paths: Arc<Mutex<Vec<PathBuf>>>,
    refuse_admission: Arc<AtomicBool>,
}

#[async_trait]
impl Provider for SetupPeer {
    fn for_turn(&self) -> Arc<dyn Provider> {
        Arc::new(self.clone())
    }

    fn descriptor(&self) -> ProviderDescriptor {
        ProviderDescriptor {
            requires_setup: true,
            ..self.process.descriptor()
        }
    }

    async fn inspect(
        &self,
        workspace: PathBuf,
        _: Option<Arc<dyn RuntimeRegistry>>,
    ) -> Result<ProviderAvailability, String> {
        assert!(workspace.is_dir());
        self.check_paths.lock().unwrap().push(workspace);
        Ok(ProviderAvailability {
            executable: "scripted peer".into(),
            title_unavailable_reason: None,
            version: "1".into(),
            compatibility: Default::default(),
            models: ["default", "chosen"]
                .into_iter()
                .map(|model| ModelInfo {
                    id: model.into(),
                    label: model.into(),
                    efforts: vec!["medium".into(), "high".into()],
                    default_effort: "medium".into(),
                    is_default: model == "default",
                    modes: vec![],
                    source: None,
                })
                .collect(),
        })
    }

    async fn prepare_version_owned(
        self: Arc<Self>,
        workspace: PathBuf,
        _: Option<Arc<dyn RuntimeRegistry>>,
    ) -> Result<Option<ProviderVersion>, String> {
        assert!(workspace.is_dir());
        self.admission_paths.lock().unwrap().push(workspace);
        if self.refuse_admission.load(Ordering::Relaxed) {
            return Err("scripted version check failure".into());
        }
        Ok(None)
    }

    async fn open_runtime(
        &self,
        launch: bytebite_code_provider::RuntimeLaunch,
        events: &tokio::sync::mpsc::UnboundedSender<
            bytebite_code_provider::protocol::ProviderEvent,
        >,
    ) -> Result<Box<dyn bytebite_code_provider::ProviderRuntime + '_>, String> {
        self.process.open_runtime(launch, events).await
    }
}

fn configure(command_id: &str, workspace: &str, project_id: Option<String>, pick: bool) -> Command {
    Command::Configure {
        workspace: workspace.into(),
        project_id,
        command_id: command_id.into(),
        model: pick.then(|| "chosen".into()),
        effort: pick.then(|| "high".into()),
        modes: vec![],
        provider_instance: None,
    }
}

#[tokio::test]
async fn managed_draft_checks_neutrally_and_starts_with_the_selected_model() {
    let temp = TempDir::new().unwrap();
    let root = path_spelling::canonical(temp.path()).unwrap();
    let store = root.join("store");
    let scratch = store.join("scratch");
    let project_dir = root.join("project");
    fs::create_dir(&project_dir).unwrap();

    let peer = Arc::new(SetupPeer {
        process: process_peer(&root),
        check_paths: Arc::default(),
        admission_paths: Arc::default(),
        refuse_admission: Arc::default(),
    });
    let engine = open_managed(&store, peer.clone());
    let draft = || engine.subscribe().snapshot.draft.unwrap();
    assert!(draft().workspace.is_empty());
    engine.start_provider_checks();
    wait(|| draft().selection.is_some()).await;
    assert!(!scratch.exists());
    assert_eq!(draft().selection.unwrap().model, "default");

    let project = engine.dispatch(Command::AddProject {
        command_id: "add project".into(),
        folder: project_dir.to_string_lossy().into(),
    });
    assert!(project.accepted);
    assert!(
        engine
            .dispatch(configure("project", "", project.project_id, false))
            .accepted
    );
    wait(|| draft().selection.is_some()).await;
    assert_eq!(Path::new(&draft().workspace), project_dir);

    let missing = root.join("missing folder");
    let refusal = engine.dispatch(configure("missing", missing.to_str().unwrap(), None, false));
    assert!(!refusal.accepted);
    assert!(refusal.error.unwrap().contains(missing.to_str().unwrap()));
    assert!(
        engine
            .dispatch(configure("managed", "", None, false))
            .accepted
    );
    wait(|| draft().selection.is_some()).await;
    assert!(draft().workspace.is_empty());
    assert!(draft().project_id.is_none());
    assert!(engine.dispatch(configure("model", "", None, true)).accepted);
    let selection = draft().selection.unwrap();
    assert_eq!(selection.model, "chosen");
    assert_eq!(selection.effort.as_deref(), Some("high"));
    assert!(!scratch.exists());
    let check_paths = peer.check_paths.lock().unwrap().clone();
    assert_eq!(check_paths.len(), 2);
    assert!(!check_paths[0].exists());
    assert!(!check_paths[1].exists());

    // Filesystem failure must leave no Session or provider work and let a fresh send retry.
    fs::write(&scratch, "occupied").unwrap();
    let rejected = engine.dispatch(first("blocked", "Try again"));
    assert!(!rejected.accepted);
    assert!(rejected.error.unwrap().contains(scratch.to_str().unwrap()));
    assert!(engine.subscribe().snapshot.sessions.is_empty());
    assert!(!root.join("peer.jsonl").exists());
    assert_eq!(fs::read_to_string(&scratch).unwrap(), "occupied");
    fs::remove_file(&scratch).unwrap();
    assert!(peer.admission_paths.lock().unwrap().is_empty());

    peer.refuse_admission.store(true, Ordering::Relaxed);
    let rejected = engine.dispatch(first("bad version", "Try again"));
    assert!(!rejected.accepted);
    assert!(
        rejected
            .error
            .unwrap()
            .contains("scripted version check failure")
    );
    assert!(engine.subscribe().snapshot.sessions.is_empty());
    assert!(fs::read_dir(&scratch).unwrap().next().is_none());
    assert!(!root.join("peer.jsonl").exists());
    peer.refuse_admission.store(false, Ordering::Relaxed);

    let receipt = engine.dispatch(first("retry", "Try again"));
    let session_id = accepted_id(&receipt);
    complete(&engine, session_id, "Try again", &root).await;
    let summary = engine.read_session_control(session_id).unwrap().summary;
    assert_eq!(
        Path::new(&summary.workspace).parent(),
        Some(scratch.as_path())
    );
    let admission_paths = peer.admission_paths.lock().unwrap().clone();
    assert_eq!(admission_paths.len(), 2);
    assert!(!admission_paths[0].exists());
    assert_eq!(admission_paths[1], Path::new(&summary.workspace));
    let inputs = inputs(&root);
    assert_eq!(inputs.len(), 1);
    assert_eq!(inputs[0]["model_selection"]["model"], "chosen");
    assert_eq!(inputs[0]["model_selection"]["effort"], "high");
    engine.shutdown().await;
}

#[tokio::test]
async fn first_message_is_refused_after_its_draft_moves_but_a_saved_receipt_still_answers() {
    let temp = TempDir::new().unwrap();
    let root = path_spelling::canonical(temp.path()).unwrap();
    let store = root.join("store");
    let scratch = store.join("scratch");
    let project_dir = root.join("project");
    fs::create_dir(&project_dir).unwrap();
    let peer = Arc::new(SetupPeer {
        process: process_peer(&root),
        check_paths: Arc::default(),
        admission_paths: Arc::default(),
        refuse_admission: Arc::default(),
    });
    let engine = open_managed(&store, peer.clone());
    let draft = || engine.subscribe().snapshot.draft.unwrap();
    engine.start_provider_checks();
    wait(|| draft().selection.is_some()).await;
    let project = engine.dispatch(Command::AddProject {
        command_id: "add project".into(),
        folder: project_dir.to_string_lossy().into(),
    });
    let in_project = |id: &str| configure(id, "", project.project_id.clone(), false);
    assert!(engine.dispatch(in_project("project")).accepted);
    wait(|| draft().selection.is_some()).await;
    let project_revision = draft().work_mode_revision;

    // The renderer read the Project draft; the draft then moved to a managed workspace.
    assert!(
        engine
            .dispatch(configure("managed", "", None, false))
            .accepted
    );
    wait(|| draft().selection.is_some()).await;
    let managed_revision = draft().work_mode_revision;
    assert_ne!(managed_revision, project_revision);
    let message = |command_id: &str, revision: &str| Command::StartSession {
        command_id: command_id.into(),
        text: "Draft message".into(),
        expected_draft_revision: Some(revision.into()),
    };
    let stale = engine.dispatch(message("stale", &project_revision));
    assert!(!stale.accepted);
    assert_eq!(
        stale.error.as_deref(),
        Some(
            "The draft changed before this message was sent. Send it again from the current draft."
        )
    );
    assert!(stale.session_id.is_none());
    assert!(engine.subscribe().snapshot.sessions.is_empty());
    assert!(!scratch.exists());
    assert!(peer.admission_paths.lock().unwrap().is_empty());
    assert!(!root.join("peer.jsonl").exists());

    let current = message("current", &managed_revision);
    let accepted = engine.dispatch(current.clone());
    let session_id = accepted_id(&accepted).to_owned();

    // A lost reply retried after the draft moved again still gets its saved receipt.
    assert!(engine.dispatch(in_project("project again")).accepted);
    wait(|| draft().selection.is_some()).await;
    assert_ne!(draft().work_mode_revision, managed_revision);
    assert_eq!(engine.dispatch(current), accepted);
    let sessions = engine.subscribe().snapshot.sessions;
    assert_eq!(sessions.len(), 1);
    assert_eq!(sessions[0].id, session_id);
    complete(&engine, &session_id, "Draft message", &root).await;
    assert_eq!(inputs(&root).len(), 1);
    engine.shutdown().await;
}
