use bytebite_code_codex::CodexProvider;
use bytebite_code_contracts::{Command, ModelMode, ModelSelection, TurnStatus};
use bytebite_code_engine::{Engine, ErrorLog, ProviderRegistry};
use bytebite_code_provider_test_support::liveness::{
    Bystander, kill_process, process_alive as alive, process_birth, process_state,
};
use bytebite_code_provider_test_support::staged_provider::{
    LaunchField, Rule, StagedProvider, provider_path, scripted_peer, staged_executable,
};
use std::{
    path::{Path, PathBuf},
    process::Command as ProcessCommand,
    sync::Arc,
};
use tempfile::TempDir;
use tokio::time::{Duration, sleep, timeout};

fn fixture(root: &Path) -> (Engine, PathBuf, PathBuf) {
    fixture_for(root, "ordinary")
}

fn fixture_for(root: &Path, scenario: &str) -> (Engine, PathBuf, PathBuf) {
    fixture_with_log(root, scenario, None)
}

fn fixture_with_log(
    root: &Path,
    scenario: &str,
    log: Option<ErrorLog>,
) -> (Engine, PathBuf, PathBuf) {
    let control = root.join("control");
    let workspace = root.join("workspace");
    std::fs::create_dir_all(&control).unwrap();
    std::fs::create_dir_all(&workspace).unwrap();
    let peer = scripted_peer("bytebite-code-scripted-codex");
    let version = || Rule::launch(&["--version"]);
    let executable = StagedProvider::new(peer)
        .variable("BYTEBITE_CODE_CODEX_SCENARIO", scenario)
        .variable("BYTEBITE_CODE_CODEX_CONTROL_DIR", &control)
        .rule(version().record(control.join("cwds"), '\t', [LaunchField::WorkingFolder]))
        .rule(
            version()
                .if_file("host-sentinel")
                .touch(control.join("saw-host-sentinel")),
        )
        .rule(
            version()
                .if_file(control.join("hang"))
                .write_pid(control.join("parent.pid"))
                .hold_detached_child(control.join("child.pid"), 60)
                .exit(0),
        )
        .rule(
            version()
                .if_file(control.join("noisy"))
                .stdout(&"x".repeat(70000))
                .exit(0),
        )
        .rule(
            version()
                .if_file(control.join("bad-exit"))
                .stdout("broken")
                .exit(13),
        )
        .stage(&control, "codex");
    let provider = Arc::new(CodexProvider::new(executable));
    let engine = if let Some(log) = log {
        Engine::open_with_managed_workspaces_and_errors(
            workspace.clone(),
            ProviderRegistry::new("default", provider).unwrap(),
            root.join("store"),
            Some(log),
        )
    } else {
        Engine::open(workspace.clone(), provider, root.join("store"))
    };
    (engine, control, workspace)
}

/// The fixture creates a pid file and then writes it. A file that only exists
/// may still be empty, so wait until it holds a whole number.
fn pid_written(path: &Path) -> bool {
    std::fs::read_to_string(path).is_ok_and(|text| text.trim().parse::<u32>().is_ok())
}

/// A missed deadline names the waiting line, since several waits share it.
#[track_caller]
fn wait(mut condition: impl FnMut() -> bool) -> impl std::future::Future<Output = ()> {
    let caller = std::panic::Location::caller();
    async move {
        timeout(Duration::from_secs(10), async {
            while !condition() {
                sleep(Duration::from_millis(10)).await;
            }
        })
        .await
        .unwrap_or_else(|_| panic!("admission fixture deadline at {caller}"));
    }
}

async fn ready(engine: &Engine) {
    engine.start_provider_checks();
    draft_ready(engine).await;
    // The usage-limits read that follows the check owns a runtime until it settles.
    wait(|| {
        let limits = engine.subscribe().snapshot.usage_limits;
        !limits.is_empty() && limits.iter().all(|limits| !limits.reading)
    })
    .await;
}

/// A started Session leaves a new draft that checks its provider again, and
/// sending waits for that check, as the composer does.
async fn draft_ready(engine: &Engine) {
    wait(|| {
        engine
            .snapshot()
            .draft
            .is_some_and(|setup| !setup.checking && setup.selection.is_some())
    })
    .await;
}

fn owned_count(root: &Path) -> u32 {
    let db = rusqlite::Connection::open(root.join("store/history.sqlite3")).unwrap();
    db.query_row("SELECT count(*) FROM owned_runtimes", [], |row| row.get(0))
        .unwrap()
}

struct PidGuard(u32, String);
impl PidGuard {
    fn new(pid: u32) -> Self {
        Self(pid, process_birth(pid))
    }
}
impl Drop for PidGuard {
    fn drop(&mut self) {
        if alive(self.0) && process_birth(self.0) == self.1 {
            kill_process(self.0);
        }
    }
}

fn pid(path: &Path) -> u32 {
    std::fs::read_to_string(path).unwrap().parse().unwrap()
}

