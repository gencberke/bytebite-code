// Both tests swap the provider the search finds by re-pointing a symlink,
// which Windows lets a test create only with a privilege it cannot count on;
// the held catalog is a Python proxy, which Windows does not have.
#![cfg(target_os = "macos")]
use bytebite_code_codex::{CodexProvider, ExecutableSearch};
use bytebite_code_contracts::ModelSelection;
use bytebite_code_provider::Provider;
use bytebite_code_provider_test_support::execution::StartRequest;
use bytebite_code_provider_test_support::liveness::process_alive as alive;
use std::{
    os::unix::fs::{PermissionsExt, symlink},
    path::{Path, PathBuf},
    time::Duration,
};
use tempfile::TempDir;
use tokio::{
    sync::mpsc,
    time::{sleep, timeout},
};

fn peer(root: &Path, name: &str, hold: bool) -> PathBuf {
    let control = root.join(name);
    std::fs::create_dir_all(&control).unwrap();
    let executable = control.join("codex");
    let current = std::env::current_exe().unwrap();
    let parent = current.parent().unwrap();
    let binary = [
        parent.join("bytebite-code-scripted-codex"),
        parent.join("../bytebite-code-scripted-codex"),
    ]
    .into_iter()
    .find(|path| path.is_file())
    .expect("scripted peer beside test build")
    .canonicalize()
    .unwrap();
    // Only the external peer's catalog response is gated. The production
    // provider, normal executable search and real runtime transport stay intact.
    let script = format!(
        r#"#!/usr/bin/python3
import os, sys, subprocess, threading, json, time
from pathlib import Path
control = Path({control:?})
peer = {binary:?}
os.environ['BYTEBITE_CODE_CODEX_CONTROL_DIR'] = str(control)
os.environ['BYTEBITE_CODE_CODEX_SCENARIO'] = 'ordinary'
if '--version' in sys.argv:
    os.execv(peer, [peer] + sys.argv[1:])
p = subprocess.Popen([peer] + sys.argv[1:], stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.DEVNULL)
def forward():
    for line in sys.stdin.buffer:
        try:
            p.stdin.write(line)
            p.stdin.flush()
        except BrokenPipeError:
            return
threading.Thread(target=forward, daemon=True).start()
for line in p.stdout:
    message = json.loads(line)
    if {hold} and message.get('id') == 'bytebite-code:models:0' and 'result' in message:
        (control / 'catalog-waiting').write_text('ready')
        while not (control / 'release-catalog').exists():
            time.sleep(.005)
    sys.stdout.buffer.write(line)
    sys.stdout.buffer.flush()
"#,
        control = control.to_string_lossy(),
        binary = binary.to_string_lossy(),
        hold = if hold { "True" } else { "False" }
    );
    std::fs::write(&executable, script).unwrap();
    std::fs::set_permissions(&executable, std::fs::Permissions::from_mode(0o755)).unwrap();
    executable
}
fn records(path: &Path) -> Vec<serde_json::Value> {
    std::fs::read_to_string(path)
        .unwrap_or_default()
        .split_inclusive('\n')
        .filter(|line| line.ends_with('\n'))
        .map(|line| serde_json::from_str(line).unwrap())
        .collect()
}

