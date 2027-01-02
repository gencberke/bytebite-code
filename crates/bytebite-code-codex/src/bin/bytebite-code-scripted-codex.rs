// The staged-provider sidecar every scripted peer applies first; included by
// path because this peer's crate does not depend on the test support.
#[allow(dead_code)]
#[path = "../../../bytebite-code-provider-test-support/src/staged_launch.rs"]
mod staged_launch;

use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, BTreeSet, HashMap},
    fs::OpenOptions,
    io::Write,
    path::PathBuf,
    process::Stdio,
    time::Duration,
};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};

/// The `streamed` scenario's agent-message deltas; the first is the shared partial text.
const STREAMED_CHUNKS: [&str; 3] = [
    "Codex peer is working.",
    " Second streamed chunk.",
    " Third streamed chunk.",
];
const REPORTED_FAILURE: &str = "Scripted Codex reported a failure: fixture usage limit";
const SILENT_EXIT_CODE: i32 = 37;

async fn send(message: Value) {
    let mut out = tokio::io::stdout();
    out.write_all(format!("{message}\n").as_bytes())
        .await
        .unwrap();
    out.flush().await.unwrap();
    let dir = PathBuf::from(std::env::var_os("BYTEBITE_CODE_CODEX_CONTROL_DIR").unwrap());
    journal(&dir, "sent", message);
}
fn journal(dir: &std::path::Path, stage: &str, value: Value) {
    let mut f = OpenOptions::new()
        .create(true)
        .append(true)
        .open(dir.join("peer.jsonl"))
        .unwrap();
    let line = format!(
        "{}\n",
        json!({"pid":std::process::id(),"stage":stage,"value":value})
    );
    f.write_all(line.as_bytes()).unwrap();
}
fn token_counts(input: u32, output: u32) -> Value {
    json!({
        "inputTokens": input, "cachedInputTokens": input / 10,
        "outputTokens": output, "reasoningOutputTokens": output / 2,
        "totalTokens": input + output
    })
}

async fn usage(thread: &str, turn: &str, total: (u32, u32), last: (u32, u32)) {
    notify(
        "thread/tokenUsage/updated",
        json!({
            "threadId": thread, "turnId": turn, "tokenUsage": {
                "total": token_counts(total.0, total.1),
                "last": token_counts(last.0, last.1),
                "modelContextWindow": 1000
            }
        }),
    )
    .await;
}

async fn external_tools(thread: &str, turn: &str, completed: bool) {
    let method = if completed {
        "item/completed"
    } else {
        "item/started"
    };
    let mut successful = json!({
        "id":"mcp-ok","type":"mcpToolCall","server":"docs","tool":"lookup",
        "arguments":{"section":"History"},
        "status":if completed { "completed" } else { "inProgress" }
    });
    let mut failed = json!({
        "id":"mcp-error","type":"mcpToolCall","server":"docs","tool":"read_page",
        "arguments":{"path":"/missing"},
        "status":if completed { "failed" } else { "inProgress" }
    });
    let mut web = json!({
        "id":"web","type":"webSearch","query":"local documentation",
        "action":{"type":"search","queries":["local documentation","release notes"]}
    });
    let mut chain = json!({
        "id":"chain","type":"commandExecution","cwd":"/work","commandActions":[],
        "command":"/bin/zsh -lc 'cd app && git status --short; pnpm test 2>&1 | tail -20'",
        "status":if completed { "failed" } else { "inProgress" }
    });
    if completed {
        chain["exitCode"] = json!(2);
        chain["durationMs"] = json!(65_400);
        chain["aggregatedOutput"] =
            json!("Fetching 10%\rFetching 60%\rFetching 100%\n\u{1b}[31mFAIL\u{1b}[0m one test\n");
        successful["result"] = json!({
            "content":[{"type":"text","text":"History reference found"}],
            "_meta":{"internal":"fixture protocol metadata"}
        });
        failed["error"] = json!({"message":"Page not found"});
        web["results"] = json!([{"title":"Manual","url":"https://example.invalid/manual"}]);
    }
    for item in [successful, failed, web, chain] {
        notify(method, json!({"threadId":thread,"turnId":turn,"item":item})).await;
    }
}

async fn notify(method: &str, mut params: Value) {
    if method == "item/started" {
        params["startedAtMs"] = json!(0);
    }
    if method == "item/completed" {
        params["startedAtMs"] = json!(0);
        params["completedAtMs"] = json!(1);
    }
    send(json!({"method":method,"params":params})).await;
}
fn item(id: &str, kind: &str, workspace: &std::path::Path, status: &str) -> Value {
    match kind {
        "agentMessage" => {
            json!({"id":id,"type":kind,"text":if status=="completed"{"Codex peer finished."}else{""}})
        }
        "fileChange" => {
            let mut changes = vec![
                json!({"path":workspace.join("approved.txt"),"kind":{"type":"add"},"diff":"approved\n"}),
            ];
            if id == "approval-work" {
                changes.push(json!({"path":workspace.join("updated.txt"),"kind":{"type":"update","move_path":null},"diff":"--- a/updated.txt\n+++ b/updated.txt\n@@ -1,2 +1,2 @@\n--- count\n+++ count\n keep\n@@ -8 +8 @@\n-old last\n+new last\n"}));
                changes.push(json!({"path":workspace.join("deleted.txt"),"kind":{"type":"delete"},"diff":"+++ old content\n"}));
            }
            json!({"id":id,"type":kind,"status":status,"changes":changes})
        }
        _ => {
            json!({"id":id,"type":"commandExecution","command":"sh scripts/read-fixture.sh --write","cwd":workspace,"status":status,"commandActions":[],"aggregatedOutput":if status=="completed"{json!("fixture was read")}else{Value::Null},"exitCode":if status=="completed"{json!(0)}else{Value::Null}})
        }
    }
}
// The whole Item and the incremental delivery converge on the same reply.
fn stream_reply(done: bool, partial_tail: bool) -> Value {
    let page = |letter: &str| format!("{}\n", letter.repeat(63)).repeat(256);
    if partial_tail {
        let tail = if done { "AEF" } else { "A" };
        let text = page("C").repeat(32) + tail;
        return json!({"id":"assistant","type":"agentMessage","text":text});
    }
    let mut text = page("A") + &page("B") + &page("C").repeat(38);
    if done {
        text += &page("E");
        text += &page("F");
    }
    json!({"id":"assistant","type":"agentMessage","text":text})
}

fn large_file_change(workspace: &std::path::Path) -> Value {
    let unicode = "🙂Türkçe_日本語".repeat(500);
    let new_line = |i| {
        if i == 4000 {
            unicode.clone()
        } else {
            format!("new {i}")
        }
    };
    let old: String = (1..=5000).map(|i| format!("-old {i}\n")).collect();
    let next: String = (1..=5000).map(|i| format!("+{}\n", new_line(i))).collect();
    let patch = format!(
        "--- a/large.txt\n+++ b/large.txt\n@@ -1,5000 +1,5000 @@\n{old}{next}@@ -9999,2 +9999,2 @@\n line 9999\n-old 10000\n+new 10000\n"
    );
    let body: String = (1..=10000)
        .map(|i| {
            if i <= 5000 {
                format!("{}\n", new_line(i))
            } else if i == 10000 {
                "new 10000\n".into()
            } else {
                format!("line {i}\n")
            }
        })
        .collect();
    std::fs::write(workspace.join("large.txt"), body).unwrap();
    json!({"path":workspace.join("large.txt"),"kind":{"type":"update","move_path":null},"diff":patch})
}

fn paging_file(workspace: &std::path::Path, revision: u32) -> Value {
    let lines: String = (0..180)
        .map(|i| format!("-old {i}\n+revision {revision} row {i} 🙂\n"))
        .collect();
    let mut changes = vec![json!({
        "path":workspace.join("paging.txt"),"kind":{"type":"update","move_path":null},
        "diff":format!("--- a/paging.txt\n+++ b/paging.txt\n@@ -1,180 +1,180 @@\n{lines}")
    })];
    let dir = PathBuf::from(std::env::var_os("BYTEBITE_CODE_CODEX_CONTROL_DIR").unwrap());
    if dir.join("many-files").exists() {
        for i in 0..280 {
            changes.push(json!({"path":workspace.join(format!("paging-{i:04}.txt")),"kind":{"type":"update","move_path":null},"diff":format!("--- a/paging-{i:04}.txt\n+++ b/paging-{i:04}.txt\n@@ -1 +1 @@\n-old {i}\n+revision {revision} file {i} 🙂\n")}));
        }
    }
    json!({"id":"paging-change","type":"fileChange","status":"completed","changes":changes})
}

