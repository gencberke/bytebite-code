#![cfg(target_os = "macos")]

use sphyrna_codex::CodexProvider;
use sphyrna_contracts::{Command, ModelSelection, TurnStatus};
use sphyrna_engine::Engine;
use std::{
    os::unix::fs::PermissionsExt,
    path::{Path, PathBuf},
    process::{Child, Command as ProcessCommand},
    sync::Arc,
};
use tempfile::TempDir;
use tokio::time::{Duration, sleep, timeout};

fn quote(path: &Path) -> String {
    format!("'{}'", path.to_string_lossy().replace('\'', "'\\''"))
}

fn fixture(root: &Path) -> (Engine, PathBuf, PathBuf) {
    let control = root.join("control");
    let workspace = root.join("workspace");
    std::fs::create_dir_all(&control).unwrap();
    std::fs::create_dir_all(&workspace).unwrap();
    let executable = control.join("codex");
    let current = std::env::current_exe().unwrap();
    let parent = current.parent().unwrap();
    let peer = [
        parent.join("sphyrna-scripted-codex"),
        parent.join("../sphyrna-scripted-codex"),
    ]
    .into_iter()
    .find(|path| path.is_file())
    .expect("build scripted Codex first")
    .canonicalize()
    .unwrap();
    let script = format!(
        "#!/bin/sh\nexport SPHYRNA_CODEX_SCENARIO='ordinary'\nexport SPHYRNA_CODEX_CONTROL_DIR={}\nif [ \"${{1:-}}\" = '--version' ]; then\n  /bin/pwd -P >> {}\n  if [ -f host-sentinel ]; then : > {}; fi\n  if [ -f {} ]; then\n    printf '%s' \"$$\" > {}\n    /usr/bin/python3 -c 'import os,sys,time; os.setsid(); open(sys.argv[1],\"w\").write(str(os.getpid())); time.sleep(60)' {} &\n    wait\n    exit 0\n  fi\n  if [ -f {} ]; then exec /usr/bin/python3 -c 'print(\"x\" * 70000)'; fi\n  if [ -f {} ]; then printf 'broken\\n'; exit 13; fi\nfi\nexec {} \"$@\"\n",
        quote(&control),
        quote(&control.join("cwds")),
        quote(&control.join("saw-host-sentinel")),
        quote(&control.join("hang")),
        quote(&control.join("parent.pid")),
        quote(&control.join("child.pid")),
        quote(&control.join("noisy")),
        quote(&control.join("bad-exit")),
        quote(&peer),
    );
    std::fs::write(&executable, script).unwrap();
    std::fs::set_permissions(&executable, std::fs::Permissions::from_mode(0o755)).unwrap();
    let engine = Engine::open(
        workspace.clone(),
        Arc::new(CodexProvider::new(executable)),
        root.join("store"),
    );
    (engine, control, workspace)
}

/// The fixture creates a pid file and then writes it. A file that only exists
/// may still be empty, so wait until it holds a whole number.
fn pid_written(path: &Path) -> bool {
    std::fs::read_to_string(path).is_ok_and(|text| text.trim().parse::<u32>().is_ok())
}