struct InspectionTask(
    tokio::task::JoinHandle<Result<bytebite_code_contracts::ProviderAvailability, String>>,
);
impl Drop for InspectionTask {
    fn drop(&mut self) {
        self.0.abort();
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn older_inspection_cannot_replace_a_newer_success_or_resurrect_a_newer_failure() {
    let mut failures = vec![];
    for newer_succeeds in [true, false] {
        let dir = TempDir::new().unwrap();
        let root = dir.path().canonicalize().unwrap();
        std::fs::create_dir(root.join("search")).unwrap();
        std::fs::create_dir(root.join("workspace")).unwrap();
        let older_path = peer(&root, "older", true);
        let newer_path = peer(&root, "newer", false);
        let link = root.join("search/codex");
        symlink(&older_path, &link).unwrap();
        let mut provider = CodexProvider::installed(ExecutableSearch::new(
            vec![root.join("search")],
            None,
            vec![],
        ));
        let trace = root.join("trace/codex.jsonl");
        provider.trace_dir = Some(root.join("trace"));
        let older_provider = provider.clone();
        let older_workspace = root.join("workspace");
        let mut older = InspectionTask(tokio::spawn(async move {
            older_provider.inspect(older_workspace, None).await
        }));
        // Both inspections run as independent callers. The guard aborts the
        // older task on assertion/timeout so its owned runtime is also dropped.
        timeout(Duration::from_secs(5), async {
            loop {
                tokio::select! {
                    result = &mut older.0 => panic!("older inspection finished before its gate: {result:?}"),
                    _ = sleep(Duration::from_millis(5)) => {
                        if root.join("older/catalog-waiting").exists() { break; }
                    }
                }
            }
        }).await.unwrap_or_else(|_| panic!("older peer did not reach catalog: trace={:?}, peer={:?}", records(&trace), records(&root.join("older/peer.jsonl"))));
        std::fs::remove_file(&link).unwrap();
        if newer_succeeds {
            symlink(&newer_path, &link).unwrap();
        }
        // A fresh retry must finish without waiting for the older held RPC.
        let newer = timeout(
            Duration::from_secs(5),
            provider.inspect(root.join("workspace"), None),
        )
        .await
        .unwrap();
        assert_eq!(newer.is_ok(), newer_succeeds);
        std::fs::write(root.join("older/release-catalog"), "release").unwrap();
        let older_result = timeout(Duration::from_secs(5), &mut older.0)
            .await
            .unwrap()
            .unwrap()
            .unwrap();
        assert_eq!(older_result.executable, older_path.to_string_lossy());
        let inspections = records(&trace)
            .iter()
            .filter(|r| r["direction"] == "spawn")
            .count();
        for profile in ["older", "newer"] {
            std::fs::write(root.join(profile).join("continue"), "release").unwrap();
        }
        let (_control, rx) = mpsc::unbounded_channel();
        let (events, _received) = mpsc::unbounded_channel();
        let result = timeout(
            Duration::from_secs(5),
            StartRequest {
                skills: Vec::new(),
                attachments: vec![],
                work_modes: None,
                workspace: root.join("workspace"),
                text: "discovery fixture".into(),
                conversation_reference: None,

                runtime_registry: None,
                model_selection: ModelSelection {
                    provider: "Codex".into(),
                    model: "scripted-model".into(),
                    effort: Some("low".into()),
                    modes: vec![],
                },
            }
            .run(&provider, rx, events),
        )
        .await
        .unwrap();
        let log = records(&trace);
        let spawns: Vec<_> = log.iter().filter(|r| r["direction"] == "spawn").collect();
        let work_executable = if spawns.len() > inspections {
            spawns.last().unwrap()["message"]["executable"].clone()
        } else {
            serde_json::Value::Null
        };
        let newer_work = records(&root.join("newer/peer.jsonl"))
            .iter()
            .any(|r| r["stage"] == "turn-started");
        let contents = std::fs::read_to_string(root.join("workspace/ordinary.txt")).ok();
        let pids: Vec<_> = log
            .iter()
            .filter(|r| r["direction"] == "spawn" || r["direction"] == "owned-child")
            .filter_map(|r| r["message"]["pid"].as_u64().map(|pid| pid as u32))
            .collect();
        timeout(Duration::from_secs(3), async {
            while pids.iter().any(|pid| alive(*pid)) {
                sleep(Duration::from_millis(5)).await;
            }
        })
        .await
        .unwrap();
        let passed = if newer_succeeds {
            result.is_ok()
                && work_executable == serde_json::json!(newer_path)
                && newer_work
                && contents.as_deref() == Some("ordinary\n")
        } else {
            result
                .as_ref()
                .is_err_and(|error| error.contains("Codex is not available"))
                && work_executable.is_null()
                && contents.is_none()
        };
        println!(
            "{}",
            serde_json::json!({"newerSucceeds":newer_succeeds,"newerInspection":newer,"workExecutable":work_executable,"runResult":result,"newerPeerStartedWork":newer_work,"diskContents":contents,"ownedPids":pids,"ownedProcessesGone":true,"passed":passed})
        );
        if !passed {
            failures.push(newer_succeeds);
        }
    }
    assert!(
        failures.is_empty(),
        "stale executable selection after newer inspection: {failures:?}"
    );
}

#[tokio::test(flavor = "current_thread")]
async fn accepted_turn_keeps_its_executable_when_the_next_draft_inspection_fails() {
    let dir = TempDir::new().unwrap();
    let root = dir.path().canonicalize().unwrap();
    std::fs::create_dir(root.join("search")).unwrap();
    std::fs::create_dir(root.join("workspace")).unwrap();
    let executable = peer(&root, "accepted", false);
    let link = root.join("search/codex");
    symlink(&executable, &link).unwrap();
    let provider = CodexProvider::installed(ExecutableSearch::new(
        vec![root.join("search")],
        None,
        vec![],
    ));
    provider
        .inspect(root.join("workspace"), None)
        .await
        .unwrap();
    // Capture occurs synchronously during acceptance, before run() can first poll.
    let accepted = provider.for_turn();
    std::fs::remove_file(link).unwrap();
    assert!(
        provider
            .inspect(root.join("workspace"), None)
            .await
            .is_err()
    );
    std::fs::write(root.join("accepted/continue"), "release").unwrap();
    let (_control, rx) = mpsc::unbounded_channel();
    let (events, mut received) = mpsc::unbounded_channel();
    timeout(
        Duration::from_secs(5),
        StartRequest {
            skills: Vec::new(),
            attachments: vec![],
            work_modes: None,
            workspace: root.join("workspace"),
            text: "accepted before next draft".into(),
            conversation_reference: None,

            runtime_registry: None,
            model_selection: ModelSelection {
                provider: "Codex".into(),
                model: "scripted-model".into(),
                effort: Some("low".into()),
                modes: vec![],
            },
        }
        .run(accepted.as_ref(), rx, events),
    )
    .await
    .unwrap()
    .unwrap();
    let mut completed = false;
    while let Ok(event) = received.try_recv() {
        if matches!(
            event,
            bytebite_code_provider::protocol::ProviderEvent::Terminal {
                outcome: bytebite_code_provider::protocol::Outcome::Completed
            }
        ) {
            completed = true;
        }
    }
    assert!(completed);
    assert_eq!(
        std::fs::read_to_string(root.join("workspace/ordinary.txt")).unwrap(),
        "ordinary\n"
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn inspect_waits_for_online_models_cache_refresh_after_cli_upgrade() {
    let dir = TempDir::new().unwrap();
    let root = dir.path().canonicalize().unwrap();
    let workspace = root.join("workspace");
    let home = root.join("codex-home");
    std::fs::create_dir_all(&workspace).unwrap();
    std::fs::create_dir_all(&home).unwrap();
    let cache = home.join("models_cache.json");
    std::fs::write(
        &cache,
        r#"{"fetched_at":"2026-12-20T00:00:00Z","client_version":"0.178.0","models":[]}"#,
    )
    .unwrap();

    // Scripted Codex binary simulating `codex app-server`: returns the stale on-disk
    // catalog on the first `model/list`, writes the refreshed `models_cache.json`
    // asynchronously for the new CLI version, and returns the updated model list on
    // the subsequent `model/list`.
    let executable = root.join("codex");
    let script = format!(
        r#"#!/usr/bin/python3
import json, sys, threading, time
from pathlib import Path

if "--version" in sys.argv:
    print("codex-cli 0.179.0")
    sys.exit(0)

cache = Path({cache:?})
refreshed = threading.Event()

def write_refreshed_cache():
    time.sleep(0.08)
    cache.write_text(json.dumps({{
        "fetched_at": "2026-12-21T21:30:00Z",
        "client_version": "0.179.0",
        "models": [],
    }}))
    refreshed.set()

for raw in sys.stdin:
    msg = json.loads(raw)
    msg_id = msg.get("id")
    method = msg.get("method")
    if msg_id is None:
        continue
    if method == "initialize":
        result = {{"userAgent": "codex-scripted"}}
    elif method == "account/read":
        result = {{"account": {{"email": "test@example.com"}}}}
    elif method == "config/read":
        result = {{"config": {{
            "approval_policy": "on-request",
            "approvals_reviewer": "user",
            "sandbox_mode": "workspace-write",
        }}}}
    elif method == "model/list":
        if not refreshed.is_set():
            threading.Thread(target=write_refreshed_cache, daemon=True).start()
            data = [
                {{
                    "model": "gpt-old",
                    "displayName": "GPT Old",
                    "supportedReasoningEfforts": [{{"reasoningEffort": "medium"}}],
                    "defaultReasoningEffort": "medium",
                    "isDefault": True,
                }},
                {{
                    "model": "gpt-no-effort",
                    "displayName": "GPT No Effort",
                    "supportedReasoningEfforts": [],
                    "isDefault": False,
                }},
            ]
        else:
            data = [
                {{
                    "model": "gpt-old",
                    "displayName": "GPT Old",
                    "supportedReasoningEfforts": [{{"reasoningEffort": "medium"}}],
                    "defaultReasoningEffort": "medium",
                    "isDefault": True,
                }},
                {{
                    "model": "gpt-new",
                    "displayName": "GPT New",
                    "supportedReasoningEfforts": [
                        {{"reasoningEffort": "low"}},
                        {{"reasoningEffort": "medium"}},
                        {{"reasoningEffort": "high"}},
                    ],
                    "isDefault": False,
                }},
            ]
        result = {{"data": data, "nextCursor": None}}
    else:
        result = {{}}
    sys.stdout.write(json.dumps({{"id": msg_id, "result": result}}) + "\n")
    sys.stdout.flush()
"#,
        cache = cache.to_string_lossy(),
    );
    std::fs::write(&executable, script).unwrap();
    std::fs::set_permissions(&executable, std::fs::Permissions::from_mode(0o755)).unwrap();

    let provider = CodexProvider::new(executable).with_home(home);
    let availability = timeout(Duration::from_secs(5), provider.inspect(workspace, None))
        .await
        .unwrap()
        .unwrap();
    let ids: Vec<_> = availability.models.iter().map(|m| m.id.as_str()).collect();
    assert_eq!(ids, ["gpt-old", "gpt-new"]);
    assert_eq!(availability.models[1].default_effort, "medium");
}
