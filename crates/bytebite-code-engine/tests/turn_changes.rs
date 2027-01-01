use async_trait::async_trait;
use bytebite_code_contracts::{
    BackgroundTaskKind, BranchSwitchOutcome, BranchTarget, Command, EngineUpdate, HistoryWindow,
    ModelInfo, ProviderAvailability, SwitchBranchRequest, TurnChanges, TurnChangesKind,
    TurnChangesUnavailableReason, TurnStatus,
};
use bytebite_code_engine::Engine;
use bytebite_code_provider::{
    Provider, ProviderControl, ProviderDescriptor, ProviderRuntime, RuntimeLaunch, RuntimeRegistry,
    TurnEnd, TurnRequest,
    background_task::{BackgroundEvent, DescribedTask},
    execution::{RuntimeActivity, RuntimeReuseKey},
    protocol::{Outcome, ProviderEvent},
};
use std::{
    path::{Path, PathBuf},
    process::Command as Git,
    sync::Arc,
    time::{Duration, Instant},
};
use tempfile::TempDir;
use tokio::sync::{mpsc, oneshot};

#[cfg(windows)]
#[path = "../../bytebite-code-checkpoint/tests/junction/mod.rs"]
mod junction;

static CHECKPOINT_TESTS: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

/// A link at `link` to the folder `target`: a symbolic link on Unix, a
/// junction on Windows.
fn link_folder(target: &Path, link: &Path) {
    #[cfg(unix)]
    std::os::unix::fs::symlink(target, link).unwrap();
    #[cfg(windows)]
    junction::create(target, link);
}

/// Remove a link [`link_folder`] made, before the folders around it.
fn unlink_folder(link: &Path) {
    #[cfg(unix)]
    std::fs::remove_file(link).unwrap();
    #[cfg(windows)]
    std::fs::remove_dir(link).unwrap();
}

struct Started {
    prompt: String,
    finish: oneshot::Sender<()>,
    events: mpsc::UnboundedSender<ProviderEvent>,
    wake: mpsc::UnboundedSender<RuntimeActivity>,
}
struct Peer(mpsc::UnboundedSender<Started>);
struct Runtime {
    starts: mpsc::UnboundedSender<Started>,
    wake: mpsc::UnboundedSender<RuntimeActivity>,
    activity: mpsc::UnboundedReceiver<RuntimeActivity>,
}

#[async_trait]
impl Provider for Peer {
    fn for_turn(&self) -> Arc<dyn Provider> {
        Arc::new(Self(self.0.clone()))
    }

    fn descriptor(&self) -> ProviderDescriptor {
        ProviderDescriptor {
            name: "Checkpoint peer".into(),
            requires_setup: false,
            runtime_mode: "test".into(),
            capabilities: bytebite_code_contracts::ProviderCapabilities {
                continuation: true,
                ..Default::default()
            },
        }
    }

    fn runtime_reuse_key(&self, launch: &RuntimeLaunch) -> Option<RuntimeReuseKey> {
        Some(RuntimeReuseKey {
            workspace: Some(launch.workspace.clone()),
            ..Default::default()
        })
    }

    async fn inspect(
        &self,
        _: PathBuf,
        _: Option<Arc<dyn RuntimeRegistry>>,
    ) -> Result<ProviderAvailability, String> {
        Ok(ProviderAvailability {
            executable: "checkpoint-peer".into(),
            title_unavailable_reason: None,
            version: "1.0.0".into(),
            compatibility: Default::default(),
            models: vec![ModelInfo {
                id: "model".into(),
                label: "Model".into(),
                efforts: vec![],
                default_effort: String::new(),
                is_default: true,
                modes: vec![],
                source: None,
            }],
        })
    }

    async fn open_runtime(
        &self,
        _: RuntimeLaunch,
        _: &mpsc::UnboundedSender<ProviderEvent>,
    ) -> Result<Box<dyn ProviderRuntime + '_>, String> {
        let (wake, activity) = mpsc::unbounded_channel();
        Ok(Box::new(Runtime {
            starts: self.0.clone(),
            wake,
            activity,
        }))
    }
}