#[test]
fn direct_admission_uses_workspace_instead_of_host_directory() {
    if let Some(path) = std::env::var_os("BYTEBITE_CODE_ADMISSION_CWD_FIXTURE") {
        let root = PathBuf::from(path);
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .enable_all()
            .build()
            .unwrap();
        runtime.block_on(async {
            let (engine, control, workspace) = fixture(&root);
            ready(&engine).await;
            let receipt = engine.dispatch(Command::StartSession {
                command_id: "start".into(),
                text: "hello".into(),
                expected_draft_revision: None,
            });
            assert!(receipt.accepted, "{receipt:?}");
            let cwds = std::fs::read_to_string(control.join("cwds")).unwrap();
            let expected = provider_path(&workspace);
            assert_eq!(cwds.lines().count(), 2);
            assert!(cwds.lines().all(|cwd| Path::new(cwd) == expected));
            assert!(!control.join("saw-host-sentinel").exists());
            engine.shutdown().await;
        });
        // Proves to the parent that this child ran the fixture to its end.
        std::fs::write(root.join("fixture-completed"), "yes").unwrap();
        return;
    }
    let root = TempDir::new().unwrap();
    let host = root.path().join("host");
    std::fs::create_dir(&host).unwrap();
    std::fs::write(host.join("host-sentinel"), "host").unwrap();
    let result = ProcessCommand::new(std::env::current_exe().unwrap())
        .args([
            "--exact",
            "direct_admission_uses_workspace_instead_of_host_directory",
            "--nocapture",
        ])
        .current_dir(host)
        .env("BYTEBITE_CODE_ADMISSION_CWD_FIXTURE", root.path())
        .status()
        .unwrap();
    assert!(result.success());
    assert!(
        root.path().join("fixture-completed").exists(),
        "the child process did not run the workspace fixture"
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn failed_and_oversized_versions_are_refused_before_acceptance() {
    let root = TempDir::new().unwrap();
    let (engine, control, _) = fixture(root.path());
    ready(&engine).await;
    std::fs::write(control.join("bad-exit"), "yes").unwrap();
    let refused = engine.dispatch(Command::StartSession {
        command_id: "bad-exit".into(),
        text: "not accepted".into(),
        expected_draft_revision: None,
    });
    assert!(!refused.accepted);
    assert!(refused.error.unwrap().contains("Could not determine"));
    assert!(engine.snapshot().sessions.is_empty());
    assert_eq!(owned_count(root.path()), 0);
    std::fs::remove_file(control.join("bad-exit")).unwrap();
    std::fs::write(control.join("noisy"), "yes").unwrap();
    let worker_engine = engine.clone();
    let refused = timeout(
        Duration::from_secs(5),
        tokio::task::spawn_blocking(move || {
            worker_engine.dispatch(Command::StartSession {
                command_id: "oversized".into(),
                text: "not accepted".into(),
                expected_draft_revision: None,
            })
        }),
    )
    .await
    .expect("oversized version output was not bounded")
    .unwrap();
    assert!(!refused.accepted);
    assert!(refused.error.unwrap().contains("exceeds 64 KiB"));
    assert!(engine.snapshot().sessions.is_empty());
    assert_eq!(owned_count(root.path()), 0);
    engine.shutdown().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn missing_executable_preserves_explicit_followup_as_failed_history() {
    let root = TempDir::new().unwrap();
    let (engine, control, workspace) = fixture(root.path());
    ready(&engine).await;
    std::fs::write(control.join("continue"), "yes").unwrap();
    let first = engine.dispatch(Command::StartSession {
        command_id: "first".into(),
        text: "first message".into(),
        expected_draft_revision: None,
    });
    let session_id = first.session_id.expect("first Turn accepted");
    wait(|| engine.detail(&session_id).unwrap().session.turns[0].status == TurnStatus::Completed)
        .await;
    engine.shutdown().await;
    drop(engine);

    let executable = staged_executable(&control, "codex");
    let store = root.path().join("store");
    let engine = Engine::open(
        workspace.clone(),
        Arc::new(CodexProvider::new(executable.clone())),
        store.clone(),
    );
    wait(|| engine.subscribe().snapshot.runtime_recovery_error.is_none()).await;
    assert!(
        engine
            .snapshot()
            .storage
            .as_ref()
            .is_some_and(|storage| storage.error.is_none()),
        "reopen failed: {:?}",
        engine.snapshot().storage
    );
    let before = engine.detail(&session_id).unwrap().session;
    let journal = std::fs::read(control.join("peer.jsonl")).unwrap();
    std::fs::remove_file(&executable).unwrap();
    let send = Command::SendMessage {
        command_id: "missing-followup".into(),
        session_id: session_id.clone(),
        text: "keep this message".into(),
    };
    let receipt = engine.dispatch(send.clone());
    assert!(receipt.accepted, "{receipt:?}");
    let session = engine.detail(&session_id).unwrap().session;
    assert_eq!(session.turns.len(), 2);
    let turn = &session.turns[1];
    assert_eq!(turn.status, TurnStatus::Failed);
    assert_eq!(Some(turn.id.as_str()), receipt.turn_id.as_deref());
    assert!(
        turn.error
            .as_deref()
            .unwrap()
            .contains("Codex is not available")
    );
    assert!(
        turn.error
            .as_deref()
            .unwrap()
            .contains("only in ByteBite Code history")
    );
    assert!(
        session
            .items
            .iter()
            .any(|item| item.turn_id == turn.id && item.text == "keep this message")
    );
    assert_eq!(
        session.provider_conversation_reference,
        before.provider_conversation_reference
    );
    assert_eq!(std::fs::read(control.join("peer.jsonl")).unwrap(), journal);
    assert_eq!(owned_count(root.path()), 0);
    engine.shutdown().await;
    drop(engine);

    let restored = Engine::open(workspace, Arc::new(CodexProvider::new(executable)), store);
    wait(|| {
        restored
            .subscribe()
            .snapshot
            .runtime_recovery_error
            .is_none()
    })
    .await;
    let saved = restored.detail(&session_id).unwrap().session;
    assert_eq!(saved.turns[1].status, TurnStatus::Failed);
    assert!(
        saved
            .items
            .iter()
            .any(|item| item.turn_id == turn.id && item.text == "keep this message")
    );
    let replay = restored.dispatch(send);
    assert!(replay.accepted);
    assert_eq!(replay.turn_id, receipt.turn_id);
    assert_eq!(restored.detail(&session_id).unwrap().session.turns.len(), 2);
    assert_eq!(std::fs::read(control.join("peer.jsonl")).unwrap(), journal);
    restored.shutdown().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn timed_out_followup_cleans_owned_probe_before_saving_failure() {
    let root = TempDir::new().unwrap();
    let (engine, control, workspace) = fixture(root.path());
    ready(&engine).await;
    std::fs::write(control.join("continue"), "yes").unwrap();
    let first = engine.dispatch(Command::StartSession {
        command_id: "first".into(),
        text: "first".into(),
        expected_draft_revision: None,
    });
    let session = first.session_id.expect("first Turn accepted");
    wait(|| engine.detail(&session).unwrap().session.turns[0].status == TurnStatus::Completed)
        .await;
    engine.shutdown().await;
    drop(engine);
    let journal = std::fs::read(control.join("peer.jsonl")).unwrap();
    let engine = Engine::open(
        workspace,
        Arc::new(CodexProvider::new(staged_executable(&control, "codex"))),
        root.path().join("store"),
    );
    wait(|| engine.subscribe().snapshot.runtime_recovery_error.is_none()).await;
    std::fs::write(control.join("hang"), "yes").unwrap();
    let pending = tokio::task::spawn_blocking({
        let engine = engine.clone();
        let session = session.clone();
        move || {
            engine.dispatch(Command::SendMessage {
                command_id: "timed-out-followup".into(),
                session_id: session,
                text: "keep timed-out message".into(),
            })
        }
    });
    wait(|| pid_written(&control.join("child.pid"))).await;
    let child = pid(&control.join("child.pid"));
    let parent = pid(&control.join("parent.pid"));
    let _guards = (PidGuard::new(parent), PidGuard::new(child));
    assert_eq!(owned_count(root.path()), 1);
    let receipt = timeout(Duration::from_secs(16), pending)
        .await
        .unwrap()
        .unwrap();
    assert!(receipt.accepted, "{receipt:?}");
    assert!(!alive(child));
    assert!(!alive(parent));
    assert_eq!(owned_count(root.path()), 0);
    let detail = engine.detail(&session).unwrap().session;
    assert_eq!(detail.turns.len(), 2);
    assert_eq!(detail.turns[1].status, TurnStatus::Failed);
    assert!(
        detail.turns[1]
            .error
            .as_deref()
            .unwrap()
            .contains("timed out")
    );
    assert!(detail.items.iter().any(|item| item.turn_id == detail.turns[1].id && item.text == "keep timed-out message"));
    assert_eq!(std::fs::read(control.join("peer.jsonl")).unwrap(), journal);
    engine.shutdown().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn shutdown_joins_inflight_admission_and_reaps_detached_work() {
    let root = TempDir::new().unwrap();
    let (engine, control, workspace) = fixture(root.path());
    let sentinel = Bystander::start(&scripted_peer("bytebite-code-scripted-codex"), 60);
    ready(&engine).await;
    std::fs::write(control.join("hang"), "yes").unwrap();
    let dispatch_engine = engine.clone();
    let pending = tokio::task::spawn_blocking(move || {
        dispatch_engine.dispatch(Command::StartSession {
            command_id: "pending".into(),
            text: "not accepted".into(),
            expected_draft_revision: None,
        })
    });
    wait(|| pid_written(&control.join("child.pid"))).await;
    let child = pid(&control.join("child.pid"));
    let parent = pid(&control.join("parent.pid"));
    let _guards = (PidGuard::new(parent), PidGuard::new(child));
    assert!(alive(child));
    assert_eq!(owned_count(root.path()), 1);
    assert!(engine.snapshot().sessions.is_empty());
    assert_eq!(
        std::fs::read_to_string(control.join("cwds"))
            .unwrap()
            .lines()
            .last()
            .unwrap(),
        provider_path(&workspace).to_str().unwrap()
    );
    timeout(Duration::from_secs(8), engine.shutdown())
        .await
        .expect("shutdown did not join admission cleanup");
    let receipt = pending.await.unwrap();
    assert!(!receipt.accepted);
    assert!(receipt.error.unwrap().contains("shutting down"));
    assert!(
        !alive(child),
        "detached child state: {:?}",
        process_state(child)
    );
    assert!(!alive(parent), "parent state: {:?}", process_state(parent));
    assert!(alive(sentinel.id()));
    assert_eq!(owned_count(root.path()), 0);
    assert!(engine.snapshot().sessions.is_empty());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn storage_failure_cancels_and_reaps_inflight_admission() {
    let root = TempDir::new().unwrap();
    let (engine, control, _) = fixture(root.path());
    ready(&engine).await;
    std::fs::write(control.join("hang"), "yes").unwrap();
    let dispatch_engine = engine.clone();
    let mut pending = tokio::task::spawn_blocking(move || {
        dispatch_engine.dispatch(Command::StartSession {
            command_id: "pending".into(),
            text: "not accepted".into(),
            expected_draft_revision: None,
        })
    });
    wait(|| pid_written(&control.join("child.pid"))).await;
    let child = pid(&control.join("child.pid"));
    let parent = pid(&control.join("parent.pid"));
    let _guards = (PidGuard::new(parent), PidGuard::new(child));
    let db = rusqlite::Connection::open(root.path().join("store/history.sqlite3")).unwrap();
    db.execute_batch("CREATE TRIGGER reject_receipt BEFORE INSERT ON receipts WHEN NEW.command_id='storage-failure' BEGIN SELECT RAISE(ABORT, 'injected failure'); END;").unwrap();
    drop(db);
    // A selection that saves nothing would not touch the store.
    let failed = engine.dispatch(Command::SaveSetting {
        command_id: "storage-failure".into(),
        setting: bytebite_code_contracts::Setting {
            key: "test".into(),
            value: true.into(),
        },
    });
    assert!(!failed.accepted);
    assert!(failed.error.unwrap().contains("write failed"));
    let result = timeout(Duration::from_secs(5), &mut pending).await;
    if result.is_err() {
        engine.shutdown().await;
    }
    let receipt = result
        .expect("storage failure did not cancel admission")
        .unwrap();
    assert!(!receipt.accepted);
    assert!(!alive(child));
    assert!(!alive(parent));
    assert_eq!(owned_count(root.path()), 0);
    assert!(engine.snapshot().sessions.is_empty());
    engine.shutdown().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn failed_cleanup_keeps_admission_record_for_restart_recovery() {
    let root = TempDir::new().unwrap();
    let (engine, control, workspace) = fixture(root.path());
    ready(&engine).await;
    std::fs::write(control.join("hang"), "yes").unwrap();
    let dispatch_engine = engine.clone();
    let pending = tokio::task::spawn_blocking(move || {
        dispatch_engine.dispatch(Command::StartSession {
            command_id: "pending".into(),
            text: "not accepted".into(),
            expected_draft_revision: None,
        })
    });
    wait(|| pid_written(&control.join("child.pid"))).await;
    let child = pid(&control.join("child.pid"));
    let parent = pid(&control.join("parent.pid"));
    let _guards = (PidGuard::new(parent), PidGuard::new(child));
    let db = rusqlite::Connection::open(root.path().join("store/history.sqlite3")).unwrap();
    db.execute_batch("CREATE TRIGGER reject_cleanup BEFORE DELETE ON owned_runtimes BEGIN SELECT RAISE(ABORT, 'injected cleanup failure'); END;").unwrap();
    drop(db);
    timeout(Duration::from_secs(8), engine.shutdown())
        .await
        .unwrap();
    assert!(!pending.await.unwrap().accepted);
    assert!(!alive(child));
    assert!(!alive(parent));
    assert_eq!(owned_count(root.path()), 1);
    assert!(engine.snapshot().storage.unwrap().error.is_some());
    assert!(
        engine
            .subscribe()
            .snapshot
            .runtime_recovery_error
            .unwrap()
            .contains("could not be cleaned up")
    );
    let db = rusqlite::Connection::open(root.path().join("store/history.sqlite3")).unwrap();
    db.execute_batch("DROP TRIGGER reject_cleanup").unwrap();
    drop(db);
    drop(engine);
    let restored = Engine::open(
        workspace,
        Arc::new(CodexProvider::new(staged_executable(&control, "codex"))),
        root.path().join("store"),
    );
    wait(|| {
        restored
            .subscribe()
            .snapshot
            .runtime_recovery_error
            .is_none()
    })
    .await;
    assert_eq!(owned_count(root.path()), 0);
    restored.shutdown().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn admission_timeout_reaps_detached_work_before_refusal() {
    let root = TempDir::new().unwrap();
    let (engine, control, _) = fixture(root.path());
    let sentinel = Bystander::start(&scripted_peer("bytebite-code-scripted-codex"), 60);
    ready(&engine).await;
    std::fs::write(control.join("hang"), "yes").unwrap();
    let dispatch_engine = engine.clone();
    let pending = tokio::task::spawn_blocking(move || {
        dispatch_engine.dispatch(Command::StartSession {
            command_id: "timeout".into(),
            text: "not accepted".into(),
            expected_draft_revision: None,
        })
    });
    wait(|| pid_written(&control.join("child.pid"))).await;
    let child = pid(&control.join("child.pid"));
    let parent = pid(&control.join("parent.pid"));
    let _guards = (PidGuard::new(parent), PidGuard::new(child));
    assert_eq!(owned_count(root.path()), 1);
    let receipt = timeout(Duration::from_secs(16), pending)
        .await
        .expect("admission timeout did not settle")
        .unwrap();
    assert!(!receipt.accepted);
    assert!(receipt.error.unwrap().contains("timed out"));
    assert!(!alive(child));
    assert!(!alive(parent));
    assert!(alive(sentinel.id()));
    assert_eq!(owned_count(root.path()), 0);
    assert!(engine.snapshot().sessions.is_empty());
    engine.shutdown().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn paused_queue_cancels_its_owned_admission_and_can_resume() {
    let root = TempDir::new().unwrap();
    let (engine, control, workspace) = fixture(root.path());
    ready(&engine).await;
    let first = engine.dispatch(Command::StartSession {
        command_id: "start".into(),
        text: "first".into(),
        expected_draft_revision: None,
    });
    let session = first.session_id.expect("first Turn accepted");
    wait(|| {
        engine
            .detail(&session)
            .unwrap()
            .session
            .provider_conversation_reference
            .is_some()
    })
    .await;
    assert!(
        engine
            .dispatch(Command::QueueMessage {
                stopping_turn_id: None,
                command_id: "queue".into(),
                session_id: session.clone(),
                text: "second".into(),
                model_selection: ModelSelection {
                    provider: "Codex".into(),
                    model: "scripted-model".into(),
                    effort: Some("low".into()),
                    modes: vec![],
                },
            })
            .accepted
    );
    std::fs::write(control.join("hang"), "yes").unwrap();
    std::fs::write(control.join("continue"), "yes").unwrap();
    wait(|| pid_written(&control.join("child.pid"))).await;
    let child = pid(&control.join("child.pid"));
    let parent = pid(&control.join("parent.pid"));
    let _guards = (PidGuard::new(parent), PidGuard::new(child));
    // The settled attachment and the in-flight version probe are both owned.
    assert_eq!(owned_count(root.path()), 2);
    assert!(
        engine
            .dispatch(Command::PauseQueue {
                command_id: "pause".into(),
                session_id: session.clone(),
            })
            .accepted
    );
    let paused = engine.detail(&session).unwrap().session;
    assert!(paused.queue.paused);
    assert_eq!(paused.queue.entries[0].text, "second");
    assert_eq!(paused.turns.len(), 1);
    std::fs::remove_file(control.join("hang")).unwrap();
    std::fs::write(control.join("older-version"), "yes").unwrap();
    assert!(
        engine
            .dispatch(Command::ResumeQueue {
                command_id: "resume-older-release".into(),
                session_id: session.clone(),
            })
            .accepted
    );
    wait(|| {
        let detail = engine.detail(&session).unwrap().session;
        detail.turns.len() == 2 && detail.turns[1].status == TurnStatus::Completed
    })
    .await;
    let detail = engine.detail(&session).unwrap().session;
    assert!(detail.queue.entries.is_empty());
    assert_eq!(detail.turns[1].model_selection.model, "scripted-model");
    let cwds = std::fs::read_to_string(control.join("cwds")).unwrap();
    assert!(cwds.lines().count() >= 5);
    assert!(
        cwds.lines()
            .all(|cwd| Path::new(cwd) == provider_path(&workspace))
    );
    engine.shutdown().await;
}

// On Windows nothing outlives the host: the Job Object ends the provider when
// the crashed host's handle to it closes, so there is no surviving work for
// recovery to find, which this test starts from.
#[cfg(target_os = "macos")]
#[test]
fn crashed_host_recovers_inflight_admission() {
    use std::os::unix::process::ExitStatusExt;
    if let Some(path) = std::env::var_os("BYTEBITE_CODE_ADMISSION_CRASH_FIXTURE") {
        let root = PathBuf::from(path);
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .enable_all()
            .build()
            .unwrap();
        runtime.block_on(async {
            let (engine, control, _) = fixture(&root);
            ready(&engine).await;
            std::fs::write(control.join("hang"), "yes").unwrap();
            let dispatch_engine = engine.clone();
            tokio::task::spawn_blocking(move || {
                dispatch_engine.dispatch(Command::StartSession {
                    command_id: "crash".into(),
                    text: "not accepted".into(),
                    expected_draft_revision: None,
                })
            });
            wait(|| pid_written(&control.join("child.pid"))).await;
            assert_eq!(owned_count(&root), 1);
            assert!(engine.snapshot().sessions.is_empty());
            unsafe { libc::kill(libc::getpid(), libc::SIGKILL) };
            loop {
                std::thread::park();
            }
        });
        unreachable!();
    }
    let root = TempDir::new().unwrap();
    let sentinel = Bystander::start(&scripted_peer("bytebite-code-scripted-codex"), 60);
    let result = ProcessCommand::new(std::env::current_exe().unwrap())
        .args([
            "--exact",
            "crashed_host_recovers_inflight_admission",
            "--nocapture",
        ])
        .env("BYTEBITE_CODE_ADMISSION_CRASH_FIXTURE", root.path())
        .status()
        .unwrap();
    assert_eq!(result.signal(), Some(libc::SIGKILL));
    let control = root.path().join("control");
    let child = pid(&control.join("child.pid"));
    let parent = pid(&control.join("parent.pid"));
    let _guards = (PidGuard::new(parent), PidGuard::new(child));
    assert!(alive(child), "fixture did not survive host loss");
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();
    runtime.block_on(async {
        let engine = Engine::open(
            root.path().join("workspace"),
            Arc::new(CodexProvider::new(staged_executable(&control, "codex"))),
            root.path().join("store"),
        );
        wait(|| engine.subscribe().snapshot.runtime_recovery_error.is_none()).await;
        assert!(!alive(child));
        assert!(!alive(parent));
        assert!(alive(sentinel.id()));
        assert_eq!(owned_count(root.path()), 0);
        assert!(engine.snapshot().sessions.is_empty());
        engine.shutdown().await;
    });
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn codex_sends_selected_options_and_dispatches_captured_options() {
    let root = TempDir::new().unwrap();
    let (engine, control, _) = fixture(root.path());
    std::fs::write(control.join("extended-model-catalog"), "").unwrap();
    ready(&engine).await;
    let first = engine.dispatch(Command::StartSession {
        command_id: "start".into(),
        text: "first".into(),
        expected_draft_revision: None,
    });
    assert!(first.accepted, "{first:?}");
    let session = first.session_id.unwrap();
    let selection = |model: &str, effort: &str| ModelSelection {
        provider: "Codex".into(),
        model: model.into(),
        effort: Some(effort.into()),
        modes: vec![],
    };
    let catalog_revision = || {
        engine.subscribe().snapshot.provider_checks[0]
            .catalog_revision
            .clone()
            .unwrap()
    };
    let configure = |command_id: &str, revision: String, model_selection: ModelSelection| {
        engine.dispatch(Command::ConfigureSessionModel {
            command_id: command_id.into(),
            session_id: session.clone(),
            expected_provider_instance: "default".into(),
            expected_catalog_revision: revision,
            model_selection,
        })
    };
    let queue = |command_id: &str, model_selection| {
        engine.dispatch(Command::QueueMessage {
            stopping_turn_id: None,
            command_id: command_id.into(),
            session_id: session.clone(),
            text: "queued message".into(),
            model_selection,
        })
    };
    let settled = |count: usize| {
        let control = engine.read_session_control(&session).unwrap();
        !control.runtime_present
            && control
                .latest_turn
                .is_some_and(|turn| turn.position as usize + 1 == count && !turn.status.is_active())
    };
    wait(|| {
        engine
            .detail(&session)
            .unwrap()
            .session
            .provider_conversation_reference
            .is_some()
    })
    .await;
    let initial_revision = catalog_revision();
    let check = engine.dispatch(Command::RecheckProvider {
        command_id: "refresh".into(),
        provider_instance: "default".into(),
    });
    assert!(check.accepted, "{check:?}");
    ready(&engine).await;
    let revision = catalog_revision();
    assert_ne!(initial_revision, revision);
    let stale = configure("stale", initial_revision, selection("alternate", "high"));
    assert!(!stale.accepted && stale.error.unwrap().contains("catalog changed"));
    let unsupported = configure(
        "unsupported",
        revision.clone(),
        selection("alternate", "max"),
    );
    assert!(!unsupported.accepted && unsupported.error.unwrap().contains("reasoning effort"));
    assert!(configure("next", revision.clone(), selection("alternate", "high")).accepted);
    let saved = engine.detail(&session).unwrap().session;
    assert_eq!(
        saved.turns[0].model_selection,
        selection("scripted-model", "low")
    );
    assert!(saved.turns[0].status.is_active());
    assert_eq!(
        saved.next_model_selection,
        Some(selection("alternate", "high"))
    );
    let stale_enqueue = queue("stale-queue", selection("scripted-model", "low"));
    assert!(
        !stale_enqueue.accepted
            && stale_enqueue
                .error
                .unwrap()
                .contains("next model selection changed")
    );
    assert!(queue("queue", selection("alternate", "high")).accepted);
    assert!(configure("later", revision, selection("alternate", "low")).accepted);
    std::fs::write(control.join("continue"), "").unwrap();
    wait(|| settled(2)).await;
    let direct = engine.dispatch(Command::SendMessage {
        command_id: "direct".into(),
        session_id: session.clone(),
        text: "direct message".into(),
    });
    assert!(direct.accepted, "{direct:?}");
    wait(|| settled(3)).await;
    let saved = engine.detail(&session).unwrap().session;
    let reference = saved.provider_conversation_reference.unwrap();
    for turn in saved.turns {
        assert_eq!(turn.status, TurnStatus::Completed, "{:?}", turn.error);
    }
    std::fs::write(control.join("resume-model-mismatch"), "").unwrap();
    // Force a replacement to test enforcement in the cold resume path.
    std::fs::write(control.join("newer-version"), "").unwrap();
    let refused_model = engine.dispatch(Command::SendMessage {
        command_id: "provider-refused".into(),
        session_id: session.clone(),
        text: "model not applied".into(),
    });
    assert!(refused_model.accepted, "{refused_model:?}");
    wait(|| settled(4)).await;
    let saved = engine.detail(&session).unwrap().session;
    assert_eq!(saved.turns[3].status, TurnStatus::Failed);
    assert!(
        saved.turns[3]
            .error
            .as_deref()
            .unwrap()
            .contains("selected model")
    );
    assert_eq!(
        saved.next_model_selection,
        Some(selection("alternate", "low"))
    );
    // Nothing waits in the queue, so the failure pauses nothing.
    assert!(!saved.queue.paused);
    let journal: Vec<serde_json::Value> = std::fs::read_to_string(control.join("peer.jsonl"))
        .unwrap()
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect();
    let starts: Vec<_> = journal
        .iter()
        .filter(|frame| frame["stage"] == "received" && frame["value"]["method"] == "turn/start")
        .map(|frame| {
            let params = &frame["value"]["params"];
            (
                params["model"].as_str().unwrap(),
                params["effort"].as_str().unwrap(),
            )
        })
        .collect();
    assert_eq!(
        starts,
        [
            ("scripted-model", "low"),
            ("alternate", "high"),
            ("alternate", "low")
        ]
    );
    let resumes: Vec<_> = journal
        .iter()
        .filter(|frame| frame["stage"] == "conversation-resume")
        .map(|frame| &frame["value"])
        .collect();
    assert_eq!(resumes.len(), 1);
    let resume = resumes[0];
    assert_eq!(resume["id"], reference);
    assert_eq!(resume["params"]["model"], "alternate");
    assert_eq!(resume["params"]["config"]["model_reasoning_effort"], "low");
    engine.shutdown().await;
}

/// D-106: Fast reaches Codex with the Turn that chose it, a queued message keeps
/// what it was sent with, and off names the standard tier: Codex's own default
/// for some models is Fast.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn codex_runs_each_turn_at_the_speed_it_was_sent_with() {
    let root = TempDir::new().unwrap();
    let (engine, control, _) = fixture(root.path());
    std::fs::write(control.join("fast-tier"), "").unwrap();
    ready(&engine).await;
    let draft = || engine.subscribe().snapshot.draft.unwrap();
    let chosen = engine.dispatch(Command::Configure {
        command_id: "fast".into(),
        workspace: draft().workspace,
        project_id: draft().project_id,
        model: Some("scripted-model".into()),
        effort: None,
        modes: vec![ModelMode::Fast],
        provider_instance: None,
    });
    assert!(chosen.accepted, "{chosen:?}");
    // A refused start gives nothing away: the next check still finds the mode.
    std::fs::write(control.join("bad-exit"), "").unwrap();
    let refused = engine.dispatch(Command::StartSession {
        command_id: "refused".into(),
        text: "first".into(),
        expected_draft_revision: None,
    });
    assert!(!refused.accepted);
    std::fs::remove_file(control.join("bad-exit")).unwrap();
    ready(&engine).await;
    assert_eq!(draft().selection.unwrap().modes, [ModelMode::Fast]);
    let first = engine.dispatch(Command::StartSession {
        command_id: "start".into(),
        text: "first".into(),
        expected_draft_revision: None,
    });
    assert!(first.accepted, "{first:?}");
    let session = first.session_id.unwrap();
    assert!(draft().selection.unwrap().modes.is_empty());
    let selection = |modes: &[ModelMode]| ModelSelection {
        provider: "Codex".into(),
        model: "scripted-model".into(),
        effort: Some("low".into()),
        modes: modes.to_vec(),
    };
    let queued = engine.dispatch(Command::QueueMessage {
        stopping_turn_id: None,
        command_id: "queue".into(),
        session_id: session.clone(),
        text: "queued at Fast".into(),
        model_selection: selection(&[ModelMode::Fast]),
    });
    assert!(queued.accepted, "{queued:?}");
    let configure = |command: &str, modes: &[ModelMode]| {
        let revision = engine.subscribe().snapshot.provider_checks[0]
            .catalog_revision
            .clone()
            .unwrap();
        engine.dispatch(Command::ConfigureSessionModel {
            command_id: command.into(),
            session_id: session.clone(),
            expected_provider_instance: "default".into(),
            expected_catalog_revision: revision,
            model_selection: selection(modes),
        })
    };
    assert!(!configure("not-offered", &[ModelMode::Ultracode]).accepted);
    assert!(configure("off", &[]).accepted);
    let settled = |count: u32| {
        let control = engine.read_session_control(&session).unwrap();
        control
            .latest_turn
            .is_some_and(|turn| turn.position + 1 == count && !turn.status.is_active())
    };
    std::fs::write(control.join("continue"), "").unwrap();
    wait(|| settled(2)).await;
    let direct = engine.dispatch(Command::SendMessage {
        command_id: "direct".into(),
        session_id: session.clone(),
        text: "standard".into(),
    });
    assert!(direct.accepted, "{direct:?}");
    wait(|| settled(3)).await;
    let tiers = |method: &str| -> Vec<serde_json::Value> {
        peer_requests(&control, method)
            .iter()
            .map(|request| request["params"]["serviceTier"].clone())
            .collect()
    };
    assert_eq!(tiers("thread/start"), ["priority"]);
    assert_eq!(tiers("turn/start"), ["priority", "priority", "default"]);
    // The saved Turns tell which speed they ran at.
    let turns = engine.detail(&session).unwrap().session.turns;
    let saved: Vec<_> = turns
        .iter()
        .map(|t| t.model_selection.modes.len())
        .collect();
    assert_eq!(saved, [1, 1, 0]);
    for turn in turns {
        assert_eq!(turn.status, TurnStatus::Completed, "{:?}", turn.error);
    }
    engine.shutdown().await;
}

fn steer_summary(engine: &Engine, session: &str) -> bytebite_code_contracts::SessionSummary {
    engine.read_session_control(session).unwrap().summary
}

fn direct_steer(session: &str, turn: &str, instance: &str, command: &str) -> Command {
    Command::SteerTurn {
        skills: None,
        command_id: command.into(),
        session_id: session.into(),
        expected_turn_id: turn.into(),
        expected_provider_instance: instance.into(),
        text: "Keep the scope small.".into(),
    }
}

fn promote(session: &str, turn: &str, message: &str, command: &str) -> Command {
    Command::SteerQueuedMessage {
        command_id: command.into(),
        session_id: session.into(),
        expected_turn_id: turn.into(),
        expected_provider_instance: "default".into(),
        message_id: message.into(),
    }
}

fn queue_for_steer(engine: &Engine, session: &str, label: &str) -> String {
    let queued = engine.dispatch(Command::QueueMessage {
        stopping_turn_id: None,
        command_id: format!("queue-{label}"),
        session_id: session.into(),
        text: label.into(),
        model_selection: ModelSelection {
            provider: "Codex".into(),
            model: "scripted-model".into(),
            effort: Some("low".into()),
            modes: vec![],
        },
    });
    assert!(queued.accepted, "{queued:?}");
    steer_summary(engine, session)
        .queue
        .entries
        .last()
        .unwrap()
        .id
        .clone()
}

fn peer_requests(control: &Path, method: &str) -> Vec<serde_json::Value> {
    std::fs::read_to_string(control.join("peer.jsonl"))
        .unwrap_or_default()
        .lines()
        .filter_map(|line| serde_json::from_str::<serde_json::Value>(line).ok())
        .filter(|entry| entry["stage"] == "received" && entry["value"]["method"] == method)
        .map(|entry| entry["value"].clone())
        .collect()
}

async fn start_steerable(engine: &Engine) -> (String, String) {
    ready(engine).await;
    let started = engine.dispatch(Command::StartSession {
        command_id: "start".into(),
        text: "Start working".into(),
        expected_draft_revision: None,
    });
    assert!(started.accepted, "{started:?}");
    let (session, turn) = (started.session_id.unwrap(), started.turn_id.unwrap());
    wait(|| steer_summary(engine, &session).steerable_turn_id.as_deref() == Some(turn.as_str()))
        .await;
    (session, turn)
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn queued_compaction_never_steers_an_ordinary_turn() {
    let root = TempDir::new().unwrap();
    let (engine, control, _) = fixture(root.path());
    let (session, turn) = start_steerable(&engine).await;
    let entry = queue_for_steer(&engine, &session, "/compact");
    let result = engine.dispatch(promote(&session, &turn, &entry, "compact-now"));
    assert!(!result.accepted, "{result:?}");
    let summary = steer_summary(&engine, &session);
    assert_eq!(summary.queue.entries[0].id, entry);
    assert!(summary.latest_steer.is_none());
    assert!(peer_requests(&control, "turn/steer").is_empty());
    std::fs::write(control.join("continue"), "").unwrap();
    wait(|| {
        let detail = engine.detail(&session).unwrap().session;
        detail.turns.len() == 2
            && detail.turns[1].compaction.is_some()
            && detail.turns[1].status == TurnStatus::Completed
    })
    .await;
    assert_eq!(peer_requests(&control, "thread/compact/start").len(), 1);
    assert!(steer_summary(&engine, &session).queue.entries.is_empty());
    engine.shutdown().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn codex_steers_once_and_promotes_only_the_acknowledged_queue_entry() {
    use bytebite_code_contracts::SteerStatus;
    let root = TempDir::new().unwrap();
    let (engine, control, _) = fixture(root.path());
    std::fs::write(control.join("newer-version"), "").unwrap();
    let (session, turn) = start_steerable(&engine).await;
    let first = queue_for_steer(&engine, &session, "First queued text");
    let guidance = queue_for_steer(&engine, &session, "Promoted guidance");
    let last = queue_for_steer(&engine, &session, "Last queued text");
    let pending = |status| {
        steer_summary(&engine, &session)
            .latest_steer
            .is_some_and(|s| s.status == status)
    };

    for command in [
        direct_steer(&session, "stale", "default", "wrong-turn"),
        direct_steer(&session, &turn, "different", "wrong-instance"),
    ] {
        assert!(!engine.dispatch(command).accepted);
    }
    assert!(peer_requests(&control, "turn/steer").is_empty());
    let direct = direct_steer(&session, &turn, "default", "direct");
    let admitted = engine.dispatch(direct.clone());
    assert!(admitted.accepted, "{admitted:?}");
    assert_eq!(engine.dispatch(direct), admitted);
    wait(|| pending(SteerStatus::Applied)).await;

    std::fs::write(control.join("steer-refuse"), "").unwrap();
    assert!(
        engine
            .dispatch(promote(&session, &turn, &guidance, "refused"))
            .accepted
    );
    wait(|| pending(SteerStatus::Rejected)).await;
    let ids = || {
        steer_summary(&engine, &session)
            .queue
            .entries
            .into_iter()
            .map(|entry| entry.id)
            .collect::<Vec<_>>()
    };
    assert_eq!(ids(), [first.clone(), guidance.clone(), last.clone()]);
    std::fs::remove_file(control.join("steer-refuse")).unwrap();
    let promotion = promote(&session, &turn, &guidance, "promoted");
    let admitted = engine.dispatch(promotion.clone());
    assert!(admitted.accepted, "{admitted:?}");
    wait(|| pending(SteerStatus::Applied)).await;
    assert_eq!(engine.dispatch(promotion), admitted);
    assert_eq!(ids(), [first, last]);

    let turn_starts = peer_requests(&control, "turn/start");
    let wire = peer_requests(&control, "turn/steer");
    assert_eq!(turn_starts.len(), 1);
    assert_eq!(wire.len(), 3);
    for (frame, expected) in wire.iter().zip([
        "Keep the scope small.",
        "Promoted guidance",
        "Promoted guidance",
    ]) {
        let params = &frame["params"];
        assert_eq!(params["threadId"], turn_starts[0]["params"]["threadId"]);
        assert_eq!(params["expectedTurnId"], "native-turn");
        assert_eq!(params["input"][0]["text"], expected);
    }
    std::fs::write(control.join("continue"), "").unwrap();
    wait(|| {
        let detail = engine.detail(&session).unwrap().session;
        detail.turns.len() == 3
            && detail
                .turns
                .iter()
                .all(|turn| turn.status == TurnStatus::Completed)
    })
    .await;
    let turn_starts = peer_requests(&control, "turn/start");
    let inputs = turn_starts
        .iter()
        .map(|frame| frame["params"]["input"][0]["text"].as_str().unwrap())
        .collect::<Vec<_>>();
    assert_eq!(
        inputs,
        ["Start working", "First queued text", "Last queued text"]
    );
    engine.shutdown().await;
}

/// GEN-75: guidance with a Skill steers as a first message carries it, the
/// Skill as Codex's own `skill` item before the text, typed or queued.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn codex_steers_with_the_skills_of_typed_and_queued_guidance() {
    use bytebite_code_contracts::{
        AttachedMessageTarget, CommandCatalogState, ProviderCommandSource, SkillSelection,
        SteerStatus,
    };
    let root = TempDir::new().unwrap();
    let (engine, control, _) = fixture(root.path());
    let (session, turn) = start_steerable(&engine).await;
    let workspace = steer_summary(&engine, &session).workspace;
    let path = format!("{workspace}/.agents/skills/fixture-review/SKILL.md");
    let skill = SkillSelection {
        provider_instance: "default".into(),
        workspace: workspace.clone(),
        name: "fixture-review".into(),
        path: Some(path.clone()),
        source: ProviderCommandSource::Project,
        user_invocation_only: false,
    };
    let applied = || {
        steer_summary(&engine, &session)
            .latest_steer
            .is_some_and(|s| s.status == SteerStatus::Applied)
    };

    // A queued Skill steered before any catalog was read (after a restart)
    // starts the read and waits for its list.
    let queued = engine.dispatch(Command::SubmitAttachedMessage {
        command_id: "queued".into(),
        target: AttachedMessageTarget::Queue {
            stopping_turn_id: None,
            session_id: session.clone(),
            model_selection: ModelSelection {
                provider: "Codex".into(),
                model: "scripted-model".into(),
                effort: Some("low".into()),
                modes: vec![],
            },
        },
        text: String::new(),
        attachment_ids: vec![],
        skills: Some(vec![skill.clone()]),
    });
    assert!(queued.accepted, "{queued:?}");
    let message = steer_summary(&engine, &session).queue.entries[0].id.clone();
    let early = engine.dispatch(promote(&session, &turn, &message, "early"));
    assert_eq!(
        early.error.as_deref(),
        Some("Reading Codex's Skills. Steer again in a moment.")
    );
    wait(|| {
        engine
            .subscribe()
            .snapshot
            .command_catalogs
            .iter()
            .any(|catalog| catalog.state == CommandCatalogState::Ready)
    })
    .await;
    let promoted = engine.dispatch(promote(&session, &turn, &message, "promoted"));
    assert!(promoted.accepted, "{promoted:?}");
    wait(|| peer_requests(&control, "turn/steer").len() == 1 && applied()).await;

    let typed = engine.dispatch(Command::SteerTurn {
        command_id: "typed".into(),
        session_id: session.clone(),
        expected_turn_id: turn.clone(),
        expected_provider_instance: "default".into(),
        text: "focus on errors".into(),
        skills: Some(vec![skill]),
    });
    assert!(typed.accepted, "{typed:?}");
    wait(|| peer_requests(&control, "turn/steer").len() == 2 && applied()).await;

    let item = serde_json::json!({"type": "skill", "name": "fixture-review", "path": path});
    let wire = peer_requests(&control, "turn/steer");
    assert_eq!(wire[0]["params"]["input"], serde_json::json!([item]));
    assert_eq!(
        wire[1]["params"]["input"],
        serde_json::json!([item, {"type": "text", "text": "focus on errors", "text_elements": []}])
    );
    assert!(steer_summary(&engine, &session).queue.entries.is_empty());
    std::fs::write(control.join("continue"), "").unwrap();
    engine.shutdown().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn stop_during_a_sent_steer_keeps_uncertainty_and_does_not_replay() {
    use bytebite_code_contracts::{ItemKind, SteerStatus};
    let root = TempDir::new().unwrap();
    let (engine, control, _) = fixture(root.path());
    let (session, turn) = start_steerable(&engine).await;
    let ambiguous = queue_for_steer(&engine, &session, "Possibly delivered guidance");
    let survivor = queue_for_steer(&engine, &session, "Still queued");
    std::fs::write(control.join("steer-hold"), "").unwrap();
    let promotion = promote(&session, &turn, &ambiguous, "uncertain");
    let admitted = engine.dispatch(promotion.clone());
    assert!(admitted.accepted, "{admitted:?}");
    wait(|| peer_requests(&control, "turn/steer").len() == 1).await;
    let waiting = steer_summary(&engine, &session);
    assert_eq!(
        waiting.latest_steer.unwrap().status,
        SteerStatus::Submitting
    );
    assert_eq!(waiting.queue.entries[0].id, ambiguous);
    assert!(
        !engine
            .dispatch(Command::RemoveQueuedMessage {
                command_id: "remove-pending".into(),
                session_id: session.clone(),
                message_id: ambiguous,
            })
            .accepted
    );
    assert!(
        !engine
            .dispatch(direct_steer(&session, &turn, "default", "another"))
            .accepted
    );
    assert!(
        engine
            .dispatch(Command::Interrupt {
                command_id: "stop".into(),
                session_id: session.clone(),
                turn_id: turn.clone(),
            })
            .accepted
    );
    assert!(
        !engine
            .dispatch(direct_steer(&session, &turn, "default", "after-stop"))
            .accepted
    );
    std::fs::write(control.join("interrupt-terminal"), "").unwrap();
    wait(|| steer_summary(&engine, &session).latest_turn_status == TurnStatus::Interrupted).await;
    let stopped = steer_summary(&engine, &session);
    assert_eq!(stopped.latest_steer.unwrap().status, SteerStatus::Uncertain);
    assert!(stopped.steerable_turn_id.is_none() && stopped.queue.paused);
    assert_eq!(
        stopped
            .queue
            .entries
            .iter()
            .map(|entry| &entry.id)
            .collect::<Vec<_>>(),
        [&survivor]
    );
    engine.shutdown().await;
    drop(engine);

    let (engine, control, _) = fixture(root.path());
    assert_eq!(engine.dispatch(promotion), admitted);
    let restored = steer_summary(&engine, &session);
    assert_eq!(
        restored.latest_steer.unwrap().status,
        SteerStatus::Uncertain
    );
    assert!(
        engine
            .detail(&session)
            .unwrap()
            .session
            .items
            .iter()
            .any(|item| {
                item.kind == ItemKind::Notice && item.text.contains("Possibly delivered guidance")
            })
    );
    std::fs::write(control.join("continue"), "").unwrap();
    assert!(
        engine
            .dispatch(Command::ResumeQueue {
                command_id: "resume".into(),
                session_id: session.clone(),
            })
            .accepted
    );
    wait(|| {
        engine.detail(&session).unwrap().session.turns.len() == 2
            && steer_summary(&engine, &session).latest_turn_status == TurnStatus::Completed
    })
    .await;
    assert_eq!(peer_requests(&control, "turn/steer").len(), 1);
    let wire = peer_requests(&control, "turn/start");
    assert_eq!(wire.len(), 2);
    assert_eq!(wire[1]["params"]["input"][0]["text"], "Still queued");
    engine.shutdown().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn codex_ignores_late_steer_response_and_plan_has_no_steering_path() {
    use bytebite_code_contracts::{InteractionMode, SteerStatus, WorkModes};
    let root = TempDir::new().unwrap();
    let (engine, control, _) = fixture(root.path());
    let (session, turn) = start_steerable(&engine).await;
    std::fs::write(control.join("steer-hold"), "").unwrap();
    assert!(
        engine
            .dispatch(direct_steer(&session, &turn, "default", "timeout"))
            .accepted
    );
    wait(|| {
        steer_summary(&engine, &session)
            .latest_steer
            .is_some_and(|steer| steer.status == SteerStatus::Uncertain)
    })
    .await;
    std::fs::write(control.join("steer-reply"), "").unwrap();
    std::fs::remove_file(control.join("steer-hold")).unwrap();
    assert!(
        engine
            .dispatch(direct_steer(&session, &turn, "default", "next"))
            .accepted
    );
    wait(|| {
        steer_summary(&engine, &session)
            .latest_steer
            .is_some_and(|steer| steer.status == SteerStatus::Applied)
    })
    .await;
    assert_eq!(
        steer_summary(&engine, &session).latest_turn_status,
        TurnStatus::Working
    );

    std::fs::write(control.join("continue"), "").unwrap();
    wait(|| {
        let observed = engine.read_session_control(&session).unwrap();
        observed.summary.latest_turn_status == TurnStatus::Completed && !observed.runtime_present
    })
    .await;
    std::fs::remove_file(control.join("continue")).unwrap();
    let setup = engine.subscribe().snapshot.draft.unwrap();
    let changed = engine.dispatch(Command::ConfigureWorkModes {
        command_id: "plan".into(),
        session_id: None,
        expected_provider_instance: setup.provider_instance,
        expected_draft_revision: Some(setup.work_mode_revision),
        modes: WorkModes {
            runtime_mode: "manual".into(),
            interaction_mode: InteractionMode::Plan,
        },
    });
    assert!(changed.accepted, "{changed:?}");
    let plan = engine.dispatch(Command::StartSession {
        command_id: "start-plan".into(),
        text: "Plan".into(),
        expected_draft_revision: None,
    });
    assert!(plan.accepted, "{plan:?}");
    let plan_session = plan.session_id.unwrap();
    let plan_turn = plan.turn_id.unwrap();
    wait(|| peer_requests(&control, "turn/start").len() == 2).await;
    assert!(
        !engine
            .dispatch(direct_steer(
                &plan_session,
                &plan_turn,
                "default",
                "plan-steer"
            ))
            .accepted
    );
    assert!(
        steer_summary(&engine, &plan_session)
            .steerable_turn_id
            .is_none()
    );
    assert_eq!(peer_requests(&control, "turn/steer").len(), 2);
    engine.shutdown().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn codex_history_keeps_titled_work_and_only_readable_reasoning() {
    use bytebite_code_contracts::{HistoryItemCollection, HistoryWindow, ItemKind, ToolActionKind};
    let directory = TempDir::new().unwrap();
    let (engine, _, workspace) = fixture_for(directory.path(), "titled-work");
    ready(&engine).await;
    let started = engine.dispatch(Command::StartSession {
        command_id: "start-titled-work".into(),
        text: "Check the files".into(),
        expected_draft_revision: None,
    });
    assert!(started.accepted, "{started:?}");
    let session = started.session_id.unwrap();
    wait(|| {
        engine.read_session_control(&session).is_ok_and(|state| {
            state
                .latest_turn
                .is_some_and(|turn| turn.status == TurnStatus::Completed)
        })
    })
    .await;
    engine.shutdown().await;
    drop(engine);

    let (reopened, _, _) = fixture_for(directory.path(), "titled-work");
    let turn = reopened
        .read_session_history(&session, HistoryWindow::Latest)
        .unwrap()
        .entries
        .pop()
        .unwrap();
    let rows = reopened
        .read_turn_items(
            &session,
            &turn.id,
            HistoryItemCollection::All,
            HistoryWindow::First,
        )
        .unwrap()
        .entries;
    let command = rows
        .iter()
        .find(|row| row.kind == ItemKind::CommandExecution)
        .unwrap()
        .work
        .as_ref()
        .unwrap();
    assert_eq!(command.title.preview, "node scripts/check.mjs --quick");
    let action = command.action.as_ref().unwrap();
    assert_eq!(
        (action.kind, action.target.as_str()),
        (ToolActionKind::Command, "scripts/check.mjs")
    );
    let reasoning: Vec<_> = rows
        .iter()
        .filter(|row| row.kind == ItemKind::Reasoning)
        .map(|row| (row.completed, row.text.preview.as_str()))
        .collect();
    assert_eq!(
        reasoning,
        [
            (true, "  Compare the results."),
            (true, "Check the output.")
        ]
    );
    let files: Vec<_> = rows
        .iter()
        .filter(|row| row.kind == ItemKind::FileChange)
        .collect();
    assert_eq!(files.len(), 2);
    let one = files[0].work.as_ref().unwrap().action.as_ref().unwrap();
    assert_eq!(
        (one.kind, one.target.as_str()),
        (ToolActionKind::Create, "notes.md")
    );
    let several = files[1].work.as_ref().unwrap();
    assert_eq!(several.action.as_ref().unwrap().kind, ToolActionKind::Edit);
    assert_eq!(several.change_count, 2);
    let details: Vec<_> = reopened
        .read_item_changes(&session, &files[1].id, HistoryWindow::First)
        .unwrap()
        .entries
        .into_iter()
        .map(|change| change.path.preview)
        .collect();
    assert_eq!(
        details,
        ["docs/README.md", "docs/todo.md"].map(|path| workspace.join(path).display().to_string())
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn codex_turn_progress_fences_prior_usage_and_keeps_plan_and_tasks_after_restart() {
    use bytebite_code_contracts::{
        EngineUpdate, HistoryWindow, TaskStatus, TurnUsageCoverage, TurnUsageSource,
    };
    let directory = TempDir::new().unwrap();
    let (engine, _, _) = fixture_for(directory.path(), "turn-progress");
    ready(&engine).await;
    let mut events = engine.subscribe().events;
    let started = engine.dispatch(Command::StartSession {
        command_id: "start-progress".into(),
        text: "report a plan and tasks".into(),
        expected_draft_revision: None,
    });
    assert!(started.accepted, "{started:?}");
    let session = started.session_id.unwrap();
    wait(|| {
        engine.read_session_control(&session).is_ok_and(|state| {
            state
                .latest_turn
                .is_some_and(|turn| turn.status == TurnStatus::Completed)
        })
    })
    .await;
    let mut live_ids = Vec::new();
    while let Ok(event) = events.try_recv() {
        if let EngineUpdate::TurnChanged { turn, .. } = event.update
            && let Some(tasks) = turn.progress.and_then(|progress| progress.tasks)
        {
            live_ids.push(
                tasks
                    .steps
                    .into_iter()
                    .map(|step| step.id)
                    .collect::<Vec<_>>(),
            );
        }
    }
    assert!(live_ids.len() >= 2);
    assert!(live_ids.iter().all(|ids| ids == &["step-1", "step-2"]));
    engine.shutdown().await;
    drop(engine);

    let (reopened, _, _) = fixture_for(directory.path(), "turn-progress");
    let first = reopened
        .read_session_history(&session, HistoryWindow::Latest)
        .unwrap()
        .entries
        .pop()
        .unwrap();
    let first_progress = first.progress.unwrap();
    let first_usage = first_progress.usage.unwrap();
    assert_eq!(first_usage.source, TurnUsageSource::CodexThreadCounters);
    assert_eq!(first_usage.coverage, TurnUsageCoverage::Complete);
    assert_eq!(first_usage.counts.input_tokens, Some(260));
    assert_eq!(first_usage.counts.output_tokens, Some(25));
    assert_eq!(first_progress.context.unwrap().used_tokens, 175);
    assert_eq!(first.plan_count, 1);
    let tasks = first_progress.tasks.unwrap();
    assert_eq!(tasks.steps[0].status, TaskStatus::Completed);
    assert_eq!(tasks.steps[1].status, TaskStatus::InProgress);

    let follow = reopened.dispatch(Command::SendMessage {
        command_id: "resume-progress".into(),
        session_id: session.clone(),
        text: "repeat counters".into(),
    });
    assert!(follow.accepted, "{follow:?}");
    wait(|| {
        reopened
            .read_session_control(&session)
            .unwrap()
            .latest_turn
            .is_some_and(|turn| turn.position == 1 && turn.status == TurnStatus::Completed)
    })
    .await;
    reopened.shutdown().await;
    drop(reopened);

    let (restored, _, _) = fixture_for(directory.path(), "turn-progress");
    let page = restored
        .read_session_history(&session, HistoryWindow::Latest)
        .unwrap();
    assert_eq!(page.entries.len(), 2);
    let progress = page.entries[1].progress.as_ref().unwrap();
    let usage = progress.usage.unwrap();
    assert_eq!(usage.coverage, TurnUsageCoverage::Complete);
    assert_eq!(usage.counts.input_tokens, Some(80));
    assert_eq!(usage.counts.output_tokens, Some(14));
    assert_eq!(usage.counts.cached_input_tokens, Some(8));
    assert_eq!(usage.counts.reasoning_output_tokens, Some(7));
    assert_eq!(progress.context.unwrap().used_tokens, 38);
    assert_eq!(progress.context.unwrap().max_tokens, Some(1000));
    assert_eq!(
        page.entries[0].progress.as_ref().unwrap().usage,
        Some(first_usage)
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn codex_titles_use_a_dedicated_read_only_request_and_keep_fallback_on_invalid_output() {
    let root = TempDir::new().unwrap();
    let log = ErrorLog::start(root.path()).unwrap();
    let (engine, control, workspace) = fixture_with_log(root.path(), "ordinary", Some(log.clone()));
    let user_server = serde_json::json!({"fixture": {"command": "fixture-user-mcp"}});
    std::fs::write(
        control.join("title-config.json"),
        serde_json::json!({
            "config": {"mcp_servers": user_server},
            "layers": [{"name": {"type": "user"}, "config": {"mcp_servers": user_server}}],
            "origins": {}
        })
        .to_string(),
    )
    .unwrap();
    ready(&engine).await;
    let setting = engine.dispatch(Command::SaveSetting {
        command_id: "title-model".into(),
        setting: bytebite_code_contracts::Setting {
            key: bytebite_code_contracts::TITLE_MODEL_SETTING_KEY.into(),
            value: serde_json::json!({"providerInstance":"default","model":"scripted-model","effort":"low"}),
        },
    });
    assert!(setting.accepted, "{setting:?}");
    std::fs::write(control.join("newer-version"), "").unwrap();
    let command = Command::StartSession {
        command_id: "first-title".into(),
        text: "Explain the transaction boundaries".into(),
        expected_draft_revision: None,
    };
    let receipt = engine.dispatch(command.clone());
    assert!(receipt.accepted, "{receipt:?}");
    let session = receipt.session_id.clone().unwrap();
    assert_eq!(engine.dispatch(command), receipt);
    wait(|| {
        engine.read_session_control(&session).unwrap().summary.title == "Generated Codex title"
    })
    .await;
    let read_calls = || -> Vec<serde_json::Value> {
        std::fs::read_to_string(control.join("peer.jsonl"))
            .unwrap()
            .lines()
            .filter_map(|row| serde_json::from_str::<serde_json::Value>(row).ok())
            .filter(|row| row["stage"] == "title-exec")
            .map(|row| row["value"].clone())
            .collect()
    };
    let calls = read_calls();
    assert_eq!(calls.len(), 1);
    let args: Vec<&str> = calls[0]["arguments"]
        .as_array()
        .unwrap()
        .iter()
        .map(|value| value.as_str().unwrap())
        .collect();
    assert!(
        args.windows(2)
            .any(|pair| pair == ["--model", "scripted-model"])
    );
    assert!(
        args.windows(2)
            .any(|pair| pair == ["--config", r#"model_reasoning_effort="low""#])
    );
    let title_workspace = PathBuf::from(calls[0]["workspace"].as_str().unwrap());
    assert_ne!(title_workspace, workspace.canonicalize().unwrap());
    assert!(!title_workspace.exists());
    assert!(
        calls[0]["input"]
            .as_str()
            .unwrap()
            .ends_with("Explain the transaction boundaries")
    );
    assert_eq!(engine.detail(&session).unwrap().session.turns.len(), 1);
    assert!(
        engine
            .read_session_control(&session)
            .unwrap()
            .runtime_present
    );
    assert!(!workspace.join("title-schema.json").exists());

    std::fs::write(control.join("continue"), "").unwrap();
    wait(|| {
        !engine
            .read_session_control(&session)
            .unwrap()
            .runtime_present
    })
    .await;
    // Hold both jobs until their simultaneous ownership has been observed.
    // Otherwise either can finish between the peer journal write and our poll.
    std::fs::remove_file(control.join("continue")).unwrap();
    std::fs::write(control.join("hold-title"), "").unwrap();
    std::fs::write(control.join("invalid-title"), "").unwrap();
    // Held after it is called, so the title's own runtime is still owned when
    // the wait looks; a title that ends at once can be gone before then.
    std::fs::write(control.join("hold-title"), "").unwrap();
    draft_ready(&engine).await;
    let original = "Ş".repeat(80);
    let second = engine.dispatch(Command::StartSession {
        command_id: "invalid-title".into(),
        text: original,
        expected_draft_revision: None,
    });
    assert!(second.accepted, "{second:?}");
    let second = second.session_id.unwrap();
    wait(|| read_calls().len() == 2 && owned_count(root.path()) == 2).await;
    std::fs::remove_file(control.join("hold-title")).unwrap();
    std::fs::write(control.join("continue"), "").unwrap();
    wait(|| {
        log.read()
            .is_ok_and(|snapshot| snapshot.content.contains("provider.title"))
    })
    .await;
    assert_eq!(
        engine.read_session_control(&second).unwrap().summary.title,
        "Ş".repeat(64)
    );
    let logged = log.read().unwrap().content;
    assert!(logged.contains("Codex could not generate a session title"));
    assert!(!logged.contains("second line"));
    engine.shutdown().await;
    let raw = std::fs::read_to_string(
        engine
            .provider_log_directory()
            .unwrap()
            .join("events.jsonl"),
    )
    .unwrap();
    assert!(
        !raw.contains("Explain the transaction boundaries")
            && !raw.contains("Generated Codex title")
    );
    let phases: Vec<_> = raw
        .lines()
        .filter_map(|line| {
            let row: serde_json::Value = serde_json::from_str(line).unwrap();
            let activity = &row["event"]["activity"];
            (activity["operation"] == "title")
                .then(|| activity["phase"].as_str().unwrap().to_owned())
        })
        .collect();
    assert_eq!(
        phases,
        [
            "started",
            "attempted",
            "succeeded",
            "started",
            "attempted",
            "failed"
        ]
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn title_setting_rejects_isolation_failures_without_disabling_codex_work() {
    use serde_json::json;

    let root = TempDir::new().unwrap();
    let (engine, control, _) = fixture(root.path());
    ready(&engine).await;

    let save = |id: &str, effort: Option<&str>| {
        engine.dispatch(Command::SaveSetting {
            command_id: id.into(),
            setting: bytebite_code_contracts::Setting {
                key: bytebite_code_contracts::TITLE_MODEL_SETTING_KEY.into(),
                value: json!({"providerInstance": "default", "model": "scripted-model", "effort": effort}),
            },
        })
    };
    assert!(save("original-title-model", None).accepted);
    let original = engine.read_settings().unwrap().settings;
    let server = |enabled: bool| json!({"fixture": {"command": "fixture-mcp", "enabled": enabled}});
    let layer = |source: &str, mcp_servers| {
        json!({
            "name": {"type": source}, "config": {"mcp_servers": mcp_servers}
        })
    };
    let cases = [
        (
            "hidden-system-server",
            json!({
                "config": {"mcp_servers": server(false)},
                "layers": [layer("user", server(false)), layer("system", server(true))]
            }),
            Some("MCP server enabled outside the user configuration"),
        ),
        (
            "managed-disable",
            json!({
                "config": {"mcp_servers": server(false)},
                "layers": [
                    layer("legacyManagedConfigTomlFromFile", server(false)),
                    layer("user", server(true)),
                    layer("system", server(true))
                ]
            }),
            None,
        ),
        (
            "managed-enable",
            json!({
                "config": {"mcp_servers": server(true)},
                "layers": [
                    layer("legacyManagedConfigTomlFromMdm", server(true)),
                    layer("user", server(false)),
                    layer("system", server(false))
                ]
            }),
            Some("MCP server enabled outside the user configuration"),
        ),
        (
            "custom-endpoint",
            json!({
                "config": {"openai_base_url": "https://custom.example.invalid"},
                "layers": []
            }),
            Some("custom endpoint"),
        ),
    ];
    for (id, config, cause) in cases {
        std::fs::write(control.join("title-config.json"), config.to_string()).unwrap();
        assert!(
            engine
                .dispatch(Command::RecheckProvider {
                    command_id: format!("recheck-{id}"),
                    provider_instance: "default".into()
                })
                .accepted
        );
        wait(|| {
            engine
                .snapshot()
                .draft
                .is_some_and(|setup| !setup.checking && setup.selection.is_some())
        })
        .await;
        let availability = engine.snapshot().draft.unwrap().availability.unwrap();
        let effort = matches!(id, "hidden-system-server" | "managed-disable").then_some("low");
        let receipt = save(id, effort);
        if let Some(cause) = cause {
            let reason = availability.title_unavailable_reason.unwrap();
            assert!(reason.contains(cause), "{id}: {reason}");
            assert!(!receipt.accepted, "{id}: {receipt:?}");
            assert_eq!(receipt.error.as_deref(), Some(reason.as_str()));
            if id == "hidden-system-server" {
                assert_eq!(engine.read_settings().unwrap().settings, original);
            }
        } else {
            assert!(availability.title_unavailable_reason.is_none(), "{id}");
            assert!(receipt.accepted, "{id}: {receipt:?}");
        }
    }
    engine.shutdown().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn resume_reads_no_old_turns_and_ignores_an_earlier_turns_late_notifications() {
    let directory = TempDir::new().unwrap();
    // This scenario completes each Turn without further gates.
    let (engine, control, _) = fixture_for(directory.path(), "turn-progress");
    ready(&engine).await;
    let started = engine.dispatch(Command::StartSession {
        command_id: "start".into(),
        text: "first".into(),
        expected_draft_revision: None,
    });
    assert!(started.accepted, "{started:?}");
    let session = started.session_id.unwrap();
    let completed = |turns: usize| {
        engine.detail(&session).is_ok_and(|detail| {
            detail.session.turns.len() == turns
                && detail.session.turns[turns - 1].status == TurnStatus::Completed
        }) && !engine
            .read_session_control(&session)
            .unwrap()
            .runtime_present
    };
    wait(|| completed(1)).await;
    // This test exercises cold resume and its optional predecessor lookup.
    std::fs::write(control.join("newer-version"), "").unwrap();
    // Full turns of this conversation exceed one frame, and the next Turn
    // first sees an earlier Turn's late output and terminal.
    std::fs::write(control.join("long-history"), "").unwrap();
    std::fs::write(control.join("stale-turn-notifications"), "").unwrap();
    let follow = engine.dispatch(Command::SendMessage {
        command_id: "follow".into(),
        session_id: session.clone(),
        text: "second".into(),
    });
    assert!(follow.accepted, "{follow:?}");
    wait(|| {
        engine.detail(&session).is_ok_and(|detail| {
            detail.session.turns.len() == 2 && !detail.session.turns[1].status.is_active()
        })
    })
    .await;
    let detail = engine.detail(&session).unwrap().session;
    assert_eq!(
        detail.turns[1].status,
        TurnStatus::Completed,
        "{:?}",
        detail.turns[1].error
    );
    assert!(
        detail
            .items
            .iter()
            .all(|item| !item.text.contains("late unrelated text"))
    );
    let resume = peer_requests(&control, "thread/resume");
    assert_eq!(resume[0]["params"]["excludeTurns"], true);

    wait(|| completed(2)).await;
    std::fs::write(control.join("no-turns-list-response"), "").unwrap();
    std::fs::remove_file(control.join("newer-version")).unwrap();
    let follow = engine.dispatch(Command::SendMessage {
        command_id: "follow-without-predecessor".into(),
        session_id: session.clone(),
        text: "third".into(),
    });
    assert!(follow.accepted, "{follow:?}");
    wait(|| completed(3)).await;
    assert_eq!(
        engine.detail(&session).unwrap().session.turns[2]
            .progress
            .as_ref()
            .unwrap()
            .usage
            .as_ref()
            .unwrap()
            .coverage,
        bytebite_code_contracts::TurnUsageCoverage::Partial
    );
    engine.shutdown().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn codex_reuses_the_process_for_a_queued_turn_and_finalizes_its_own_usage() {
    use bytebite_code_contracts::{InteractionMode, WorkModes};
    let root = TempDir::new().unwrap();
    let (engine, control, _) = fixture_for(root.path(), "turn-progress");
    ready(&engine).await;
    // Approval-required now starts read-only. Select Auto explicitly so
    // the queued Turn must narrow the reused process's sandbox.
    let setup = engine.snapshot().draft.unwrap();
    let initial = engine.dispatch(Command::ConfigureWorkModes {
        command_id: "auto-first".into(),
        session_id: None,
        expected_provider_instance: setup.provider_instance,
        expected_draft_revision: Some(setup.work_mode_revision),
        modes: WorkModes {
            runtime_mode: "auto".into(),
            interaction_mode: InteractionMode::Default,
        },
    });
    assert!(initial.accepted, "{initial:?}");
    std::fs::write(control.join("hold-progress"), "").unwrap();
    let first = engine.dispatch(Command::StartSession {
        command_id: "new-session".into(),
        text: "first".into(),
        expected_draft_revision: None,
    });
    let session = first.session_id.unwrap();
    wait(|| {
        engine
            .detail(&session)
            .unwrap()
            .session
            .provider_conversation_reference
            .is_some()
    })
    .await;
    let modes = engine.dispatch(Command::ConfigureWorkModes {
        command_id: "ask-next".into(),
        expected_provider_instance: "default".into(),
        expected_draft_revision: None,
        session_id: Some(session.clone()),
        modes: bytebite_code_contracts::WorkModes {
            runtime_mode: "manual".into(),
            interaction_mode: bytebite_code_contracts::InteractionMode::Default,
        },
    });
    assert!(modes.accepted, "{modes:?}");
    queue_for_steer(&engine, &session, "second");
    std::fs::write(control.join("advance-progress"), "").unwrap();
    wait(|| {
        engine
            .read_session_control(&session)
            .unwrap()
            .latest_turn
            .is_some_and(|turn| turn.position == 1 && turn.status == TurnStatus::Completed)
    })
    .await;

    let rows = std::fs::read_to_string(control.join("peer.jsonl")).unwrap();
    let prompts: Vec<serde_json::Value> = rows
        .lines()
        .filter_map(|line| {
            let row = serde_json::from_str::<serde_json::Value>(line).ok()?;
            (row["stage"] == "received" && row["value"]["method"] == "turn/start").then_some(row)
        })
        .collect();
    assert_eq!(prompts.len(), 2);
    assert_eq!(
        prompts[0]["value"]["params"]["sandboxPolicy"]["type"],
        "workspaceWrite"
    );
    assert_eq!(
        prompts[1]["value"]["params"]["sandboxPolicy"]["type"],
        "readOnly"
    );
    assert_eq!(prompts[0]["pid"], prompts[1]["pid"]);
    let pid = prompts[0]["pid"].as_u64().unwrap() as u32;
    assert!(
        alive(pid),
        "terminal must be published while process is retained"
    );
    assert_eq!(owned_count(root.path()), 1);
    assert!(peer_requests(&control, "thread/resume").is_empty());
    let state = engine.detail(&session).unwrap().session;
    assert!(state.queue.entries.is_empty());
    let usage = state.turns[1].progress.as_ref().unwrap().usage.unwrap();
    assert_eq!(
        usage.coverage,
        bytebite_code_contracts::TurnUsageCoverage::Complete
    );
    assert_eq!(usage.counts.input_tokens, Some(80));
    assert_eq!(usage.counts.output_tokens, Some(14));
    assert!(
        !engine
            .read_session_control(&session)
            .unwrap()
            .runtime_present
    );
    engine.shutdown().await;
    assert!(!alive(pid));
    assert_eq!(owned_count(root.path()), 0);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn losing_a_quiet_process_creates_no_turn_and_delete_and_quit_reap_quiet_runtimes() {
    let root = TempDir::new().unwrap();
    let (engine, control, _) = fixture_for(root.path(), "turn-progress");
    ready(&engine).await;
    let start = |engine: &Engine, command: &str| {
        engine
            .dispatch(Command::StartSession {
                command_id: command.into(),
                text: command.into(),
                expected_draft_revision: None,
            })
            .session_id
            .unwrap()
    };
    let settled = |engine: &Engine, session: &str, position| {
        engine.read_session_control(session).is_ok_and(|state| {
            state.latest_turn.is_some_and(|turn| {
                turn.position == position && turn.status == TurnStatus::Completed
            })
        })
    };
    let pid = || {
        std::fs::read_to_string(control.join("peer.jsonl"))
            .unwrap()
            .lines()
            .filter_map(|line| serde_json::from_str::<serde_json::Value>(line).ok())
            .rfind(|row| row["stage"] == "received" && row["value"]["method"] == "turn/start")
            .unwrap()["pid"]
            .as_u64()
            .unwrap() as u32
    };

    let session = start(&engine, "first");
    wait(|| settled(&engine, &session, 0)).await;
    let lost = pid();
    assert!(alive(lost));
    assert_eq!(owned_count(root.path()), 1);
    assert!(kill_process(lost));
    wait(|| owned_count(root.path()) == 0).await;
    assert_eq!(engine.detail(&session).unwrap().session.turns.len(), 1);

    let follow = engine.dispatch(Command::SendMessage {
        command_id: "after-loss".into(),
        session_id: session.clone(),
        text: "again".into(),
    });
    assert!(follow.accepted, "{follow:?}");
    wait(|| settled(&engine, &session, 1)).await;
    let resumed = pid();
    assert_ne!(lost, resumed);
    assert_eq!(peer_requests(&control, "thread/resume").len(), 1);
    let deleted = engine
        .dispatch_delete("delete".into(), session.clone(), false)
        .await;
    assert!(deleted.accepted, "{deleted:?}");
    assert!(!alive(resumed));
    assert_eq!(owned_count(root.path()), 0);
    assert!(engine.detail(&session).is_err());

    let kept = start(&engine, "keep");
    wait(|| settled(&engine, &kept, 0)).await;
    let quiet = pid();
    assert!(alive(quiet));
    assert_eq!(owned_count(root.path()), 1);
    assert!(engine.shutdown_within(Duration::from_secs(10)).await);
    drop(engine);
    let (restored, _, _) = fixture_for(root.path(), "turn-progress");
    assert!(!alive(quiet));
    assert_eq!(owned_count(root.path()), 0);
    assert!(settled(&restored, &kept, 0));
    assert!(restored.detail(&session).is_err());
    restored.shutdown().await;
}
