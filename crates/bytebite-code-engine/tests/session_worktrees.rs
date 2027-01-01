//! Session worktrees on a real store with real Git and the scripted peer
//! (`docs/specs/session-worktrees.md`, GEN-74).
use async_trait::async_trait;
use bytebite_code_contracts::{
    BranchSwitchOutcome, BranchTarget, Command, CommandReceipt, EngineUpdate, ModelInfo,
    ProviderAvailability, SessionSummary, SessionWorktreeState, Setting, SwitchBranchRequest,
    TurnChanges, TurnStatus, WorkspaceChoice, WorktreeProvenance,
};
use bytebite_code_engine::{Engine, ProviderRegistry};
use bytebite_code_provider::{Provider, ProviderDescriptor, ProviderVersion, RuntimeRegistry};
use bytebite_code_provider_test_support::ProcessProvider;
use serde_json::Value;
use std::{
    fs,
    path::{Path, PathBuf},
    process::Command as Process,
    sync::Arc,
};
use tempfile::TempDir;
use tokio::time::{Duration, sleep, timeout};

#[cfg(windows)]
mod junction;

/// A link at `link` to the folder `target`: a symbolic link on Unix, a
/// junction on Windows, where a symbolic link needs a privilege.
fn link_folder(target: &Path, link: &Path) {
    #[cfg(unix)]
    std::os::unix::fs::symlink(target, link).unwrap();
    #[cfg(windows)]
    junction::create(target, link);
}

struct Fixture {
    _temp: TempDir,
    root: PathBuf,
    repo: PathBuf,
    store: PathBuf,
    control: PathBuf,
}

impl Fixture {
    fn new() -> Self {
        let temp = TempDir::new().unwrap();
        let root = bytebite_code_contracts::path_spelling::canonical(temp.path()).unwrap();
        let repo = root.join("ledger");
        let control = root.join("control");
        fs::create_dir_all(repo.join("apps")).unwrap();
        fs::create_dir(&control).unwrap();
        git(&repo, &["init", "--quiet", "--initial-branch=main"]);
        git(&repo, &["config", "core.autocrlf", "false"]);
        fs::write(repo.join("apps/file.txt"), "base\n").unwrap();
        git(&repo, &["add", "-A"]);
        git(&repo, &["commit", "--quiet", "-m", "base"]);
        Self {
            store: root.join("store"),
            _temp: temp,
            root,
            repo,
            control,
        }
    }

    fn engine(&self) -> Engine {
        self.engine_at(self.store.clone())
    }

    fn engine_at(&self, store: PathBuf) -> Engine {
        let executable = std::env::var_os("BYTEBITE_CODE_FAKE_PROVIDER")
            .map(PathBuf::from)
            .unwrap_or_else(|| {
                PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                    .join("../../target/debug/bytebite-code-fake-provider")
            });
        let mut peer = ProcessProvider::new(executable);
        peer.scenario = "queue".into();
        peer.control_dir = Some(self.control.clone());
        let engine = Engine::open_with_managed_workspaces(
            PathBuf::new(),
            ProviderRegistry::new("default", Arc::new(SetupPeer { process: peer })).unwrap(),
            store,
        );
        engine.start_provider_checks();
        engine
    }

    fn worktrees(&self) -> PathBuf {
        self.store.join("worktrees")
    }

    /// A slow smudge filter holds `git worktree add` in its checkout, so a
    /// new worktree's Turn stays "Creating worktree" for seconds.
    fn slow_checkout(&self) {
        fs::write(self.repo.join(".gitattributes"), "*.slow filter=slow\n").unwrap();
        fs::write(self.repo.join("apps/big.slow"), "slow\n").unwrap();
        git(
            &self.repo,
            &[
                "config",
                "filter.slow.smudge",
                if cfg!(windows) {
                    "sleep 2; cat"
                } else {
                    "sleep 20; cat"
                },
            ],
        );
        git(&self.repo, &["config", "filter.slow.clean", "cat"]);
        git(&self.repo, &["add", "-A"]);
        git(&self.repo, &["commit", "--quiet", "-m", "slow"]);
    }

    /// Git writes this tracked file before reaching the slow smudge filter.
    /// A fixed delay can expire before Git even creates the branch on Windows.
    async fn wait_for_checkout(&self, session: &SessionSummary) {
        let folder = &session.worktree.as_ref().unwrap().path;
        wait(|| Path::new(folder).join(".gitattributes").is_file()).await;
    }

    /// Makes the slow filter instant again.
    fn quick_checkout(&self) {
        git(&self.repo, &["config", "filter.slow.smudge", "cat"]);
    }

    /// The saved header of the Session's Turn at this position.
    fn turn_header(&self, session_id: &str, position: u32) -> Value {
        let store = rusqlite::Connection::open(self.store.join("history.sqlite3")).unwrap();
        let header: String = store
            .query_row(
                "SELECT header FROM paging_turns WHERE session_id=?1 AND position=?2",
                rusqlite::params![session_id, position],
                |row| row.get(0),
            )
            .unwrap();
        serde_json::from_str(&header).unwrap()
    }

    /// Lines of `git worktree list --porcelain` naming a worktree.
    fn registered(&self) -> Vec<String> {
        git(&self.repo, &["worktree", "list", "--porcelain"])
            .lines()
            .filter_map(|line| line.strip_prefix("worktree ").map(str::to_owned))
            .collect()
    }

    fn inputs(&self) -> Vec<Value> {
        fs::read_to_string(self.control.join("peer.jsonl"))
            .unwrap_or_default()
            .lines()
            .map(|line| serde_json::from_str::<Value>(line).unwrap())
            .filter(|entry| entry["stage"] == "input")
            .collect()
    }

    fn input_cwd(&self, text: &str) -> Option<PathBuf> {
        self.inputs()
            .into_iter()
            .find(|entry| entry["text"] == text)
            .map(|entry| PathBuf::from(entry["cwd"].as_str().unwrap()))
    }
}