#[async_trait]
impl ProviderRuntime for Runtime {
    async fn send_turn(
        &mut self,
        request: TurnRequest,
        _: &mut mpsc::UnboundedReceiver<ProviderControl>,
        events: &mpsc::UnboundedSender<ProviderEvent>,
    ) -> Result<Option<TurnEnd>, String> {
        events
            .send(ProviderEvent::ConversationConfirmed {
                reference: "checkpoint-peer".into(),
            })
            .unwrap();
        events
            .send(ProviderEvent::ModelResolved {
                model: "model".into(),
            })
            .unwrap();
        self.run(request.text, events).await
    }

    async fn wait_for_activity(&mut self) -> RuntimeActivity {
        self.activity.recv().await.unwrap()
    }

    async fn continue_turn(
        &mut self,
        _: &mut mpsc::UnboundedReceiver<ProviderControl>,
        events: &mpsc::UnboundedSender<ProviderEvent>,
    ) -> Result<Option<TurnEnd>, String> {
        self.run("autonomous continuation".into(), events).await
    }

    async fn close(self: Box<Self>) -> Result<(), String> {
        Ok(())
    }
}

impl Runtime {
    async fn run(
        &self,
        prompt: String,
        events: &mpsc::UnboundedSender<ProviderEvent>,
    ) -> Result<Option<TurnEnd>, String> {
        let (finish, wait) = oneshot::channel();
        self.starts
            .send(Started {
                prompt,
                finish,
                events: events.clone(),
                wake: self.wake.clone(),
            })
            .unwrap();
        wait.await.unwrap();
        Ok(Some(Outcome::Completed.into()))
    }
}

struct Harness {
    engine: Engine,
    provider: Arc<Peer>,
    workspace: PathBuf,
    state: PathBuf,
    starts: mpsc::UnboundedReceiver<Started>,
    _root: TempDir,
}

impl Started {
    fn background(&self, event: BackgroundEvent) {
        self.events
            .send(ProviderEvent::BackgroundTask { event })
            .unwrap();
    }

    fn start_task(&self) {
        self.background(BackgroundEvent::Observed(DescribedTask {
            id: "task".into(),
            item_reference: None,
            kind: BackgroundTaskKind::Command,
            label: "Background writer".into(),
            output_while_running: false,
        }));
    }
}

impl Harness {
    fn new(git: bool) -> Self {
        let root = TempDir::new().unwrap();
        let workspace = root.path().join("workspace");
        let state = root.path().join("state");
        std::fs::create_dir(&workspace).unwrap();
        if git {
            git_run(&workspace, &["init", "-q"]);
        }
        let (send, starts) = mpsc::unbounded_channel();
        let provider = Arc::new(Peer(send));
        let engine = Engine::open(workspace.clone(), provider.clone(), state.clone());
        Self {
            engine,
            provider,
            workspace,
            state,
            starts,
            _root: root,
        }
    }

    async fn start(&mut self, prompt: &str) -> (String, Started) {
        let receipt = self.engine.dispatch(Command::StartSession {
            command_id: prompt.into(),
            text: prompt.into(),
            expected_draft_revision: None,
        });
        assert!(receipt.accepted, "{receipt:?}");
        let start = self.next_start().await;
        assert_eq!(start.prompt, prompt);
        (receipt.session_id.unwrap(), start)
    }

    async fn next_start(&mut self) -> Started {
        tokio::time::timeout(Duration::from_secs(5), self.starts.recv())
            .await
            .unwrap()
            .unwrap()
    }
}

fn git_run(directory: &Path, args: &[&str]) {
    let result = Git::new("git")
        .current_dir(directory)
        .args(args)
        .output()
        .unwrap();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
}