async fn wait(mut condition: impl FnMut() -> bool) {
    timeout(Duration::from_secs(10), async {
        while !condition() {
            sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .expect("admission fixture deadline");
}

async fn ready(engine: &Engine) {
    engine.start_provider_checks();
    wait(|| {
        engine
            .snapshot()
            .setup
            .is_some_and(|setup| !setup.checking && setup.selection.is_some())
    })
    .await;
}

fn owned_count(root: &Path) -> u32 {
    let db = rusqlite::Connection::open(root.join("store/history.sqlite3")).unwrap();
    db.query_row("SELECT count(*) FROM owned_runtimes", [], |row| row.get(0))
        .unwrap()
}

fn alive(pid: u32) -> bool {
    let output = ProcessCommand::new("/bin/ps")
        .args(["-p", &pid.to_string(), "-o", "stat="])
        .output()
        .unwrap();
    let state = String::from_utf8_lossy(&output.stdout).trim().to_owned();
    !state.is_empty() && !state.starts_with('Z')
}

fn birth(pid: u32) -> Vec<u8> {
    ProcessCommand::new("/bin/ps")
        .args(["-p", &pid.to_string(), "-o", "lstart="])
        .output()
        .unwrap()
        .stdout
}

struct PidGuard(u32, Vec<u8>);
impl PidGuard {
    fn new(pid: u32) -> Self {
        Self(pid, birth(pid))
    }
}
impl Drop for PidGuard {
    fn drop(&mut self) {
        if alive(self.0) && birth(self.0) == self.1 {
            unsafe { libc::kill(self.0 as i32, libc::SIGKILL) };
        }
    }
}
struct Sentinel(Child);
impl Drop for Sentinel {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn pid(path: &Path) -> u32 {
    std::fs::read_to_string(path).unwrap().parse().unwrap()
}

#[test]
fn direct_admission_uses_workspace_instead_of_host_directory() {
    if let Some(path) = std::env::var_os("SPHYRNA_ADMISSION_CWD_FIXTURE") {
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
            });
            assert!(receipt.accepted, "{receipt:?}");
            let cwds = std::fs::read_to_string(control.join("cwds")).unwrap();
            let expected = workspace.canonicalize().unwrap();
            assert_eq!(cwds.lines().count(), 2);
            assert!(cwds.lines().all(|cwd| Path::new(cwd) == expected));
            assert!(!control.join("saw-host-sentinel").exists());
            engine.shutdown().await;
        });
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
        .env("SPHYRNA_ADMISSION_CWD_FIXTURE", root.path())
        .status()
        .unwrap();
    assert!(result.success());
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
    });
    let session_id = first.session_id.expect("first Turn accepted");
    wait(|| engine.detail(&session_id).unwrap().session.turns[0].status == TurnStatus::Completed)
        .await;
    engine.shutdown().await;
    drop(engine);

    let executable = control.join("codex");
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
            .contains("only in Sphyrna history")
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
    });
    let session = first.session_id.expect("first Turn accepted");
    wait(|| engine.detail(&session).unwrap().session.turns[0].status == TurnStatus::Completed)
        .await;
    engine.shutdown().await;
    drop(engine);
    let journal = std::fs::read(control.join("peer.jsonl")).unwrap();
    let engine = Engine::open(
        workspace,
        Arc::new(CodexProvider::new(control.join("codex"))),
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
    let sentinel = Sentinel(ProcessCommand::new("/bin/sleep").arg("60").spawn().unwrap());
    ready(&engine).await;
    std::fs::write(control.join("hang"), "yes").unwrap();
    let dispatch_engine = engine.clone();
    let pending = tokio::task::spawn_blocking(move || {
        dispatch_engine.dispatch(Command::StartSession {
            command_id: "pending".into(),
            text: "not accepted".into(),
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
        workspace.canonicalize().unwrap().to_str().unwrap()
    );
    timeout(Duration::from_secs(8), engine.shutdown())
        .await
        .expect("shutdown did not join admission cleanup");
    let receipt = pending.await.unwrap();
    assert!(!receipt.accepted);
    assert!(receipt.error.unwrap().contains("shutting down"));
    assert!(!alive(child));
    assert!(!alive(parent));
    assert!(alive(sentinel.0.id()));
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
        })
    });
    wait(|| pid_written(&control.join("child.pid"))).await;
    let child = pid(&control.join("child.pid"));
    let parent = pid(&control.join("parent.pid"));
    let _guards = (PidGuard::new(parent), PidGuard::new(child));
    let db = rusqlite::Connection::open(root.path().join("store/history.sqlite3")).unwrap();
    db.execute_batch("CREATE TRIGGER reject_receipt BEFORE INSERT ON receipts WHEN NEW.command_id='storage-failure' BEGIN SELECT RAISE(ABORT, 'injected failure'); END;").unwrap();
    drop(db);
    let failed = engine.dispatch(Command::SelectSession {
        command_id: "storage-failure".into(),
        session_id: None,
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
        Arc::new(CodexProvider::new(control.join("codex"))),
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
    let sentinel = Sentinel(ProcessCommand::new("/bin/sleep").arg("60").spawn().unwrap());
    ready(&engine).await;
    std::fs::write(control.join("hang"), "yes").unwrap();
    let dispatch_engine = engine.clone();
    let pending = tokio::task::spawn_blocking(move || {
        dispatch_engine.dispatch(Command::StartSession {
            command_id: "timeout".into(),
            text: "not accepted".into(),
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
    assert!(alive(sentinel.0.id()));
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
                command_id: "queue".into(),
                session_id: session.clone(),
                text: "second".into(),
                model_selection: ModelSelection {
                    provider: "Codex".into(),
                    model: "scripted-model".into(),
                    effort: Some("low".into()),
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
    assert_eq!(owned_count(root.path()), 1);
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
    std::fs::write(control.join("untested-version"), "yes").unwrap();
    assert!(
        engine
            .dispatch(Command::ResumeQueue {
                command_id: "resume-untested".into(),
                session_id: session.clone(),
            })
            .accepted
    );
    wait(|| {
        engine.detail(&session).unwrap().session.queue.paused
            && engine
                .snapshot()
                .setup
                .is_some_and(|setup| setup.untested_version.as_deref() == Some("codex-cli 0.166.0"))
            && !alive(child)
            && owned_count(root.path()) == 0
    })
    .await;
    assert_eq!(engine.detail(&session).unwrap().session.turns.len(), 1);
    assert_eq!(
        engine.snapshot().setup.unwrap().untested_version.as_deref(),
        Some("codex-cli 0.166.0")
    );
    assert!(
        engine
            .dispatch(Command::AcknowledgeVersion {
                command_id: "ack".into(),
                provider_instance: "default".into(),
                version: "codex-cli 0.166.0".into(),
            })
            .accepted
    );
    assert!(
        engine
            .dispatch(Command::ResumeQueue {
                command_id: "resume-acknowledged".into(),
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
            .all(|cwd| Path::new(cwd) == workspace.canonicalize().unwrap())
    );
    engine.shutdown().await;
}

#[test]
fn crashed_host_recovers_inflight_admission() {
    use std::os::unix::process::ExitStatusExt;
    if let Some(path) = std::env::var_os("SPHYRNA_ADMISSION_CRASH_FIXTURE") {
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
    let sentinel = Sentinel(ProcessCommand::new("/bin/sleep").arg("60").spawn().unwrap());
    let result = ProcessCommand::new(std::env::current_exe().unwrap())
        .args([
            "--exact",
            "crashed_host_recovers_inflight_admission",
            "--nocapture",
        ])
        .env("SPHYRNA_ADMISSION_CRASH_FIXTURE", root.path())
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
            Arc::new(CodexProvider::new(control.join("codex"))),
            root.path().join("store"),
        );
        wait(|| engine.subscribe().snapshot.runtime_recovery_error.is_none()).await;
        assert!(!alive(child));
        assert!(!alive(parent));
        assert!(alive(sentinel.0.id()));
        assert_eq!(owned_count(root.path()), 0);
        assert!(engine.snapshot().sessions.is_empty());
        engine.shutdown().await;
    });
}
