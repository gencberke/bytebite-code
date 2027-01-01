use bytebite_code_codex::CodexProvider;
use bytebite_code_contracts::{Command, ProviderCheck, TurnStatus};
use bytebite_code_engine::{Engine, ProviderRegistry};
use bytebite_code_provider_test_support::liveness::{
    Bystander, kill_process, process_alive as alive, process_birth, process_state,
};
use bytebite_code_provider_test_support::staged_provider::{
    LaunchField, Rule, StagedProvider, scripted_peer, staged_executable,
};
use std::{
    path::{Path, PathBuf},
    sync::Arc,
};
use tempfile::TempDir;
use tokio::time::{Duration, sleep, timeout};

fn provider(root: &Path, name: &str, scenario: &str) -> Arc<CodexProvider> {
    provider_after(root, name, scenario, None)
}

/// The scripted Codex, following `first` before anything else when given.
fn provider_after(
    root: &Path,
    name: &str,
    scenario: &str,
    first: Option<Rule>,
) -> Arc<CodexProvider> {
    let control = root.join(name);
    std::fs::create_dir_all(&control).unwrap();
    let peer = scripted_peer("bytebite-code-scripted-codex");
    let mut staging = StagedProvider::new(peer)
        .variable("BYTEBITE_CODE_CODEX_SCENARIO", scenario)
        .variable("BYTEBITE_CODE_CODEX_CONTROL_DIR", &control);
    if let Some(first) = first {
        staging = staging.rule(first);
    }
    let executable = staging
        .rule(Rule::launch(&["--version"]).record(
            control.join("version-cwds.txt"),
            '\t',
            [LaunchField::WorkingFolder],
        ))
        .stage(&control, "codex");
    Arc::new(CodexProvider::new(executable))
}

fn records(control: &Path) -> Vec<serde_json::Value> {
    std::fs::read_to_string(control.join("peer.jsonl"))
        .unwrap_or_default()
        .split_inclusive('\n')
        .filter(|line| line.ends_with('\n'))
        .map(|line| serde_json::from_str(line).unwrap())
        .collect()
}

/// App-servers started for provider checks, leaving out the model-free
/// usage-limits read that follows each successful check.
fn check_spawns(control: &Path) -> Vec<serde_json::Value> {
    let rows = records(control);
    let usage_reads: Vec<_> = rows
        .iter()
        .filter(|row| {
            row["stage"] == "received" && row["value"]["method"] == "account/rateLimits/read"
        })
        .map(|row| row["pid"].clone())
        .collect();
    rows.into_iter()
        .filter(|row| row["stage"] == "spawned" && !usage_reads.contains(&row["pid"]))
        .collect()
}

fn check(engine: &Engine, instance: &str) -> ProviderCheck {
    engine
        .subscribe()
        .snapshot
        .provider_checks
        .into_iter()
        .find(|check| check.provider_instance == instance)
        .unwrap()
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
    .expect("provider check deadline");
}

fn methods(control: &Path) -> Vec<String> {
    records(control)
        .iter()
        .filter(|row| row["stage"] == "received")
        .filter_map(|row| row["value"]["method"].as_str().map(str::to_string))
        .collect()
}

fn assert_passive(control: &Path) {
    let methods = methods(control);
    assert!(methods.iter().any(|method| method == "initialize"));
    assert!(methods.iter().any(|method| method == "account/read"));
    assert!(
        methods.iter().all(|method| matches!(
            method.as_str(),
            // A successful check is followed by a model-free usage-limits read.
            "initialize"
                | "initialized"
                | "account/read"
                | "config/read"
                | "model/list"
                | "account/rateLimits/read"
        )),
        "unexpected provider method: {methods:?}"
    );
    assert!(
        !records(control)
            .iter()
            .any(|row| row["stage"] == "conversation-started" || row["stage"] == "turn-started")
    );
}