async fn finish(engine: &Engine, session: &str, start: Started) -> TurnChanges {
    let mut events = engine.subscribe().events;
    start.finish.send(()).unwrap();
    tokio::time::timeout(Duration::from_secs(10), async {
        let mut pending = false;
        loop {
            if let EngineUpdate::TurnChanged { session_id, turn } =
                events.recv().await.unwrap().update
                && session_id == session
                && turn.status == TurnStatus::Completed
                && let Some(changes) = turn.changes
            {
                match changes {
                    TurnChanges::Pending => pending = true,
                    TurnChanges::Measured { .. } => {
                        assert!(pending, "terminal status must publish before measurement");
                        return changes;
                    }
                    _ => return changes,
                }
            }
        }
    })
    .await
    .expect("terminal measurement event")
}

fn measured(
    count: u32,
    additions: u64,
    deletions: u64,
    kind: Option<TurnChangesKind>,
    path: Option<&str>,
) -> TurnChanges {
    TurnChanges::Measured {
        file_count: count,
        additions,
        deletions,
        kind,
        single_path: path.map(str::to_owned),
        files: Vec::new(),
    }
}

#[tokio::test]
async fn git_turns_measure_net_changes_and_survive_a_cold_history_read() {
    let _exclusive = CHECKPOINT_TESTS.lock().await;
    let mut h = Harness::new(true);
    let (added, started) = h.start("add").await;
    std::fs::write(h.workspace.join("literal [file].txt"), "old\nkeep\n").unwrap();
    let added_summary = measured(
        1,
        2,
        0,
        Some(TurnChangesKind::Added),
        Some("literal [file].txt"),
    );
    assert_eq!(finish(&h.engine, &added, started).await, added_summary);

    let (edited, started) = h.start("edit").await;
    std::fs::write(h.workspace.join("literal [file].txt"), "new\nkeep\n").unwrap();
    std::fs::write(h.workspace.join("other.txt"), "line\n").unwrap();
    assert_eq!(
        finish(&h.engine, &edited, started).await,
        measured(2, 2, 1, Some(TurnChangesKind::Edited), None)
    );

    let (deleted, started) = h.start("delete").await;
    std::fs::remove_file(h.workspace.join("other.txt")).unwrap();
    assert_eq!(
        finish(&h.engine, &deleted, started).await,
        measured(1, 0, 1, Some(TurnChangesKind::Deleted), Some("other.txt"))
    );

    let (made, started) = h.start("make a deck").await;
    std::fs::write(h.workspace.join("deck.pptx"), b"\0deck").unwrap();
    let mut made_summary = measured(0, 0, 0, None, None);
    if let TurnChanges::Measured { files, .. } = &mut made_summary {
        files.push(bytebite_code_contracts::TurnFile {
            path: "deck.pptx".into(),
            size: 5,
        });
    }
    assert_eq!(finish(&h.engine, &made, started).await, made_summary);

    let (empty, started) = h.start("empty").await;
    assert_eq!(
        finish(&h.engine, &empty, started).await,
        measured(0, 0, 0, None, None)
    );
    h.engine.shutdown().await;
    drop(h.engine);
    std::fs::remove_dir_all(&h.workspace).unwrap();
    let cold = Engine::open(h.workspace, h.provider, h.state);
    let page = cold
        .read_session_history(&added, HistoryWindow::Latest)
        .unwrap();
    assert_eq!(page.entries[0].changes, Some(added_summary));
    let page = cold
        .read_session_history(&made, HistoryWindow::Latest)
        .unwrap();
    assert_eq!(page.entries[0].changes, Some(made_summary));
}

#[tokio::test]
async fn a_non_git_turn_settles_without_a_measurement() {
    let _exclusive = CHECKPOINT_TESTS.lock().await;
    let mut h = Harness::new(false);
    let (session, started) = h.start("outside Git").await;
    assert_eq!(
        finish(&h.engine, &session, started).await,
        TurnChanges::Unavailable {
            reason: TurnChangesUnavailableReason::NonGit,
        }
    );
    h.engine.shutdown().await;
}