/// The scripted peer behind a provider check, so New session has a draft.
#[derive(Clone)]
struct SetupPeer {
    process: ProcessProvider,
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
        _: PathBuf,
        _: Option<Arc<dyn RuntimeRegistry>>,
    ) -> Result<ProviderAvailability, String> {
        Ok(ProviderAvailability {
            executable: "scripted peer".into(),
            title_unavailable_reason: None,
            version: "1".into(),
            compatibility: Default::default(),
            models: vec![ModelInfo {
                id: "default".into(),
                label: "default".into(),
                efforts: vec!["medium".into()],
                default_effort: "medium".into(),
                is_default: true,
                modes: vec![],
                source: None,
            }],
        })
    }

    async fn prepare_version_owned(
        self: Arc<Self>,
        workspace: PathBuf,
        _: Option<Arc<dyn RuntimeRegistry>>,
    ) -> Result<Option<ProviderVersion>, String> {
        assert!(
            workspace.is_dir(),
            "the provider check runs in an existing folder"
        );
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

fn git(directory: &Path, args: &[&str]) -> String {
    let output = Process::new("git")
        .current_dir(directory)
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .args([
            "-c",
            "core.hooksPath=/dev/null",
            "-c",
            "commit.gpgsign=false",
            "-c",
            "user.name=Test",
            "-c",
            "user.email=test@example.invalid",
        ])
        .args(args)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8(output.stdout).unwrap()
}

async fn wait(mut ready: impl FnMut() -> bool) {
    timeout(Duration::from_secs(10), async {
        while !ready() {
            sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .expect("timed out waiting for engine state");
}

fn accepted(receipt: &CommandReceipt) -> String {
    assert!(receipt.accepted, "{receipt:?}");
    receipt.session_id.clone().unwrap()
}

fn summary_of(engine: &Engine, session_id: &str) -> SessionSummary {
    engine.read_session_control(session_id).unwrap().summary
}

fn revision(engine: &Engine) -> String {
    engine
        .subscribe()
        .snapshot
        .draft
        .unwrap()
        .work_mode_revision
}

/// Adds the repository as a Project and points the draft at it.
fn open_project(engine: &Engine, folder: &Path) {
    let project = engine.dispatch(Command::AddProject {
        command_id: format!("add {}", folder.display()),
        folder: folder.to_string_lossy().into(),
    });
    assert!(project.accepted, "{project:?}");
    let configured = engine.dispatch(Command::Configure {
        command_id: format!("configure {}", folder.display()),
        workspace: String::new(),
        project_id: project.project_id,
        model: None,
        effort: None,
        modes: vec![],
        provider_instance: None,
    });
    assert!(configured.accepted, "{configured:?}");
}

async fn ready(engine: &Engine) {
    wait(|| {
        engine
            .subscribe()
            .snapshot
            .draft
            .is_some_and(|draft| draft.selection.is_some() && !draft.checking)
    })
    .await;
}

fn choose(engine: &Engine, id: &str, choice: WorkspaceChoice) -> CommandReceipt {
    engine.dispatch(Command::ChooseDraftWorkspace {
        command_id: id.into(),
        choice,
        expected_draft_revision: revision(engine),
    })
}

fn first(engine: &Engine, id: &str, text: &str) -> CommandReceipt {
    engine.dispatch(Command::StartSession {
        command_id: id.into(),
        text: text.into(),
        expected_draft_revision: Some(revision(engine)),
    })
}

fn new_worktree() -> WorkspaceChoice {
    WorkspaceChoice::NewWorktree {
        base: "main".into(),
    }
}

async fn complete(fixture: &Fixture, engine: &Engine, session_id: &str, text: &str) {
    fs::write(fixture.control.join(format!("continue-{text}")), "").unwrap();
    wait(|| {
        let control = engine.read_session_control(session_id).unwrap();
        control.summary.latest_turn_status == TurnStatus::Completed && !control.runtime_present
    })
    .await;
}

/// These tests remove a checkout outside the engine, bypassing its removal
/// claim. A completed Turn can still be reading it for the after snapshot.
async fn complete_before_external_removal(
    fixture: &Fixture,
    engine: &Engine,
    session: &str,
    text: &str,
) {
    let mut events = engine.subscribe().events;
    complete(fixture, engine, session, text).await;
    timeout(Duration::from_secs(10), async {
        loop {
            if let EngineUpdate::TurnChanged { session_id, turn } =
                events.recv().await.unwrap().update
                && session_id == session
                && turn.status == TurnStatus::Completed
                && !matches!(turn.changes, Some(TurnChanges::Pending))
            {
                break;
            }
        }
    })
    .await
    .expect("worktree snapshot finished");
}

fn branch_of(summary: &SessionSummary) -> String {
    match &summary.worktree.as_ref().unwrap().provenance {
        WorktreeProvenance::Created { branch, .. } => branch.clone(),
        WorktreeProvenance::Reused => panic!("not created"),
    }
}

#[tokio::test]
async fn a_new_worktree_is_made_before_the_provider_starts_and_survives_restart() {
    let fixture = Fixture::new();
    let engine = fixture.engine();
    open_project(&engine, &fixture.repo);
    ready(&engine).await;
    fs::write(fixture.repo.join("apps/file.txt"), "uncommitted\n").unwrap();
    assert!(choose(&engine, "choose", new_worktree()).accepted);
    let text = "Work apart";
    let receipt = first(&engine, "first", text);
    let session_id = accepted(&receipt);
    // A repeated command answers its receipt and makes nothing more.
    assert_eq!(
        engine.dispatch(Command::StartSession {
            command_id: "first".into(),
            text: text.into(),
            expected_draft_revision: None,
        }),
        receipt
    );
    wait(|| fixture.input_cwd(text).is_some()).await;
    let summary = summary_of(&engine, &session_id);
    let binding = summary.worktree.clone().unwrap();
    assert_eq!(binding.state, SessionWorktreeState::Ready);
    let branch = branch_of(&summary);
    assert!(branch.starts_with("bytebite/"), "{branch}");
    let worktree = PathBuf::from(&binding.path);
    assert!(worktree.starts_with(fixture.worktrees().join("ledger")));
    assert_eq!(summary.workspace, binding.path);
    assert_eq!(fixture.input_cwd(text).unwrap(), worktree);
    assert_eq!(fixture.registered().len(), 2);
    // The worktree starts at the committed base; the checkout keeps its branch and edits.
    assert_eq!(
        fs::read_to_string(worktree.join("apps/file.txt")).unwrap(),
        "base\n"
    );
    assert_eq!(
        git(&fixture.repo, &["branch", "--show-current"]).trim(),
        "main"
    );
    assert_eq!(
        fs::read_to_string(fixture.repo.join("apps/file.txt")).unwrap(),
        "uncommitted\n"
    );
    assert_eq!(git(&worktree, &["branch", "--show-current"]).trim(), branch);
    complete(&fixture, &engine, &session_id, text).await;
    engine.shutdown().await;
    drop(engine);

    let engine = fixture.engine();
    assert_eq!(
        summary_of(&engine, &session_id).worktree.unwrap().state,
        SessionWorktreeState::Ready
    );
    let follow = "Again apart";
    assert!(
        engine
            .dispatch(Command::SendMessage {
                command_id: "follow".into(),
                session_id: session_id.clone(),
                text: follow.into(),
            })
            .accepted
    );
    wait(|| fixture.input_cwd(follow).is_some()).await;
    assert_eq!(fixture.input_cwd(follow).unwrap(), worktree);
    complete(&fixture, &engine, &session_id, follow).await;
    engine.shutdown().await;
}

#[tokio::test]
async fn two_launches_at_once_get_their_own_branch_and_folder() {
    let fixture = Fixture::new();
    let engine = fixture.engine();
    open_project(&engine, &fixture.repo);
    ready(&engine).await;
    assert!(choose(&engine, "choose", new_worktree()).accepted);
    let one = accepted(&first(&engine, "one", "First apart"));
    let two = accepted(&first(&engine, "two", "Second apart"));
    wait(|| {
        fixture.input_cwd("First apart").is_some() && fixture.input_cwd("Second apart").is_some()
    })
    .await;
    let (one, two) = (summary_of(&engine, &one), summary_of(&engine, &two));
    assert_ne!(branch_of(&one), branch_of(&two));
    assert_ne!(one.workspace, two.workspace);
    assert_eq!(
        fixture.input_cwd("First apart").unwrap(),
        PathBuf::from(&one.workspace)
    );
    assert_eq!(
        fixture.input_cwd("Second apart").unwrap(),
        PathBuf::from(&two.workspace)
    );
    assert_eq!(fixture.registered().len(), 3);
    complete(&fixture, &engine, &one.id, "First apart").await;
    complete(&fixture, &engine, &two.id, "Second apart").await;
    engine.shutdown().await;
}

#[tokio::test]
async fn a_project_in_a_subfolder_works_in_the_same_subfolder_of_the_worktree() {
    let fixture = Fixture::new();
    let engine = fixture.engine();
    open_project(&engine, &fixture.repo.join("apps"));
    ready(&engine).await;
    assert!(choose(&engine, "choose", new_worktree()).accepted);
    let session_id = accepted(&first(&engine, "first", "In apps"));
    wait(|| fixture.input_cwd("In apps").is_some()).await;
    let summary = summary_of(&engine, &session_id);
    let binding = summary.worktree.clone().unwrap();
    assert_eq!(binding.subfolder, "apps");
    assert_eq!(
        fixture.input_cwd("In apps").unwrap(),
        PathBuf::from(&binding.path).join("apps")
    );
    complete(&fixture, &engine, &session_id, "In apps").await;
    engine.shutdown().await;
}

#[tokio::test]
async fn a_failed_creation_fails_the_turn_and_the_next_send_makes_it_again() {
    let fixture = Fixture::new();
    let engine = fixture.engine();
    open_project(&engine, &fixture.repo);
    ready(&engine).await;
    assert!(choose(&engine, "choose", new_worktree()).accepted);
    // A file where the worktrees folder belongs: Git cannot create the worktree.
    fs::create_dir_all(&fixture.store).unwrap();
    fs::write(fixture.worktrees(), "in the way").unwrap();
    let text = "Blocked apart";
    let session_id = accepted(&first(&engine, "first", text));
    wait(|| summary_of(&engine, &session_id).latest_turn_status == TurnStatus::Failed).await;
    let failed = summary_of(&engine, &session_id);
    assert_eq!(
        failed.worktree.as_ref().unwrap().state,
        SessionWorktreeState::NotCreated
    );
    // Nothing tells the composer the Session cannot go on: the next Send retries.
    assert_eq!(failed.continuation_unavailable_reason, None);
    let branch = branch_of(&failed);
    assert!(fixture.inputs().is_empty(), "no provider Turn starts");
    assert_eq!(fixture.registered().len(), 1);
    assert!(
        git(&fixture.repo, &["branch", "--list", &branch])
            .trim()
            .is_empty()
    );
    // Not made, the worktree has no branch to switch.
    let switched = engine.switch_branch(SwitchBranchRequest {
        target: BranchTarget::Session {
            session_id: session_id.clone(),
        },
        branch: "main".into(),
        create: false,
        confirmed: true,
        expected_draft_revision: None,
    });
    assert_eq!(
        switched,
        Ok(BranchSwitchOutcome::Refused {
            message: "Wait until the worktree is created to switch its branch.".into()
        })
    );

    fs::remove_file(fixture.worktrees()).unwrap();
    let retry = "Retry apart";
    let retried = engine.dispatch(Command::SendMessage {
        command_id: "retry".into(),
        session_id: session_id.clone(),
        text: retry.into(),
    });
    assert!(retried.accepted, "{retried:?}");
    wait(|| fixture.input_cwd(retry).is_some()).await;
    let ready = summary_of(&engine, &session_id);
    let binding = ready.worktree.clone().unwrap();
    assert_eq!(binding.state, SessionWorktreeState::Ready);
    assert_ne!(branch_of(&ready), branch, "the retry uses new names");
    assert_eq!(
        fixture.input_cwd(retry).unwrap(),
        PathBuf::from(&binding.path)
    );
    assert_ne!(fixture.input_cwd(retry).unwrap(), fixture.repo);
    complete(&fixture, &engine, &session_id, retry).await;
    // The follow-up works where the retry made the worktree.
    let follow = "Follow apart";
    let followed = engine.dispatch(Command::SendMessage {
        command_id: "follow".into(),
        session_id: session_id.clone(),
        text: follow.into(),
    });
    assert!(followed.accepted, "{followed:?}");
    wait(|| fixture.input_cwd(follow).is_some()).await;
    assert_eq!(
        fixture.input_cwd(follow).unwrap(),
        PathBuf::from(&binding.path)
    );
    complete(&fixture, &engine, &session_id, follow).await;
    engine.shutdown().await;
    // The failed Turn says it plainly and keeps Git's words for its Details.
    let store = rusqlite::Connection::open(fixture.store.join("history.sqlite3")).unwrap();
    let header: String = store
        .query_row(
            "SELECT header FROM paging_turns WHERE session_id=?1 ORDER BY position ASC LIMIT 1",
            [&session_id],
            |row| row.get(0),
        )
        .unwrap();
    let header: serde_json::Value = serde_json::from_str(&header).unwrap();
    assert_eq!(header["status"], "failed", "{header}");
    assert!(
        header["error"]
            .to_string()
            .contains("The worktree could not be created."),
        "{header}"
    );
    let detail = header["failureDetail"].as_str().unwrap_or_default();
    // Windows checks the parent before Git starts. Unix gets Git's own refusal.
    assert!(
        detail.contains(if cfg!(windows) {
            "not a plain folder"
        } else {
            "fatal"
        }),
        "{header}"
    );
    assert!(!header["error"].to_string().contains("fatal"), "{header}");
}

#[tokio::test]
async fn a_base_without_the_projects_subfolder_fails_and_leaves_nothing() {
    let fixture = Fixture::new();
    git(&fixture.repo, &["checkout", "--quiet", "--orphan", "old"]);
    git(&fixture.repo, &["rm", "-r", "--quiet", "--cached", "."]);
    fs::write(fixture.repo.join("readme.txt"), "old\n").unwrap();
    git(&fixture.repo, &["add", "readme.txt"]);
    git(&fixture.repo, &["commit", "--quiet", "-m", "old"]);
    git(&fixture.repo, &["checkout", "--quiet", "--force", "main"]);
    let engine = fixture.engine();
    open_project(&engine, &fixture.repo.join("apps"));
    ready(&engine).await;
    let choice = WorkspaceChoice::NewWorktree { base: "old".into() };
    assert!(choose(&engine, "choose", choice).accepted);
    let session_id = accepted(&first(&engine, "first", "Older base"));
    wait(|| summary_of(&engine, &session_id).latest_turn_status == TurnStatus::Failed).await;
    let failed = summary_of(&engine, &session_id);
    assert_eq!(
        failed.worktree.as_ref().unwrap().state,
        SessionWorktreeState::NotCreated
    );
    assert!(
        fixture.inputs().is_empty(),
        "no provider starts in a missing folder"
    );
    assert_eq!(fixture.registered().len(), 1);
    let branch = branch_of(&failed);
    assert!(
        git(&fixture.repo, &["branch", "--list", &branch])
            .trim()
            .is_empty()
    );
    engine.shutdown().await;
}

#[tokio::test]
async fn a_worktree_root_reached_through_a_link_works() {
    let fixture = Fixture::new();
    let linked = fixture.root.join("linked-store");
    fs::create_dir_all(&fixture.store).unwrap();
    link_folder(&fixture.store, &linked);
    let engine = fixture.engine_at(linked);
    open_project(&engine, &fixture.repo);
    ready(&engine).await;
    assert!(choose(&engine, "choose", new_worktree()).accepted);
    let text = "Through a link";
    let session_id = accepted(&first(&engine, "first", text));
    wait(|| fixture.input_cwd(text).is_some()).await;
    let summary = summary_of(&engine, &session_id);
    assert_eq!(
        summary.worktree.as_ref().unwrap().state,
        SessionWorktreeState::Ready
    );
    assert!(
        summary
            .workspace
            .starts_with(&fixture.store.to_string_lossy()[..])
    );
    complete(&fixture, &engine, &session_id, text).await;
    engine.shutdown().await;
}

#[tokio::test]
async fn removing_the_drafts_project_forgets_its_worktree_choice() {
    let fixture = Fixture::new();
    let engine = fixture.engine();
    open_project(&engine, &fixture.repo);
    ready(&engine).await;
    assert!(choose(&engine, "choose", new_worktree()).accepted);
    let project_id = engine
        .subscribe()
        .snapshot
        .draft
        .unwrap()
        .project_id
        .unwrap();
    let removed = engine.dispatch(Command::RemoveProject {
        command_id: "remove".into(),
        project_id,
    });
    assert!(removed.accepted, "{removed:?}");
    let draft = engine.subscribe().snapshot.draft.unwrap();
    assert_eq!(draft.workspace_choice, None);
    assert_eq!(draft.checkout, None);
    engine.shutdown().await;
}

#[tokio::test]
async fn stop_while_git_creates_the_worktree_starts_no_provider_and_leaves_nothing() {
    let fixture = Fixture::new();
    fixture.slow_checkout();
    let engine = fixture.engine();
    open_project(&engine, &fixture.repo);
    ready(&engine).await;
    assert!(choose(&engine, "choose", new_worktree()).accepted);
    let receipt = first(&engine, "first", "Stop apart");
    let session_id = accepted(&receipt);
    let started = summary_of(&engine, &session_id);
    assert_eq!(
        started.worktree.as_ref().unwrap().state,
        SessionWorktreeState::Provisioning
    );
    assert_eq!(started.latest_turn_status, TurnStatus::Working);
    let branch = branch_of(&started);
    fixture.wait_for_checkout(&started).await;
    assert!(
        engine
            .dispatch(Command::Interrupt {
                command_id: "stop".into(),
                session_id: session_id.clone(),
                turn_id: receipt.turn_id.clone().unwrap(),
            })
            .accepted
    );
    wait(|| summary_of(&engine, &session_id).latest_turn_status == TurnStatus::Interrupted).await;
    let stopped = engine.read_session_control(&session_id).unwrap();
    let error = stopped
        .latest_turn
        .and_then(|turn| turn.error)
        .map(|error| error.preview);
    let registered = fixture.registered();
    let diagnostics = format!("turn error: {error:?}, registered: {registered:?}");
    assert_eq!(
        stopped.summary.worktree.unwrap().state,
        SessionWorktreeState::NotCreated,
        "{diagnostics}"
    );
    assert!(
        fixture.inputs().is_empty(),
        "no provider Turn starts, {diagnostics}"
    );
    assert_eq!(registered.len(), 1, "{diagnostics}");
    assert!(
        git(&fixture.repo, &["branch", "--list", &branch])
            .trim()
            .is_empty(),
        "{diagnostics}"
    );
    assert!(!Path::new(&started.workspace).exists(), "{diagnostics}");
    engine.shutdown().await;
}

/// Starts a new worktree's first Turn on a slow checkout and stops the app
/// while Git is still making the worktree.
async fn stop_app_while_creating(fixture: &Fixture, text: &str) -> SessionSummary {
    stop_app_while_creating_in(fixture, &fixture.repo, text).await
}

async fn stop_app_while_creating_in(
    fixture: &Fixture,
    project: &Path,
    text: &str,
) -> SessionSummary {
    fixture.slow_checkout();
    let engine = fixture.engine();
    open_project(&engine, project);
    ready(&engine).await;
    assert!(choose(&engine, "choose", new_worktree()).accepted);
    let session_id = accepted(&first(&engine, "first", text));
    let started = summary_of(&engine, &session_id);
    assert_eq!(started.latest_turn_status, TurnStatus::Working);
    assert_eq!(
        started.worktree.as_ref().unwrap().state,
        SessionWorktreeState::Provisioning
    );
    fixture.wait_for_checkout(&started).await;
    engine.shutdown().await;
    drop(engine);
    // Quit only stopped Git: the launch's branch is still there for startup.
    assert!(
        !git(&fixture.repo, &["branch", "--list", &branch_of(&started)])
            .trim()
            .is_empty(),
        "quit leaves cleanup to startup recovery"
    );
    started
}

#[tokio::test]
async fn a_launch_cut_off_by_restart_is_cleaned_only_where_it_matches() {
    let fixture = Fixture::new();
    let started = stop_app_while_creating(&fixture, "Cut apart").await;
    let branch = branch_of(&started);
    let engine = fixture.engine();
    wait(|| {
        summary_of(&engine, &started.id).worktree.unwrap().state == SessionWorktreeState::NotCreated
    })
    .await;
    let restarted = summary_of(&engine, &started.id);
    assert_eq!(restarted.latest_turn_status, TurnStatus::Interrupted);
    // What the composer reads: nothing says the Session cannot go on.
    assert_eq!(restarted.continuation_unavailable_reason, None);
    assert!(fixture.inputs().is_empty(), "no provider Turn starts");
    assert_eq!(
        fixture.registered().len(),
        1,
        "the launch's worktree is gone"
    );
    assert!(!Path::new(&started.workspace).exists());
    assert!(
        git(&fixture.repo, &["branch", "--list", &branch])
            .trim()
            .is_empty()
    );
    engine.shutdown().await;
}

/// Holds every Git command in the repository at its configuration read: an
/// included config file that is a named pipe blocks until it is opened for
/// writing. Opening the gate restores the config and lets waiting Git go on.
#[tokio::test]
async fn a_restart_with_the_project_folder_gone_still_removes_the_launch_branch() {
    let fixture = Fixture::new();
    let started =
        stop_app_while_creating_in(&fixture, &fixture.repo.join("apps"), "Gone apart").await;
    let binding = started.worktree.clone().unwrap();
    // The Project's folder and the reserved folder are both gone at restart.
    fs::remove_dir_all(fixture.repo.join("apps")).unwrap();
    let _ = fs::remove_dir_all(&binding.path);
    let engine = fixture.engine();
    wait(|| {
        summary_of(&engine, &started.id).worktree.unwrap().state == SessionWorktreeState::NotCreated
    })
    .await;
    assert!(
        git(&fixture.repo, &["branch", "--list", &branch_of(&started)])
            .trim()
            .is_empty(),
        "the recorded repository still finds the launch's branch"
    );
    engine.shutdown().await;
}

#[tokio::test]
async fn a_worktree_another_session_is_still_creating_is_not_offered_or_taken() {
    let fixture = Fixture::new();
    fixture.slow_checkout();
    let engine = fixture.engine();
    open_project(&engine, &fixture.repo);
    ready(&engine).await;
    assert!(choose(&engine, "choose", new_worktree()).accepted);
    let receipt = first(&engine, "first", "Making apart");
    let making = summary_of(&engine, &accepted(&receipt));
    let path = making.worktree.clone().unwrap().path;
    // Git registers the worktree and gives it a checkout before it finishes.
    wait(|| {
        fixture
            .registered()
            .iter()
            .any(|line| Path::new(line) == Path::new(&path))
            && Path::new(&path).join(".git").exists()
    })
    .await;
    let listed = engine.read_worktrees().unwrap();
    assert!(
        listed
            .worktrees
            .iter()
            .all(|worktree| worktree.path != path),
        "{listed:?}"
    );
    let taken = choose(
        &engine,
        "take",
        WorkspaceChoice::ExistingWorktree { path: path.clone() },
    );
    assert_eq!(
        taken.error.as_deref(),
        Some("Another session has not finished creating this worktree."),
        "{taken:?}"
    );
    assert!(
        engine
            .dispatch(Command::Interrupt {
                command_id: "stop".into(),
                session_id: making.id.clone(),
                turn_id: receipt.turn_id.clone().unwrap(),
            })
            .accepted
    );
    engine.shutdown().await;
}

/// Unix only: it needs a named pipe.
#[cfg(unix)]
struct GitGate {
    config: PathBuf,
    original: String,
    fifo: PathBuf,
}

#[cfg(unix)]
impl GitGate {
    fn close(fixture: &Fixture) -> Self {
        let fifo = fixture.root.join("git-gate");
        let made = Process::new("mkfifo").arg(&fifo).status().unwrap();
        assert!(made.success());
        let config = fixture.repo.join(".git/config");
        let original = fs::read_to_string(&config).unwrap();
        fs::write(
            &config,
            format!("{original}[include]\n\tpath = {}\n", fifo.display()),
        )
        .unwrap();
        Self {
            config,
            original,
            fifo,
        }
    }

    /// Restores the config and puts an empty file where the pipe was, so no
    /// Git can start waiting from now on, then answers every Git already
    /// waiting on the pipe until none is left. Nothing is timed.
    fn open(self) {
        use std::os::unix::fs::OpenOptionsExt;
        fs::write(&self.config, &self.original).unwrap();
        let held = self.fifo.with_extension("held");
        fs::hard_link(&self.fifo, &held).unwrap();
        let empty = self.fifo.with_extension("empty");
        fs::write(&empty, "").unwrap();
        fs::rename(&empty, &self.fifo).unwrap();
        loop {
            // Each open ends the reads waiting on it; none waiting refuses it.
            match fs::OpenOptions::new()
                .write(true)
                .custom_flags(libc::O_NONBLOCK)
                .open(&held)
            {
                Ok(_) => std::thread::sleep(Duration::from_millis(1)),
                Err(error) if error.raw_os_error() == Some(libc::ENXIO) => break,
                Err(error) => panic!("answering the Git gate: {error}"),
            }
        }
    }
}

#[cfg(unix)]
#[tokio::test]
async fn a_message_during_startup_cleanup_waits_for_it_then_makes_the_worktree_again() {
    let fixture = Fixture::new();
    let started = stop_app_while_creating(&fixture, "Cleanup apart").await;
    fixture.quick_checkout();
    // Startup cleanup's first Git waits at the gate, within its 5 s limit,
    // until the commands were refused. Nothing between closing and opening
    // the gate awaits, so no other task of this runtime runs in between.
    let gate = GitGate::close(&fixture);
    let engine = fixture.engine();
    let refused = engine.dispatch(Command::SendMessage {
        command_id: "during cleanup".into(),
        session_id: started.id.clone(),
        text: "Again apart".into(),
    });
    assert!(!refused.accepted, "{refused:?}");
    assert_eq!(
        refused.error.as_deref(),
        Some("This session is still working or cleaning up")
    );
    // Nothing that could drop cleanup's word on what it left, or race its
    // Git, runs meanwhile.
    let cleaning = "This session is still cleaning up its worktree. Try again in a moment.";
    let deleted = engine.dispatch(Command::DeleteSession {
        command_id: "delete during cleanup".into(),
        session_id: started.id.clone(),
        remove_worktree: true,
    });
    assert_eq!(deleted.error.as_deref(), Some(cleaning), "{deleted:?}");
    let archived = engine.dispatch(Command::ArchiveSession {
        command_id: "archive during cleanup".into(),
        session_id: started.id.clone(),
    });
    assert_eq!(archived.error.as_deref(), Some(cleaning), "{archived:?}");
    let switched = engine.switch_branch(SwitchBranchRequest {
        target: BranchTarget::Session {
            session_id: started.id.clone(),
        },
        branch: "main".into(),
        create: false,
        confirmed: true,
        expected_draft_revision: None,
    });
    assert_eq!(
        switched,
        Ok(BranchSwitchOutcome::Refused {
            message: cleaning.into()
        })
    );
    assert_eq!(
        summary_of(&engine, &started.id).worktree.unwrap().state,
        SessionWorktreeState::Provisioning,
        "cleanup has not run yet"
    );
    gate.open();
    wait(|| {
        summary_of(&engine, &started.id).worktree.unwrap().state == SessionWorktreeState::NotCreated
    })
    .await;
    assert!(
        git(&fixture.repo, &["branch", "--list", &branch_of(&started)])
            .trim()
            .is_empty(),
        "startup cleanup removed the launch's branch"
    );
    let retried = engine.dispatch(Command::SendMessage {
        command_id: "after cleanup".into(),
        session_id: started.id.clone(),
        text: "Again apart".into(),
    });
    assert!(retried.accepted, "{retried:?}");
    wait(|| fixture.input_cwd("Again apart").is_some()).await;
    let ready = summary_of(&engine, &started.id);
    let binding = ready.worktree.clone().unwrap();
    assert_eq!(binding.state, SessionWorktreeState::Ready);
    assert_ne!(branch_of(&ready), branch_of(&started), "new names");
    assert_eq!(
        fixture.input_cwd("Again apart").unwrap(),
        PathBuf::from(&binding.path)
    );
    complete(&fixture, &engine, &started.id, "Again apart").await;
    engine.shutdown().await;
}

#[tokio::test]
async fn a_message_waits_to_be_queued_until_the_worktree_exists() {
    let fixture = Fixture::new();
    fixture.slow_checkout();
    let engine = fixture.engine();
    open_project(&engine, &fixture.repo);
    ready(&engine).await;
    assert!(choose(&engine, "choose", new_worktree()).accepted);
    let receipt = first(&engine, "first", "Queue apart");
    let session_id = accepted(&receipt);
    let started = summary_of(&engine, &session_id);
    let queued = engine.dispatch(Command::QueueMessage {
        stopping_turn_id: None,
        command_id: "queue".into(),
        session_id: session_id.clone(),
        text: "Queued apart".into(),
        model_selection: started.latest_model_selection.clone(),
    });
    assert!(!queued.accepted, "{queued:?}");
    assert_eq!(
        queued.error.as_deref(),
        Some("Wait until the worktree is created to queue a message")
    );
    assert!(summary_of(&engine, &session_id).queue.entries.is_empty());
    // Creation stops: the Session is not left with a message it cannot send.
    fixture.wait_for_checkout(&started).await;
    assert!(
        engine
            .dispatch(Command::Interrupt {
                command_id: "stop".into(),
                session_id: session_id.clone(),
                turn_id: receipt.turn_id.clone().unwrap(),
            })
            .accepted
    );
    wait(|| summary_of(&engine, &session_id).latest_turn_status == TurnStatus::Interrupted).await;
    fixture.quick_checkout();
    let retried = engine.dispatch(Command::SendMessage {
        command_id: "retry".into(),
        session_id: session_id.clone(),
        text: "Queued apart".into(),
    });
    assert!(retried.accepted, "{retried:?}");
    wait(|| fixture.input_cwd("Queued apart").is_some()).await;
    complete(&fixture, &engine, &session_id, "Queued apart").await;
    engine.shutdown().await;
}

#[tokio::test]
async fn a_restart_leaves_a_worktree_with_new_commits_and_names_it() {
    let fixture = Fixture::new();
    let engine = fixture.engine();
    open_project(&engine, &fixture.repo);
    ready(&engine).await;
    assert!(choose(&engine, "choose", new_worktree()).accepted);
    let session_id = accepted(&first(&engine, "first", "Keep apart"));
    wait(|| fixture.input_cwd("Keep apart").is_some()).await;
    let made = summary_of(&engine, &session_id);
    // The app stops while the Turn is still working.
    assert_eq!(made.latest_turn_status, TurnStatus::Working);
    engine.shutdown().await;
    drop(engine);
    let worktree = PathBuf::from(&made.workspace);
    fs::write(worktree.join("apps/work.txt"), "work").unwrap();
    git(&worktree, &["add", "-A"]);
    git(&worktree, &["commit", "--quiet", "-m", "work"]);
    let store = rusqlite::Connection::open(fixture.store.join("history.sqlite3")).unwrap();
    store
        .execute(
            "UPDATE sessions SET payload=json_set(payload,'$.worktree.state','provisioning') WHERE id=?1",
            [&session_id],
        )
        .unwrap();
    drop(store);
    let engine = fixture.engine();
    wait(|| {
        summary_of(&engine, &session_id).worktree.unwrap().state == SessionWorktreeState::NotCreated
    })
    .await;
    assert!(worktree.join("apps/work.txt").exists());
    assert_eq!(fixture.registered().len(), 2);
    assert_eq!(
        summary_of(&engine, &session_id).latest_turn_status,
        TurnStatus::Interrupted
    );
    engine.shutdown().await;
    // The interrupted Turn names the folder it left behind.
    let header = fixture.turn_header(&session_id, 0);
    assert_eq!(header["status"], "interrupted", "{header}");
    let error = header["error"]["preview"].as_str().unwrap();
    assert!(
        error.contains("Application closed during this turn"),
        "{error}"
    );
    assert!(error.contains(&made.workspace), "{error}");
}

#[tokio::test]
async fn a_missing_worktree_refuses_work_and_never_moves_to_the_project() {
    let fixture = Fixture::new();
    let engine = fixture.engine();
    open_project(&engine, &fixture.repo);
    ready(&engine).await;
    assert!(choose(&engine, "choose", new_worktree()).accepted);
    let session_id = accepted(&first(&engine, "first", "Gone apart"));
    wait(|| fixture.input_cwd("Gone apart").is_some()).await;
    complete_before_external_removal(&fixture, &engine, &session_id, "Gone apart").await;
    let workspace = summary_of(&engine, &session_id).workspace;
    engine.shutdown().await;
    drop(engine);
    fs::remove_dir_all(&workspace).unwrap();
    let engine = fixture.engine();
    let refused = engine.dispatch(Command::SendMessage {
        command_id: "follow".into(),
        session_id: session_id.clone(),
        text: "Where now".into(),
    });
    assert!(!refused.accepted);
    assert!(refused.error.unwrap().contains(&workspace));
    assert!(fixture.input_cwd("Where now").is_none());
    engine.shutdown().await;
}

#[tokio::test]
async fn an_existing_worktree_is_listed_used_and_left_as_it_is() {
    let fixture = Fixture::new();
    let linked = fixture.root.join("ledger-review");
    git(
        &fixture.repo,
        &[
            "worktree",
            "add",
            "--quiet",
            "-b",
            "review",
            linked.to_str().unwrap(),
        ],
    );
    let gone = fixture.root.join("ledger-gone");
    git(
        &fixture.repo,
        &[
            "worktree",
            "add",
            "--quiet",
            "-b",
            "gone",
            gone.to_str().unwrap(),
        ],
    );
    fs::remove_dir_all(&gone).unwrap();
    let engine = fixture.engine();
    open_project(&engine, &fixture.repo);
    ready(&engine).await;
    let listed = engine.read_worktrees().unwrap();
    assert_eq!(
        listed.worktrees.len(),
        1,
        "not the main checkout or a missing one"
    );
    assert_eq!(listed.worktrees[0].path, linked.to_string_lossy());
    assert_eq!(listed.worktrees[0].branch.as_deref(), Some("review"));
    assert_eq!(listed.checkout_branch.as_deref(), Some("main"));
    let before = fixture.registered();
    let choice = WorkspaceChoice::ExistingWorktree {
        path: linked.to_string_lossy().into(),
    };
    assert!(choose(&engine, "choose", choice).accepted);
    let draft = engine.subscribe().snapshot.draft.unwrap();
    // Current checkout's branches stay the project's (GEN-74 review).
    assert_eq!(draft.checkout.unwrap().label, "main");
    let session_id = accepted(&first(&engine, "first", "Review here"));
    wait(|| fixture.input_cwd("Review here").is_some()).await;
    assert_eq!(fixture.input_cwd("Review here").unwrap(), linked);
    let summary = summary_of(&engine, &session_id);
    // The exact folder, without a trailing separator (found by native PJ7).
    assert_eq!(summary.workspace, linked.to_string_lossy());
    let binding = summary.worktree.unwrap();
    assert_eq!(binding.provenance, WorktreeProvenance::Reused);
    assert_eq!(binding.state, SessionWorktreeState::Ready);
    assert_eq!(fixture.registered(), before);
    complete(&fixture, &engine, &session_id, "Review here").await;
    // A worktree that is not this repository's is refused.
    let stranger = fixture.root.join("stranger");
    fs::create_dir(&stranger).unwrap();
    let refused = choose(
        &engine,
        "stranger",
        WorkspaceChoice::ExistingWorktree {
            path: stranger.to_string_lossy().into(),
        },
    );
    assert!(!refused.accepted);
    engine.shutdown().await;
}

fn copied_beside_its_original(engine: &Engine) {
    let saved = engine.dispatch(Command::SaveSetting {
        command_id: "beside".into(),
        setting: Setting {
            key: "bytebite-code.copiedBeside".into(),
            value: true.into(),
        },
    });
    assert!(saved.accepted, "{:?}", saved.error);
}

/// The other app may run an agent in a worktree that was there before the copy.
#[tokio::test]
async fn a_copy_beside_its_original_keeps_worktrees_it_did_not_make() {
    let fixture = Fixture::new();
    let path = fixture.repo.with_file_name("older");
    let folder = path.to_str().unwrap();
    git(
        &fixture.repo,
        &["worktree", "add", "-q", "-b", "older", folder],
    );
    let engine = fixture.engine();
    copied_beside_its_original(&engine);
    open_project(&engine, &fixture.repo);
    ready(&engine).await;
    let choice = WorkspaceChoice::ExistingWorktree {
        path: folder.into(),
    };
    assert!(choose(&engine, "choose", choice).accepted);
    let session = accepted(&first(&engine, "first", "Older work"));
    wait(|| fixture.input_cwd("Older work").is_some()).await;
    complete(&fixture, &engine, &session, "Older work").await;
    let preview = engine.preview_session_deletion(session.clone()).unwrap();
    assert_eq!(preview.worktree.unwrap().shared_with.len(), 1);
    let mut events = engine.subscribe().events;
    let deleted = engine.dispatch_delete("delete".into(), session, true).await;
    assert!(deleted.accepted);
    let outcome = timeout(Duration::from_secs(10), async {
        loop {
            if let Ok(event) = events.recv().await
                && let EngineUpdate::WorktreeRemoval { outcome } = event.update
            {
                return outcome;
            }
        }
    })
    .await
    .unwrap();
    assert!(!outcome.removed);
    assert!(path.join("apps/file.txt").exists());
}

#[tokio::test]
async fn deletion_previews_and_removes_only_when_chosen_and_unshared() {
    let fixture = Fixture::new();
    let engine = fixture.engine();
    // A copy still removes the worktrees it made itself.
    copied_beside_its_original(&engine);
    let mut events = engine.subscribe().events;
    open_project(&engine, &fixture.repo);
    ready(&engine).await;
    assert!(choose(&engine, "choose", new_worktree()).accepted);
    let kept = accepted(&first(&engine, "kept", "Kept apart"));
    let removed = accepted(&first(&engine, "removed", "Removed apart"));
    wait(|| {
        fixture.input_cwd("Kept apart").is_some() && fixture.input_cwd("Removed apart").is_some()
    })
    .await;
    complete(&fixture, &engine, &kept, "Kept apart").await;
    complete(&fixture, &engine, &removed, "Removed apart").await;
    let kept_path = PathBuf::from(summary_of(&engine, &kept).workspace);
    let removed_summary = summary_of(&engine, &removed);
    let removed_path = PathBuf::from(&removed_summary.workspace);
    let removed_branch = branch_of(&removed_summary);

    // Without removal the folder and branch stay.
    assert!(
        engine
            .dispatch_delete("delete kept".into(), kept.clone(), false)
            .await
            .accepted
    );
    assert!(kept_path.join("apps/file.txt").exists());

    // Uncommitted and untracked files are counted before removal.
    fs::write(removed_path.join("apps/file.txt"), "changed\n").unwrap();
    fs::write(removed_path.join("notes.txt"), "notes").unwrap();
    let preview = engine.preview_session_deletion(removed.clone()).unwrap();
    let worktree = preview.worktree.unwrap();
    assert!(worktree.shared_with.is_empty());
    assert_eq!((worktree.changed, worktree.untracked), (1, 1));
    assert_eq!(worktree.branch.as_deref(), Some(removed_branch.as_str()));
    assert!(
        engine
            .dispatch_delete("delete removed".into(), removed.clone(), true)
            .await
            .accepted
    );
    let outcome = timeout(Duration::from_secs(10), async {
        loop {
            if let Ok(event) = events.recv().await
                && let EngineUpdate::WorktreeRemoval { outcome } = event.update
            {
                return outcome;
            }
        }
    })
    .await
    .unwrap();
    assert!(outcome.removed, "{outcome:?}");
    assert!(!removed_path.exists());
    assert!(
        !git(&fixture.repo, &["branch", "--list", &removed_branch])
            .trim()
            .is_empty()
    );
    assert!(kept_path.exists());
    engine.shutdown().await;
}

#[tokio::test]
async fn a_gone_or_replaced_worktree_folder_previews_only_what_removal_can_do() {
    let fixture = Fixture::new();
    let linked = |name: &str| {
        let path = fixture.root.join(format!("ledger-{name}"));
        git(
            &fixture.repo,
            &[
                "worktree",
                "add",
                "--quiet",
                "-b",
                name,
                path.to_str().unwrap(),
            ],
        );
        path
    };
    let (locked, unregistered, linked_away) = (linked("locked"), linked("plain"), linked("link"));
    let engine = fixture.engine();
    open_project(&engine, &fixture.repo);
    ready(&engine).await;
    let mut sessions = Vec::new();
    for (index, path) in [&locked, &unregistered, &linked_away]
        .into_iter()
        .enumerate()
    {
        let choice = WorkspaceChoice::ExistingWorktree {
            path: path.to_string_lossy().into(),
        };
        assert!(choose(&engine, &format!("choose {index}"), choice).accepted);
        let text = format!("Gone {index}");
        let session_id = accepted(&first(&engine, &format!("first {index}"), &text));
        wait(|| fixture.input_cwd(&text).is_some()).await;
        complete_before_external_removal(&fixture, &engine, &session_id, &text).await;
        sessions.push(session_id);
    }

    // Release the last provider's working directory before simulating changes
    // made outside the app. Windows keeps the folder open while it runs.
    engine.shutdown().await;
    drop(engine);
    let engine = fixture.engine();
    // Gone but still registered and locked: removal refuses it, so the
    // dialog names the branch and the lock.
    git(
        &fixture.repo,
        &["worktree", "lock", locked.to_str().unwrap()],
    );
    fs::remove_dir_all(&locked).unwrap();
    let gone = engine
        .preview_session_deletion(sessions[0].clone())
        .unwrap()
        .worktree
        .unwrap();
    assert!(gone.missing);
    assert!(gone.locked);
    assert_eq!(gone.branch.as_deref(), Some("locked"));

    // No longer a worktree, a plain folder in its place: nothing to remove.
    git(
        &fixture.repo,
        &[
            "worktree",
            "remove",
            "--force",
            unregistered.to_str().unwrap(),
        ],
    );
    fs::create_dir(&unregistered).unwrap();
    let preview = engine
        .preview_session_deletion(sessions[1].clone())
        .unwrap();
    assert_eq!(preview.worktree, None, "{preview:?}");

    // Still registered, but its folder replaced by a link: never removed.
    fs::remove_dir_all(&linked_away).unwrap();
    link_folder(&fixture.repo, &linked_away);
    let preview = engine
        .preview_session_deletion(sessions[2].clone())
        .unwrap();
    assert_eq!(preview.worktree, None, "{preview:?}");
    engine.shutdown().await;
}

#[tokio::test]
async fn a_gone_worktree_is_previewed_even_when_the_project_folder_is_gone_too() {
    let fixture = Fixture::new();
    let linked = fixture.root.join("ledger-sub");
    git(
        &fixture.repo,
        &[
            "worktree",
            "add",
            "--quiet",
            "-b",
            "sub",
            linked.to_str().unwrap(),
        ],
    );
    let engine = fixture.engine();
    open_project(&engine, &fixture.repo.join("apps"));
    ready(&engine).await;
    let choice = WorkspaceChoice::ExistingWorktree {
        path: linked.to_string_lossy().into(),
    };
    assert!(choose(&engine, "choose", choice).accepted);
    let session_id = accepted(&first(&engine, "first", "In sub"));
    wait(|| fixture.input_cwd("In sub").is_some()).await;
    complete_before_external_removal(&fixture, &engine, &session_id, "In sub").await;
    // The Project's folder and the worktree's are both gone; Git still
    // registers the worktree, so removal can prune it.
    fs::remove_dir_all(fixture.repo.join("apps")).unwrap();
    fs::remove_dir_all(&linked).unwrap();
    let gone = engine
        .preview_session_deletion(session_id)
        .unwrap()
        .worktree
        .expect("a registered worktree whose folder is gone is offered");
    assert!(gone.missing);
    assert_eq!(gone.branch.as_deref(), Some("sub"));
    engine.shutdown().await;
}

#[tokio::test]
async fn a_shared_worktree_offers_no_removal_and_is_kept() {
    let fixture = Fixture::new();
    let linked = fixture.root.join("ledger-shared");
    git(
        &fixture.repo,
        &[
            "worktree",
            "add",
            "--quiet",
            "-b",
            "shared",
            linked.to_str().unwrap(),
        ],
    );
    let engine = fixture.engine();
    let mut events = engine.subscribe().events;
    open_project(&engine, &fixture.repo);
    ready(&engine).await;
    let choice = WorkspaceChoice::ExistingWorktree {
        path: linked.to_string_lossy().into(),
    };
    assert!(choose(&engine, "choose", choice.clone()).accepted);
    let one = accepted(&first(&engine, "one", "Shared one"));
    let two = accepted(&first(&engine, "two", "Shared two"));
    wait(|| fixture.input_cwd("Shared one").is_some() && fixture.input_cwd("Shared two").is_some())
        .await;
    complete(&fixture, &engine, &one, "Shared one").await;
    complete(&fixture, &engine, &two, "Shared two").await;
    let preview = engine.preview_session_deletion(one.clone()).unwrap();
    let shared = preview.worktree.unwrap().shared_with;
    assert_eq!(shared, vec![summary_of(&engine, &two).title]);
    assert!(
        engine
            .dispatch_delete("delete one".into(), one.clone(), true)
            .await
            .accepted
    );
    let outcome = timeout(Duration::from_secs(10), async {
        loop {
            if let Ok(event) = events.recv().await
                && let EngineUpdate::WorktreeRemoval { outcome } = event.update
            {
                return outcome;
            }
        }
    })
    .await
    .unwrap();
    assert!(!outcome.removed);
    assert!(linked.join("apps/file.txt").exists());
    engine.shutdown().await;
}

#[tokio::test]
async fn a_base_that_vanished_before_send_keeps_the_draft() {
    let fixture = Fixture::new();
    git(&fixture.repo, &["branch", "feature"]);
    let engine = fixture.engine();
    open_project(&engine, &fixture.repo);
    ready(&engine).await;
    assert!(
        choose(
            &engine,
            "choose",
            WorkspaceChoice::NewWorktree {
                base: "feature".into()
            }
        )
        .accepted
    );
    git(&fixture.repo, &["branch", "-D", "feature"]);
    let refused = first(&engine, "first", "No base");
    assert!(!refused.accepted);
    assert_eq!(
        refused.error.as_deref(),
        Some("Branch feature no longer exists. Pick another base.")
    );
    assert!(
        engine
            .subscribe()
            .snapshot
            .draft
            .unwrap()
            .workspace_choice
            .is_some()
    );
    assert_eq!(fixture.registered().len(), 1);
    engine.shutdown().await;
}