fn hanging_version(root: &Path) -> Arc<CodexProvider> {
    let executable = StagedProvider::new(scripted_peer("bytebite-code-scripted-codex"))
        .rule(
            Rule::launch(&["--version"])
                .write_pid(root.join("version-parent.pid"))
                .hold_detached_child(root.join("version-child.pid"), 30)
                .exit(0),
        )
        .rule(Rule::launch(&[]).exit(17))
        .stage(root, "hanging-codex");
    Arc::new(CodexProvider::new(executable))
}

/// A provider that only prints `line` and exits with `code`.
fn printing_provider(root: &Path, name: &str, line: &str, code: i32) -> Arc<CodexProvider> {
    let executable = StagedProvider::new(scripted_peer("bytebite-code-scripted-codex"))
        .rule(Rule::launch(&[]).stdout(line).exit(code))
        .stage(root, name);
    Arc::new(CodexProvider::new(executable))
}

struct PidGuard {
    pid: u32,
    birth: String,
}
impl PidGuard {
    fn new(pid: u32) -> Self {
        Self {
            pid,
            birth: process_birth(pid),
        }
    }
}
impl Drop for PidGuard {
    fn drop(&mut self) {
        if alive(self.pid) && process_birth(self.pid) == self.birth {
            kill_process(self.pid);
        }
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn shutdown_reaps_a_version_probe_and_its_child_without_touching_unrelated_work() {
    let root = TempDir::new().unwrap();
    let sentinel = Bystander::start(&scripted_peer("bytebite-code-scripted-codex"), 30);
    let engine = Engine::open(
        PathBuf::new(),
        hanging_version(root.path()),
        root.path().join("store"),
    );
    engine.start_provider_checks();
    wait(|| pid_written(&root.path().join("version-child.pid"))).await;
    let parent_pid: u32 = std::fs::read_to_string(root.path().join("version-parent.pid"))
        .unwrap()
        .parse()
        .unwrap();
    let child_pid: u32 = std::fs::read_to_string(root.path().join("version-child.pid"))
        .unwrap()
        .parse()
        .unwrap();
    let _guards = (PidGuard::new(parent_pid), PidGuard::new(child_pid));
    assert!(alive(child_pid));
    // The fixture's own check that its child escaped: Windows has no process
    // group a test can read, and its child leaves with CREATE_NEW_PROCESS_GROUP.
    #[cfg(unix)]
    {
        let group = |pid: u32| {
            std::process::Command::new("/bin/ps")
                .args(["-p", &pid.to_string(), "-o", "pgid="])
                .output()
                .unwrap()
                .stdout
        };
        assert_ne!(
            group(parent_pid),
            group(child_pid),
            "fixture child did not leave the parent process group"
        );
    }
    let db = rusqlite::Connection::open(root.path().join("store/history.sqlite3")).unwrap();
    let owner: String = db
        .query_row("SELECT provider_instance FROM owned_runtimes", [], |row| {
            row.get(0)
        })
        .unwrap();
    assert_eq!(owner, "default");
    drop(db);
    timeout(Duration::from_secs(5), engine.shutdown())
        .await
        .expect("shutdown did not finish");
    assert!(
        !alive(child_pid),
        "version probe child survived shutdown: {:?}",
        process_state(child_pid)
    );
    assert!(
        !alive(parent_pid),
        "version probe parent survived shutdown: {:?}",
        process_state(parent_pid)
    );
    assert!(alive(sentinel.id()), "unrelated process was terminated");
    let db = rusqlite::Connection::open(root.path().join("store/history.sqlite3")).unwrap();
    let owned: u32 = db
        .query_row("SELECT count(*) FROM owned_runtimes", [], |row| row.get(0))
        .unwrap();
    assert_eq!(owned, 0);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn superseded_version_probe_remains_owned_until_shutdown_joins_cleanup() {
    let root = TempDir::new().unwrap();
    let control = root.path().join("primary");
    let provider = provider_after(
        root.path(),
        "primary",
        "ordinary",
        Some(
            Rule::launch(&["--version"])
                .unless_file(control.join("first-started"))
                .touch(control.join("first-started"))
                .hold_detached_child(control.join("first-child.pid"), 30)
                .exit(0),
        ),
    );
    let engine = Engine::open(PathBuf::new(), provider, root.path().join("store"));
    engine.start_provider_checks();
    wait(|| pid_written(&control.join("first-child.pid"))).await;
    let child_pid: u32 = std::fs::read_to_string(control.join("first-child.pid"))
        .unwrap()
        .parse()
        .unwrap();
    let _guard = PidGuard::new(child_pid);
    assert!(alive(child_pid));
    assert!(
        engine
            .dispatch(Command::RecheckProvider {
                command_id: "supersede".into(),
                provider_instance: "default".into()
            })
            .accepted
    );
    timeout(Duration::from_secs(5), engine.shutdown())
        .await
        .expect("shutdown did not join superseded check");
    assert!(
        !alive(child_pid),
        "superseded version child survived shutdown"
    );
    let db = rusqlite::Connection::open(root.path().join("store/history.sqlite3")).unwrap();
    let owned: u32 = db
        .query_row("SELECT count(*) FROM owned_runtimes", [], |row| row.get(0))
        .unwrap();
    assert_eq!(owned, 0);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn version_timeout_reaps_the_detached_child_before_reporting_failure() {
    let root = TempDir::new().unwrap();
    let sentinel = Bystander::start(&scripted_peer("bytebite-code-scripted-codex"), 30);
    let engine = Engine::open(
        PathBuf::new(),
        hanging_version(root.path()),
        root.path().join("store"),
    );
    engine.start_provider_checks();
    wait(|| pid_written(&root.path().join("version-child.pid"))).await;
    let child_pid: u32 = std::fs::read_to_string(root.path().join("version-child.pid"))
        .unwrap()
        .parse()
        .unwrap();
    let _guard = PidGuard::new(child_pid);
    timeout(Duration::from_secs(16), async {
        while check(&engine, "default").error.is_none() {
            sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .expect("version timeout did not settle");
    assert!(
        check(&engine, "default")
            .error
            .unwrap()
            .contains("timed out")
    );
    assert!(
        !alive(child_pid),
        "version probe child survived timeout: {:?}",
        process_state(child_pid)
    );
    assert!(alive(sentinel.id()), "unrelated process was terminated");
    engine.shutdown().await;
    let db = rusqlite::Connection::open(root.path().join("store/history.sqlite3")).unwrap();
    let owned: u32 = db
        .query_row("SELECT count(*) FROM owned_runtimes", [], |row| row.get(0))
        .unwrap();
    assert_eq!(owned, 0);
}

// On Windows nothing outlives the host: the Job Object ends the probe when the
// crashed host's handle to it closes, so there is no surviving work for
// recovery to find, which this test starts from.
#[cfg(target_os = "macos")]
#[test]
fn crashed_host_recovers_the_owned_version_probe() {
    use std::os::unix::process::ExitStatusExt;
    if let Some(root) = std::env::var_os("BYTEBITE_CODE_VERSION_CRASH_FIXTURE") {
        let root = PathBuf::from(root);
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .enable_all()
            .build()
            .unwrap();
        runtime.block_on(async {
            let engine = Engine::open(
                root.join("workspace"),
                hanging_version(&root),
                root.join("store"),
            );
            engine.start_provider_checks();
            wait(|| pid_written(&root.join("version-child.pid"))).await;
            let db = rusqlite::Connection::open(root.join("store/history.sqlite3")).unwrap();
            let count: u32 = db
                .query_row("SELECT count(*) FROM owned_runtimes", [], |row| row.get(0))
                .unwrap();
            assert_eq!(count, 1);
            unsafe {
                libc::kill(libc::getpid(), libc::SIGKILL);
            }
            loop {
                std::thread::park();
            }
        });
        unreachable!();
    }
    let root = TempDir::new().unwrap();
    std::fs::create_dir(root.path().join("workspace")).unwrap();
    let sentinel = Bystander::start(&scripted_peer("bytebite-code-scripted-codex"), 30);
    let status = std::process::Command::new(std::env::current_exe().unwrap())
        .args([
            "--exact",
            "crashed_host_recovers_the_owned_version_probe",
            "--nocapture",
        ])
        .env("BYTEBITE_CODE_VERSION_CRASH_FIXTURE", root.path())
        .status()
        .unwrap();
    assert_eq!(status.signal(), Some(libc::SIGKILL));
    let child_pid: u32 = std::fs::read_to_string(root.path().join("version-child.pid"))
        .unwrap()
        .parse()
        .unwrap();
    let _guard = PidGuard::new(child_pid);
    assert!(
        alive(child_pid),
        "fixture did not retain the owned process after host loss"
    );
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();
    runtime.block_on(async {
        let provider = Arc::new(CodexProvider::new(root.path().join("hanging-codex")));
        let engine = Engine::open(
            root.path().join("workspace"),
            provider,
            root.path().join("store"),
        );
        wait(|| engine.subscribe().snapshot.runtime_recovery_error.is_none()).await;
        assert!(
            !alive(child_pid),
            "recovery left the version child alive: {:?}",
            process_state(child_pid)
        );
        assert!(alive(sentinel.id()), "recovery terminated unrelated work");
        let db = rusqlite::Connection::open(root.path().join("store/history.sqlite3")).unwrap();
        let count: u32 = db
            .query_row("SELECT count(*) FROM owned_runtimes", [], |row| row.get(0))
            .unwrap();
        assert_eq!(count, 0);
        drop(db);
        engine.shutdown().await;
    });
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn nonzero_version_exit_is_not_treated_as_success() {
    let root = TempDir::new().unwrap();
    let engine = Engine::open(
        PathBuf::new(),
        printing_provider(root.path(), "bad-codex", "codex-cli 0.167.0", 13),
        root.path().join("store"),
    );
    engine.start_provider_checks();
    wait(|| check(&engine, "default").error.is_some()).await;
    assert!(
        check(&engine, "default")
            .error
            .unwrap()
            .contains("Could not determine Codex version")
    );
    assert!(check(&engine, "default").availability.is_none());
    engine.shutdown().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn oversized_version_output_is_rejected_and_cleaned_up() {
    let root = TempDir::new().unwrap();
    let engine = Engine::open(
        PathBuf::new(),
        printing_provider(root.path(), "noisy-codex", &"x".repeat(70000), 0),
        root.path().join("store"),
    );
    engine.start_provider_checks();
    wait(|| check(&engine, "default").error.is_some()).await;
    assert!(
        check(&engine, "default")
            .error
            .unwrap()
            .contains("exceeds 64 KiB")
    );
    engine.shutdown().await;
    let db = rusqlite::Connection::open(root.path().join("store/history.sqlite3")).unwrap();
    let owned: u32 = db
        .query_row("SELECT count(*) FROM owned_runtimes", [], |row| row.get(0))
        .unwrap();
    assert_eq!(owned, 0);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn missing_version_executable_is_explained_and_cleaned_up() {
    let root = TempDir::new().unwrap();
    let engine = Engine::open(
        PathBuf::new(),
        // Named as the platform names a program: on Windows only an `.exe`
        // is one, and a path without it is refused for that before it is looked for.
        Arc::new(CodexProvider::new(staged_executable(
            root.path(),
            "missing-codex",
        ))),
        root.path().join("store"),
    );
    engine.start_provider_checks();
    wait(|| check(&engine, "default").error.is_some()).await;
    assert_eq!(
        check(&engine, "default").failure,
        Some(bytebite_code_contracts::ProviderCheckFailure::Missing)
    );
    assert!(
        check(&engine, "default")
            .error
            .unwrap()
            .contains("Codex is not available")
    );
    engine.shutdown().await;
    let db = rusqlite::Connection::open(root.path().join("store/history.sqlite3")).unwrap();
    let owned: u32 = db
        .query_row("SELECT count(*) FROM owned_runtimes", [], |row| row.get(0))
        .unwrap();
    assert_eq!(owned, 0);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn startup_checks_without_workspace_and_failure_can_be_retried() {
    let root = TempDir::new().unwrap();
    let control = root.path().join("primary");
    let provider = provider(root.path(), "primary", "setup");
    std::fs::write(control.join("protocol-ready"), "yes").unwrap();
    let engine = Engine::open(PathBuf::new(), provider, root.path().join("store"));
    engine.start_provider_checks();
    wait(|| check(&engine, "default").error.is_some()).await;
    let failed = check(&engine, "default");
    assert_eq!(
        failed.failure,
        Some(bytebite_code_contracts::ProviderCheckFailure::SignedOut)
    );
    assert!(failed.error.unwrap().contains("not signed in"));
    assert!(failed.availability.is_none());
    assert_eq!(engine.snapshot().draft.unwrap().workspace, "");
    assert_passive(&control);
    std::fs::write(control.join("auth-ready"), "yes").unwrap();
    let retry = Command::RecheckProvider {
        command_id: "retry".into(),
        provider_instance: "default".into(),
    };
    let receipt = engine.dispatch(retry.clone());
    assert!(receipt.accepted, "{receipt:?}");
    assert_eq!(engine.dispatch(retry), receipt);
    wait(|| check(&engine, "default").availability.is_some()).await;
    let ready = check(&engine, "default");
    assert!(!ready.checking && ready.error.is_none());
    assert_eq!(ready.availability.unwrap().models[0].id, "scripted-model");
    let setup = engine.snapshot().draft.unwrap();
    assert_eq!(setup.selection.unwrap().model, "scripted-model");
    assert_eq!(setup.workspace, "");
    engine.start_provider_checks();
    // A successful check starts a separate usage reader. Wait until its
    // request identifies that process before shutdown can interrupt it.
    wait(|| {
        methods(&control)
            .iter()
            .any(|m| m == "account/rateLimits/read")
    })
    .await;
    engine.shutdown().await;
    assert_passive(&control);
    let spawns = check_spawns(&control);
    assert_eq!(
        spawns.len(),
        2,
        "startup or duplicate receipt caused another check"
    );
    let version_cwds = std::fs::read_to_string(control.join("version-cwds.txt")).unwrap();
    let version_cwds: Vec<_> = version_cwds.lines().collect();
    assert_eq!(version_cwds.len(), spawns.len());
    for (row, version_cwd) in spawns.into_iter().zip(version_cwds) {
        let cwd = PathBuf::from(row["value"]["cwd"].as_str().unwrap());
        assert_eq!(
            version_cwd,
            cwd.to_string_lossy(),
            "version and app-server used different working directories"
        );
        assert!(
            !cwd.exists(),
            "neutral check directory was not removed: {cwd:?}"
        );
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn workspace_change_and_instance_recheck_fence_old_and_other_results() {
    let root = TempDir::new().unwrap();
    let alpha_dir = root.path().join("alpha");
    let beta_dir = root.path().join("beta");
    let alpha = provider(root.path(), "alpha", "setup-hold");
    let beta = provider(root.path(), "beta", "ordinary");
    let mut providers = ProviderRegistry::new("alpha-id", alpha).unwrap();
    providers.register("beta-id", beta).unwrap();
    let engine = Engine::open_with_registry(PathBuf::new(), providers, root.path().join("store"));
    engine.start_provider_checks();
    wait(|| {
        records(&alpha_dir)
            .iter()
            .any(|row| row["stage"] == "setup-held")
            && check(&engine, "beta-id").availability.is_some()
    })
    .await;
    assert!(check(&engine, "alpha-id").checking);
    let beta = check(&engine, "beta-id");
    std::fs::write(alpha_dir.join("setup-ready"), "yes").unwrap();
    // RecheckProvider supersedes the hung check without touching beta-id.
    assert!(
        engine
            .dispatch(Command::RecheckProvider {
                command_id: "settings-change-alpha".into(),
                provider_instance: "alpha-id".into()
            })
            .accepted
    );
    wait(|| {
        !check(&engine, "alpha-id").checking && check(&engine, "alpha-id").availability.is_some()
    })
    .await;
    assert_eq!(check(&engine, "beta-id"), beta);
    assert_eq!(
        engine.snapshot().draft.unwrap().selection.unwrap().model,
        "scripted-model"
    );
    // Switching workspace reuses the cached check without spawning another CLI inspection.
    let workspace = root.path().join("selected-workspace");
    std::fs::create_dir(&workspace).unwrap();
    assert!(
        engine
            .dispatch(Command::Configure {
                command_id: "workspace-changed".into(),
                workspace: workspace.to_string_lossy().into(),
                model: None,
                effort: None,
                project_id: None,
                modes: vec![],
                provider_instance: None,
            })
            .accepted
    );
    assert!(!engine.snapshot().draft.unwrap().checking);
    assert_eq!(
        engine.snapshot().draft.unwrap().selection.unwrap().model,
        "scripted-model"
    );
    assert_eq!(check(&engine, "beta-id"), beta);
    assert!(
        !engine
            .dispatch(Command::RecheckProvider {
                command_id: "missing".into(),
                provider_instance: "missing".into()
            })
            .accepted
    );
    for dir in [&alpha_dir, &beta_dir] {
        wait(|| methods(dir).iter().any(|m| m == "account/rateLimits/read")).await;
    }
    engine.shutdown().await;
    assert_passive(&alpha_dir);
    assert_passive(&beta_dir);
    assert_eq!(check_spawns(&beta_dir).len(), 1);
    let spawns = check_spawns(&alpha_dir);
    assert_eq!(spawns.len(), 2);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn recheck_does_not_interrupt_a_bound_active_turn() {
    let root = TempDir::new().unwrap();
    let control = root.path().join("primary");
    let provider = provider(root.path(), "primary", "ordinary");
    let engine = Engine::open(root.path().into(), provider, root.path().join("store"));
    engine.start_provider_checks();
    wait(|| {
        engine
            .snapshot()
            .draft
            .as_ref()
            .is_some_and(|setup| setup.selection.is_some())
    })
    .await;
    let start = engine.dispatch(Command::StartSession {
        command_id: "start".into(),
        text: "scripted".into(),
        expected_draft_revision: None,
    });
    assert!(start.accepted, "{start:?}");
    let session = start.session_id.unwrap();
    wait(|| {
        records(&control)
            .iter()
            .any(|row| row["stage"] == "turn-started")
    })
    .await;
    assert!(
        engine
            .dispatch(Command::RecheckProvider {
                command_id: "changed".into(),
                provider_instance: "default".into()
            })
            .accepted
    );
    wait(|| {
        !check(&engine, "default").checking && check(&engine, "default").availability.is_some()
    })
    .await;
    assert_eq!(
        engine.detail(&session).unwrap().session.turns[0].status,
        TurnStatus::Working
    );
    std::fs::write(control.join("continue"), "release").unwrap();
    wait(|| engine.detail(&session).unwrap().session.turns[0].status == TurnStatus::Completed)
        .await;
    engine.shutdown().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn older_version_accepts_work_and_refreshes_the_catalog() {
    let root = TempDir::new().unwrap();
    let control = root.path().join("primary");
    let provider = provider(root.path(), "primary", "ordinary");
    let engine = Engine::open(root.path().into(), provider, root.path().join("store"));
    engine.start_provider_checks();
    wait(|| {
        engine
            .snapshot()
            .draft
            .is_some_and(|setup| setup.selection.is_some())
    })
    .await;
    std::fs::write(control.join("older-version"), "yes").unwrap();
    let receipt = engine.dispatch(Command::StartSession {
        command_id: "send-on-older-release".into(),
        text: "first message".into(),
        expected_draft_revision: None,
    });
    assert!(receipt.accepted, "{receipt:?}");
    wait(|| {
        check(&engine, "default")
            .availability
            .is_some_and(|available| {
                available.version == "codex-cli 0.166.0"
                    && matches!(
                        available.compatibility,
                        bytebite_code_contracts::ProviderCompatibility::Unsupported { .. }
                    )
            })
            && engine
                .snapshot()
                .draft
                .is_some_and(|setup| setup.selection.is_some())
    })
    .await;
    engine.shutdown().await;
}