#[tokio::test]
async fn shared_worktree_admission_invalidates_both_turns_in_either_finish_order() {
    let _exclusive = CHECKPOINT_TESTS.lock().await;
    let mut h = Harness::new(true);
    for reverse in [false, true] {
        let (a, first) = h.start(if reverse { "later first" } else { "first" }).await;
        let (b, second) = h
            .start(if reverse { "later second" } else { "second" })
            .await;
        let order = if reverse {
            [(b, second), (a, first)]
        } else {
            [(a, first), (b, second)]
        };
        for (session, started) in order {
            assert_eq!(
                finish(&h.engine, &session, started).await,
                TurnChanges::Ambiguous
            );
        }
    }
    h.engine.shutdown().await;
}

fn ended_task(request_continuation: bool) -> ProviderEvent {
    ProviderEvent::BackgroundTask {
        event: BackgroundEvent::Ended {
            id: "task".into(),
            exit_code: Some(0),
            stopped: false,
            request_continuation,
        },
    }
}

#[tokio::test]
async fn an_older_background_writer_omits_the_measurement_and_the_queued_continuation_gets_a_baseline()
 {
    let _exclusive = CHECKPOINT_TESTS.lock().await;
    let mut h = Harness::new(true);
    let (owner, first) = h.start("start task").await;
    let task_events = first.events.clone();
    first.start_task();
    let unavailable = TurnChanges::Unavailable {
        reason: TurnChangesUnavailableReason::BackgroundWork,
    };
    assert_eq!(finish(&h.engine, &owner, first).await, unavailable);

    let (shared, second) = h.start("run while task is alive").await;
    std::fs::write(h.workspace.join("older task.txt"), "already here\n").unwrap();
    assert_eq!(finish(&h.engine, &shared, second).await, unavailable);

    task_events.send(ended_task(true)).unwrap();
    let continuation = h.next_start().await;
    assert!(continuation.prompt.contains("Background writer"));
    std::fs::write(h.workspace.join("continuation.txt"), "new\n").unwrap();
    assert_eq!(
        finish(&h.engine, &owner, continuation).await,
        measured(
            1,
            1,
            0,
            Some(TurnChangesKind::Added),
            Some("continuation.txt")
        )
    );
    let page = h
        .engine
        .read_session_history(&owner, HistoryWindow::Latest)
        .unwrap();
    assert_eq!(
        page.entries.last().unwrap().origin,
        bytebite_code_contracts::TurnOrigin::Provider
    );
    h.engine.shutdown().await;
}

#[tokio::test]
async fn autonomous_continuations_have_no_baseline_and_invalidate_a_proven_closed_overlap() {
    let _exclusive = CHECKPOINT_TESTS.lock().await;
    let mut h = Harness::new(true);
    for overlaps in [false, true] {
        let (owner, first) = h
            .start(if overlaps {
                "second task"
            } else {
                "first task"
            })
            .await;
        let task_events = first.events.clone();
        let wake = first.wake.clone();
        first.start_task();
        assert_eq!(
            finish(&h.engine, &owner, first).await,
            TurnChanges::Unavailable {
                reason: TurnChangesUnavailableReason::BackgroundWork,
            }
        );
        let mut events = h.engine.subscribe().events;
        task_events.send(ended_task(false)).unwrap();
        tokio::time::timeout(Duration::from_secs(5), async {
            loop {
                if let EngineUpdate::BackgroundTaskChanged { session_id, task } =
                    events.recv().await.unwrap().update
                    && session_id == owner
                    && !task.state.is_live()
                {
                    break;
                }
            }
        })
        .await
        .unwrap();

        let expected = if overlaps {
            TurnChanges::Ambiguous
        } else {
            TurnChanges::Unavailable {
                reason: TurnChangesUnavailableReason::MissingBaseline,
            }
        };
        let (observed_at, closed) = if overlaps {
            let (shared, started) = h.start("already measuring").await;
            let observed_at = Instant::now();
            std::fs::write(h.workspace.join("overlap.txt"), "first observation\n").unwrap();
            assert_eq!(
                finish(&h.engine, &shared, started).await,
                measured(1, 1, 0, Some(TurnChangesKind::Added), Some("overlap.txt"))
            );
            (observed_at, Some(shared))
        } else {
            (Instant::now(), None)
        };
        wake.send(RuntimeActivity::Continuation {
            task_id: "task".into(),
            observed_at,
        })
        .unwrap();
        let continued = h.next_start().await;
        assert_eq!(continued.prompt, "autonomous continuation");
        assert_eq!(finish(&h.engine, &owner, continued).await, expected);
        if let Some(closed) = closed {
            let page = h
                .engine
                .read_session_history(&closed, HistoryWindow::Latest)
                .unwrap();
            assert_eq!(page.entries[0].changes, Some(TurnChanges::Ambiguous));
        }
    }
    h.engine.shutdown().await;
}