async fn titled_work(dir: &std::path::Path, workspace: &std::path::Path, thread: &str, turn: &str) {
    let item = |item: &Value| json!({"threadId":thread,"turnId":turn,"item":item});
    let reasoning =
        |id, summary| json!({"id":id,"type":"reasoning","summary":summary,"content":[]});
    let blank = reasoning("blank", json!([]));
    let streamed = reasoning("streamed", json!([]));
    for value in [&blank, &streamed] {
        notify("item/started", item(value)).await;
        notify(
            "item/reasoning/summaryTextDelta",
            json!({
                "threadId":thread,"turnId":turn,"itemId":value["id"],"delta":"  "
            }),
        )
        .await;
    }
    for delta in ["Compare", " the results."] {
        notify(
            "item/reasoning/summaryTextDelta",
            json!({
                "threadId":thread,"turnId":turn,"itemId":"streamed","delta":delta
            }),
        )
        .await;
    }
    notify("item/completed", item(&blank)).await;
    notify("item/completed", item(&streamed)).await;
    let mut content = reasoning("content-only", json!([]));
    content["content"] = json!(["Check the output."]);
    notify("item/completed", item(&content)).await;
    let command = "node scripts/check.mjs --quick";
    notify(
        "item/started",
        item(&json!({
            "id":"check","type":"commandExecution","command":command,"cwd":workspace,
            "status":"inProgress","commandActions":[{"type":"unknown","command":command}]
        })),
    )
    .await;
    if dir.join("hold-activity").exists() {
        while !dir.join("finish-first").exists() {
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    }
    notify(
        "item/completed",
        item(&json!({
            "id":"check","type":"commandExecution","status":"completed","exitCode":0
        })),
    )
    .await;
    // The native case inspects the compact live group before the Turn folds.
    if dir.join("hold-activity").exists() {
        notify(
            "item/completed",
            item(&reasoning("review", json!(["Review the command."]))),
        )
        .await;
        notify(
            "item/started",
            item(&json!({
                "id":"verify","type":"commandExecution","command":"git status","cwd":workspace,
                "status":"inProgress","commandActions":[{"type":"unknown","command":"git status"}]
            })),
        )
        .await;
        while !dir.join("finish-command").exists() {
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        notify(
            "item/completed",
            item(&json!({
                "id":"verify","type":"commandExecution","status":"completed","exitCode":0
            })),
        )
        .await;
        let thought = reasoning("latest", json!([]));
        notify("item/started", item(&thought)).await;
        notify(
            "item/reasoning/summaryTextDelta",
            json!({
                "threadId":thread,"turnId":turn,"itemId":"latest","delta":"Check the files."
            }),
        )
        .await;
        while !dir.join("finish-activity").exists() {
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        notify("item/completed", item(&thought)).await;
    }
    notify("item/completed", item(&json!({
        "id":"created","type":"fileChange","status":"completed",
        "changes":[{"path":workspace.join("docs/notes.md"),"kind":{"type":"add"},"diff":"notes\n"}]
    }))).await;
    notify(
        "item/completed",
        item(&json!({
            "id":"changed","type":"fileChange","status":"completed","changes":[
                {"path":workspace.join("docs/README.md"),"kind":{"type":"update"},"diff":""},
                {"path":workspace.join("docs/todo.md"),"kind":{"type":"add"},"diff":"todo\n"}
            ]
        })),
    )
    .await;
    notify(
        "turn/completed",
        json!({"threadId":thread,"turn":{
            "id":turn,"status":"completed","items":[blank, streamed]
        }}),
    )
    .await;
}

async fn paging_items(workspace: &std::path::Path, thread: &str, turn: &str) {
    for i in 0..350 {
        let id = format!("paging-call-{i:04}");
        let mut call = item(&id, "commandExecution", workspace, "completed");
        call["command"] = json!(format!("sh scripts/history-part-{i:04}.sh"));
        call["aggregatedOutput"] = json!(format!("CALL {i:04} retained output 🙂\n").repeat(40));
        notify(
            "item/completed",
            json!({"threadId":thread,"turnId":turn,"item":call}),
        )
        .await;
    }
}

async fn pressure_stream(
    workspace: &std::path::Path,
    file: &str,
    id: &str,
    thread: &str,
    turn: &str,
) {
    let body = std::fs::read_to_string(workspace.join(file)).expect("pressure source is UTF-8");
    let mut start = 0;
    while start < body.len() {
        let mut end = (start + 64 * 1024).min(body.len());
        while !body.is_char_boundary(end) {
            end -= 1;
        }
        notify(
            "item/commandExecution/outputDelta",
            json!({
                "threadId":thread,"turnId":turn,"itemId":id,"delta":&body[start..end]
            }),
        )
        .await;
        start = end;
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
}

async fn title_exec(directory: &std::path::Path, arguments: &[String]) {
    let has = |flag: &str| arguments.iter().any(|arg| arg == flag);
    let has_value =
        |flag: &str, value: &str| arguments.windows(2).any(|pair| pair == [flag, value]);
    for flag in [
        "--ephemeral",
        "--strict-config",
        "--ignore-user-config",
        "--ignore-rules",
        "--skip-git-repo-check",
        "-",
    ] {
        assert!(has(flag), "{flag}");
    }
    for setting in [
        r#"approval_policy="never""#,
        "features.hooks=false",
        "features.plugins=false",
        "features.apps=false",
        "features.shell_tool=false",
        "features.shell_snapshot=false",
        "features.code_mode=false",
        "features.multi_agent=false",
        "features.multi_agent_v2=false",
        "features.in_app_browser=false",
        "features.browser_use=false",
        "features.browser_use_external=false",
        "features.computer_use=false",
        "features.view_image=false",
        "features.image_generation=false",
        "features.memories=false",
        "features.standalone_web_search=false",
        "project_doc_max_bytes=0",
        r#"web_search="disabled""#,
    ] {
        assert!(has_value("--config", setting), "{setting}");
    }
    assert!(has_value("--sandbox", "read-only"));
    assert!(!has("resume") && !has("--cd") && !has("--add-dir"));
    let workspace = std::env::current_dir().unwrap();
    let schema = arguments
        .windows(2)
        .find(|pair| pair[0] == "--output-schema")
        .unwrap();
    // The same file, however each side spells it: on Windows the working
    // folder is plain and the argument may be verbatim (`\\?\C:\…`).
    assert_eq!(
        std::fs::canonicalize(&schema[1]).unwrap(),
        workspace.join("title-schema.json").canonicalize().unwrap()
    );
    assert_eq!(std::fs::read_dir(&workspace).unwrap().count(), 1);
    let mut input = String::new();
    tokio::io::AsyncReadExt::read_to_string(&mut tokio::io::stdin(), &mut input)
        .await
        .unwrap();
    journal(
        directory,
        "title-exec",
        json!({"arguments":arguments,"input":input,"workspace":workspace}),
    );
    while directory.join("hold-title").exists() {
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    if directory.join("invalid-title").exists() {
        println!(
            r#"{{"title":"bad
second line"}}"#
        );
    } else {
        println!(r#"{{"title":"Generated Codex title"}}"#);
    }
}

fn config_response(
    directory: &std::path::Path,
    scenario: &str,
    approval: &str,
    sandbox: &str,
    reviewer: &str,
    include_layers: bool,
) -> Value {
    let mut response = if let Ok(config) = std::fs::read(directory.join("title-config.json")) {
        serde_json::from_slice::<Value>(&config).unwrap()
    } else {
        json!({"config": {}, "origins": {}, "layers": []})
    };
    response["config"]["approval_policy"] = approval.into();
    response["config"]["approvals_reviewer"] = reviewer.into();
    response["config"]["sandbox_mode"] = sandbox.into();
    if !include_layers {
        response.as_object_mut().unwrap().remove("layers");
    }
    if scenario == "setup" {
        response["fixturePadding"] = "x".repeat(128 * 1024).into();
    }
    response
}

fn emit_failure_stderr(dir: &std::path::Path) {
    // The child keeps stderr open after the crashing provider has closed stdout.
    let mut child = helper(Helper::Sleep(60))
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::inherit())
        .spawn()
        .unwrap();
    std::fs::write(dir.join("stderr-child-pid"), child.id().to_string()).unwrap();
    std::thread::spawn(move || {
        let _ = child.wait();
    });
    eprintln!(
        "Error: evicted diagnostic sentinel\n{}",
        "é".repeat(132_000)
    );
    eprintln!("\x1b[31mError: permission denied while loading fixture 私\x1b[0m\n    at startup");
}

/// The `measure-stream` scenario (GEN-62 measurement runs): one agent message
/// carrying a generated text cut into equal fragments, so many small and few
/// large fragments deliver byte-identical text. `measure-stream.json` in the
/// control folder sets `totalBytes`, `fragments`, `perTick` (fragments per 10 ms
/// tick), `intervalMs` (least time between emitting ticks) and `approval`; the
/// text is written to `measure-stream-text.txt`.
struct MeasureStream {
    text: String,
    fragment: usize,
    per_tick: usize,
    interval: Duration,
    last: Option<std::time::Instant>,
    emitted: usize,
    approval: bool,
    side_edit: bool,
}

impl MeasureStream {
    fn load(dir: &std::path::Path) -> Self {
        let spec: Value = std::fs::read_to_string(dir.join("measure-stream.json"))
            .ok()
            .and_then(|text| serde_json::from_str(&text).ok())
            .unwrap_or_else(|| json!({}));
        let number =
            |key: &str, default: u64| spec[key].as_u64().unwrap_or(default).max(1) as usize;
        let total = number("totalBytes", 64 * 1024);
        let fragments = number("fragments", 64);
        const WORDS: [&str; 8] = [
            "stream", "fragment", "measure", "budget", "frame", "item", "text", "row",
        ];
        let text = if let Some(reply) = spec["reply"].as_str() {
            assert!(
                !reply.is_empty() && reply.len() <= 64 * 1024,
                "bounded replay fixture"
            );
            reply.to_owned()
        } else {
            let mut text = String::with_capacity(total + 16);
            let mut word = 0;
            while text.len() < total {
                text.push_str(WORDS[(word * 7 + word / 5) % WORDS.len()]);
                text.push_str(if word % 64 == 63 { "\n\n" } else { " " });
                word += 1;
            }
            text.truncate(total);
            text
        };
        std::fs::write(dir.join("measure-stream-text.txt"), &text).unwrap();
        Self {
            fragment: text.len().div_ceil(fragments),
            per_tick: number("perTick", 1),
            interval: Duration::from_millis(spec["intervalMs"].as_u64().unwrap_or(0)),
            last: None,
            approval: spec["approval"] == true,
            side_edit: spec["sideEdit"] == true,
            emitted: 0,
            text,
        }
    }
    /// The next fragments for this tick, or none once the whole text is out.
    fn next(&mut self) -> Vec<&str> {
        if self.last.is_some_and(|last| last.elapsed() < self.interval) {
            return Vec::new();
        }
        self.last = Some(std::time::Instant::now());
        let mut fragments = Vec::new();
        for _ in 0..self.per_tick {
            let start = self.emitted;
            if start == self.text.len() {
                break;
            }
            let end = self
                .text
                .ceil_char_boundary(start.saturating_add(self.fragment));
            fragments.push(&self.text[start..end]);
            self.emitted = end;
        }
        fragments
    }
    fn finished(&self) -> bool {
        self.emitted >= self.text.len()
    }
}

async fn background_item(
    thread: &str,
    turn: &str,
    workspace: &std::path::Path,
    id: &str,
    status: &str,
) {
    let mut value = item(id, "commandExecution", workspace, status);
    value["processId"] = json!(id);
    value["source"] = json!("unifiedExecStartup");
    value["command"] = json!(format!("fixture background command {id}"));
    if status != "inProgress" {
        value["aggregatedOutput"] = json!("é".repeat(140_000) + " finished in Codex");
        value["exitCode"] = json!(0);
    }
    let method = if status == "inProgress" {
        "item/started"
    } else {
        "item/completed"
    };
    notify(
        method,
        json!({"threadId":thread,"turnId":turn,"item":value}),
    )
    .await;
}

#[path = "scripted_codex/agent_endpoint.rs"]
mod agent_endpoint;
#[path = "scripted_codex/shared.rs"]
mod shared;

#[derive(Default)]
struct ScriptedThread {
    resumed: bool,
    turn: String,
    prompt_count: u32,
    holding_check_b: bool,
    approval_check: Option<&'static str>,
    thread_sandbox: Value,
    effective_settings: Value,
    workspace: PathBuf,
    active: bool,
    approval_sent: bool,
    answered: Option<(Value, Value)>,
    interrupted: bool,
    held_steer: Option<Value>,
    held_roster: Option<Value>,
    correlated: HashMap<String, Value>,
    first_resolved: bool,
    request_closed: bool,
    question_wrong_sent: bool,
    foreign_sent: bool,
    refusal_received: bool,
    second_question_sent: bool,
    second_answered: bool,
    second_resolved: bool,
    paging_burst: bool,
    paging_revision: u32,
    pressure_source_emitted: bool,
    pressure_tail_emitted: bool,
    pressure_more_emitted: bool,
    output_appends: usize,
    reply_tail: Option<String>,
    streamed_more: bool,
    measure: Option<MeasureStream>,
    measure_emitted: bool,
    background_tasks: BTreeSet<&'static str>,
    background_origin: String,
    namespace_requests: bool,
}

#[derive(Default)]
struct FixtureRequests {
    // Keep a route after a reply so a duplicate still reaches the fixture's assertion.
    owners: HashMap<String, (String, Value)>,
}

impl FixtureRequests {
    fn wire_id(thread: &str, namespace: bool, id: &Value) -> Value {
        if namespace {
            json!(format!("{thread}:{id}"))
        } else {
            id.clone()
        }
    }

    async fn send(&mut self, thread: &str, namespace: bool, mut message: Value) {
        let id = message["id"].clone();
        let wire_id = Self::wire_id(thread, namespace, &id);
        self.owners.insert(wire_id.to_string(), (thread.into(), id));
        message["id"] = wire_id;
        send(message).await;
    }

    async fn resolve(thread: &str, namespace: bool, mut params: Value) {
        params["requestId"] = Self::wire_id(thread, namespace, &params["requestId"]);
        notify("serverRequest/resolved", params).await;
    }
}

/// What a helper this peer starts does. Unix runs the system's tools; Windows
/// has none of them, so there the peer starts itself in a helper mode.
enum Helper<'a> {
    Sleep(u64),
    /// Work that escapes the provider's process group once `detach-now`
    /// exists in `dir`, and acts once `after-cleanup` exists.
    EscapingWork(&'a std::path::Path),
}

/// The argument this peer is started with to be the escaping work.
const ESCAPING_WORK_ARGUMENT: &str = "--scripted-escaping-work";

#[cfg(unix)]
fn helper(helper: Helper) -> std::process::Command {
    match helper {
        Helper::Sleep(seconds) => {
            let mut command = std::process::Command::new("/bin/sleep");
            command.arg(seconds.to_string());
            command
        }
        Helper::EscapingWork(dir) => {
            let script = "import os,sys,time\nfrom pathlib import Path\nd=Path(sys.argv[1])\nwhile not (d/'detach-now').exists():time.sleep(.005)\np=os.fork()\nif p==0:\n os.setsid();p=os.fork()\n if p:os._exit(0)\n for fd in (0,1,2):os.close(fd)\n (d/'detached.pid').write_text(str(os.getpid()))\n while not (d/'after-cleanup').exists():time.sleep(.005)\n (d/'after-cleanup.txt').write_text('escaped work ran after cleanup')\n time.sleep(120);os._exit(0)\nos.waitpid(p,0)\n";
            let mut command = std::process::Command::new("/usr/bin/python3");
            command.args(["-c", script, dir.to_str().unwrap()]);
            command
        }
    }
}

#[cfg(windows)]
fn helper(helper: Helper) -> std::process::Command {
    use std::os::windows::process::CommandExt;
    let executable = std::env::current_exe().unwrap();
    match helper {
        Helper::Sleep(seconds) => staged_launch::sleep_command(&executable, seconds),
        Helper::EscapingWork(dir) => {
            let mut command = std::process::Command::new(executable);
            command.arg(ESCAPING_WORK_ARGUMENT).arg(dir);
            // DETACHED_PROCESS | CREATE_NEW_PROCESS_GROUP: as far from the
            // provider as Windows lets a child go; it stays in the Job Object.
            command.creation_flags(0x0000_0008 | 0x0000_0200);
            command
        }
    }
}

/// Be the escaping work, if the arguments name it.
fn run_escaping_work() -> bool {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    let [argument, dir] = arguments.as_slice() else {
        return false;
    };
    if argument != ESCAPING_WORK_ARGUMENT {
        return false;
    }
    let dir = std::path::Path::new(dir);
    while !dir.join("detach-now").exists() {
        std::thread::sleep(Duration::from_millis(5));
    }
    std::fs::write(dir.join("detached.pid"), std::process::id().to_string()).unwrap();
    while !dir.join("after-cleanup").exists() {
        std::thread::sleep(Duration::from_millis(5));
    }
    std::fs::write(
        dir.join("after-cleanup.txt"),
        "escaped work ran after cleanup",
    )
    .unwrap();
    std::thread::sleep(Duration::from_secs(120));
    true
}

fn main() {
    // The escaping work is no launch of the provider.
    if run_escaping_work() {
        return;
    }
    staged_launch::apply_sidecar();
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap()
        .block_on(serve());
}

fn follow_up_color(long: bool) -> Value {
    let mut prompt = String::from("Choose again?");
    let mut colors = vec!["Amber", "Blue"];
    if long {
        prompt = "Select the accent color for the active tab. Consider light and dark backgrounds, selected and unfocused panels, and users who rely on keyboard focus. ".repeat(6);
        colors.extend([
            "Coral", "Cyan", "Lilac", "Lime", "Orange", "Rose", "Teal", "Violet",
        ]);
    }
    let options: Vec<_> = colors.into_iter().map(|label| {
        json!({"label":label, "description":format!("Select {}.", label.to_lowercase())})
    }).collect();
    json!({"id":"color","header":"Color","question":prompt,"options":options,"isOther":false,"isSecret":false})
}

async fn serve() {
    let scenario =
        std::env::var("BYTEBITE_CODE_CODEX_SCENARIO").unwrap_or_else(|_| "ordinary".into());
    let dir = std::env::var_os("BYTEBITE_CODE_CODEX_CONTROL_DIR")
        .map(PathBuf::from)
        .expect("scripted peer requires control directory");
    std::fs::create_dir_all(&dir).unwrap();
    let partial_tail = scenario == "stream-reply" && dir.join("partial-tail").exists();
    let two_accounts = dir.join("primary-signed-out").exists();
    let second = two_accounts
        && std::env::var_os("CODEX_HOME")
            .is_some_and(|home| PathBuf::from(home).ends_with("second-home"));
    if second && dir.join("hold-second").exists() {
        while !dir.join("release-check").exists() {
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    }
    let primary_signed_out = two_accounts && !second;
    let update = std::env::var_os("BYTEBITE_CODE_TEST_NPM").map(PathBuf::from);
    if let Some(control) = &update {
        let version =
            std::fs::read_to_string(control.join("swapped")).unwrap_or_else(|_| "0.167.0".into());
        if std::env::args().any(|a| a == "--version") {
            if control.join("version-unavailable").exists() {
                std::process::exit(1);
            }
            println!("codex-cli {version}");
            return;
        }
        writeln!(
            OpenOptions::new()
                .create(true)
                .append(true)
                .open(control.join("codex-processes"))
                .unwrap(),
            "{} {version}",
            std::process::id()
        )
        .unwrap();
    }
    if std::env::args().any(|a| a == "--version") {
        let mut probes = OpenOptions::new()
            .create(true)
            .append(true)
            .open(dir.join("version-probes.jsonl"))
            .unwrap();
        writeln!(probes, "{}", json!({"pid":std::process::id()})).unwrap();
        while dir.join("hold-version-probe").exists() {
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        println!(
            "codex-cli {}",
            if dir.join("broken-version").exists() {
                "0.0.9999"
            } else if scenario == "older-version" || dir.join("older-version").exists() {
                "0.166.0"
            } else if scenario == "newer-version" || dir.join("newer-version").exists() {
                "0.168.0"
            } else if scenario == "setup" && !dir.join("protocol-ready").exists() {
                "0.1.0"
            } else {
                "0.167.0"
            }
        );
        return;
    }
    let args: Vec<String> = std::env::args().collect();
    if args.get(1).is_some_and(|argument| argument == "exec") {
        title_exec(&dir, &args[2..]).await;
        return;
    }
    if scenario.starts_with("multiplexed-") {
        shared::serve(&dir, &scenario).await;
        return;
    }
    let config = |key: &str, default: &str| -> String {
        args.windows(2)
            .find_map(|pair| {
                pair[1]
                    .strip_prefix(&format!("{key}=\""))
                    .and_then(|v| v.strip_suffix('"'))
                    .map(str::to_string)
            })
            .unwrap_or_else(|| default.into())
    };
    let reviewer = config("approvals_reviewer", "user");
    let sandbox = config("sandbox_mode", "workspace-write");
    let approval = config("approval_policy", "on-request");
    let sandbox_wire = match sandbox.as_str() {
        "read-only" => json!({"type":"readOnly","networkAccess":false}),
        "danger-full-access" => json!({"type":"dangerFullAccess"}),
        _ => json!({"type":"workspaceWrite","networkAccess":false,"writableRoots":[]}),
    };
    let mut threads = BTreeMap::<String, ScriptedThread>::new();
    let mut requests = FixtureRequests::default();
    let mut attachments = 0;
    let initial_turn = if scenario == "turn-progress" {
        format!("native-turn-{}", std::process::id())
    } else {
        "native-turn".into()
    };
    let mut lines = BufReader::new(tokio::io::stdin()).lines();
    let mut ticker = tokio::time::interval(Duration::from_millis(10));
    let background = scenario.starts_with("background-");
    let approval_kind = if scenario.contains("file") {
        "fileChange"
    } else if scenario.contains("permission") {
        "permissions"
    } else {
        "commandExecution"
    };
    let approval_id = if scenario == "question-fractional-id" {
        json!(7.5)
    } else if scenario.contains("string") {
        json!("7")
    } else {
        json!(7)
    };
    // Arguments, and the names of environment variables holding anything
    // shaped like an agent endpoint credential, so tests can show neither
    // carries one. Other environment values are not copied.
    journal(
        &dir,
        "spawned",
        json!({
            "cwd": std::env::current_dir().unwrap(),
            "arguments": args,
            "registered_core": std::env::var_os("CODEX_WINDOWS_REGISTERED_CORE").is_some(),
            "credential_environment": std::env::vars().filter(|(_, value)| value.contains("bbc_")).map(|(key, _)| key).collect::<Vec<_>>(),
        }),
    );
    // Each attached thread's agent endpoint entry, in the order received.
    let mut agent_servers: Vec<(String, Value)> = Vec::new();
    // Server entries refused with `refuse-agent-server`, called at the next prompt.
    let mut refused_servers: Vec<Value> = Vec::new();
    loop {
        tokio::select! {
            line=lines.next_line()=>{
                let Some(line)=line.unwrap() else{return;};let message:Value=serde_json::from_str(&line).unwrap();
                journal(&dir,"received",message.clone());let id=message["id"].clone();let p=&message["params"];
                match message["method"].as_str(){
                    Some("initialize")=>{
                        if dir.join("handshake-failure").exists() {send(json!({"id":id,"error":{"code":-32603,"message":"scripted handshake failed"}})).await;}
                        else {send(json!({"id":id,"result":{"userAgent":"Scripted Codex/0.167.0","codexHome":dir,"platformFamily":std::env::consts::FAMILY,"platformOs":std::env::consts::OS}})).await;}
                    },
                    Some("initialized")=>{},
                    Some("account/read")=>send(json!({"id":id,"result":{"account":if primary_signed_out || (scenario=="setup" && !dir.join("auth-ready").exists()){Value::Null}else if dir.join("api-key-account").exists(){json!({"type":"apiKey"})}else{json!({"type":"chatgpt","email":"fixture@example.invalid","planType":"plus"})},"requiresOpenaiAuth":true}})).await,
                    // Plan usage: a five-hour and a weekly window in the `codex` bucket.
                    Some("account/rateLimits/read") if dir.join("usage-failure").exists()=>send(json!({"id":id,"error":{"code":-32603,"message":"scripted usage read failed"}})).await,
                    Some("account/rateLimits/read") if dir.join("usage-reset").exists()=>{
                        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs();
                        send(json!({"id":id,"result":{"rateLimits":{
                            "limitId":"codex","planType":"plus",
                            "primary":{"usedPercent":99,"windowDurationMins":300,"resetsAt":now + 8},
                            "secondary":{"usedPercent":7,"windowDurationMins":10080,"resetsAt":now + 81 * 3600}
                        }}})).await;
                    },
                    Some("account/rateLimits/read")=>send(json!({"id":id,"result":{
                        "rateLimits":{"limitId":"codex","planType":"plus","primary":{"usedPercent":42,"windowDurationMins":300,"resetsAt":1_900_000_000},"secondary":{"usedPercent":7,"windowDurationMins":10080,"resetsAt":1_900_400_000}},
                        "rateLimitsByLimitId":null,"rateLimitResetCredits":null,"ordinaryUsageAllowed":true,"accountId":null,"rateLimitUpsell":null
                    }})).await,
                    Some("config/read") if scenario=="setup-hold" && !dir.join("setup-ready").exists()=>journal(&dir,"setup-held",json!({})),
                    // Setup exercises frames larger than the native transport buffer, as
                    // real installed configuration and model catalogs routinely are.
                    Some("config/read") => {
                        let include_layers = message["params"]["includeLayers"] == true;
                        let result = config_response(&dir, &scenario, &approval, &sandbox, &reviewer, include_layers);
                        send(json!({"id":id,"result":result})).await;
                    },
                    Some("model/list")=>{
                        while dir.join("hold-models").exists() { tokio::time::sleep(Duration::from_millis(10)).await; }
                        let mut models = vec![json!({"id":"scripted-model","model":"scripted-model","displayName":"Scripted Codex model","description":if scenario=="setup"{"Fixture model catalog. ".repeat(8192)}else{"Deterministic native protocol model".into()},"hidden":false,"isDefault":true,"defaultReasoningEffort":"low","supportedReasoningEfforts":[{"reasoningEffort":"low","description":"Fixture effort"}]})];
                        if dir.join("extended-model-catalog").exists() {
                            models.push(json!({"id":"alternate","model":"alternate","displayName":"Alternate","description":"Fixture model","hidden":false,"isDefault":false,"defaultReasoningEffort":"low","supportedReasoningEfforts":[{"reasoningEffort":"low","description":"Fixture effort"},{"reasoningEffort":"high","description":"Fixture effort"}]}));
                        }
                        if dir.join("fast-tier").exists() {
                            models[0]["serviceTiers"] = json!([{"id":"priority","name":"Fast","description":"Fixture tier"}]);
                        }
                        send(json!({"id":id,"result":{"data":models,"nextCursor":null}})).await;
                    },
                    // GEN-75: the slash menu's Skills, one repo Skill per listed folder.
                    Some("skills/list")=>{
                        let data: Vec<Value> = p["cwds"].as_array().into_iter().flatten().map(|cwd| json!({
                            "cwd": cwd,
                            "skills": [{
                                "name": "fixture-review",
                                "description": "Review the change with the fixture checklist",
                                "shortDescription": "Review with the fixture checklist",
                                "path": format!("{}/.agents/skills/fixture-review/SKILL.md", cwd.as_str().unwrap_or_default()),
                                "scope": "repo",
                                "enabled": true
                            }],
                            "errors": []
                        })).collect();
                        send(json!({"id":id,"result":{"data":data}})).await;
                    },
                    Some("thread/start" | "thread/fork")=>{
                        assert!(!primary_signed_out, "unexpected work on the signed-out account");
                        let fork = message["method"] == "thread/fork";
                        if fork {
                            assert_eq!(p["excludeTurns"], true);
                            assert!(p["model"].is_string() && p["sandbox"].is_string() && p["approvalPolicy"].is_string());
                            assert!(dir.join(format!("conversation-{}", p["threadId"].as_str().unwrap())).exists());
                            journal(&dir,"conversation-fork",json!({"source":p["threadId"],"boundary":p["lastTurnId"]}));
                        }
                        let ephemeral = !fork && p["ephemeral"] == true;
                        if dir.join("start-failure").exists() { send(json!({"id":id,"error":{"code":-32603,"message":"scripted conversation start failed"}})).await; continue; }
                        // A Codex that refuses the app's server entry (GEN-300).
                        if dir.join("refuse-agent-server").exists() && !p["config"]["mcp_servers.bytebite-code"].is_null() {
                            journal(&dir,"agent-server-refused",json!({"method":"thread/start"}));
                            refused_servers.push(p["config"]["mcp_servers.bytebite-code"].clone());
                            send(json!({"id":id,"error":{"code":-32600,"message":"Invalid mcp_servers.bytebite-code: unsupported transport"}})).await;
                            continue;
                        }
                        assert!(matches!(p["approvalsReviewer"].as_str(),Some("user"|"auto_review")));
                        let shared=p["config"]["thread_unload_delay_secs"]==0;
                        if !shared { assert_eq!(p["approvalPolicy"],approval);assert_eq!(p["sandbox"],sandbox); }
                        let thread_sandbox = if shared { shared::sandbox(&p["sandbox"]) } else { sandbox_wire.clone() };
                        let workspace=PathBuf::from(p["cwd"].as_str().unwrap());
                        let mut thread=format!("native-thread-{}",std::process::id());
                        attachments += 1;
                        if attachments > 1 { thread.push_str(&format!("-{attachments}")); }
                        if !ephemeral { std::fs::write(dir.join(format!("conversation-{thread}")), workspace.to_string_lossy().as_bytes()).unwrap(); }
                        journal(&dir,"conversation-started",json!({"id":thread,"ephemeral":p["ephemeral"]}));
                        let agent_server = p["config"]["mcp_servers.bytebite-code"].clone();
                        journal(&dir,"agent-server",json!({"thread":thread,"server":agent_server}));
                        if !agent_server.is_null() { agent_servers.push((thread.clone(), agent_server)); }
                        send(json!({"id":id,"result":{"thread":{"id":thread,"sessionId":thread,"cliVersion":"0.167.0","createdAt":0,"updatedAt":0,"cwd":workspace,"forkedFromId":p["threadId"],"ephemeral":ephemeral,"modelProvider":"openai","preview":"","projectId":null,"source":"appServer","status":{"type":"idle"},"turns":[]},"modelProvider":"openai","model":p["model"],"cwd":workspace,"approvalPolicy":p["approvalPolicy"],"approvalsReviewer":p["approvalsReviewer"],"sandbox":if scenario=="modes-thread-conflict" {json!({"type":"dangerFullAccess"})} else {thread_sandbox.clone()}}})).await;
                        let namespace_requests = !threads.is_empty();
                        threads.insert(thread.clone(), ScriptedThread {
                            workspace, thread_sandbox, turn: initial_turn.clone(),
                            namespace_requests, ..Default::default()
                        });
                        let turn = &initial_turn;
                        if dir.join("idle-output").exists() {
                            for _ in 0..8 {
                                notify("item/agentMessage/delta", json!({"threadId":thread,"turnId":turn,"itemId":"idle","delta":"outside a Turn","padding":"x".repeat(128 * 1024)})).await;
                            }
                            std::fs::write(dir.join("idle-before-prompt"), "").unwrap();
                        }
                    },
                    Some("thread/resume") if p.get("cwd").is_none() => {
                        let thread = p["threadId"].as_str().unwrap();
                        assert_eq!(p, &json!({"threadId":thread,"excludeTurns":true}));
                        let mut result = threads[thread].effective_settings.clone();
                        result["thread"] = json!({"id":thread});
                        result["reasoningEffort"] = result["effort"].take();
                        result["sandbox"] = result["sandboxPolicy"].take();
                        if scenario == "modes-warm-partial" {
                            result["collaborationMode"]["settings"].as_object_mut().unwrap().remove("reasoning_effort");
                        }
                        if scenario == "modes-warm-foreign-read" {
                            result["thread"]["id"] = json!("foreign-thread");
                        }
                        send(json!({"id":id,"result":result})).await;
                    },
                    Some("thread/resume")=>{
                        let thread=p["threadId"].as_str().unwrap().to_owned();
                        if dir.join("refuse-agent-server").exists() && !p["config"]["mcp_servers.bytebite-code"].is_null() {
                            journal(&dir,"agent-server-refused",json!({"method":"thread/resume"}));
                            refused_servers.push(p["config"]["mcp_servers.bytebite-code"].clone());
                            send(json!({"id":id,"error":{"code":-32600,"message":"Invalid mcp_servers.bytebite-code: unsupported transport"}})).await;
                            continue;
                        }
                        journal(&dir,"conversation-resume",json!({"id":thread,"params":p}));
                        if dir.join("resume-missing").exists() || !dir.join(format!("conversation-{thread}")).exists() {
                            send(json!({"id":id,"error":{"code":-32600,"message":format!("no rollout found for thread id {thread}")}})).await;
                            continue;
                        }
                        assert!(matches!(p["approvalsReviewer"].as_str(),Some("user"|"auto_review")));
                        let shared=p["config"]["thread_unload_delay_secs"]==0;
                        if !shared { assert_eq!(p["approvalPolicy"],approval);assert_eq!(p["sandbox"],sandbox); }
                        let thread_sandbox = if shared { shared::sandbox(&p["sandbox"]) } else { sandbox_wire.clone() };
                        let workspace=PathBuf::from(p["cwd"].as_str().unwrap());
                        // Resume can report conversation telemetry for an earlier Turn.
                        notify("thread/tokenUsage/updated",json!({"threadId":thread,"turnId":"completed-prior-turn","tokenUsage":{"total":{},"last":{}}})).await;
                        let network=dir.join("resume-mismatch").exists();
                        let resumed_model = if dir.join("resume-model-mismatch").exists() {
                            json!("scripted-model")
                        } else {
                            p["model"].clone()
                        };
                        if scenario=="modes-resume-stale" {
                            notify("thread/settings/updated",json!({"threadId":thread,"threadSettings":{"collaborationMode":{"mode":"default","settings":{"model":p["model"],"reasoning_effort":p["config"]["model_reasoning_effort"]}},"model":p["model"],"effort":p["config"]["model_reasoning_effort"],"cwd":workspace,"approvalPolicy":approval,"approvalsReviewer":p["approvalsReviewer"],"sandboxPolicy":sandbox_wire}})).await;
                        }
                        let mut response=json!({"id":id,"result":{"thread":{"id":thread,"sessionId":thread,"cliVersion":"0.167.0","createdAt":0,"updatedAt":0,"cwd":workspace,"ephemeral":false,"modelProvider":"openai","preview":"","projectId":null,"source":"appServer","status":{"type":"idle"},"turns":[]},"modelProvider":"openai","model":resumed_model,"cwd":workspace,"approvalPolicy":p["approvalPolicy"],"approvalsReviewer":p["approvalsReviewer"],"sandbox":if network {json!({"type":"workspaceWrite","networkAccess":true,"writableRoots":[]})} else {thread_sandbox.clone()}}});
                        if let Ok(path)=std::fs::read_to_string(dir.join("resume-path")) {
                            response["result"]["thread"]["path"]=json!(path);
                        }
                        if scenario.starts_with("modes-resume-") && scenario != "modes-resume-absent" && scenario != "modes-resume-stale" {
                            let mode = if scenario == "modes-resume-match" || scenario == "modes-resume-effort-conflict" {"default"} else {"plan"};
                            response["result"]["collaborationMode"]=json!({"mode":mode,"settings":{"model":p["model"],"reasoning_effort":p["config"]["model_reasoning_effort"]}});
                            response["result"]["reasoningEffort"]=if scenario == "modes-resume-effort-conflict" {json!("high")} else {p["config"]["model_reasoning_effort"].clone()};
                        }
                        if scenario == "turn-progress" {
                            let previous = std::fs::read_to_string(dir.join(format!("progress-turn-{thread}"))).unwrap();
                            if p["excludeTurns"] != true {
                                response["result"]["thread"]["turns"] = json!([{"id":previous,"status":"completed","items":[]}]);
                            }
                            usage(&thread, &previous, (260, 25), (160, 15)).await;
                        }
                        // A long conversation's full turns exceed one protocol frame.
                        if dir.join("long-history").exists() && p["excludeTurns"] != true {
                            response["result"]["thread"]["turns"] = json!([{"id":"old","status":"completed","items":[{"id":"old-item","type":"agentMessage","text":"x".repeat(8 * 1024 * 1024)}]}]);
                        }
                        let agent_server = p["config"]["mcp_servers.bytebite-code"].clone();
                        journal(&dir,"agent-server",json!({"thread":thread,"server":agent_server}));
                        if !agent_server.is_null() { agent_servers.push((thread.clone(), agent_server)); }
                        attachments += 1;
                        let namespace_requests = !threads.is_empty();
                        assert!(threads.insert(thread, ScriptedThread {
                            workspace, thread_sandbox, turn: initial_turn.clone(), resumed: true,
                            namespace_requests, ..Default::default()
                        }).is_none(), "resumed an already attached thread");
                        send(response).await;
                    },
                    Some("thread/turns/list")=>{
                        let thread = p["threadId"].as_str().unwrap();
                        assert!(threads.contains_key(thread));
                        if dir.join("no-turns-list-response").exists() {continue;}
                        let latest = std::fs::read_to_string(dir.join(format!("progress-turn-{thread}"))).ok();
                        let data = latest.map(|id| vec![json!({"id":id,"status":"completed","items":[]})]).unwrap_or_default();
                        send(json!({"id":id,"result":{"data":data,"nextCursor":null}})).await;
                    },
                    Some("thread/settings/update") => {
                        let thread = p["threadId"].as_str().unwrap();
                        let thread_state = threads.get_mut(thread).expect("known thread");
                        thread_state.effective_settings = p.clone();
                        while dir.join("hold-before-settings-ack").exists() {
                            tokio::time::sleep(Duration::from_millis(10)).await;
                        }
                        send(json!({"id":id,"result":{}})).await;
                        notify("thread/settings/updated",json!({"threadId":thread,"threadSettings":thread_state.effective_settings})).await;
                    },
                    Some("thread/unsubscribe") => {
                        let released = p["threadId"].as_str().unwrap();
                        if threads.remove(released).is_some() {
                            requests.owners.retain(|_, (owner, _)| owner != released);
                            send(json!({"id":id,"result":{"status":"unsubscribed"}})).await;
                            notify("thread/closed",json!({"threadId":released})).await;
                        } else {
                            send(json!({"id":id,"result":{"status":"notLoaded"}})).await;
                        }
                    },
                    Some("thread/backgroundTerminals/clean") => {
                        let thread = p["threadId"].as_str().unwrap();
                        let thread_state = threads.get_mut(thread).expect("known thread");
                        thread_state.background_tasks.clear();
                        send(json!({"id":id,"result":{}})).await;
                    },
                    Some("turn/start")=>{
                        let thread = p["threadId"].as_str().unwrap();
                        let thread_state = threads.get_mut(thread).expect("known thread");
                        assert!(!thread_state.active, "second prompt before the first Turn settled");
                        // Arm after the first terminal. The follow-up is already
                        // committed, but cannot yet advertise a native Turn ID.
                        if scenario == "measure-reply" && dir.join("hold-followup-start").is_file() {
                            std::fs::write(dir.join("followup-received"), b"").unwrap();
                            let deadline = std::time::Instant::now() + Duration::from_secs(25);
                            while !dir.join("release-followup").is_file() {
                                assert!(std::time::Instant::now() < deadline, "follow-up gate timed out");
                                tokio::time::sleep(Duration::from_millis(10)).await;
                            }
                        }
                        if thread_state.prompt_count == 0 {
                            assert_eq!(p["sandboxPolicy"],thread_state.thread_sandbox);
                        } else {
                            thread_state.turn = format!("native-turn-{}-{}", std::process::id(), thread_state.prompt_count + 1);
                        }
                        thread_state.prompt_count += 1;
                        thread_state.approval_sent = false;
                        thread_state.answered = None;
                        thread_state.interrupted = false;
                        thread_state.output_appends = 0;
                        thread_state.reply_tail = None;
                        thread_state.streamed_more = false;
                        thread_state.held_steer = None;
                        let turn = thread_state.turn.as_str();
                        let warm = scenario.starts_with("modes-warm-");
                        let suppress_echo = warm && thread_state.prompt_count > 1
                            && !(scenario == "modes-warm-switch-back" && thread_state.prompt_count == 2)
                            && scenario != "modes-warm-conflict";
                        let mut settings=json!({"collaborationMode":p["collaborationMode"],"model":p["model"],"effort":p["effort"],"serviceTier":p["serviceTier"],"cwd":thread_state.workspace,"approvalPolicy":p["approvalPolicy"],"approvalsReviewer":p["approvalsReviewer"],"sandboxPolicy":p["sandboxPolicy"]});
                        if !suppress_echo {
                            if scenario=="modes-settings-conflict" { settings["collaborationMode"]["mode"]=json!("default"); }
                            if scenario == "modes-warm-drift" {
                                settings["sandboxPolicy"]["excludeSlashTmp"] = json!(true);
                            }
                            if scenario == "modes-warm-conflict" && thread_state.prompt_count > 1 {
                                settings["approvalPolicy"] = json!("never");
                            }
                            thread_state.effective_settings = settings.clone();
                            if scenario != "modes-no-settings" && !(thread_state.resumed && scenario.starts_with("modes-resume-") && scenario != "modes-resume-changed") {
                                notify("thread/settings/updated",json!({"threadId":thread,"threadSettings":settings})).await;
                            }
                        } else if scenario == "modes-warm-foreign-echo" {
                            notify("thread/settings/updated",json!({"threadId":"foreign-thread","threadSettings":settings})).await;
                        }
                        send(json!({"id":id,"result":{"turn":{"id":turn,"status":if scenario=="question-not-live"{"completed"}else{"inProgress"},"items":[]}}})).await;
                        thread_state.active=true;journal(&dir,"turn-started",json!({"cwd":thread_state.workspace,"model":p["model"]}));
                        // Two callers share a host. Leave the input loop free to receive the
                        // second start while the first waits at the same bounded gate.
                        if scenario == "agent-sender" && matches!(p["input"][0]["text"].as_str(),Some("Plan the migration"|"Plan the rollout")) {
                            let server = agent_servers.iter().find(|(owner, _)| owner == thread).map(|(_, server)| server.clone()).unwrap_or_default();
                            let name = if p["input"][0]["text"]=="Plan the migration" { "migration" } else { "rollout" };
                            let dir = dir.clone();
                            let completed = json!({"threadId":thread,"turn":{"id":turn,"status":"completed","items":[]}});
                            tokio::spawn(async move {
                                let calls = tokio::task::spawn_blocking(move || {
                                    let arguments: Value = serde_json::from_str(&std::fs::read_to_string(dir.join(format!("{name}.json"))).unwrap()).unwrap();
                                    journal(&dir,"sender-ready",json!(name));
                                    let deadline = std::time::Instant::now() + Duration::from_secs(15);
                                    while !dir.join("send-together").exists() {
                                        assert!(std::time::Instant::now() < deadline,"sender gate timed out");
                                        std::thread::sleep(Duration::from_millis(5));
                                    }
                                    for _ in 0..2 {
                                        let reply = agent_endpoint::call(&server, "send_message", arguments.clone());
                                        journal(&dir, "message-call", json!({"name":name,"reply":reply}));
                                    }
                                });
                                calls.await.unwrap();
                                notify("turn/completed",completed).await;
                            });
                            thread_state.active=false;
                            continue;
                        }
                        // GEN-386: propose what `propose.json` says once, then reply as usual.
                        if let Ok(arguments) = std::fs::read_to_string(dir.join("propose.json")) {
                            std::fs::remove_file(dir.join("propose.json")).unwrap();
                            let server = agent_servers.iter().find(|(owner, _)| owner == thread).map(|(_, server)| server.clone()).unwrap_or_default();
                            let reply = agent_endpoint::call(&server, "extensions", serde_json::from_str(&arguments).unwrap());
                            journal(&dir,"proposal-call",json!({"thread":thread,"reply":reply}));
                        }
                        if matches!(scenario.as_str(), "delegate-wait" | "delegate-approvals") {
                            // Every thread uses this same peer. Only the original parent
                            // may delegate, once across all processes of the test profile.
                            if p["input"][0]["text"] == "Delegate two checks"
                                && thread_state.prompt_count == 1 && !thread_state.resumed
                                && std::fs::File::create_new(dir.join("parent-claimed")).is_ok()
                            {
                                let server = agent_servers.iter().find(|(owner, _)| owner == thread)
                                    .map(|(_,server)| server.clone()).unwrap_or_default();
                                for name in ["A","B"] {
                                    let args = json!({"brief":format!("Hold archive child {name}"),"title":format!("Check {name}")});
                                    let reply = agent_endpoint::call(&server, "delegate", args);
                                    if scenario == "delegate-wait" && name == "B" {
                                        let b = &reply["body"]["result"]["structuredContent"];
                                        let target = json!({"parent":thread,"session":b["session_id"],"task":b["task_id"]});
                                        std::fs::write(dir.join("check-b.json"), target.to_string()).unwrap();
                                    }
                                    journal(&dir,"delegate-call",json!({"thread":thread,"reply":reply}));
                                }
                                notify("turn/completed",json!({"threadId":thread,"turn":{"id":turn,"status":"completed","error":null,"items":[]}})).await;
                                thread_state.active=false;
                                journal(&dir,"terminal",json!("completed"));
                            } else if scenario == "delegate-approvals" {
                                thread_state.approval_check = match p["input"][0]["text"].as_str() {
                                    Some("Hold archive child A") => Some("check-a"),
                                    Some("Hold archive child B") => Some("check-b"),
                                    _ => panic!("unexpected child approval prompt"),
                                };
                            } else if p["input"][0]["text"] == "Hold archive child B" {
                                thread_state.holding_check_b = true;
                            } else if dir.join("release-b").is_file() {
                                // A delivery can resume on another host. Only the original parent
                                // may answer B's outcome, once, via its own live agent endpoint.
                                let target: Value = serde_json::from_slice(&std::fs::read(dir.join("check-b.json")).unwrap()).unwrap();
                                let expected = format!("Delegated task {} (", target["task"].as_str().unwrap());
                                if target["parent"] == thread
                                    && p["input"].as_array().is_some_and(|parts| parts.iter().any(|part|
                                        part["text"].as_str().is_some_and(|text| text.contains(&expected))))
                                    && std::fs::File::create_new(dir.join("follow-b-claimed")).is_ok()
                                {
                                    let server = agent_servers.iter().rev().find(|(owner, _)| owner == thread)
                                        .map(|(_, server)| server.clone()).unwrap();
                                    let args = json!({"session_id":target["session"],"message":"Follow up B","mode":"auto"});
                                    let dir = dir.clone();
                                    let (parent, delivery) = (thread.to_owned(), turn.to_owned());
                                    // Leave the shared input loop free for the child's turn/start.
                                    tokio::spawn(async move {
                                        let reply = tokio::task::spawn_blocking(move || agent_endpoint::call(&server, "send_message", args)).await.unwrap();
                                        journal(&dir,"follow-b-call",json!({"thread":parent,"reply":reply}));
                                        assert_eq!(reply["body"]["result"]["structuredContent"]["delivery"], "started");
                                        notify("item/completed", json!({"threadId":parent,"turnId":delivery,"item":{"id":"follow-b","type":"agentMessage","text":"Sent the follow-up."}})).await;
                                        notify("turn/completed", json!({"threadId":parent,"turn":{"id":delivery,"status":"completed","error":null,"items":[]}})).await;
                                    });
                                    thread_state.active = false;
                                }
                            }
                            continue;
                        }
                        // GEN-69: a thread's first Turn delegates through the app's
                        // endpoint with the arguments in `delegate.json`, as Codex
                        // calls an approved server's tool; every later prompt, such
                        // as a delegated result's delivery, is recorded with its input.
                        if scenario == "delegate" {
                            if thread_state.prompt_count == 1 && !thread_state.resumed {
                                let server = agent_servers.iter().find(|(owner, _)| owner == thread).map(|(_, server)| server.clone()).unwrap_or_default();
                                let arguments = std::fs::read_to_string(dir.join("delegate.json")).ok().and_then(|text| serde_json::from_str(&text).ok()).unwrap_or_else(|| json!({"brief":"Write approved.txt."}));
                                let held = dir.join("delegate-hold").exists();
                                let mut call = json!({"id":"delegate-1","type":"mcpToolCall","server":"bytebite-code","tool":"delegate","arguments":arguments,"status":"inProgress"});
                                if held {
                                    notify("item/started",json!({"threadId":thread,"turnId":turn,"item":call})).await;
                                }
                                let reply = agent_endpoint::call(&server, "delegate", arguments);
                                if held {
                                    // Put the real receipt beyond the preview boundary, as with a long waiting result.
                                    let output = format!("{:>513}", reply["body"]["result"]["structuredContent"].to_string());
                                    call["status"] = json!("completed");
                                    call["result"] = json!({"content":[{"type":"text","text":output}]});
                                    notify("item/completed",json!({"threadId":thread,"turnId":turn,"item":call})).await;
                                }
                                journal(&dir,"delegate-call",json!({"thread":thread,"reply":reply}));
                                // The Turn goes on working, so what its child sends
                                // is pushed into it; `finish-turn` ends it.
                                if held { continue; }
                            } else {
                                journal(&dir,"delegate-prompt",json!({"thread":thread,"turn":turn,"input":p["input"]}));
                                // Fail only the next delivery, before any reply or provider work.
                                if std::fs::remove_file(dir.join("limit-delivery")).is_ok() {
                                    let error=json!({"message":"You've hit your usage limit.","codexErrorInfo":"usageLimitExceeded","additionalDetails":null});
                                    notify("error",json!({"threadId":thread,"turnId":turn,"willRetry":false,"error":error})).await;
                                    notify("turn/completed",json!({"threadId":thread,"turn":{"id":turn,"status":"failed","error":error,"items":[]}})).await;
                                    thread_state.active=false;journal(&dir,"terminal",json!("usage-limit"));
                                    continue;
                                }
                            }
                            notify("item/completed",json!({"threadId":thread,"turnId":turn,"item":item("assistant","agentMessage",&thread_state.workspace,"completed")})).await;
                            notify("turn/completed",json!({"threadId":thread,"turn":{"id":turn,"status":"completed","items":[]}})).await;
                            thread_state.active=false;journal(&dir,"terminal",json!("completed"));
                            continue;
                        }
                        // GEN-300: call the app's `capabilities` with every header
                        // received so far, as Codex calls an approved server's
                        // tool; an unapproved server's tool asks first.
                        if scenario.starts_with("agent-endpoint") {
                            // A refused entry's credential, presented from this process.
                            for server in refused_servers.drain(..) {
                                let reply = agent_endpoint::capabilities(&server);
                                journal(&dir,"refused-server-call",json!({"reply":reply}));
                            }
                            let mut asked = false;
                            for (owner, server) in &agent_servers {
                                if server["default_tools_approval_mode"] != "approve" {
                                    requests.send(thread, thread_state.namespace_requests, json!({"id":"agent-approval","method":"mcpServer/elicitation/request","params":{
                                        "threadId":thread,"turnId":turn,"serverName":"bytebite-code","mode":"openai/form",
                                        "message":"Allow Codex to use bytebite-code?","requestedSchema":{"type":"object","properties":{"approval":{"type":"string","oneOf":[{"const":"once","title":"Allow once"}]}},"required":["approval"]},
                                        "_meta":{}
                                    }})).await;
                                    journal(&dir,"agent-approval-asked",json!({"thread":owner}));
                                    asked = true;
                                    break;
                                }
                                let reply = agent_endpoint::capabilities(server);
                                journal(&dir,"agent-call",json!({"thread":owner,"turnThread":thread,"reply":reply}));
                            }
                            if asked { continue; }
                            let header = agent_servers.iter().find(|(owner, _)| owner == thread).map(|(_, server)| server["http_headers"]["Authorization"].clone()).unwrap_or_default();
                            if scenario == "agent-endpoint-leak" && thread_state.prompt_count > 1 {
                                // A provider printing its credential to stderr as it dies.
                                eprintln!("Error: bytebite-code refused Authorization: {}", header.as_str().unwrap_or_default());
                                journal(&dir,"exiting",json!({"code":SILENT_EXIT_CODE}));
                                std::process::exit(SILENT_EXIT_CODE);
                            }
                            if scenario == "agent-endpoint-leak" {
                                // A provider echoing its credential in output and in an error.
                                notify("item/started",json!({"threadId":thread,"turnId":turn,"item":item("assistant","agentMessage",&thread_state.workspace,"inProgress")})).await;
                                notify("item/agentMessage/delta",json!({"threadId":thread,"turnId":turn,"itemId":"assistant","delta":format!("Connected with {}.", header.as_str().unwrap_or_default())})).await;
                                notify("turn/completed",json!({"threadId":thread,"turn":{"id":turn,"status":"failed","error":{"message":format!("MCP server bytebite-code failed with header {}", header.as_str().unwrap_or_default()),"codexErrorInfo":null,"additionalDetails":null},"items":[]}})).await;
                            } else {
                                notify("item/completed",json!({"threadId":thread,"turnId":turn,"item":item("assistant","agentMessage",&thread_state.workspace,"completed")})).await;
                                notify("turn/completed",json!({"threadId":thread,"turn":{"id":turn,"status":"completed","items":[]}})).await;
                            }
                            thread_state.active=false;journal(&dir,"terminal",json!("completed"));
                            continue;
                        }
                        if warm {
                            notify("turn/started",json!({"threadId":thread,"turn":{"id":turn,"status":"inProgress","items":[]}})).await;
                        }
                        if background {
                            journal(&dir, "background-prompt", p["input"].clone());
                            if thread_state.prompt_count == 1 && !thread_state.resumed {
                                thread_state.background_origin = turn.into();
                                let jobs: &[&str] = if matches!(scenario.as_str(), "background-continuation" | "background-foreground") { &["job-1"] } else { &["job-1", "job-2"] };
                                for &task in jobs {
                                    if scenario != "background-roster" {
                                        background_item(thread, turn, &thread_state.workspace, task, "inProgress").await;
                                    }
                                    thread_state.background_tasks.insert(task);
                                }
                                background_item("foreign-thread", turn, &thread_state.workspace, "foreign-job", "inProgress").await;
                                if scenario == "background-foreground" {
                                    // A delayed start and settlement from an older Turn cannot create a task here.
                                    background_item(thread, "previous-turn", &thread_state.workspace, "stale-job", "inProgress").await;
                                    notify("turn/completed", json!({"threadId":thread,"turn":{"id":"previous-turn","status":"completed","items":[]}})).await;
                                }
                                if scenario != "background-foreground" && scenario != "background-roster" {
                                    // The model resumed generating text while its commands were still running.
                                    notify("item/started", json!({"threadId":thread,"turnId":turn,
                                        "item":{"id":"after-command","type":"agentMessage","text":""}})).await;
                                }
                                if scenario == "background-grant" {
                                    requests.send(thread, thread_state.namespace_requests, json!({"id":approval_id,"method":"item/commandExecution/requestApproval","params":{
                                        "threadId":thread,"turnId":turn,"itemId":"job-1",
                                        "command":"fixture background command job-1","cwd":thread_state.workspace,"kind":"command"
                                    }})).await;
                                }
                            }
                            continue;
                        }
                        if dir.join("stale-turn-notifications").exists() {
                            // Late output and the terminal of an earlier Turn on this thread.
                            notify("item/agentMessage/delta",json!({"threadId":thread,"turnId":"completed-prior-turn","itemId":"old-item","delta":"late unrelated text"})).await;
                            notify("turn/completed",json!({"threadId":thread,"turn":{"id":"completed-prior-turn","status":"completed","items":[]}})).await;
                        }
                        if scenario=="ordinary" && dir.join("emit-stderr").exists() {
                            eprintln!("Error: successful diagnostic sentinel");
                        }
                        if scenario == "external-tools" {
                            external_tools(thread, turn, false).await;
                            continue;
                        }
                        if scenario == "titled-work" {
                            titled_work(&dir, &thread_state.workspace, thread, turn).await;
                            thread_state.active = false;
                            continue;
                        }
                        if scenario == "turn-progress" {
                            let steps = |done: bool| json!([
                                {"step":"Inspect files","status":if done {"completed"} else {"inProgress"}},
                                {"step":"Write tests","status":if done {"inProgress"} else {"pending"}}
                            ]);
                            notify("turn/plan/updated",json!({"threadId":thread,"turnId":turn,"explanation":"Reported tasks","plan":steps(false)})).await;
                            // A sparse account update: the five-hour window moved, nothing else is known.
                            notify("account/rateLimits/updated",json!({"rateLimits":{"limitId":"codex","planType":null,"primary":{"usedPercent":55,"windowDurationMins":null,"resetsAt":null},"secondary":null}})).await;
                            let reports = if thread_state.prompt_count > 1 || thread_state.resumed {
                                let prior = 80 * (thread_state.prompt_count - 1 + u32::from(thread_state.resumed));
                                let prior_output = 14 * (thread_state.prompt_count - 1 + u32::from(thread_state.resumed));
                                [((230 + prior,17 + prior_output),(50,6)), ((260 + prior,25 + prior_output),(30,8))]
                            } else {
                                [((100,10),(100,10)), ((260,25),(160,15))]
                            };
                            for (total, last) in reports {
                                usage(thread, turn, total, last).await;
                                usage(thread, turn, total, last).await;
                            }
                            if thread_state.resumed {
                                let old = std::fs::read_to_string(dir.join(format!("progress-turn-{thread}"))).unwrap();
                                usage(thread, &old, (990, 990), (990, 990)).await;
                                notify("turn/plan/updated",json!({"threadId":thread,"turnId":old,"plan":[]})).await;
                            }
                            while dir.join("hold-progress").exists() && !dir.join("advance-progress").exists() {
                                tokio::time::sleep(Duration::from_millis(10)).await;
                            }
                            notify("turn/plan/updated",json!({"threadId":thread,"turnId":turn,"explanation":"Reported tasks","plan":steps(true)})).await;
                            notify("turn/plan/updated",json!({"threadId":thread,"turnId":turn,"plan":[{"step":"Invalid","status":"unknown"}]})).await;
                            notify("item/plan/delta",json!({"threadId":thread,"turnId":turn,"itemId":"plan","delta":"Draft plan"})).await;
                            notify("item/completed",json!({"threadId":thread,"turnId":turn,"item":{"id":"plan","type":"plan","text":"Final written plan"}})).await;
                            std::fs::write(dir.join(format!("progress-turn-{thread}")), turn).unwrap();
                            notify("turn/completed",json!({"threadId":thread,"turn":{"id":turn,"status":"completed","items":[]}})).await;
                            thread_state.active=false;continue;
                        }
                        if scenario.starts_with("modes-") {
                            notify("item/plan/delta",json!({"threadId":thread,"turnId":turn,"itemId":"plan","delta":"Draft plan"})).await;
                            notify("item/completed",json!({"threadId":thread,"turnId":turn,"item":{"id":"plan","type":"plan","text":"Authoritative plan"}})).await;
                            notify("turn/completed",json!({"threadId":thread,"turn":{"id":turn,"status":"completed","items":[]}})).await;
                            if scenario == "modes-warm-drift" && thread_state.prompt_count == 1 {
                                thread_state.effective_settings["sandboxPolicy"]["excludeSlashTmp"] = json!(false);
                                notify("thread/settings/updated",json!({"threadId":thread,"threadSettings":thread_state.effective_settings})).await;
                            }
                            thread_state.active=false;continue;
                        }
                        if scenario == "stream-reply" {
                            let mut reply = stream_reply(false, partial_tail);
                            let deltas = dir.join("stream-deltas").exists().then(|| reply["text"].take());
                            if deltas.is_some() {
                                reply["text"] = json!("");
                            }
                            notify("item/started",json!({"threadId":thread,"turnId":turn,"item":reply})).await;
                            if let Some(Value::String(mut delta)) = deltas {
                                // Wait for the desktop to retain page one before crossing its layout budget.
                                thread_state.reply_tail = Some(delta.split_off(16 * 1024));
                                notify("item/agentMessage/delta",json!({"threadId":thread,"turnId":turn,"itemId":"assistant","delta":delta})).await;
                            }
                            continue;
                        }
                        notify("item/started",json!({"threadId":thread,"turnId":turn,"item":item("assistant","agentMessage",&thread_state.workspace,"inProgress")})).await;
                        if scenario != "measure-reply" {
                            notify("item/agentMessage/delta",json!({"threadId":thread,"turnId":turn,"itemId":"assistant","delta":STREAMED_CHUNKS[0]})).await;
                        }
                        if !scenario.starts_with("mcp-approval") && scenario != "measure-reply" {
                            notify("item/started",json!({"threadId":thread,"turnId":turn,"item":item("work","commandExecution",&thread_state.workspace,"inProgress")})).await;
                        }
                        if scenario == "paged-history" {
                            if dir.join("pressure-output").exists() {
                                std::fs::write(dir.join("active-peer.pid"), std::process::id().to_string()).unwrap();
                                for id in ["pressure-a", "pressure-b"] {
                                    let mut call = item(id, "commandExecution", &thread_state.workspace, "inProgress");
                                    call["command"] = json!(format!("sh scripts/{id}.sh {id}.txt"));
                                    notify("item/started", json!({"threadId":thread,"turnId":turn,"item":call})).await;
                                }
                                pressure_stream(&thread_state.workspace, "pressure-a.txt", "pressure-a", thread, turn).await;
                                pressure_stream(&thread_state.workspace, "pressure-b.txt", "pressure-b", thread, turn).await;
                                thread_state.pressure_source_emitted = true;
                                journal(&dir,"pressure-source-emitted",json!({"aBytes":8*1024*1024,"bBytes":7*1024*1024-1024}));
                            }
                            if dir.join("many-items").exists() { paging_items(&thread_state.workspace, thread, turn).await; }
                            if dir.join("live-diff").exists() {
                                notify("item/completed",json!({"threadId":thread,"turnId":turn,"item":paging_file(&thread_state.workspace, 0)})).await;
                            }
                        }
                        if scenario == "measure-stream" || scenario == "measure-reply" {
                            thread_state.measure = Some(MeasureStream::load(&dir));
                            thread_state.measure_emitted = false;
                            thread_state.approval_sent = false;
                            thread_state.answered = None;
                            thread_state.request_closed = false;
                        }
                        if scenario == "continuation-output" {
                            notify("item/started",json!({"threadId":thread,"turnId":turn,"item":{"id":"new-kind","type":"futureActivity","summary":"fixture activity"}})).await;
                            for _ in 0..130 { notify("item/commandExecution/outputDelta",json!({"threadId":thread,"turnId":turn,"itemId":"work","delta":"x".repeat(65536)})).await; }
                            notify("item/commandExecution/outputDelta",json!({"threadId":thread,"turnId":turn,"itemId":"work","delta":"TAIL_MARKER_T8"})).await;
                        }
                        if scenario == "large-output" {
                            let body = std::fs::read_to_string(thread_state.workspace.join("large-command-source.txt")).unwrap();
                            let mut start = 0;
                            while start < body.len() {
                                let mut end = (start + 65536).min(body.len());
                                while !body.is_char_boundary(end) { end -= 1; }
                                notify("item/commandExecution/outputDelta",json!({"threadId":thread,"turnId":turn,"itemId":"work","delta":&body[start..end]})).await;
                                start = end;
                            }
                        }
                        if scenario == "history-crash" {
                            let mut complete=item("assistant","agentMessage",&thread_state.workspace,"completed");complete["text"]=json!("Completed before application loss.");
                            notify("item/completed",json!({"threadId":thread,"turnId":turn,"item":complete})).await;
                            notify("item/started",json!({"threadId":thread,"turnId":turn,"item":{"id":"unfinished-message","type":"agentMessage","text":""}})).await;
                            notify("item/agentMessage/delta",json!({"threadId":thread,"turnId":turn,"itemId":"unfinished-message","delta":"UNFINISHED_SECRET_FRAGMENT_H2"})).await;
                            notify("item/commandExecution/outputDelta",json!({"threadId":thread,"turnId":turn,"itemId":"work","delta":"UNFINISHED_COMMAND_FRAGMENT_H2"})).await;
                        }

                        if scenario.starts_with("history-terminal-") {
                            let mut complete=item("assistant","agentMessage",&thread_state.workspace,"completed");complete["text"]=json!("Completed before terminal snapshot.");
                            notify("item/completed",json!({"threadId":thread,"turnId":turn,"item":complete})).await;
                            let mut complete=item("work","commandExecution",&thread_state.workspace,"completed");complete["aggregatedOutput"]=json!("CONFIRMED_BEFORE_TERMINAL");
                            notify("item/completed",json!({"threadId":thread,"turnId":turn,"item":complete})).await;
                            let mut complete=item("completed-file","fileChange",&thread_state.workspace,"completed");complete["changes"][0]["diff"]=json!("confirmed before terminal\n");
                            notify("item/completed",json!({"threadId":thread,"turnId":turn,"item":complete})).await;
                            journal(&dir,"terminal-history-ready",json!({}));
                        }
                        if scenario.starts_with("detached-") || scenario=="running" || (scenario=="continuation-detached" && thread_state.resumed) {
                            let mut child=helper(Helper::EscapingWork(&dir)).stdin(Stdio::null()).stdout(Stdio::null()).stderr(std::fs::File::create(dir.join("detached-error.txt")).unwrap()).spawn().unwrap();
                            std::thread::spawn(move || { let _=child.wait(); });
                        }
                        if scenario=="running" || scenario=="failure" {
                            std::fs::write(thread_state.workspace.join("ordinary.txt"),"ordinary\n").unwrap();
                            let mut command=helper(Helper::Sleep(120));command.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
                            #[cfg(unix)] {use std::os::unix::process::CommandExt;command.process_group(0);}
                            let mut child=command.spawn().unwrap();journal(&dir,"work-child",json!({"pid":child.id()}));
                            std::thread::spawn(move || { let _ = child.wait(); });
                        }
                    },
                    Some("turn/steer")=>{
                        let thread = p["threadId"].as_str().unwrap();
                        let Some(thread_state) = threads.get_mut(thread) else {
                            send(json!({"id":id,"error":{"code":-32600,"message":"scripted steer refused"}})).await;
                            continue;
                        };
                        let turn = thread_state.turn.as_str();
                        if scenario == "question-async" {journal(&dir,"async-answer",p.clone());}
                        if !thread_state.active || thread_state.interrupted || p["expectedTurnId"] != turn || dir.join("steer-refuse").exists() {
                            send(json!({"id":id,"error":{"code":-32600,"message":"scripted steer refused"}})).await;
                        } else if dir.join("steer-hold").exists() {
                            thread_state.held_steer=Some(id.clone());
                        } else {
                            send(json!({"id":id,"result":{"turnId":turn}})).await;
                            if scenario == "measure-reply" && dir.join("hold-followup-end").is_file() {
                                std::fs::write(dir.join("followup-steered"), b"").unwrap();
                            }
                        }
                    },
                    // A note for the working Turn. Codex answers `{}` whether the
                    // Turn took it as pending input or was already ending.
                    Some("thread/inject_items")=>{
                        let thread = p["threadId"].as_str().unwrap();
                        let thread_state = threads.get_mut(thread).expect("known thread");
                        let turn = thread_state.turn.clone();
                        if scenario == "delegate" {
                            journal(&dir,"delegate-inject",json!({"thread":thread,"active":thread_state.active,"items":p["items"]}));
                        }
                        if dir.join("inject-refuse").exists() {
                            send(json!({"id":id,"error":{"code":-32600,"message":"scripted inject refused"}})).await;
                        } else if dir.join("inject-at-end").exists() && thread_state.active {
                            notify("turn/completed",json!({"threadId":thread,"turn":{"id":turn,"status":"completed","error":null,"items":[]}})).await;
                            thread_state.active=false;
                            journal(&dir,"terminal",json!("completed"));
                            send(json!({"id":id,"result":{}})).await;
                        } else {
                            send(json!({"id":id,"result":{}})).await;
                            if dir.join("inject-late").exists() {
                                tokio::time::sleep(std::time::Duration::from_millis(1300)).await;
                            }
                            if thread_state.active && ["inject-read", "inject-late", "inject-other-turn", "inject-other-text"].iter().any(|flag| dir.join(flag).exists()) {
                                let target = if dir.join("inject-other-turn").exists() { "previous" } else { &turn };
                                let body = if dir.join("inject-other-text").exists() { json!("another note") } else { p["items"][0]["content"][0]["text"].clone() };
                                notify("item/started",json!({"threadId":thread,"turnId":target,"item":{"type":"userMessage","id":format!("note-{id}"),"content":[{"type":"text","text":body}]}})).await;
                            } else if thread_state.active && dir.join("inject-work").exists() {
                                notify("item/started",json!({"threadId":thread,"turnId":turn,"item":{"type":"reasoning","id":"after-note","summary":[],"content":[]}})).await;
                            }
                        }
                    },
                    Some("thread/backgroundTerminals/list") => {
                        let thread = p["threadId"].as_str().unwrap();
                        let thread_state = threads.get_mut(thread).expect("known thread");
                        let data: Vec<_> = thread_state.background_tasks.iter().map(|task| json!({
                            "processId":task,"itemId":task,"command":format!("fixture background command {task}"),"cwd":thread_state.workspace
                        })).collect();
                        let reply = json!({"id":id,"result":{"data":data,"nextCursor":null}});
                        if dir.join("refuse-roster").exists() {
                            send(json!({"id":id,"error":{"code":-32601,"message":"Method not found"}})).await;
                        } else if dir.join("return-first-roster-on-retry").exists() {
                            if let Some(first) = thread_state.held_roster.take() {
                                send(first).await;
                            } else {
                                thread_state.held_roster = Some(reply);
                            }
                        } else {
                            send(reply).await;
                        }
                    },
                    Some("thread/backgroundTerminals/terminate") if background => {
                        let thread = p["threadId"].as_str().unwrap();
                        let thread_state = threads.get_mut(thread).expect("known thread");
                        if dir.join("ignore-task-stop").exists() { continue; }
                        let task=p["processId"].as_str().unwrap();
                        let terminated=thread_state.background_tasks.remove(task);
                        send(json!({"id":id,"result":{"terminated":terminated}})).await;
                        if terminated {
                            background_item(thread,&thread_state.background_origin,&thread_state.workspace,task,"failed").await;
                        }
                    },
                    // GEN-73: Codex answers with nothing, then starts a Turn whose
                    // `contextCompaction` Item completes, as codex-cli 0.172.0 did live;
                    // `compact-fail` ends that Turn failed without completing the Item.
                    Some("thread/compact/start")=>{
                        let thread = p["threadId"].as_str().unwrap();
                        let thread_state = threads.get_mut(thread).expect("known thread");
                        assert!(!thread_state.active, "compaction before the Turn settled");
                        thread_state.prompt_count += 1;
                        let turn = format!("native-compaction-{}-{}", std::process::id(), thread_state.prompt_count);
                        send(json!({"id":id,"result":{}})).await;
                        notify("turn/started",json!({"threadId":thread,"turn":{"id":turn,"status":"inProgress","items":[]}})).await;
                        journal(&dir,"compaction",json!({"thread":thread}));
                        let compaction = json!({"type":"contextCompaction","id":"compaction"});
                        notify("item/started",json!({"threadId":thread,"turnId":turn,"item":compaction})).await;
                        if scenario == "compact-fail" {
                            notify("turn/completed",json!({"threadId":thread,"turn":{"id":turn,"status":"failed",
                                "error":{"message":"Codex could not compact the conversation.","codexErrorInfo":null,"additionalDetails":null},"items":[]}})).await;
                        } else {
                            notify("item/completed",json!({"threadId":thread,"turnId":turn,"item":compaction})).await;
                            usage(thread, &turn, (40, 4), (9, 1)).await;
                            notify("turn/completed",json!({"threadId":thread,"turn":{"id":turn,"status":"completed","items":[]}})).await;
                        }
                    },
                    Some("turn/interrupt")=>{
                        let thread = p["threadId"].as_str().unwrap();
                        // A linked child's own thread is no conversation of this peer.
                        if let Some(thread_state) = threads.get_mut(thread) { thread_state.interrupted=true; }
                        send(json!({"id":id,"result":{}})).await;
                        journal(&dir,"interrupt",json!({"threadId":thread,"turnId":p["turnId"]}));
                    },
                    None if message.get("error").is_some()=>{
                        let (thread, _) = &requests.owners[&id.to_string()];
                        let thread_state = threads.get_mut(thread).expect("known request thread");
                        journal(&dir,"refusal",message.clone());thread_state.refusal_received=true;
                    },
                    None if message.get("result").is_some()=>{
                        let (thread, id) = requests.owners[&id.to_string()].clone();
                        let thread_state = threads.get_mut(&thread).expect("known request thread");
                        if scenario == "delegate-approvals" {
                            journal(&dir,"child-answer",json!({"thread":thread,"wire":message["id"],"result":message["result"]}));
                        }
                        if scenario == "mcp-approval-stop" && id == "late-mcp" {
                            assert!(thread_state.correlated.insert("late-mcp".into(),message["result"].clone()).is_none(),"duplicate late approval response");
                            journal(&dir,"answer",json!({"id":id,"result":message["result"]}));
                            continue;
                        }
                        if scenario.starts_with("question-") {
                            if id == json!("7") && thread_state.second_question_sent { assert!(!thread_state.second_answered); thread_state.second_answered = true; }
                            else { assert_eq!(id, approval_id); assert!(thread_state.answered.is_none(),"duplicate question response"); thread_state.answered=Some((id.clone(),message["result"].clone())); }
                            journal(&dir,"answer",message.clone());
                            continue;
                        }
                        if scenario=="subagents" {
                            assert_eq!(id, json!("child-approval"), "the child's approval is answered on its own id");
                            thread_state.answered=Some((id.clone(),message["result"].clone()));
                            journal(&dir,"answer",message["result"].clone());
                            continue;
                        }
                        if scenario=="correlation" {let key=serde_json::to_string(&id).unwrap();assert!(thread_state.correlated.insert(key,message["result"].clone()).is_none(),"duplicate approval response");}
                        else {assert_eq!(id,approval_id);assert!(thread_state.answered.is_none(),"duplicate approval response");thread_state.answered=Some((id.clone(),message["result"].clone()));}
                        if scenario=="correlation" {journal(&dir,"answer",json!({"id":id,"result":message["result"]}));} else {journal(&dir,"answer",message["result"].clone());}
                    },
                    _=>panic!("Unexpected client message: {message}"),
                }
            },
            _=ticker.tick(),if !threads.is_empty()=>{
                for (thread, thread_state) in &mut threads {
                    if !thread_state.active && !background { continue; }
                    let thread = thread.as_str();
                    let turn = thread_state.turn.as_str();
                    if thread_state.active && dir.join("finish-turn").exists() {
                        if scenario == "delegate" {
                            notify("item/completed",json!({"threadId":thread,"turnId":turn,"item":item("assistant","agentMessage",&thread_state.workspace,"completed")})).await;
                        }
                        notify("turn/completed",json!({"threadId":thread,"turn":{"id":turn,"status":"completed","error":null,"items":[]}})).await;
                        thread_state.active=false;
                        journal(&dir,"terminal",json!("completed"));
                        continue;
                    }
                    // A held `delegate` Turn only waits: it asks for nothing.
                    if scenario == "delegate" { continue; }
                    if matches!(scenario.as_str(), "delegate-wait" | "delegate-approvals") {
                        if thread_state.interrupted {
                            thread_state.holding_check_b = false;
                            notify("turn/completed",json!({"threadId":thread,"turn":{"id":turn,"status":"interrupted","error":null,"items":[]}})).await;
                            thread_state.active = false;
                            journal(&dir,"terminal",json!("interrupted"));
                        } else if let Some(command) = thread_state.approval_check {
                            // Keep both child Turns alive after resolution so their results cannot
                            // open an unrelated parent delivery Turn during this journey.
                            if !thread_state.approval_sent && dir.join("ask-children").is_file() {
                                let mut work = item("work","commandExecution",&thread_state.workspace,"inProgress");
                                work["command"] = json!(command);
                                notify("item/started",json!({"threadId":thread,"turnId":turn,"item":work})).await;
                                requests.send(thread, thread_state.namespace_requests, json!({"id":approval_id,
                                    "method":"item/commandExecution/requestApproval","params":{
                                        "threadId":thread,"turnId":turn,"itemId":"work","startedAtMs":0,
                                        "command":command,"cwd":thread_state.workspace,"kind":"command"
                                    }})).await;
                                thread_state.approval_sent = true;
                            }
                            if thread_state.answered.is_some() && !thread_state.request_closed {
                                FixtureRequests::resolve(thread, thread_state.namespace_requests,
                                    json!({"threadId":thread,"requestId":approval_id})).await;
                                thread_state.request_closed = true;
                            }
                        } else if thread_state.holding_check_b && dir.join("release-b").is_file() {
                            thread_state.holding_check_b = false;
                            notify("item/completed",json!({"threadId":thread,"turnId":turn,"item":{"id":"check-b","type":"agentMessage","text":"Check B finished."}})).await;
                            notify("turn/completed",json!({"threadId":thread,"turn":{"id":turn,"status":"completed","error":null,"items":[]}})).await;
                            thread_state.active = false;
                            journal(&dir,"terminal",json!("completed"));
                        }
                        continue;
                    }
                    if background {
                        if !thread_state.background_tasks.is_empty() && dir.join("lose-background").exists() {
                            std::process::exit(23);
                        }
                        if dir.join("drop-from-task-roster").exists() {
                            thread_state.background_tasks.remove("job-1");
                        }
                        if dir.join("finish-background").exists() {
                            for task in std::mem::take(&mut thread_state.background_tasks) {
                                background_item(thread,&thread_state.background_origin,&thread_state.workspace,task,"completed").await;
                                if scenario == "background-continuation" {
                                    background_item(thread,&thread_state.background_origin,&thread_state.workspace,task,"completed").await;
                                }
                            }
                        }
                        if thread_state.active && (thread_state.interrupted || (scenario == "background-grant" && thread_state.answered.is_some())
                            || dir.join("complete-user-turn").exists()) {
                            if thread_state.answered.is_some() {
                                FixtureRequests::resolve(thread, thread_state.namespace_requests,json!({"threadId":thread,"requestId":approval_id})).await;
                            }
                            // The provider may complete after Stop reached it but before cancellation took effect.
                            let status=if thread_state.interrupted && !dir.join("completion-wins-stop").exists() {"interrupted"} else {"completed"};
                            notify("turn/completed",json!({"threadId":thread,"turn":{"id":turn,"status":status,"error":null,"items":[]}})).await;
                            thread_state.active=false;
                            journal(&dir,"terminal",json!(status));
                        }
                        continue;
                    }
                    if dir.join("steer-reply").exists() && let Some(id) = thread_state.held_steer.take() {
                        send(json!({"id":id,"error":{"code":-32600,"message":"late steer refusal"}})).await;
                    }
                    if thread_state.interrupted {
                        if scenario == "mcp-approval-stop" && !thread_state.request_closed {
                            requests.send(thread, thread_state.namespace_requests, json!({"id":"late-mcp","method":"mcpServer/elicitation/request","params":{
                                "threadId":thread,"turnId":turn,"serverName":"calendar-tools","mode":"url",
                                "message":"Sign in to Calendar","url":"https://example.invalid/sign-in","elicitationId":"late-url"
                            }})).await;
                            thread_state.request_closed = true;
                        }
                        if !dir.join("interrupt-terminal").exists(){continue;}
                        if scenario == "mcp-approval-stop" && !thread_state.correlated.contains_key("late-mcp") {continue;}
                        if scenario=="correlation" {FixtureRequests::resolve(thread, thread_state.namespace_requests,json!({"threadId":thread,"requestId":"7"})).await;}
                        notify("turn/completed",json!({"threadId":thread,"turn":{"id":turn,"status":"interrupted","error":null,"items":[]}})).await;thread_state.active=false;journal(&dir,"terminal",json!("interrupted"));continue;
                    }
                    if scenario == "external-tools" {
                        if dir.join("finish-external-tools").exists() {
                            external_tools(thread, turn, true).await;
                            notify("turn/completed", json!({"threadId":thread,"turn":{"id":turn,"status":"completed","items":[]}})).await;
                            thread_state.active=false;
                        }
                        continue;
                    }
                    if scenario.starts_with("mcp-approval") {
                        if !thread_state.approval_sent {
                            let (mode, requested_schema) = match scenario.as_str() {
                                "mcp-approval-input" => ("form", json!({"type":"object","properties":{"email":{"type":"string","format":"email"}},"required":["email"]})),
                                "mcp-approval-url" => ("url", Value::Null),
                                "mcp-approval-persistence" => ("openaiForm", json!({"type":"object","properties":{
                                    "rememberChoice":{"type":"boolean","default":true},
                                    "persistApproval":{"type":"boolean","default":true},
                                    "remember":{"type":"boolean","default":true},
                                    "persist":{"type":"string","enum":["once","always"],"default":"always"}
                                },"required":["remember","persist"]})),
                                _ => ("openai/form", json!({"type":"object","properties":{"approval":{"type":"string","oneOf":[
                                    {"const":"once","title":"Allow once"},
                                    {"const":"always_allow_this_session","title":"Allow for this session"},
                                    {"const":"always","title":"Always allow Calendar"}
                                ]}},"required":["approval"]})),
                            };
                            let mut params = json!({
                                "threadId":thread,"turnId":turn,"serverName":"calendar-tools","mode":mode,
                                "message":"Allow Codex to use Calendar?","requestedSchema":requested_schema,
                                "_meta":{"app_name":"Calendar","persist":["session","always"]}
                            });
                            match scenario.as_str() {
                                "mcp-approval-url" => {
                                    params.as_object_mut().unwrap().remove("requestedSchema");
                                    params["url"] = json!("https://example.invalid/sign-in");
                                    params["elicitationId"] = json!("sign-in");
                                }
                                "mcp-approval-no-turn" => params["turnId"] = Value::Null,
                                "mcp-approval-wrong-turn" => params["turnId"] = json!("another-turn"),
                                "mcp-approval-wrong-thread" => params["threadId"] = json!("another-thread"),
                                "mcp-approval-unnamed" => {
                                    params.as_object_mut().unwrap().remove("serverName");
                                }
                                _ => (),
                            }
                            requests.send(thread, thread_state.namespace_requests, json!({"id":approval_id,"method":"mcpServer/elicitation/request","params":params})).await;
                            thread_state.approval_sent = true;
                        }
                        if scenario == "mcp-approval-exit" && dir.join("exit-mcp-approval").exists() {
                            std::process::exit(23);
                        }
                        let automatically_declined = matches!(scenario.as_str(),
                            "mcp-approval-input" | "mcp-approval-url" | "mcp-approval-no-turn" |
                            "mcp-approval-wrong-turn" | "mcp-approval-wrong-thread" | "mcp-approval-unnamed");
                        if thread_state.answered.is_some() && (automatically_declined || dir.join("resolution").exists()) {
                            let request_thread = if scenario == "mcp-approval-wrong-thread" { "another-thread" } else { thread };
                            FixtureRequests::resolve(thread, thread_state.namespace_requests,json!({"threadId":request_thread,"requestId":approval_id})).await;
                            notify("item/completed",json!({"threadId":thread,"turnId":turn,"item":item("assistant","agentMessage",&thread_state.workspace,"completed")})).await;
                            notify("turn/completed",json!({"threadId":thread,"turn":{"id":turn,"status":"completed","items":[]}})).await;
                            thread_state.active = false;
                        }
                        continue;
                    }
                    if scenario=="history-crash" || (scenario=="continuation-detached" && thread_state.resumed && dir.join("hold-resume").exists()) { continue; }
                    // GEN-68: two linked subagent threads, a child approval, and the
                    // children's ends reported by `agentsStates` and the child's own Turn.
                    if scenario=="subagents" {
                        let parent_item=|value: Value| json!({"threadId":thread,"turnId":turn,"item":value});
                        if !thread_state.foreign_sent {
                            let spawn=json!({"id":"spawn","type":"collabAgentToolCall","tool":"spawnAgent","status":"completed","senderThreadId":thread,
                                "receiverThreadIds":["child-a","child-b"],"prompt":"Find where the reader stops.","model":"gpt-6-luna","reasoningEffort":"medium",
                                "agentsStates":{"child-a":{"status":"pendingInit","message":null},"child-b":{"status":"pendingInit","message":null}}});
                            notify("item/started",parent_item(spawn.clone())).await;
                            for (child, path) in [("child-a","/root/ping"),("child-b","/root/pong_check")] {
                                let mut activity=json!({"id":format!("started-{child}"),"type":"subAgentActivity","kind":"started","agentThreadId":child,"agentPath":path});
                                if child == "child-a" {
                                    activity["model"] = json!("gpt-6-sol");
                                    activity["reasoningEffort"] = json!("high");
                                }
                                notify("item/started",parent_item(activity.clone())).await;
                                notify("item/completed",parent_item(activity)).await;
                            }
                            notify("item/completed",parent_item(spawn)).await;
                            for (child, words) in [("child-a","A is reading."),("child-b","B is reading.")] {
                                let child_turn=format!("turn-{child}");
                                notify("turn/started",json!({"threadId":child,"turn":{"id":child_turn,"status":"inProgress","items":[]}})).await;
                                notify("item/started",json!({"threadId":child,"turnId":child_turn,"item":{"id":"child-message","type":"agentMessage","text":""}})).await;
                                notify("item/agentMessage/delta",json!({"threadId":child,"turnId":child_turn,"itemId":"child-message","delta":words})).await;
                                notify("item/completed",json!({"threadId":child,"turnId":child_turn,"item":{"id":"child-message","type":"agentMessage","text":words}})).await;
                            }
                            if dir.join("reopen-child").exists() {
                                let old_end = json!({"threadId":"child-b","turn":{"id":"turn-child-b","status":"completed","items":[]}});
                                notify("turn/completed",old_end.clone()).await;
                                notify("turn/started",json!({"threadId":"child-b","turn":{"id":"follow-up","status":"inProgress","items":[]}})).await;
                                notify("turn/completed",old_end).await;
                                notify("item/started",json!({"threadId":"child-b","turnId":"follow-up","item":{"id":"nested","type":"collabAgentToolCall","tool":"spawnAgent","receiverThreadIds":["grandchild"]}})).await;
                                notify("turn/started",json!({"threadId":"grandchild","turn":{"id":"nested-work","status":"inProgress","items":[]}})).await;
                                notify("item/completed",json!({"threadId":"child-b","turnId":"turn-child-b","item":{"id":"old-wait","type":"collabAgentToolCall","tool":"wait","agentsStates":{"grandchild":{"status":"completed"}}}})).await;
                                notify("item/completed",json!({"threadId":"child-b","turnId":"follow-up","item":{"id":"fresh","type":"agentMessage","text":"Checking the follow-up."}})).await;
                                notify("turn/started",json!({"threadId":"child-b","turn":{"id":"turn-child-b","status":"inProgress","items":[]}})).await;
                            }
                            notify("item/started",json!({"threadId":"child-a","turnId":"turn-child-a","item":item("child-command","commandExecution",&thread_state.workspace,"inProgress")})).await;
                            // A request kind the app cannot answer is refused; the parent's Turn goes on.
                            requests.send(thread, thread_state.namespace_requests, json!({"id":"child-unsupported","method":"item/tool/call","params":{"threadId":"child-b","turnId":"turn-child-b"}})).await;
                            if dir.join("child-mcp").exists() {
                                requests.send(thread, thread_state.namespace_requests, json!({"id":"child-approval","method":"mcpServer/elicitation/request","params":{
                                    "threadId":"child-a","turnId":"turn-child-a","serverName":"test-server","mode":"form",
                                    "message":"Allow this action?","requestedSchema":{"type":"object","properties":{}}
                                }})).await;
                            } else {
                                requests.send(thread, thread_state.namespace_requests, json!({"id":"child-approval","method":"item/commandExecution/requestApproval","params":{"threadId":"child-a","turnId":"turn-child-a","itemId":"child-command","startedAtMs":0,"command":"cargo test","cwd":thread_state.workspace}})).await;
                            }
                            // The parent has nothing left to do but wait, until its children report.
                            notify("item/completed",parent_item(item("work","commandExecution",&thread_state.workspace,"completed"))).await;
                            notify("item/started",parent_item(json!({"id":"wait","type":"collabAgentToolCall","tool":"wait","status":"inProgress","senderThreadId":thread,
                                "receiverThreadIds":["child-a","child-b"],"agentsStates":{}}))).await;
                            thread_state.foreign_sent=true;journal(&dir,"subagents-sent",json!({}));
                        }
                        if thread_state.answered.is_none() {continue;}
                        FixtureRequests::resolve(thread, thread_state.namespace_requests,json!({"threadId":"child-a","requestId":"child-approval"})).await;
                        notify("turn/completed",json!({"threadId":"child-a","turn":{"id":"turn-child-a","status":"completed","error":null,"items":[]}})).await;
                        let done=json!({"id":"done-child-a","type":"subAgentActivity","kind":"completed","agentThreadId":"child-a","agentPath":"/root/ping"});
                        notify("item/completed",parent_item(done)).await;
                        let wait=json!({"id":"wait","type":"collabAgentToolCall","tool":"wait","status":"completed","senderThreadId":thread,"receiverThreadIds":[],
                            "agentsStates":{"child-a":{"status":"completed","message":"The reader stops at line 88."},"child-b":{"status":"errored","message":"Pong crashed."}}});
                        notify("item/completed",parent_item(wait)).await;
                        notify("item/completed",json!({"threadId":thread,"turnId":turn,"item":item("assistant","agentMessage",&thread_state.workspace,"completed")})).await;
                        notify("turn/completed",json!({"threadId":thread,"turn":{"id":turn,"status":"completed","error":null,"items":[]}})).await;
                        thread_state.active=false;journal(&dir,"terminal",json!("completed"));
                        continue;
                    }
                    // Codex's own subagent runs in another thread of the same app-server.
                    if scenario=="other-thread" {
                        if !thread_state.foreign_sent {
                            let foreign="subagent-thread";
                            let mut child=item("subagent-message","agentMessage",&thread_state.workspace,"completed");child["text"]=json!("Subagent reply.");
                            notify("item/started",json!({"threadId":foreign,"turnId":"subagent-turn","item":item("subagent-message","agentMessage",&thread_state.workspace,"inProgress")})).await;
                            notify("item/agentMessage/delta",json!({"threadId":foreign,"turnId":"subagent-turn","itemId":"subagent-message","delta":"Subagent reply."})).await;
                            notify("item/completed",json!({"threadId":foreign,"turnId":"subagent-turn","item":child})).await;
                            notify("error",json!({"threadId":foreign,"turnId":"subagent-turn","error":{"message":"subagent failure"},"willRetry":false})).await;
                            notify("turn/completed",json!({"threadId":foreign,"turn":{"id":"subagent-turn","status":"failed","error":{"message":"subagent failure"},"items":[]}})).await;
                            requests.send(thread, thread_state.namespace_requests, json!({"id":"foreign-approval","method":"item/commandExecution/requestApproval","params":{"threadId":foreign,"turnId":"subagent-turn","itemId":"subagent-work","startedAtMs":0,"command":"true","cwd":thread_state.workspace}})).await;
                            thread_state.foreign_sent=true;journal(&dir,"foreign-sent",json!({}));
                        }
                        if !thread_state.refusal_received {continue;}
                        notify("item/completed",json!({"threadId":thread,"turnId":turn,"item":item("assistant","agentMessage",&thread_state.workspace,"completed")})).await;
                        notify("turn/completed",json!({"threadId":thread,"turn":{"id":turn,"status":"completed","error":null,"items":[]}})).await;
                        thread_state.active=false;journal(&dir,"terminal",json!("completed"));
                        continue;
                    }
                    if scenario.starts_with("history-terminal-") {
                        if !dir.join("continue").exists(){continue;}
                        let mut stale_command=item("work","commandExecution",&thread_state.workspace,"inProgress");stale_command["aggregatedOutput"]=json!("UNFINISHED_TERMINAL_STALE_COMMAND");
                        let mut stale_file=item("completed-file","fileChange",&thread_state.workspace,"inProgress");stale_file["changes"][0]["diff"]=json!("UNFINISHED_TERMINAL_STALE_DIFF");
                        let mut unfinished_command=item("unfinished-terminal-command","commandExecution",&thread_state.workspace,"inProgress");unfinished_command["aggregatedOutput"]=json!("UNFINISHED_TERMINAL_NEW_COMMAND");
                        let mut unfinished_file=item("unfinished-terminal-file","fileChange",&thread_state.workspace,"inProgress");unfinished_file["changes"][0]["diff"]=json!("UNFINISHED_TERMINAL_NEW_DIFF");
                        let mut final_message=item("terminal-final-message","agentMessage",&thread_state.workspace,"completed");final_message["text"]=json!("Final terminal message.");
                        let mut confirmed_command=item("terminal-confirmed-command","commandExecution",&thread_state.workspace,"completed");confirmed_command["aggregatedOutput"]=json!("CONFIRMED_TERMINAL_OUTPUT");
                        let mut confirmed_file=item("terminal-confirmed-file","fileChange",&thread_state.workspace,"completed");confirmed_file["changes"][0]["diff"]=json!("confirmed terminal change\n");
                        let mut failed_command=item("terminal-failed-command","commandExecution",&thread_state.workspace,"failed");failed_command["aggregatedOutput"]=json!("CONFIRMED_TERMINAL_FAILURE");
                        let declined_file=item("terminal-declined-file","fileChange",&thread_state.workspace,"declined");
                        let outcome=if scenario.ends_with("interrupted"){"interrupted"}else{"completed"};
                        notify("turn/completed",json!({"threadId":thread,"turn":{"id":turn,"status":outcome,"error":null,"items":[stale_command,stale_file,unfinished_command,unfinished_file,final_message,confirmed_command,confirmed_file,failed_command,declined_file]}})).await;
                        thread_state.active=false;journal(&dir,"terminal",json!(outcome));continue;
                    }
                    // Codex compacts on its own inside the Turn, answers, and replays the Item.
                    if scenario == "inline-compaction" {
                        let compaction=json!({"type":"contextCompaction","id":"auto-compaction"});
                        for method in ["item/started","item/completed"] {
                            notify(method,json!({"threadId":thread,"turnId":turn,"item":compaction})).await;
                        }
                        let mut answer=item("after-compaction","agentMessage",&thread_state.workspace,"completed");answer["text"]=json!("Still working.");
                        notify("item/completed",json!({"threadId":thread,"turnId":turn,"item":answer})).await;
                        notify("turn/completed",json!({"threadId":thread,"turn":{"id":turn,"status":"completed","items":[compaction,answer]}})).await;
                        thread_state.active=false;
                        continue;
                    }
                    if scenario == "question-async-prose" {
                        for id in ["finished", "empty", "partial", "replayed"] {
                            let mut item=json!({"type":"agentMessage","id":id,"delivery":"async","text":""});
                            notify("item/started",json!({"threadId":thread,"turnId":turn,"item":item})).await;
                            for delta in ["Some ", "prose"] {
                                notify("item/agentMessage/delta",json!({"threadId":thread,"turnId":turn,"itemId":id,"delta":delta})).await;
                            }
                            if id == "finished" || id == "empty" {
                                if id == "finished" { item["text"]=json!("Some prose."); }
                                notify("item/completed",json!({"threadId":thread,"turnId":turn,"item":item})).await;
                            }
                        }
                        notify("turn/completed",json!({"threadId":thread,"turn":{"id":turn,"status":"interrupted","items":[
                            {"type":"agentMessage","id":"replayed","delivery":"async","text":""}
                        ]}})).await;
                        thread_state.active=false;
                        continue;
                    }
                    if scenario == "question-async" || (scenario == "question-number" && dir.join("async-question").exists()) {
                        let question=json!({"type":"agentMessage","id":"async-item","delivery":"async","text":"Duplicate markdown question",
                            "questions":[{"title":"Which color?","options":["Amber","Blue"]},{"title":"Which shape?","options":null}]});
                        if !thread_state.approval_sent {
                            notify("item/started",json!({"threadId":thread,"turnId":turn,"item":question})).await;
                            notify("item/agentMessage/delta",json!({"threadId":thread,"turnId":turn,"itemId":"async-item","delta":"Duplicate markdown"})).await;
                            for _ in 0..2 {
                                notify("item/completed",json!({"threadId":thread,"turnId":turn,"item":question})).await;
                            }
                            thread_state.approval_sent=true;
                        }
                        if dir.join("continue").exists() {
                            notify("turn/completed",json!({"threadId":thread,"turn":{"id":turn,"status":"completed","items":[question]}})).await;
                            thread_state.active=false;journal(&dir,"terminal",json!("completed"));
                        }
                        continue;
                    }
                    if scenario.starts_with("question-") {
                        if !thread_state.approval_sent {
                            let mut params=json!({"threadId":thread,"turnId":turn,"itemId":"question-item-one","isBlocking":true,"autoResolutionMs":null,"questions":[
                                {"id":"color","header":"Color","question":"Which color?","options":[{"label":"Amber","description":"Select amber."},{"label":"Blue","description":"Select blue."}],"isOther":true,"isSecret":false},
                                {"id":"shape","header":"Shape","question":"Which shape?","options":[{"label":"Circle","description":"Select circle."},{"label":"Square","description":"Select square."}],"isOther":true,"isSecret":false}
                            ]});
                            if scenario == "question-pair" && dir.join("long-receipt").exists() {
                                // Split a four-byte scalar across the 16 KiB page boundary.
                                let line = "Select a shape. Select a shape. Select a shape. Select a shape.\n";
                                let prompt = format!("{}🦈 Which shape should we use?", line.repeat(256).trim_end());
                                params["questions"][1]["question"] = json!(prompt);
                            }
                            match scenario.as_str() {
                                "question-many" => {
                                    let mut questions = vec![params["questions"][0].clone()];
                                    for n in 2..=128 {
                                        questions.push(json!({
                                            "id":format!("q{n}"), "header":format!("Q{n}"),
                                            "question":format!("Confirm step {n}?"),
                                            "options":[{"label":format!("Step {n}"),"description":"Confirm."}],
                                            "isOther":false, "isSecret":false
                                        }));
                                    }
                                    questions.push(params["questions"][1].clone());
                                    params["questions"] = Value::Array(questions);
                                },
                                "question-secret"=>{params["questions"][0]["isSecret"]=json!(true);params["questions"][0]["question"]=json!("SECRET_PROVIDER_PAYLOAD");},
                                "question-unverifiable-secret"=>{params["questions"][0]["isSecret"]=Value::Null;},
                                "question-nonblocking"=>{params["isBlocking"]=json!(false);params["autoResolutionMs"]=json!(10);},
                                "question-duplicate-label"=>params["questions"][0]["options"][1]["label"]=json!(" Amber "),
                                "question-duplicate-id"=>params["questions"][1]["id"]=json!("color"),
                                "question-missing-item"=>{params.as_object_mut().unwrap().remove("itemId");},
                                "question-auto"=>params["autoResolutionMs"]=json!(10),
                                "question-unknown"=>{
                                    params["uiHint"]=json!({"source":"fixture"});
                                    params["questions"][0]["uiHint"]=json!({"style":"compact"});
                                    params["questions"][0]["options"][0]["badge"]=json!("recommended");
                                },
                                "question-optional-flags"=>{
                                    let question=params["questions"][0].as_object_mut().unwrap();
                                    question.remove("isSecret");
                                    question.remove("isOther");
                                },
                                "question-unverifiable-other"=>params["questions"][0]["isOther"]=json!("false"),
                                "question-missing-option-description"=>{params["questions"][0]["options"][0].as_object_mut().unwrap().remove("description");},
                                "question-null-options"=>params["questions"][0]["options"]=Value::Null,
                                "question-request-wrong-thread"=>params["threadId"]=json!("another-thread"),
                                "question-request-wrong-turn"=>params["turnId"]=json!("another-turn"),
                                _=>{}
                            }
                            requests.send(thread, thread_state.namespace_requests, json!({"id":approval_id,"method":"item/tool/requestUserInput","params":params})).await;
                            thread_state.approval_sent=true;journal(&dir,"question",json!({"id":approval_id}));
                        }
                        if matches!(scenario.as_str(), "question-nonblocking" | "question-request-wrong-thread" | "question-request-wrong-turn") && thread_state.refusal_received && dir.join("continue").exists() {
                            notify("turn/completed",json!({"threadId":thread,"turn":{"id":turn,"status":"completed","items":[]}})).await;thread_state.active=false;continue;
                        }
                        if scenario=="question-preclose" && !thread_state.request_closed && dir.join("preclose").exists() {
                            FixtureRequests::resolve(thread, thread_state.namespace_requests,json!({"threadId":thread,"requestId":approval_id})).await;
                            thread_state.request_closed=true;
                        }
                        if thread_state.request_closed && scenario=="question-preclose" && dir.join("continue").exists() {
                            notify("turn/completed",json!({"threadId":thread,"turn":{"id":turn,"status":"completed","items":[]}})).await;thread_state.active=false;
                        }
                        if thread_state.answered.is_none() {continue;}
                        if !thread_state.question_wrong_sent && dir.join("wrong").exists() {
                            let params=match scenario.as_str() {
                                "question-wrong-thread"=>json!({"threadId":"another-thread","requestId":approval_id}),
                                "question-wrong-turn"=>json!({"threadId":thread,"turnId":"another-turn","requestId":approval_id}),
                                _=>json!({"threadId":thread,"requestId":if approval_id.is_string(){json!(7)}else{json!("7")}}),
                            };
                            FixtureRequests::resolve(thread, thread_state.namespace_requests,params).await;
                            notify("item/agentMessage/delta",json!({"threadId":thread,"turnId":turn,"itemId":"assistant","delta":" Wrong notification sent."})).await;thread_state.question_wrong_sent=true;
                        }
                        if !thread_state.request_closed && dir.join("resolution").exists() {
                            FixtureRequests::resolve(thread, thread_state.namespace_requests,json!({"threadId":thread,"requestId":approval_id})).await;thread_state.request_closed=true;
                            if scenario!="question-cleanup-exit" {notify("item/agentMessage/delta",json!({"threadId":thread,"turnId":turn,"itemId":"assistant","delta":" Resolution notification sent."})).await;}
                            if scenario=="question-cleanup-exit" {std::process::exit(23);}
                        }
                        if matches!(scenario.as_str(), "question-pair" | "question-reused-id") && thread_state.request_closed && !thread_state.second_question_sent {
                            let second_id=if scenario=="question-reused-id"{approval_id.clone()}else{json!("7")};
                            requests.send(thread, thread_state.namespace_requests, json!({"id":second_id,"method":"item/tool/requestUserInput","params":{"threadId":thread,"turnId":turn,"itemId":"question-item-two","isBlocking":true,"questions":[follow_up_color(dir.join("long-question").exists())]}})).await;
                            thread_state.second_question_sent=true;
                        }
                        if scenario=="question-pair" && thread_state.second_answered && !thread_state.second_resolved && dir.join("second-resolution").exists() {
                            FixtureRequests::resolve(thread, thread_state.namespace_requests,json!({"threadId":thread,"requestId":"7"})).await;thread_state.second_resolved=true;
                        }
                        if thread_state.request_closed && dir.join("continue").exists() && (scenario!="question-pair" || thread_state.second_resolved) {
                            notify("turn/completed",json!({"threadId":thread,"turn":{"id":turn,"status":"completed","items":[]}})).await;thread_state.active=false;
                        }
                        continue;
                    }
                    if scenario=="paged-history" {
                        if !thread_state.paging_burst && dir.join("burst").exists() {
                            for i in 0..600 {
                                notify("item/agentMessage/delta",json!({"threadId":thread,"turnId":turn,"itemId":"assistant","delta":format!(" stream-{i}🙂")})).await;
                            }
                            thread_state.paging_burst=true;
                            journal(&dir,"burst-emitted",json!({"fragments":600}));
                        }
                        if thread_state.paging_revision==0 && dir.join("diff-next").exists() {
                            notify("item/completed",json!({"threadId":thread,"turnId":turn,"item":paging_file(&thread_state.workspace, 1)})).await;
                            thread_state.paging_revision=1;
                            journal(&dir,"diff-replaced",json!({"revision":1}));
                        }
                        if thread_state.paging_revision==1 && dir.join("diff-last").exists() {
                            notify("item/completed",json!({"threadId":thread,"turnId":turn,"item":paging_file(&thread_state.workspace, 2)})).await;
                            thread_state.paging_revision=2;
                            journal(&dir,"diff-replaced",json!({"revision":2}));
                        }
                        if thread_state.pressure_source_emitted && !thread_state.pressure_tail_emitted && dir.join("pressure-tail").exists() {
                            pressure_stream(&thread_state.workspace, "pressure-tail.txt", "pressure-b", thread, turn).await;
                            thread_state.pressure_tail_emitted = true;
                            journal(&dir,"pressure-tail-emitted",json!({"bytes":1024}));
                        }
                        if thread_state.pressure_source_emitted && !thread_state.pressure_more_emitted && dir.join("pressure-more").exists() {
                            pressure_stream(&thread_state.workspace, "pressure-more.txt", "pressure-b", thread, turn).await;
                            notify("item/agentMessage/delta",json!({"threadId":thread,"turnId":turn,"itemId":"assistant","delta":" pressure-more-delivered"})).await;
                            thread_state.pressure_more_emitted = true;
                            journal(&dir,"pressure-more-emitted",json!({"bytes":3*1024*1024/2}));
                        }
                        if thread_state.pressure_source_emitted { continue; }
                    }
                    if let Some(stream) = thread_state.measure.as_mut() {
                        if stream.approval && !thread_state.approval_sent && dir.join("measure-approval").exists() {
                            requests.send(thread, thread_state.namespace_requests, json!({"id":approval_id,"method":"item/commandExecution/requestApproval","params":{
                                "threadId":thread,"turnId":turn,"itemId":"work","startedAtMs":0,
                                "reason":"Measured answer during a stream","command":if stream.side_edit {"git --version > side-version.txt"} else {"measure answer"},"cwd":thread_state.workspace,"kind":"command"
                            }})).await;
                            thread_state.approval_sent=true;journal(&dir,"approval",json!({"id":approval_id,"kind":"commandExecution"}));
                        }
                        // The provider confirms an answer as soon as it arrives.
                        if thread_state.answered.is_some() && !thread_state.request_closed {
                            if stream.side_edit && thread_state.answered.as_ref().is_some_and(|(_,r)|r["decision"]=="accept") {
                                let output = std::process::Command::new("git").arg("--version").current_dir(&thread_state.workspace).output().unwrap();
                                assert!(output.status.success());
                                std::fs::write(thread_state.workspace.join("side-version.txt"),output.stdout).unwrap();
                            }
                            FixtureRequests::resolve(thread, thread_state.namespace_requests,json!({"threadId":thread,"requestId":approval_id})).await;
                            thread_state.request_closed=true;
                        }
                        if !dir.join("measure-hold").exists() {
                            for delta in stream.next() {
                                notify("item/agentMessage/delta",json!({"threadId":thread,"turnId":turn,"itemId":"assistant","delta":delta})).await;
                            }
                        }
                        if stream.finished() && !thread_state.measure_emitted {
                            thread_state.measure_emitted=true;
                            journal(&dir,"measure-stream-emitted",json!({"bytes":stream.text.len(),"fragmentBytes":stream.fragment}));
                        }
                        if dir.join("continue").exists() {
                            if scenario != "measure-reply" {
                                notify("item/completed",json!({"threadId":thread,"turnId":turn,"item":item("work","commandExecution",&thread_state.workspace,"completed")})).await;
                            }
                            let prefix = if scenario == "measure-reply" { "" } else { STREAMED_CHUNKS[0] };
                            let mut reply=item("assistant","agentMessage",&thread_state.workspace,"completed");
                            reply["text"]=json!(format!("{prefix}{}", &stream.text[..stream.emitted]));
                            notify("item/completed",json!({"threadId":thread,"turnId":turn,"item":reply})).await;
                            notify("turn/completed",json!({"threadId":thread,"turn":{"id":turn,"status":"completed","error":null,"items":[]}})).await;
                            thread_state.active=false;journal(&dir,"terminal",json!("completed"));
                        }
                        continue;
                    }
                    if let Some(tail) = &thread_state.reply_tail {
                        if !dir.join("delta-prefix-ready").is_file() { continue; }
                        for chunk in tail.as_bytes().chunks(16 * 1024) {
                            let delta = std::str::from_utf8(chunk).expect("ASCII pages");
                            notify("item/agentMessage/delta",json!({"threadId":thread,"turnId":turn,"itemId":"assistant","delta":delta})).await;
                        }
                        thread_state.reply_tail = None;
                        journal(&dir, "delta-prefix-ready", json!({"threadId":thread,"turnId":turn}));
                    }
                    if matches!(scenario.as_str(), "large-output" | "stream-reply") && thread_state.output_appends < 2 {
                        let marker = format!("append-output-{}", thread_state.output_appends + 1);
                        if dir.join(&marker).exists() {
                            let delta = if thread_state.output_appends == 0 { "E" } else { "F" };
                            let body = if partial_tail {
                                delta.to_owned()
                            } else {
                                format!("{}\n", delta.repeat(63)).repeat(256)
                            };
                            if scenario == "stream-reply" {
                                notify("item/agentMessage/delta",json!({"threadId":thread,"turnId":turn,"itemId":"assistant","delta":body})).await;
                            } else {
                                notify("item/commandExecution/outputDelta",json!({"threadId":thread,"turnId":turn,"itemId":"work","delta":body})).await;
                            }
                            thread_state.output_appends += 1;
                            journal(&dir, &marker, json!({"threadId":thread,"turnId":turn}));
                        }
                    }
                    if scenario == "stream-reply" {
                        if thread_state.output_appends == 2 && dir.join("continue").exists() {
                            notify("item/completed",json!({"threadId":thread,"turnId":turn,"item":stream_reply(true, partial_tail)})).await;
                            notify("turn/completed",json!({"threadId":thread,"turn":{"id":turn,"status":"completed","items":[]}})).await;
                            thread_state.active=false;
                            journal(&dir,"terminal",json!("completed"));
                        }
                        continue;
                    }
                    if scenario=="streamed" {
                        if !thread_state.streamed_more && dir.join("more").exists() {
                            // The already streaming main Turn cannot consume the one-shot failure.
                            if dir.join("fail-next-stream").is_file() {
                                std::fs::remove_file(dir.join("fail-next-stream")).unwrap();
                                notify("turn/completed",json!({"threadId":thread,"turn":{"id":turn,"status":"failed","error":{"message":"Codex lost its sandbox.","codexErrorInfo":"sandboxError","additionalDetails":null},"items":[]}})).await;
                                thread_state.active=false;
                                journal(&dir,"terminal",json!("failed"));
                                continue;
                            }
                            for delta in &STREAMED_CHUNKS[1..] {
                                notify("item/agentMessage/delta",json!({"threadId":thread,"turnId":turn,"itemId":"assistant","delta":delta})).await;
                            }
                            thread_state.streamed_more=true;journal(&dir,"streamed-more",json!({"chunks":STREAMED_CHUNKS.len()}));
                        }
                        if thread_state.streamed_more && dir.join("continue").exists() {
                            notify("item/completed",json!({"threadId":thread,"turnId":turn,"item":item("work","commandExecution",&thread_state.workspace,"completed")})).await;
                            let mut reply=item("assistant","agentMessage",&thread_state.workspace,"completed");reply["text"]=json!(STREAMED_CHUNKS.concat());
                            notify("item/completed",json!({"threadId":thread,"turnId":turn,"item":reply})).await;
                            notify("turn/completed",json!({"threadId":thread,"turn":{"id":turn,"status":"completed","error":null,"items":[]}})).await;
                            thread_state.active=false;journal(&dir,"terminal",json!("completed"));
                        }
                        continue;
                    }
                    // GEN-72: the first Turn stops at the account's usage limit. `usage-limit`
                    // reports the full window's reset (`limit-reset-seconds` from now, else an
                    // hour); `usage-limit-no-reset` reports none. Later Turns run as `ordinary`.
                    if scenario.starts_with("usage-limit") && !dir.join("limit-spent").exists() {
                        std::fs::write(dir.join("limit-spent"),b"").unwrap();
                        if scenario=="usage-limit" {
                            let seconds=std::fs::read_to_string(dir.join("limit-reset-seconds")).ok().and_then(|text|text.trim().parse::<u64>().ok()).unwrap_or(3600);
                            let reset=std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs()+seconds;
                            notify("account/rateLimits/updated",json!({"rateLimits":{"limitId":"codex","planType":"plus",
                                "primary":{"usedPercent":100,"windowDurationMins":300,"resetsAt":reset},
                                "secondary":{"usedPercent":61,"windowDurationMins":10080,"resetsAt":reset+86400}}})).await;
                        }
                        let error=json!({"message":"You've hit your usage limit.","codexErrorInfo":"usageLimitExceeded","additionalDetails":"You've hit your usage limit. Try again later."});
                        notify("error",json!({"threadId":thread,"turnId":turn,"willRetry":false,"error":error})).await;
                        // `usage-limit-superseded`: a later fatal error that is not a limit decides.
                        let error=if scenario=="usage-limit-superseded" {
                            let other=json!({"message":"Codex lost its sandbox.","codexErrorInfo":"sandboxError","additionalDetails":null});
                            notify("error",json!({"threadId":thread,"turnId":turn,"willRetry":false,"error":other})).await;
                            json!({"message":"Codex lost its sandbox.","codexErrorInfo":null,"additionalDetails":null})
                        } else {error};
                        notify("turn/completed",json!({"threadId":thread,"turn":{"id":turn,"status":"failed","error":error,"items":[]}})).await;
                        thread_state.active=false;journal(&dir,"terminal",json!("usage-limit"));
                        continue;
                    }
                    // A rate limit the provider retries is not a usage limit.
                    if scenario=="rate-limit-retry" && !dir.join("retry-sent").exists() {
                        std::fs::write(dir.join("retry-sent"),b"").unwrap();
                        notify("error",json!({"threadId":thread,"turnId":turn,"willRetry":true,"error":{"message":"Reconnecting... 1/5","codexErrorInfo":"usageLimitExceeded","additionalDetails":null}})).await;
                    }
                    // The provider reports its own Turn failure; the streamed message stays unfinished.
                    if scenario=="reported-failure" {
                        if dir.join("continue").exists() {
                            notify("item/completed",json!({"threadId":thread,"turnId":turn,"item":item("work","commandExecution",&thread_state.workspace,"completed")})).await;
                            notify("turn/completed",json!({"threadId":thread,"turn":{"id":turn,"status":"failed","error":{"message":REPORTED_FAILURE,"codexErrorInfo":null,"additionalDetails":null},"items":[]}})).await;
                            thread_state.active=false;journal(&dir,"terminal",json!("failed"));
                        }
                        continue;
                    }
                    // Exit mid-Turn with a distinct code, no terminal event and nothing on stderr.
                    if scenario=="silent-exit" {
                        if dir.join("continue").exists() {
                            journal(&dir,"exiting",json!({"code":SILENT_EXIT_CODE}));
                            std::process::exit(SILENT_EXIT_CODE);
                        }
                        continue;
                    }
                    let requires_approval=(scenario=="paged-history" && dir.join("paging-approval").exists()) || (!scenario.starts_with("detached-") && !matches!(scenario.as_str(),"ordinary"|"agent-sender"|"usage-limit"|"usage-limit-no-reset"|"usage-limit-superseded"|"rate-limit-retry"|"setup"|"running"|"closed-input"|"continuation-detached"|"older-version"|"newer-version"|"continuation-output"|"diff-large"|"large-diff"|"diff-unavailable"|"large-content"|"large-output"|"paged-history"));
                    if requires_approval && !thread_state.approval_sent {
                        if approval_kind=="fileChange" {notify("item/started",json!({"threadId":thread,"turnId":turn,"item":item("approval-work","fileChange",&thread_state.workspace,"inProgress")})).await;}
                        let mut params=json!({"threadId":thread,"turnId":turn,"itemId":if approval_kind=="fileChange"{"approval-work"}else{"work"},"startedAtMs":0,"reason":"Access requires a provider-native decision"});
                        if approval_kind=="commandExecution" {params["command"]=json!(if scenario=="paged-history" {std::fs::read_to_string(thread_state.workspace.join("paging-approval-command.txt")).unwrap()} else if scenario=="approval-command" && dir.join("review-command").is_file() {
                            std::fs::read_to_string(dir.join("review-command")).unwrap()
                        } else {format!("write {}",thread_state.workspace.join("approved.txt").display())});params["cwd"]=json!(thread_state.workspace);params["kind"]=json!("command");params["networkApprovalContext"]=json!({"host":"example.invalid","protocol":"https"});}
                        else if approval_kind=="fileChange" {params["grantRoot"]=json!(thread_state.workspace.join(".codex"));}
                        else {params["cwd"]=json!(thread_state.workspace);params["permissions"]=json!({"fileSystem":{"write":[thread_state.workspace.join("approved.txt")]}});}
                        if scenario=="correlation" {
                            params["proposedExecpolicyAmendment"]=json!(["fixture-command","--safe"]);
                            params["proposedNetworkPolicyAmendments"]=json!([{"host":"example.invalid","action":"deny"}]);
                            params["additionalPermissions"]=json!({"fileSystem":{"write":[thread_state.workspace.join("first.txt")]}});
                            requests.send(thread, thread_state.namespace_requests, json!({"id":7,"method":"item/commandExecution/requestApproval","params":params})).await;
                            requests.send(thread, thread_state.namespace_requests, json!({"id":"7","method":"item/permissions/requestApproval","params":{"threadId":thread,"turnId":turn,"itemId":"work","startedAtMs":0,"cwd":thread_state.workspace,"permissions":{"fileSystem":{"write":[thread_state.workspace.join("second.txt")]}},"reason":"Independent permission request"}})).await;
                        } else {requests.send(thread, thread_state.namespace_requests, json!({"id":approval_id,"method":format!("item/{approval_kind}/requestApproval"),"params":params})).await;}
                        thread_state.approval_sent=true;journal(&dir,"approval",json!({"id":approval_id,"kind":approval_kind}));
                    }
                    if scenario=="resolve-without-answer" {
                        if !thread_state.request_closed && dir.join("resolve-without-answer").exists() {
                            FixtureRequests::resolve(thread, thread_state.namespace_requests,json!({"threadId":thread,"requestId":approval_id})).await;thread_state.request_closed=true;
                        }
                        if thread_state.request_closed && dir.join("continue").exists() {
                            notify("turn/completed",json!({"threadId":thread,"turn":{"id":turn,"status":"completed","items":[]}})).await;thread_state.active=false;
                        }
                        continue;
                    }
                                                    if scenario=="correlation" {
                        if thread_state.correlated.contains_key("7") && !thread_state.first_resolved && dir.join("resolve-first").exists() {
                            assert_eq!(thread_state.correlated["7"]["decision"]["acceptWithExecpolicyAmendment"]["execpolicy_amendment"],json!(["fixture-command","--safe"]));
                            std::fs::write(thread_state.workspace.join("first.txt"),"approved").unwrap();
                            FixtureRequests::resolve(thread, thread_state.namespace_requests,json!({"threadId":thread,"requestId":7})).await;thread_state.first_resolved=true;
                        }
                        continue;
                    }
                    if scenario=="failure" && dir.join("continue").exists(){
                        emit_failure_stderr(&dir);
                        std::process::exit(23);
                    }
                    // A blocking request no adapter path supports. Questions are supported
                    // now, so a question here would test question validation instead.
                    if scenario=="unsupported" && dir.join("continue").exists(){requests.send(thread, thread_state.namespace_requests, json!({"id":"unsupported","method":"fixture/unsupportedBlockingRequest","params":{"threadId":thread,"turnId":turn,"itemId":"unsupported-work"}})).await;thread_state.active=false;continue;}
                    if requires_approval && thread_state.answered.is_none(){continue;}
                    if requires_approval && !dir.join("resolution").exists(){continue;}
                    if !requires_approval && !dir.join("continue").exists(){continue;}
                    let allowed=thread_state.answered.as_ref().map(|(_,r)|r["decision"]=="accept" || r["decision"]=="acceptForSession" || r["decision"].is_object() || r["permissions"].as_object().is_some_and(|o|!o.is_empty())).unwrap_or(true);
                    if requires_approval {
                        if allowed {std::fs::write(thread_state.workspace.join("approved.txt"),"approved\n").unwrap();
                            if approval_kind=="fileChange" {std::fs::write(thread_state.workspace.join("updated.txt"),"++ count\nkeep\nfiller 3\nfiller 4\nfiller 5\nfiller 6\nfiller 7\nnew last\n").unwrap();std::fs::remove_file(thread_state.workspace.join("deleted.txt")).unwrap();}
                        }
                        FixtureRequests::resolve(thread, thread_state.namespace_requests,json!({"threadId":thread,"requestId":approval_id})).await;
                    } else {std::fs::write(thread_state.workspace.join("ordinary.txt"),"ordinary\n").unwrap();}
                    if !requires_approval {
                        let mut change=item("ordinary-change","fileChange",&thread_state.workspace,"completed");change["changes"][0]["path"]=json!(thread_state.workspace.join("ordinary.txt"));change["changes"][0]["diff"]=json!("ordinary\n");
                        if scenario=="large-diff" {
                            let page = |letter: &str| format!("{}\n", letter.repeat(63)).repeat(256);
                            let body = page("A") + &page("B") + &page("C").repeat(126) + "🦈";
                            std::fs::write(thread_state.workspace.join("ordinary.txt"), &body).unwrap();
                            change["changes"][0]["diff"] = json!(body);
                        }
                        if scenario=="diff-large" {change["changes"]=json!([large_file_change(&thread_state.workspace)]);}
                        if scenario=="diff-unavailable" {change["changes"]=json!([{"path":thread_state.workspace.join("ordinary.txt"),"kind":{"type":"update","move_path":null},"diff":"provider body without a valid patch hunk"}]);}
                        notify("item/completed",json!({"threadId":thread,"turnId":turn,"item":change})).await;
                        let mut recovered=item("recoverable-failure","commandExecution",&thread_state.workspace,"completed");recovered["exitCode"]=json!(1);recovered["command"]=json!("Initial fixture attempt");recovered["aggregatedOutput"]=json!("The provider recovered from this command failure.");
                        notify("item/completed",json!({"threadId":thread,"turnId":turn,"item":recovered})).await;
                    }
                    if requires_approval && approval_kind=="fileChange" {notify("item/completed",json!({"threadId":thread,"turnId":turn,"item":item("approval-work","fileChange",&thread_state.workspace,if allowed{"completed"}else{"declined"})})).await;}
                    let mut completed_work=item("work","commandExecution",&thread_state.workspace,if allowed{"completed"}else{"declined"});
                    if scenario=="continuation-output" || scenario=="large-output" {completed_work["aggregatedOutput"]=Value::Null;}
                    if scenario=="large-content" {completed_work["aggregatedOutput"]=json!(std::fs::read_to_string(thread_state.workspace.join("large-command-source.txt")).unwrap());}
                    notify("item/completed",json!({"threadId":thread,"turnId":turn,"item":completed_work})).await;
                    let mut reply=item("assistant","agentMessage",&thread_state.workspace,"completed");
                    if scenario=="large-content" {reply["text"]=json!(std::fs::read_to_string(thread_state.workspace.join("large-reply-source.md")).unwrap());}
                    if scenario=="ordinary" && dir.join("image-reply").exists() {
                        reply["text"]=json!("Here is the icon.\n\n![App icon](app%20icon.png)");
                    }
                    if scenario=="workspace-preview" {
                        let separator = if cfg!(windows) { "-" } else { "%3A" };
                        reply["text"]=json!(format!("[Field notes](specs/field%20notes{separator}phase%23draft.txt:7:3) and [TypeScript notes](src/notes.ts#L7)."));
                    }
                    if scenario=="editor-links" {
                        let separator = if cfg!(windows) { "-" } else { "%3A" };
                        reply["text"]=json!(format!("[Field notes](specs/field%20notes{separator}phase%23draft.txt:7:3), [Readme](README.md:5), [Documentation](https://example.invalid/guide), and [Blocked](javascript:alert%281%29)."));
                    }
                    notify("item/completed",json!({"threadId":thread,"turnId":turn,"item":reply})).await;
                    notify("turn/completed",json!({"threadId":thread,"turn":{"id":turn,"status":"completed","error":null,"items":[]}})).await;
                    thread_state.active=false;journal(&dir,"terminal",json!("completed"));
                    if dir.join("idle-output").exists() {
                        let delta = "outside a Turn".repeat(8192);
                        for _ in 0..24 {
                            notify("item/agentMessage/delta", json!({"threadId":thread,"turnId":turn,"itemId":"idle","delta":delta})).await;
                        }
                        std::fs::write(dir.join("idle-after-result"), "").unwrap();
                        if dir.join("idle-oversized").exists() {
                            notify("fixture/oversized", json!({"data":"x".repeat(8 * 1024 * 1024)})).await;
                            continue;
                        }
                        // Tokio's blocking stdin read may still be pending.
                        std::process::exit(0);
                    }
                    if scenario=="closed-input" {std::process::exit(0);}
                }
            }
        }
    }
}