#[tokio::test]
async fn linked_worktrees_measure_independently_while_both_turns_run() {
    let _exclusive = CHECKPOINT_TESTS.lock().await;
    let mut h = Harness::new(true);
    git_run(
        &h.workspace,
        &[
            "-c",
            "user.name=Checkpoint Test",
            "-c",
            "user.email=checkpoint@example.invalid",
            "commit",
            "--allow-empty",
            "-m",
            "baseline",
        ],
    );
    let linked = h._root.path().join("linked");
    git_run(
        &h.workspace,
        &["worktree", "add", "--detach", linked.to_str().unwrap()],
    );
    let (main_session, main) = h.start("main worktree").await;

    let select = h.engine.dispatch(Command::SelectProvider {
        command_id: "select default".into(),
        provider_instance: "default".into(),
    });
    assert!(select.accepted, "{select:?}");
    let configure = h.engine.dispatch(Command::Configure {
        command_id: "configure linked".into(),
        workspace: linked.to_string_lossy().into_owned(),
        project_id: None,
        model: None,
        effort: None,
        modes: vec![],
        provider_instance: None,
    });
    assert!(configure.accepted, "{configure:?}");
    let (linked_session, linked_turn) = h.start("linked worktree").await;

    std::fs::write(h.workspace.join("main.txt"), "one\n").unwrap();
    std::fs::write(linked.join("linked.txt"), "one\ntwo\n").unwrap();
    assert_eq!(
        finish(&h.engine, &main_session, main).await,
        measured(1, 1, 0, Some(TurnChangesKind::Added), Some("main.txt"))
    );
    assert_eq!(
        finish(&h.engine, &linked_session, linked_turn).await,
        measured(1, 2, 0, Some(TurnChangesKind::Added), Some("linked.txt"))
    );
    h.engine.shutdown().await;
}

#[tokio::test]
async fn a_task_linked_to_the_turn_can_finish_before_the_terminal_boundary() {
    let _exclusive = CHECKPOINT_TESTS.lock().await;
    let mut h = Harness::new(true);
    let (session, started) = h.start("task finishes inside turn").await;
    started
        .events
        .send(ProviderEvent::ItemUpdated {
            reference: "task-tool".into(),
            item_kind: bytebite_code_contracts::ItemKind::Tool,
            text: "Write a file in the background".into(),
            completed: true,
            work: None,
        })
        .unwrap();
    started.background(BackgroundEvent::Observed(DescribedTask {
        id: "task".into(),
        item_reference: Some("task-tool".into()),
        kind: BackgroundTaskKind::Command,
        label: "Background writer".into(),
        output_while_running: false,
    }));
    std::fs::write(h.workspace.join("task output.txt"), "line\n").unwrap();
    started.events.send(ended_task(false)).unwrap();

    assert_eq!(
        finish(&h.engine, &session, started).await,
        measured(
            1,
            1,
            0,
            Some(TurnChangesKind::Added),
            Some("task output.txt")
        )
    );
    h.engine.shutdown().await;
}

#[tokio::test]
async fn confirmed_roots_match_nested_aliases_for_overlap_and_background_writes() {
    let _exclusive = CHECKPOINT_TESTS.lock().await;
    for background in [false, true] {
        let mut h = Harness::new(true);
        let nested = h.workspace.join("nested");
        std::fs::create_dir(&nested).unwrap();
        let alias = h._root.path().join("alias");
        link_folder(&nested, &alias);

        let (owner, first) = h.start("original worktree").await;
        let background_work = TurnChanges::Unavailable {
            reason: TurnChangesUnavailableReason::BackgroundWork,
        };
        let first = if background {
            first.start_task();
            assert_eq!(finish(&h.engine, &owner, first).await, background_work);
            None
        } else {
            Some(first)
        };
        assert!(
            h.engine
                .dispatch(Command::SelectProvider {
                    command_id: "select default".into(),
                    provider_instance: "default".into(),
                })
                .accepted
        );
        assert!(
            h.engine
                .dispatch(Command::Configure {
                    command_id: "configure alias".into(),
                    workspace: alias.to_string_lossy().into_owned(),
                    project_id: None,
                    model: None,
                    effort: None,
                    modes: vec![],
                    provider_instance: None,
                })
                .accepted
        );

        let (other, second) = h.start("nested workspace via alias").await;
        assert_eq!(
            PathBuf::from(
                h.engine
                    .read_session_control(&other)
                    .unwrap()
                    .summary
                    .workspace
            ),
            bytebite_code_contracts::path_spelling::canonical(&nested).unwrap()
        );
        assert_eq!(
            finish(&h.engine, &other, second).await,
            if background {
                background_work
            } else {
                TurnChanges::Ambiguous
            }
        );
        if let Some(first) = first {
            assert_eq!(
                finish(&h.engine, &owner, first).await,
                TurnChanges::Ambiguous
            );
        }
        h.engine.shutdown().await;
        unlink_folder(&alias);
    }
}

/// Unix only: discovery is made to fail by taking a folder's mode bits.
#[cfg(unix)]
#[tokio::test]
async fn a_nested_turn_without_a_known_git_root_overlaps_a_turn_at_the_repository_root() {
    use std::os::unix::fs::PermissionsExt;

    let _exclusive = CHECKPOINT_TESTS.lock().await;
    let mut h = Harness::new(true);
    let nested = h.workspace.join("nested");
    std::fs::create_dir(&nested).unwrap();
    // Keep the root capture readable while the nested folder is locked.
    std::fs::write(h.workspace.join(".git/info/exclude"), "nested/\n").unwrap();
    let (owner, root_turn) = h.start("repository root").await;

    assert!(
        h.engine
            .dispatch(Command::SelectProvider {
                command_id: "select default".into(),
                provider_instance: "default".into(),
            })
            .accepted
    );
    assert!(
        h.engine
            .dispatch(Command::Configure {
                command_id: "configure nested".into(),
                workspace: nested.to_string_lossy().into_owned(),
                project_id: None,
                model: None,
                effort: None,
                modes: vec![],
                provider_instance: None,
            })
            .accepted
    );
    // Git-root discovery for the nested Turn fails, so its window has no root.
    std::fs::set_permissions(&nested, std::fs::Permissions::from_mode(0o000)).unwrap();
    let (other, nested_turn) = h.start("nested workspace").await;
    std::fs::set_permissions(&nested, std::fs::Permissions::from_mode(0o755)).unwrap();

    std::fs::write(h.workspace.join("written by nested turn.txt"), "line\n").unwrap();
    assert_eq!(
        finish(&h.engine, &owner, root_turn).await,
        TurnChanges::Ambiguous
    );
    assert_eq!(
        finish(&h.engine, &other, nested_turn).await,
        TurnChanges::Ambiguous
    );
    h.engine.shutdown().await;
}

#[tokio::test]
async fn a_branch_switch_under_an_open_window_is_not_measured_as_the_turns_edits() {
    let _exclusive = CHECKPOINT_TESTS.lock().await;
    let mut h = Harness::new(true);
    let workspace = h.workspace.clone();
    let commit = |message: &str| {
        git_run(
            &workspace,
            &[
                "-c",
                "user.name=Checkpoint Test",
                "-c",
                "user.email=checkpoint@example.invalid",
                "commit",
                "-qm",
                message,
            ],
        )
    };
    std::fs::write(workspace.join("base.txt"), "base\n").unwrap();
    git_run(&workspace, &["add", "-A"]);
    commit("base");
    git_run(&workspace, &["branch", "-M", "main"]);
    git_run(&workspace, &["checkout", "-q", "-b", "feature"]);
    std::fs::write(workspace.join("feature.txt"), "feature\n").unwrap();
    git_run(&workspace, &["add", "-A"]);
    commit("feature");

    let (idle, started) = h.start("idle").await;
    assert_eq!(
        finish(&h.engine, &idle, started).await,
        measured(0, 0, 0, None, None)
    );
    // A Turn that edits nothing works on `feature` while another Session
    // switches the same checkout back to its ancestor `main`.
    let (working, started) = h.start("edits nothing").await;
    let outcome = h.engine.switch_branch(SwitchBranchRequest {
        target: BranchTarget::Session { session_id: idle },
        branch: "main".into(),
        create: false,
        confirmed: true,
        expected_draft_revision: None,
    });
    assert!(
        matches!(outcome, Ok(BranchSwitchOutcome::Switched { .. })),
        "{outcome:?}"
    );
    assert!(!workspace.join("feature.txt").exists());
    assert_eq!(
        finish(&h.engine, &working, started).await,
        TurnChanges::Unavailable {
            reason: TurnChangesUnavailableReason::BranchSwitch,
        }
    );
    h.engine.shutdown().await;
}

fn commit_all(workspace: &Path, message: &str) {
    git_run(workspace, &["add", "-A"]);
    git_run(
        workspace,
        &[
            "-c",
            "user.name=Checkpoint Test",
            "-c",
            "user.email=checkpoint@example.invalid",
            "commit",
            "-qm",
            message,
        ],
    );
}

fn session_switch(session_id: &str, branch: &str, create: bool) -> SwitchBranchRequest {
    SwitchBranchRequest {
        target: BranchTarget::Session {
            session_id: session_id.into(),
        },
        branch: branch.into(),
        create,
        confirmed: true,
        expected_draft_revision: None,
    }
}

#[tokio::test]
async fn a_switch_that_changes_nothing_keeps_the_open_window_measured() {
    let _exclusive = CHECKPOINT_TESTS.lock().await;
    let mut h = Harness::new(true);
    let workspace = h.workspace.clone();
    std::fs::write(workspace.join("base.txt"), "base\n").unwrap();
    commit_all(&workspace, "base");
    git_run(&workspace, &["branch", "-M", "main"]);

    let (idle, started) = h.start("idle").await;
    assert_eq!(
        finish(&h.engine, &idle, started).await,
        measured(0, 0, 0, None, None)
    );
    let (working, started) = h.start("edits nothing").await;
    // Picking the current branch, or one Git would refuse, runs no checkout.
    for (branch, create) in [
        ("main", false),
        ("-option", false),
        ("bad..name", false),
        ("missing", false),
        ("main", true),
    ] {
        let outcome = h
            .engine
            .switch_branch(session_switch(&idle, branch, create));
        if branch == "main" && !create {
            assert!(
                matches!(outcome, Ok(BranchSwitchOutcome::Switched { .. })),
                "{outcome:?}"
            );
        } else {
            assert!(
                matches!(outcome, Ok(BranchSwitchOutcome::Refused { .. })),
                "{branch}: {outcome:?}"
            );
        }
    }
    assert_eq!(
        finish(&h.engine, &working, started).await,
        measured(0, 0, 0, None, None)
    );
    h.engine.shutdown().await;
}

/// Puts a `git` that logs its arguments ahead of the real one on `PATH`,
/// and restores `PATH` when dropped. Safe only while no other test runs:
/// every test in this file holds `CHECKPOINT_TESTS`. A `/bin/sh` wrapper with
/// mode bits and a `:`-joined `PATH`; Windows needs a native wrapper.
#[cfg(unix)]
struct LoggedGit {
    path: Option<std::ffi::OsString>,
    log: PathBuf,
}

#[cfg(unix)]
impl LoggedGit {
    fn install(directory: &Path) -> Self {
        let real = Git::new("sh")
            .args(["-c", "command -v git"])
            .output()
            .unwrap();
        let real = String::from_utf8(real.stdout).unwrap().trim().to_owned();
        let bin = directory.join("logged-bin");
        std::fs::create_dir(&bin).unwrap();
        let log = directory.join("git.log");
        let script = bin.join("git");
        std::fs::write(
            &script,
            format!(
                "#!/bin/sh\necho \"$*\" >> '{}'\nexec '{real}' \"$@\"\n",
                log.display()
            ),
        )
        .unwrap();
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).unwrap();
        let path = std::env::var_os("PATH");
        let mut joined = bin.into_os_string();
        if let Some(path) = &path {
            joined.push(":");
            joined.push(path);
        }
        // SAFETY: the tests in this binary are serialized by CHECKPOINT_TESTS,
        // so no other thread reads the environment while it changes.
        unsafe { std::env::set_var("PATH", joined) };
        Self { path, log }
    }

    fn calls(&self, needle: &str) -> Vec<String> {
        std::fs::read_to_string(&self.log)
            .unwrap_or_default()
            .lines()
            .filter(|line| line.contains(needle))
            .map(str::to_owned)
            .collect()
    }
}

#[cfg(unix)]
impl Drop for LoggedGit {
    fn drop(&mut self) {
        // SAFETY: as in `install`.
        unsafe {
            match &self.path {
                Some(path) => std::env::set_var("PATH", path),
                None => std::env::remove_var("PATH"),
            }
        }
    }
}

// The Git recorder uses a Unix shell wrapper.
#[cfg(unix)]
#[tokio::test]
async fn a_turn_whose_measurement_is_already_lost_waits_for_no_git() {
    let _exclusive = CHECKPOINT_TESTS.lock().await;
    let mut h = Harness::new(true);
    let (owner, first) = h.start("start task").await;
    first.start_task();
    finish(&h.engine, &owner, first).await;

    let git = LoggedGit::install(h._root.path());
    let (shared, second) = h.start("run while task is alive").await;
    let calls = git.calls("rev-parse");
    drop(git);
    assert_eq!(calls, Vec::<String>::new());
    assert_eq!(
        finish(&h.engine, &shared, second).await,
        TurnChanges::Unavailable {
            reason: TurnChangesUnavailableReason::BackgroundWork,
        }
    );
    h.engine.shutdown().await;
}

// The Git recorder uses a Unix shell wrapper.
#[cfg(unix)]
#[tokio::test]
async fn idle_sessions_in_the_worktree_cost_a_switch_no_git_process_each() {
    let _exclusive = CHECKPOINT_TESTS.lock().await;
    let mut h = Harness::new(true);
    let workspace = bytebite_code_contracts::path_spelling::canonical(&h.workspace).unwrap();
    std::fs::write(workspace.join("base.txt"), "base\n").unwrap();
    commit_all(&workspace, "base");
    git_run(&workspace, &["branch", "feature"]);
    let select = h.engine.dispatch(Command::SelectProvider {
        command_id: "select default".into(),
        provider_instance: "default".into(),
    });
    assert!(select.accepted, "{select:?}");
    let mut sessions = Vec::new();
    for folder in ["a", "b", "c", "d"] {
        let folder = workspace.join(folder);
        std::fs::create_dir(&folder).unwrap();
        let configure = h.engine.dispatch(Command::Configure {
            command_id: format!("configure {}", folder.display()),
            workspace: folder.to_string_lossy().into_owned(),
            project_id: None,
            model: None,
            effort: None,
            modes: vec![],
            provider_instance: None,
        });
        assert!(configure.accepted, "{configure:?}");
        let (session, started) = h.start(&format!("idle in {}", folder.display())).await;
        finish(&h.engine, &session, started).await;
        sessions.push(session);
    }

    let git = LoggedGit::install(h._root.path());
    let outcome = h
        .engine
        .switch_branch(session_switch(&sessions[0], "feature", false));
    let probes = git.calls("rev-parse --show-toplevel");
    drop(git);
    assert!(
        matches!(outcome, Ok(BranchSwitchOutcome::Switched { .. })),
        "{outcome:?}"
    );
    // One worktree lookup for the switching Session; none for the idle ones.
    assert_eq!(probes.len(), 1, "{probes:#?}");
    h.engine.shutdown().await;
}
