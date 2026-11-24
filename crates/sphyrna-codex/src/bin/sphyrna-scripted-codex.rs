use serde_json::{Value, json};
use std::{fs::OpenOptions, io::Write, path::PathBuf, process::Stdio, time::Duration};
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
    let dir = PathBuf::from(std::env::var_os("SPHYRNA_CODEX_CONTROL_DIR").unwrap());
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
    if completed {
        successful["result"] = json!({
            "content":[{"type":"text","text":"History reference found"}],
            "_meta":{"internal":"fixture protocol metadata"}
        });
        failed["error"] = json!({"message":"Page not found"});
        web["results"] = json!([{"title":"Manual","url":"https://example.invalid/manual"}]);
    }
    for item in [successful, failed, web] {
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
    let dir = PathBuf::from(std::env::var_os("SPHYRNA_CODEX_CONTROL_DIR").unwrap());
    if dir.join("many-files").exists() {
        for i in 0..280 {
            changes.push(json!({"path":workspace.join(format!("paging-{i:04}.txt")),"kind":{"type":"update","move_path":null},"diff":format!("--- a/paging-{i:04}.txt\n+++ b/paging-{i:04}.txt\n@@ -1 +1 @@\n-old {i}\n+revision {revision} file {i} 🙂\n")}));
        }
    }
    json!({"id":"paging-change","type":"fileChange","status":"completed","changes":changes})
}

async fn titled_work(workspace: &std::path::Path, thread: &str, turn: &str) {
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
    notify(
        "item/completed",
        item(&json!({
            "id":"check","type":"commandExecution","status":"completed","exitCode":0
        })),
    )
    .await;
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
    assert_eq!(
        PathBuf::from(&schema[1]),
        workspace.join("title-schema.json")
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
    include_layers: bool,
) -> Value {
    let mut response = if let Ok(config) = std::fs::read(directory.join("title-config.json")) {
        serde_json::from_slice::<Value>(&config).unwrap()
    } else {
        json!({"config": {}, "origins": {}, "layers": []})
    };
    response["config"]["approval_policy"] = approval.into();
    response["config"]["approvals_reviewer"] = "user".into();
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
    let mut child = std::process::Command::new("/bin/sleep")
        .arg("60")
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

#[path = "scripted_codex/shared.rs"]
mod shared;

#[tokio::main(flavor = "current_thread")]
async fn main() {
    let scenario = std::env::var("SPHYRNA_CODEX_SCENARIO").unwrap_or_else(|_| "ordinary".into());
    let dir = std::env::var_os("SPHYRNA_CODEX_CONTROL_DIR")
        .map(PathBuf::from)
        .expect("scripted peer requires control directory");
    std::fs::create_dir_all(&dir).unwrap();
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
    let sandbox = config("sandbox_mode", "workspace-write");
    let approval = config("approval_policy", "on-request");
    let sandbox_wire = match sandbox.as_str() {
        "read-only" => json!({"type":"readOnly","networkAccess":false}),
        "danger-full-access" => json!({"type":"dangerFullAccess"}),
        _ => json!({"type":"workspaceWrite","networkAccess":false,"writableRoots":[]}),
    };
    let mut thread = String::new();
    let mut resumed = false;
    let progress_turn = format!("native-turn-{}", std::process::id());
    let mut turn = if scenario == "turn-progress" {
        progress_turn.as_str()
    } else {
        "native-turn"
    };
    let mut prompt_count = 0;
    let mut attachments = 0;
    let mut thread_sandbox = sandbox_wire.clone();
    let mut effective_settings = Value::Null;
    let mut next_turn;
    let mut workspace = std::env::current_dir().unwrap();
    let mut lines = BufReader::new(tokio::io::stdin()).lines();
    let mut ticker = tokio::time::interval(Duration::from_millis(10));
    let mut active = false;
    let mut approval_sent = false;
    let mut answered: Option<(Value, Value)> = None;
    let mut interrupted = false;
    let mut held_steer = None;
    let mut correlated = std::collections::HashMap::<String, Value>::new();
    let mut first_resolved = false;
    let mut request_closed = false;
    let mut question_wrong_sent = false;
    let mut foreign_sent = false;
    let mut refusal_received = false;
    let mut second_question_sent = false;
    let mut second_answered = false;
    let mut second_resolved = false;
    let mut paging_burst = false;
    let mut paging_revision = 0;
    let mut pressure_source_emitted = false;
    let mut pressure_more_emitted = false;
    let mut streamed_more = false;
    let mut measure: Option<MeasureStream> = None;
    let mut measure_emitted = false;
    let background = scenario.starts_with("background-");
    let mut background_tasks = std::collections::BTreeSet::new();
    let mut background_origin = String::new();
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
    journal(&dir, "spawned", json!({"cwd": workspace}));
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
                    Some("account/read")=>send(json!({"id":id,"result":{"account":if scenario=="setup" && !dir.join("auth-ready").exists(){Value::Null}else if dir.join("api-key-account").exists(){json!({"type":"apiKey"})}else{json!({"type":"chatgpt","email":"fixture@example.invalid","planType":"plus"})},"requiresOpenaiAuth":true}})).await,
                    // Plan usage: a five-hour and a weekly window in the `codex` bucket.
                    Some("account/rateLimits/read") if dir.join("usage-failure").exists()=>send(json!({"id":id,"error":{"code":-32603,"message":"scripted usage read failed"}})).await,
                    Some("account/rateLimits/read")=>send(json!({"id":id,"result":{
                        "rateLimits":{"limitId":"codex","planType":"plus","primary":{"usedPercent":42,"windowDurationMins":300,"resetsAt":1_900_000_000},"secondary":{"usedPercent":7,"windowDurationMins":10080,"resetsAt":1_900_400_000}},
                        "rateLimitsByLimitId":null,"rateLimitResetCredits":null,"ordinaryUsageAllowed":true,"accountId":null,"rateLimitUpsell":null
                    }})).await,
                    Some("config/read") if scenario=="setup-hold" && !dir.join("setup-ready").exists()=>journal(&dir,"setup-held",json!({})),
                    // Setup exercises frames larger than the native transport buffer, as
                    // real installed configuration and model catalogs routinely are.
                    Some("config/read") => {
                        let include_layers = message["params"]["includeLayers"] == true;
                        let result = config_response(&dir, &scenario, &approval, &sandbox, include_layers);
                        send(json!({"id":id,"result":result})).await;
                    },
                    Some("model/list")=>{
                        while dir.join("hold-models").exists() { tokio::time::sleep(Duration::from_millis(10)).await; }
                        let mut models = vec![json!({"id":"scripted-model","model":"scripted-model","displayName":"Scripted Codex model","description":if scenario=="setup"{"Fixture model catalog. ".repeat(8192)}else{"Deterministic native protocol model".into()},"hidden":false,"isDefault":true,"defaultReasoningEffort":"low","supportedReasoningEfforts":[{"reasoningEffort":"low","description":"Fixture effort"}]})];
                        if dir.join("extended-model-catalog").exists() {
                            models.push(json!({"id":"alternate","model":"alternate","displayName":"Alternate","description":"Fixture model","hidden":false,"isDefault":false,"defaultReasoningEffort":"low","supportedReasoningEfforts":[{"reasoningEffort":"low","description":"Fixture effort"},{"reasoningEffort":"high","description":"Fixture effort"}]}));
                        }
                        send(json!({"id":id,"result":{"data":models,"nextCursor":null}})).await;
                    },
                    Some("thread/start")=>{
                        if dir.join("start-failure").exists() { send(json!({"id":id,"error":{"code":-32603,"message":"scripted conversation start failed"}})).await; continue; }
                        assert_eq!(p["approvalsReviewer"],"user");
                        let shared=p["config"]["thread_unload_delay_secs"]==0;
                        if !shared { assert_eq!(p["approvalPolicy"],approval);assert_eq!(p["sandbox"],sandbox); }
                        thread_sandbox = if shared { shared::sandbox(&p["sandbox"]) } else { sandbox_wire.clone() };
                        workspace=PathBuf::from(p["cwd"].as_str().unwrap());
                        thread=format!("native-thread-{}",std::process::id());
                        attachments += 1;
                        if attachments > 1 { thread.push_str(&format!("-{attachments}")); }
                        resumed=false;
                        if p["ephemeral"] == false { std::fs::write(dir.join(format!("conversation-{thread}")), workspace.to_string_lossy().as_bytes()).unwrap(); }
                        journal(&dir,"conversation-started",json!({"id":thread,"ephemeral":p["ephemeral"]}));
                        send(json!({"id":id,"result":{"thread":{"id":thread,"sessionId":thread,"cliVersion":"0.167.0","createdAt":0,"updatedAt":0,"cwd":workspace,"ephemeral":p["ephemeral"],"modelProvider":"openai","preview":"","projectId":null,"source":"appServer","status":{"type":"idle"},"turns":[]},"modelProvider":"openai","model":p["model"],"cwd":workspace,"approvalPolicy":p["approvalPolicy"],"approvalsReviewer":"user","sandbox":if scenario=="modes-thread-conflict" {json!({"type":"dangerFullAccess"})} else {thread_sandbox.clone()}}})).await;
                        if dir.join("idle-output").exists() {
                            for _ in 0..8 {
                                notify("item/agentMessage/delta", json!({"threadId":thread,"turnId":turn,"itemId":"idle","delta":"outside a Turn","padding":"x".repeat(128 * 1024)})).await;
                            }
                            std::fs::write(dir.join("idle-before-prompt"), "").unwrap();
                        }
                    },
                    Some("thread/resume") if p.get("cwd").is_none() => {
                        assert_eq!(p, &json!({"threadId":thread,"excludeTurns":true}));
                        let mut result = effective_settings.clone();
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
                        thread=p["threadId"].as_str().unwrap().to_owned();
                        journal(&dir,"conversation-resume",json!({"id":thread,"params":p}));
                        if dir.join("resume-missing").exists() || !dir.join(format!("conversation-{thread}")).exists() {
                            send(json!({"id":id,"error":{"code":-32600,"message":format!("no rollout found for thread id {thread}")}})).await;
                            continue;
                        }
                        assert_eq!(p["approvalsReviewer"],"user");
                        let shared=p["config"]["thread_unload_delay_secs"]==0;
                        if !shared { assert_eq!(p["approvalPolicy"],approval);assert_eq!(p["sandbox"],sandbox); }
                        thread_sandbox = if shared { shared::sandbox(&p["sandbox"]) } else { sandbox_wire.clone() };
                        workspace=PathBuf::from(p["cwd"].as_str().unwrap());resumed=true;
                        // Resume can report conversation telemetry for an earlier Turn.
                        notify("thread/tokenUsage/updated",json!({"threadId":thread,"turnId":"completed-prior-turn","tokenUsage":{"total":{},"last":{}}})).await;
                        let network=dir.join("resume-mismatch").exists();
                        let resumed_model = if dir.join("resume-model-mismatch").exists() {
                            json!("scripted-model")
                        } else {
                            p["model"].clone()
                        };
                        if scenario=="modes-resume-stale" {
                            notify("thread/settings/updated",json!({"threadId":thread,"threadSettings":{"collaborationMode":{"mode":"default","settings":{"model":p["model"],"reasoning_effort":p["config"]["model_reasoning_effort"]}},"model":p["model"],"effort":p["config"]["model_reasoning_effort"],"cwd":workspace,"approvalPolicy":approval,"approvalsReviewer":"user","sandboxPolicy":sandbox_wire}})).await;
                        }
                        let mut response=json!({"id":id,"result":{"thread":{"id":thread,"sessionId":thread,"cliVersion":"0.167.0","createdAt":0,"updatedAt":0,"cwd":workspace,"ephemeral":false,"modelProvider":"openai","preview":"","projectId":null,"source":"appServer","status":{"type":"idle"},"turns":[]},"modelProvider":"openai","model":resumed_model,"cwd":workspace,"approvalPolicy":p["approvalPolicy"],"approvalsReviewer":"user","sandbox":if network {json!({"type":"workspaceWrite","networkAccess":true,"writableRoots":[]})} else {thread_sandbox.clone()}}});
                        if scenario.starts_with("modes-resume-") && scenario != "modes-resume-absent" && scenario != "modes-resume-stale" {
                            let mode = if scenario == "modes-resume-match" || scenario == "modes-resume-effort-conflict" {"default"} else {"plan"};
                            response["result"]["collaborationMode"]=json!({"mode":mode,"settings":{"model":p["model"],"reasoning_effort":p["config"]["model_reasoning_effort"]}});
                            response["result"]["reasoningEffort"]=if scenario == "modes-resume-effort-conflict" {json!("high")} else {p["config"]["model_reasoning_effort"].clone()};
                        }
                        if scenario == "turn-progress" {
                            let previous = std::fs::read_to_string(dir.join("progress-turn")).unwrap();
                            if p["excludeTurns"] != true {
                                response["result"]["thread"]["turns"] = json!([{"id":previous,"status":"completed","items":[]}]);
                            }
                            usage(&thread, &previous, (260, 25), (160, 15)).await;
                        }
                        // A long conversation's full turns exceed one protocol frame.
                        if dir.join("long-history").exists() && p["excludeTurns"] != true {
                            response["result"]["thread"]["turns"] = json!([{"id":"old","status":"completed","items":[{"id":"old-item","type":"agentMessage","text":"x".repeat(8 * 1024 * 1024)}]}]);
                        }
                        send(response).await;
                    },
                    Some("thread/turns/list")=>{
                        assert_eq!(p["threadId"],thread.as_str());
                        if dir.join("no-turns-list-response").exists() {continue;}
                        let latest = std::fs::read_to_string(dir.join("progress-turn")).ok();
                        let data = latest.map(|id| vec![json!({"id":id,"status":"completed","items":[]})]).unwrap_or_default();
                        send(json!({"id":id,"result":{"data":data,"nextCursor":null}})).await;
                    },
                    Some("thread/settings/update") => {
                        assert_eq!(p["threadId"],thread.as_str());
                        effective_settings = p.clone();
                        send(json!({"id":id,"result":{}})).await;
                        notify("thread/settings/updated",json!({"threadId":thread,"threadSettings":effective_settings})).await;
                    },
                    Some("thread/unsubscribe") => {
                        let released = p["threadId"].as_str().unwrap();
                        if released == thread {
                            active = false;
                            background_tasks.clear();
                        }
                        send(json!({"id":id,"result":{"status":"unsubscribed"}})).await;
                        notify("thread/closed",json!({"threadId":released})).await;
                    },
                    Some("thread/backgroundTerminals/clean") => {
                        assert_eq!(p["threadId"],thread.as_str());
                        background_tasks.clear();
                        send(json!({"id":id,"result":{}})).await;
                    },
                    Some("turn/start")=>{
                        assert!(!active, "second prompt before the first Turn settled");
                        if prompt_count == 0 {
                            assert_eq!(p["sandboxPolicy"],thread_sandbox);
                        } else {
                            next_turn = format!("native-turn-{}-{}", std::process::id(), prompt_count + 1);
                            turn = &next_turn;
                        }
                        prompt_count += 1;
                        approval_sent = false;
                        answered = None;
                        interrupted = false;
                        streamed_more = false;
                        held_steer = None;
                        assert_eq!(p["threadId"],thread.as_str());
                        let warm = scenario.starts_with("modes-warm-");
                        let suppress_echo = warm && prompt_count > 1
                            && !(scenario == "modes-warm-switch-back" && prompt_count == 2)
                            && scenario != "modes-warm-conflict";
                        let mut settings=json!({"collaborationMode":p["collaborationMode"],"model":p["model"],"effort":p["effort"],"cwd":workspace,"approvalPolicy":p["approvalPolicy"],"approvalsReviewer":"user","sandboxPolicy":p["sandboxPolicy"]});
                        if !suppress_echo {
                            if scenario=="modes-settings-conflict" { settings["collaborationMode"]["mode"]=json!("default"); }
                            if scenario == "modes-warm-drift" {
                                settings["sandboxPolicy"]["excludeSlashTmp"] = json!(true);
                            }
                            if scenario == "modes-warm-conflict" && prompt_count > 1 {
                                settings["approvalPolicy"] = json!("never");
                            }
                            effective_settings = settings.clone();
                            if scenario != "modes-no-settings" && !(resumed && scenario.starts_with("modes-resume-") && scenario != "modes-resume-changed") {
                                notify("thread/settings/updated",json!({"threadId":thread,"threadSettings":settings})).await;
                            }
                        } else if scenario == "modes-warm-foreign-echo" {
                            notify("thread/settings/updated",json!({"threadId":"foreign-thread","threadSettings":settings})).await;
                        }
                        send(json!({"id":id,"result":{"turn":{"id":turn,"status":if scenario=="question-not-live"{"completed"}else{"inProgress"},"items":[]}}})).await;
                        active=true;journal(&dir,"turn-started",json!({"cwd":workspace,"model":p["model"]}));
                        if warm {
                            notify("turn/started",json!({"threadId":thread,"turn":{"id":turn,"status":"inProgress","items":[]}})).await;
                        }
                        if background {
                            journal(&dir, "background-prompt", p["input"].clone());
                            if prompt_count == 1 && !resumed {
                                background_origin = turn.into();
                                let jobs: &[&str] = if matches!(scenario.as_str(), "background-continuation" | "background-foreground") { &["job-1"] } else { &["job-1", "job-2"] };
                                for &task in jobs {
                                    if scenario != "background-roster" {
                                        background_item(&thread, turn, &workspace, task, "inProgress").await;
                                    }
                                    background_tasks.insert(task);
                                }
                                background_item("foreign-thread", turn, &workspace, "foreign-job", "inProgress").await;
                                if scenario == "background-foreground" {
                                    // A delayed start and settlement from an older Turn cannot create a task here.
                                    background_item(&thread, "previous-turn", &workspace, "stale-job", "inProgress").await;
                                    notify("turn/completed", json!({"threadId":thread,"turn":{"id":"previous-turn","status":"completed","items":[]}})).await;
                                }
                                if scenario != "background-foreground" && scenario != "background-roster" {
                                    // The model resumed generating text while its commands were still running.
                                    notify("item/started", json!({"threadId":thread,"turnId":turn,
                                        "item":{"id":"after-command","type":"agentMessage","text":""}})).await;
                                }
                                if scenario == "background-grant" {
                                    send(json!({"id":approval_id,"method":"item/commandExecution/requestApproval","params":{
                                        "threadId":thread,"turnId":turn,"itemId":"job-1",
                                        "command":"fixture background command job-1","cwd":workspace,"kind":"command"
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
                            external_tools(&thread, turn, false).await;
                            continue;
                        }
                        if scenario == "titled-work" {
                            titled_work(&workspace, &thread, turn).await;
                            active = false;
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
                            let reports = if prompt_count > 1 || resumed {
                                let prior = 80 * (prompt_count as u32 - 1 + u32::from(resumed));
                                let prior_output = 14 * (prompt_count as u32 - 1 + u32::from(resumed));
                                [((230 + prior,17 + prior_output),(50,6)), ((260 + prior,25 + prior_output),(30,8))]
                            } else {
                                [((100,10),(100,10)), ((260,25),(160,15))]
                            };
                            for (total, last) in reports {
                                usage(&thread, turn, total, last).await;
                                usage(&thread, turn, total, last).await;
                            }
                            if resumed {
                                let old = std::fs::read_to_string(dir.join("progress-turn")).unwrap();
                                usage(&thread, &old, (990, 990), (990, 990)).await;
                                notify("turn/plan/updated",json!({"threadId":thread,"turnId":old,"plan":[]})).await;
                            }
                            while dir.join("hold-progress").exists() && !dir.join("advance-progress").exists() {
                                tokio::time::sleep(Duration::from_millis(10)).await;
                            }
                            notify("turn/plan/updated",json!({"threadId":thread,"turnId":turn,"explanation":"Reported tasks","plan":steps(true)})).await;
                            notify("turn/plan/updated",json!({"threadId":thread,"turnId":turn,"plan":[{"step":"Invalid","status":"unknown"}]})).await;
                            notify("item/plan/delta",json!({"threadId":thread,"turnId":turn,"itemId":"plan","delta":"Draft plan"})).await;
                            notify("item/completed",json!({"threadId":thread,"turnId":turn,"item":{"id":"plan","type":"plan","text":"Final written plan"}})).await;
                            std::fs::write(dir.join("progress-turn"), turn).unwrap();
                            notify("turn/completed",json!({"threadId":thread,"turn":{"id":turn,"status":"completed","items":[]}})).await;
                            active=false;continue;
                        }
                        if scenario.starts_with("modes-") {
                            notify("item/plan/delta",json!({"threadId":thread,"turnId":turn,"itemId":"plan","delta":"Draft plan"})).await;
                            notify("item/completed",json!({"threadId":thread,"turnId":turn,"item":{"id":"plan","type":"plan","text":"Authoritative plan"}})).await;
                            notify("turn/completed",json!({"threadId":thread,"turn":{"id":turn,"status":"completed","items":[]}})).await;
                            if scenario == "modes-warm-drift" && prompt_count == 1 {
                                effective_settings["sandboxPolicy"]["excludeSlashTmp"] = json!(false);
                                notify("thread/settings/updated",json!({"threadId":thread,"threadSettings":effective_settings})).await;
                            }
                            active=false;continue;
                        }
                        notify("item/started",json!({"threadId":thread,"turnId":turn,"item":item("assistant","agentMessage",&workspace,"inProgress")})).await;
                        if scenario != "measure-reply" {
                            notify("item/agentMessage/delta",json!({"threadId":thread,"turnId":turn,"itemId":"assistant","delta":STREAMED_CHUNKS[0]})).await;
                        }
                        if !scenario.starts_with("mcp-approval") && scenario != "measure-reply" {
                            notify("item/started",json!({"threadId":thread,"turnId":turn,"item":item("work","commandExecution",&workspace,"inProgress")})).await;
                        }
                        if scenario == "paged-history" {
                            if dir.join("pressure-output").exists() {
                                std::fs::write(dir.join("active-peer.pid"), std::process::id().to_string()).unwrap();
                                for id in ["pressure-a", "pressure-b"] {
                                    let mut call = item(id, "commandExecution", &workspace, "inProgress");
                                    call["command"] = json!(format!("sh scripts/{id}.sh {id}.txt"));
                                    notify("item/started", json!({"threadId":thread,"turnId":turn,"item":call})).await;
                                }
                                pressure_stream(&workspace, "pressure-a.txt", "pressure-a", &thread, turn).await;
                                pressure_stream(&workspace, "pressure-b.txt", "pressure-b", &thread, turn).await;
                                pressure_source_emitted = true;
                                journal(&dir,"pressure-source-emitted",json!({"aBytes":8*1024*1024,"bBytes":7*1024*1024}));
                            }
                            if dir.join("many-items").exists() { paging_items(&workspace, &thread, turn).await; }
                            if dir.join("live-diff").exists() {
                                notify("item/completed",json!({"threadId":thread,"turnId":turn,"item":paging_file(&workspace, 0)})).await;
                            }
                        }
                        if scenario == "measure-stream" || scenario == "measure-reply" {
                            measure = Some(MeasureStream::load(&dir));
                            measure_emitted = false;
                            approval_sent = false;
                            answered = None;
                            request_closed = false;
                        }
                        if scenario == "continuation-output" {
                            notify("item/started",json!({"threadId":thread,"turnId":turn,"item":{"id":"new-kind","type":"futureActivity","summary":"fixture activity"}})).await;
                            for _ in 0..130 { notify("item/commandExecution/outputDelta",json!({"threadId":thread,"turnId":turn,"itemId":"work","delta":"x".repeat(65536)})).await; }
                            notify("item/commandExecution/outputDelta",json!({"threadId":thread,"turnId":turn,"itemId":"work","delta":"TAIL_MARKER_T8"})).await;
                        }
                        if scenario == "large-output" {
                            let body = std::fs::read_to_string(workspace.join("large-command-source.txt")).unwrap();
                            let mut start = 0;
                            while start < body.len() {
                                let mut end = (start + 65536).min(body.len());
                                while !body.is_char_boundary(end) { end -= 1; }
                                notify("item/commandExecution/outputDelta",json!({"threadId":thread,"turnId":turn,"itemId":"work","delta":&body[start..end]})).await;
                                start = end;
                            }
                        }
                        if scenario == "history-crash" {
                            let mut complete=item("assistant","agentMessage",&workspace,"completed");complete["text"]=json!("Completed before application loss.");
                            notify("item/completed",json!({"threadId":thread,"turnId":turn,"item":complete})).await;
                            notify("item/started",json!({"threadId":thread,"turnId":turn,"item":{"id":"unfinished-message","type":"agentMessage","text":""}})).await;
                            notify("item/agentMessage/delta",json!({"threadId":thread,"turnId":turn,"itemId":"unfinished-message","delta":"UNFINISHED_SECRET_FRAGMENT_H2"})).await;
                            notify("item/commandExecution/outputDelta",json!({"threadId":thread,"turnId":turn,"itemId":"work","delta":"UNFINISHED_COMMAND_FRAGMENT_H2"})).await;
                        }

                        if scenario.starts_with("history-terminal-") {
                            let mut complete=item("assistant","agentMessage",&workspace,"completed");complete["text"]=json!("Completed before terminal snapshot.");
                            notify("item/completed",json!({"threadId":thread,"turnId":turn,"item":complete})).await;
                            let mut complete=item("work","commandExecution",&workspace,"completed");complete["aggregatedOutput"]=json!("CONFIRMED_BEFORE_TERMINAL");
                            notify("item/completed",json!({"threadId":thread,"turnId":turn,"item":complete})).await;
                            let mut complete=item("completed-file","fileChange",&workspace,"completed");complete["changes"][0]["diff"]=json!("confirmed before terminal\n");
                            notify("item/completed",json!({"threadId":thread,"turnId":turn,"item":complete})).await;
                            journal(&dir,"terminal-history-ready",json!({}));
                        }
                        if scenario.starts_with("detached-") || scenario=="running" || (scenario=="continuation-detached" && resumed) {
                            let script = "import os,sys,time\nfrom pathlib import Path\nd=Path(sys.argv[1])\nwhile not (d/'detach-now').exists():time.sleep(.005)\np=os.fork()\nif p==0:\n os.setsid();p=os.fork()\n if p:os._exit(0)\n for fd in (0,1,2):os.close(fd)\n (d/'detached.pid').write_text(str(os.getpid()))\n while not (d/'after-cleanup').exists():time.sleep(.005)\n (d/'after-cleanup.txt').write_text('escaped work ran after cleanup')\n time.sleep(120);os._exit(0)\nos.waitpid(p,0)\n";
                            let mut child=std::process::Command::new("/usr/bin/python3").args(["-c",script,dir.to_str().unwrap()]).stdin(Stdio::null()).stdout(Stdio::null()).stderr(std::fs::File::create(dir.join("detached-error.txt")).unwrap()).spawn().unwrap();
                            std::thread::spawn(move || { let _=child.wait(); });
                        }
                        if scenario=="running" || scenario=="failure" {
                            std::fs::write(workspace.join("ordinary.txt"),"ordinary\n").unwrap();
                            let mut command=std::process::Command::new("sleep");command.arg("120").stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
                            #[cfg(unix)] {use std::os::unix::process::CommandExt;command.process_group(0);}
                            let mut child=command.spawn().unwrap();journal(&dir,"work-child",json!({"pid":child.id()}));
                            std::thread::spawn(move || { let _ = child.wait(); });
                        }
                    },
                    Some("turn/steer")=>{
                        if !active || interrupted || p["threadId"] != thread || p["expectedTurnId"] != turn || dir.join("steer-refuse").exists() {
                            send(json!({"id":id,"error":{"code":-32600,"message":"scripted steer refused"}})).await;
                        } else if dir.join("steer-hold").exists() {
                            held_steer=Some(id.clone());
                        } else {
                            send(json!({"id":id,"result":{"turnId":turn}})).await;
                        }
                    },
                    Some("thread/backgroundTerminals/list") => {
                        assert_eq!(p["threadId"],thread.as_str());
                        let data: Vec<_> = background_tasks.iter().map(|task| json!({
                            "processId":task,"itemId":task,"command":format!("fixture background command {task}"),"cwd":workspace
                        })).collect();
                        send(json!({"id":id,"result":{"data":data,"nextCursor":null}})).await;
                    },
                    Some("thread/backgroundTerminals/terminate") if background => {
                        assert_eq!(p["threadId"],thread.as_str());
                        if dir.join("ignore-task-stop").exists() { continue; }
                        let task=p["processId"].as_str().unwrap();
                        let terminated=background_tasks.remove(task);
                        send(json!({"id":id,"result":{"terminated":terminated}})).await;
                        if terminated {
                            background_item(&thread,&background_origin,&workspace,task,"failed").await;
                        }
                    },
                    Some("turn/interrupt")=>{interrupted=true;send(json!({"id":id,"result":{}})).await;journal(&dir,"interrupt",json!({}));},
                    None if message.get("error").is_some()=>{
                        journal(&dir,"refusal",message.clone());refusal_received=true;
                    },
                    None if message.get("result").is_some()=>{
                        if scenario == "mcp-approval-stop" && id == "late-mcp" {
                            assert!(correlated.insert("late-mcp".into(),message["result"].clone()).is_none(),"duplicate late approval response");
                            journal(&dir,"answer",json!({"id":id,"result":message["result"]}));
                            continue;
                        }
                        if scenario.starts_with("question-") {
                            if id == json!("7") && second_question_sent { assert!(!second_answered); second_answered = true; }
                            else { assert_eq!(id, approval_id); assert!(answered.is_none(),"duplicate question response"); answered=Some((id.clone(),message["result"].clone())); }
                            journal(&dir,"answer",message.clone());
                            continue;
                        }
                        if scenario=="correlation" {let key=serde_json::to_string(&id).unwrap();assert!(correlated.insert(key,message["result"].clone()).is_none(),"duplicate approval response");}
                        else {assert_eq!(id,approval_id);assert!(answered.is_none(),"duplicate approval response");answered=Some((id.clone(),message["result"].clone()));}
                        if scenario=="correlation" {journal(&dir,"answer",json!({"id":id,"result":message["result"]}));} else {journal(&dir,"answer",message["result"].clone());}
                    },
                    _=>panic!("Unexpected client message: {message}"),
                }
            },
            _=ticker.tick(),if active || background=>{
                if background {
                if !background_tasks.is_empty() && dir.join("lose-background").exists() {
                    std::process::exit(23);
                }
                if dir.join("drop-from-task-roster").exists() {
                    background_tasks.remove("job-1");
                }
                if dir.join("finish-background").exists() {
                    for task in std::mem::take(&mut background_tasks) {
                        background_item(&thread,&background_origin,&workspace,task,"completed").await;
                        if scenario == "background-continuation" {
                            background_item(&thread,&background_origin,&workspace,task,"completed").await;
                        }
                    }
                }
                if active && (interrupted || (scenario == "background-grant" && answered.is_some())
                    || dir.join("complete-user-turn").exists()) {
                    if answered.is_some() {
                        notify("serverRequest/resolved",json!({"threadId":thread,"requestId":approval_id})).await;
                    }
                    let status=if interrupted {"interrupted"} else {"completed"};
                    notify("turn/completed",json!({"threadId":thread,"turn":{"id":turn,"status":status,"error":null,"items":[]}})).await;
                    active=false;
                    journal(&dir,"terminal",json!(status));
                }
                continue;
                }
                if dir.join("steer-reply").exists() && let Some(id) = held_steer.take() {
                    send(json!({"id":id,"error":{"code":-32600,"message":"late steer refusal"}})).await;
                }
                if interrupted {
                    if scenario == "mcp-approval-stop" && !request_closed {
                        send(json!({"id":"late-mcp","method":"mcpServer/elicitation/request","params":{
                            "threadId":thread,"turnId":turn,"serverName":"calendar-tools","mode":"url",
                            "message":"Sign in to Calendar","url":"https://example.invalid/sign-in","elicitationId":"late-url"
                        }})).await;
                        request_closed = true;
                    }
                    if !dir.join("interrupt-terminal").exists(){continue;}
                    if scenario == "mcp-approval-stop" && !correlated.contains_key("late-mcp") {continue;}
                    if scenario=="correlation" {notify("serverRequest/resolved",json!({"threadId":thread,"requestId":"7"})).await;}
                    notify("turn/completed",json!({"threadId":thread,"turn":{"id":turn,"status":"interrupted","error":null,"items":[]}})).await;active=false;journal(&dir,"terminal",json!("interrupted"));continue;
                }
                if scenario == "external-tools" {
                    if dir.join("finish-external-tools").exists() {
                        external_tools(&thread, turn, true).await;
                        notify("turn/completed", json!({"threadId":thread,"turn":{"id":turn,"status":"completed","items":[]}})).await;
                        active=false;
                    }
                    continue;
                }
                if scenario.starts_with("mcp-approval") {
                    if !approval_sent {
                        let (mode, requested_schema) = match scenario.as_str() {
                            "mcp-approval-input" => ("form", json!({"type":"object","properties":{"email":{"type":"string","format":"email"}},"required":["email"]})),
                            "mcp-approval-url" => ("url", Value::Null),
                            "mcp-approval-persistence" => ("openaiForm", json!({"type":"object","properties":{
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
                        send(json!({"id":approval_id,"method":"mcpServer/elicitation/request","params":params})).await;
                        approval_sent = true;
                    }
                    if scenario == "mcp-approval-exit" && dir.join("exit-mcp-approval").exists() {
                        std::process::exit(23);
                    }
                    let automatically_declined = matches!(scenario.as_str(),
                        "mcp-approval-input" | "mcp-approval-url" | "mcp-approval-no-turn" |
                        "mcp-approval-wrong-turn" | "mcp-approval-wrong-thread" | "mcp-approval-unnamed");
                    if answered.is_some() && (automatically_declined || dir.join("resolution").exists()) {
                        let request_thread = if scenario == "mcp-approval-wrong-thread" { "another-thread" } else { &thread };
                        notify("serverRequest/resolved",json!({"threadId":request_thread,"requestId":approval_id})).await;
                        notify("item/completed",json!({"threadId":thread,"turnId":turn,"item":item("assistant","agentMessage",&workspace,"completed")})).await;
                        notify("turn/completed",json!({"threadId":thread,"turn":{"id":turn,"status":"completed","items":[]}})).await;
                        active = false;
                    }
                    continue;
                }
                if scenario=="history-crash" || (scenario=="continuation-detached" && resumed && dir.join("hold-resume").exists()) { continue; }
                // Codex's own subagent runs in another thread of the same app-server.
                if scenario=="other-thread" {
                    if !foreign_sent {
                        let foreign="subagent-thread";
                        let mut child=item("subagent-message","agentMessage",&workspace,"completed");child["text"]=json!("Subagent reply.");
                        notify("item/started",json!({"threadId":foreign,"turnId":"subagent-turn","item":item("subagent-message","agentMessage",&workspace,"inProgress")})).await;
                        notify("item/agentMessage/delta",json!({"threadId":foreign,"turnId":"subagent-turn","itemId":"subagent-message","delta":"Subagent reply."})).await;
                        notify("item/completed",json!({"threadId":foreign,"turnId":"subagent-turn","item":child})).await;
                        notify("error",json!({"threadId":foreign,"turnId":"subagent-turn","error":{"message":"subagent failure"},"willRetry":false})).await;
                        notify("turn/completed",json!({"threadId":foreign,"turn":{"id":"subagent-turn","status":"failed","error":{"message":"subagent failure"},"items":[]}})).await;
                        send(json!({"id":"foreign-approval","method":"item/commandExecution/requestApproval","params":{"threadId":foreign,"turnId":"subagent-turn","itemId":"subagent-work","startedAtMs":0,"command":"true","cwd":workspace}})).await;
                        foreign_sent=true;journal(&dir,"foreign-sent",json!({}));
                    }
                    if !refusal_received {continue;}
                    notify("item/completed",json!({"threadId":thread,"turnId":turn,"item":item("assistant","agentMessage",&workspace,"completed")})).await;
                    notify("turn/completed",json!({"threadId":thread,"turn":{"id":turn,"status":"completed","error":null,"items":[]}})).await;
                    active=false;journal(&dir,"terminal",json!("completed"));
                    continue;
                }
                if scenario.starts_with("history-terminal-") {
                    if !dir.join("continue").exists(){continue;}
                    let mut stale_command=item("work","commandExecution",&workspace,"inProgress");stale_command["aggregatedOutput"]=json!("UNFINISHED_TERMINAL_STALE_COMMAND");
                    let mut stale_file=item("completed-file","fileChange",&workspace,"inProgress");stale_file["changes"][0]["diff"]=json!("UNFINISHED_TERMINAL_STALE_DIFF");
                    let mut unfinished_command=item("unfinished-terminal-command","commandExecution",&workspace,"inProgress");unfinished_command["aggregatedOutput"]=json!("UNFINISHED_TERMINAL_NEW_COMMAND");
                    let mut unfinished_file=item("unfinished-terminal-file","fileChange",&workspace,"inProgress");unfinished_file["changes"][0]["diff"]=json!("UNFINISHED_TERMINAL_NEW_DIFF");
                    let mut final_message=item("terminal-final-message","agentMessage",&workspace,"completed");final_message["text"]=json!("Final terminal message.");
                    let mut confirmed_command=item("terminal-confirmed-command","commandExecution",&workspace,"completed");confirmed_command["aggregatedOutput"]=json!("CONFIRMED_TERMINAL_OUTPUT");
                    let mut confirmed_file=item("terminal-confirmed-file","fileChange",&workspace,"completed");confirmed_file["changes"][0]["diff"]=json!("confirmed terminal change\n");
                    let mut failed_command=item("terminal-failed-command","commandExecution",&workspace,"failed");failed_command["aggregatedOutput"]=json!("CONFIRMED_TERMINAL_FAILURE");
                    let declined_file=item("terminal-declined-file","fileChange",&workspace,"declined");
                    let outcome=if scenario.ends_with("interrupted"){"interrupted"}else{"completed"};
                    notify("turn/completed",json!({"threadId":thread,"turn":{"id":turn,"status":outcome,"error":null,"items":[stale_command,stale_file,unfinished_command,unfinished_file,final_message,confirmed_command,confirmed_file,failed_command,declined_file]}})).await;
                    active=false;journal(&dir,"terminal",json!(outcome));continue;
                }
                if scenario.starts_with("question-") {
                    if !approval_sent {
                        let mut params=json!({"threadId":thread,"turnId":turn,"itemId":"question-item-one","isBlocking":true,"autoResolutionMs":null,"questions":[
                            {"id":"color","header":"Color","question":"Which color?","options":[{"label":"Amber","description":"Select amber."},{"label":"Blue","description":"Select blue."}],"isOther":true,"isSecret":false},
                            {"id":"shape","header":"Shape","question":"Which shape?","options":[{"label":"Circle","description":"Select circle."},{"label":"Square","description":"Select square."}],"isOther":true,"isSecret":false}
                        ]});
                        match scenario.as_str() {
                            "question-secret"=>{params["questions"][0]["isSecret"]=json!(true);params["questions"][0]["question"]=json!("SECRET_PROVIDER_PAYLOAD");},
                            "question-unverifiable-secret"=>{params["questions"][0]["isSecret"]=Value::Null;},
                            "question-nonblocking"=>params["isBlocking"]=json!(false),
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
                        send(json!({"id":approval_id,"method":"item/tool/requestUserInput","params":params})).await;
                        approval_sent=true;journal(&dir,"question",json!({"id":approval_id}));
                    }
                    if matches!(scenario.as_str(), "question-nonblocking" | "question-request-wrong-thread" | "question-request-wrong-turn") && refusal_received && dir.join("continue").exists() {
                        notify("turn/completed",json!({"threadId":thread,"turn":{"id":turn,"status":"completed","items":[]}})).await;active=false;continue;
                    }
                    if scenario=="question-preclose" && !request_closed && dir.join("preclose").exists() {
                        notify("serverRequest/resolved",json!({"threadId":thread,"requestId":approval_id})).await;
                        request_closed=true;
                    }
                    if request_closed && scenario=="question-preclose" && dir.join("continue").exists() {
                        notify("turn/completed",json!({"threadId":thread,"turn":{"id":turn,"status":"completed","items":[]}})).await;active=false;
                    }
                    if answered.is_none() {continue;}
                    if !question_wrong_sent && dir.join("wrong").exists() {
                        let params=match scenario.as_str() {
                            "question-wrong-thread"=>json!({"threadId":"another-thread","requestId":approval_id}),
                            "question-wrong-turn"=>json!({"threadId":thread,"turnId":"another-turn","requestId":approval_id}),
                            _=>json!({"threadId":thread,"requestId":if approval_id.is_string(){json!(7)}else{json!("7")}}),
                        };
                        notify("serverRequest/resolved",params).await;
                        notify("item/agentMessage/delta",json!({"threadId":thread,"turnId":turn,"itemId":"assistant","delta":" Wrong notification sent."})).await;question_wrong_sent=true;
                    }
                    if !request_closed && dir.join("resolution").exists() {
                        notify("serverRequest/resolved",json!({"threadId":thread,"requestId":approval_id})).await;request_closed=true;
                        if scenario!="question-cleanup-exit" {notify("item/agentMessage/delta",json!({"threadId":thread,"turnId":turn,"itemId":"assistant","delta":" Resolution notification sent."})).await;}
                        if scenario=="question-cleanup-exit" {std::process::exit(23);}
                    }
                    if matches!(scenario.as_str(), "question-pair" | "question-reused-id") && request_closed && !second_question_sent {
                        let second_id=if scenario=="question-reused-id"{approval_id.clone()}else{json!("7")};
                        send(json!({"id":second_id,"method":"item/tool/requestUserInput","params":{"threadId":thread,"turnId":turn,"itemId":"question-item-two","isBlocking":true,"questions":[{"id":"color","header":"Color","question":"Choose again?","options":[{"label":"Amber","description":"Select amber."},{"label":"Blue","description":"Select blue."}],"isOther":false,"isSecret":false}]}})).await;
                        second_question_sent=true;
                    }
                    if scenario=="question-pair" && second_answered && !second_resolved && dir.join("second-resolution").exists() {
                        notify("serverRequest/resolved",json!({"threadId":thread,"requestId":"7"})).await;second_resolved=true;
                    }
                    if request_closed && dir.join("continue").exists() && (scenario!="question-pair" || second_resolved) {
                        notify("turn/completed",json!({"threadId":thread,"turn":{"id":turn,"status":"completed","items":[]}})).await;active=false;
                    }
                    continue;
                }
                if scenario=="paged-history" {
                    if !paging_burst && dir.join("burst").exists() {
                        for i in 0..600 {
                            notify("item/agentMessage/delta",json!({"threadId":thread,"turnId":turn,"itemId":"assistant","delta":format!(" stream-{i}🙂")})).await;
                        }
                        paging_burst=true;
                        journal(&dir,"burst-emitted",json!({"fragments":600}));
                    }
                    if paging_revision==0 && dir.join("diff-next").exists() {
                        notify("item/completed",json!({"threadId":thread,"turnId":turn,"item":paging_file(&workspace, 1)})).await;
                        paging_revision=1;
                        journal(&dir,"diff-replaced",json!({"revision":1}));
                    }
                    if paging_revision==1 && dir.join("diff-last").exists() {
                        notify("item/completed",json!({"threadId":thread,"turnId":turn,"item":paging_file(&workspace, 2)})).await;
                        paging_revision=2;
                        journal(&dir,"diff-replaced",json!({"revision":2}));
                    }
                    if pressure_source_emitted && !pressure_more_emitted && dir.join("pressure-more").exists() {
                        pressure_stream(&workspace, "pressure-more.txt", "pressure-b", &thread, turn).await;
                        notify("item/agentMessage/delta",json!({"threadId":thread,"turnId":turn,"itemId":"assistant","delta":" pressure-more-delivered"})).await;
                        pressure_more_emitted = true;
                        journal(&dir,"pressure-more-emitted",json!({"bytes":3*1024*1024/2}));
                    }
                    if pressure_source_emitted { continue; }
                }
                if let Some(stream) = measure.as_mut() {
                    if stream.approval && !approval_sent && dir.join("measure-approval").exists() {
                        send(json!({"id":approval_id,"method":"item/commandExecution/requestApproval","params":{
                            "threadId":thread,"turnId":turn,"itemId":"work","startedAtMs":0,
                            "reason":"Measured answer during a stream","command":"measure answer","cwd":workspace,"kind":"command"
                        }})).await;
                        approval_sent=true;journal(&dir,"approval",json!({"id":approval_id,"kind":"commandExecution"}));
                    }
                    // The provider confirms an answer as soon as it arrives.
                    if answered.is_some() && !request_closed {
                        notify("serverRequest/resolved",json!({"threadId":thread,"requestId":approval_id})).await;
                        request_closed=true;
                    }
                    if !dir.join("measure-hold").exists() {
                        for delta in stream.next() {
                            notify("item/agentMessage/delta",json!({"threadId":thread,"turnId":turn,"itemId":"assistant","delta":delta})).await;
                        }
                    }
                    if stream.finished() && !measure_emitted {
                        measure_emitted=true;
                        journal(&dir,"measure-stream-emitted",json!({"bytes":stream.text.len(),"fragmentBytes":stream.fragment}));
                    }
                    if dir.join("continue").exists() {
                        if scenario != "measure-reply" {
                            notify("item/completed",json!({"threadId":thread,"turnId":turn,"item":item("work","commandExecution",&workspace,"completed")})).await;
                        }
                        let prefix = if scenario == "measure-reply" { "" } else { STREAMED_CHUNKS[0] };
                        let mut reply=item("assistant","agentMessage",&workspace,"completed");
                        reply["text"]=json!(format!("{prefix}{}", &stream.text[..stream.emitted]));
                        notify("item/completed",json!({"threadId":thread,"turnId":turn,"item":reply})).await;
                        notify("turn/completed",json!({"threadId":thread,"turn":{"id":turn,"status":"completed","error":null,"items":[]}})).await;
                        active=false;journal(&dir,"terminal",json!("completed"));
                    }
                    continue;
                }
                if scenario=="streamed" {
                    if !streamed_more && dir.join("more").exists() {
                        for delta in &STREAMED_CHUNKS[1..] {
                            notify("item/agentMessage/delta",json!({"threadId":thread,"turnId":turn,"itemId":"assistant","delta":delta})).await;
                        }
                        streamed_more=true;journal(&dir,"streamed-more",json!({"chunks":STREAMED_CHUNKS.len()}));
                    }
                    if streamed_more && dir.join("continue").exists() {
                        notify("item/completed",json!({"threadId":thread,"turnId":turn,"item":item("work","commandExecution",&workspace,"completed")})).await;
                        let mut reply=item("assistant","agentMessage",&workspace,"completed");reply["text"]=json!(STREAMED_CHUNKS.concat());
                        notify("item/completed",json!({"threadId":thread,"turnId":turn,"item":reply})).await;
                        notify("turn/completed",json!({"threadId":thread,"turn":{"id":turn,"status":"completed","error":null,"items":[]}})).await;
                        active=false;journal(&dir,"terminal",json!("completed"));
                    }
                    continue;
                }
                // The provider reports its own Turn failure; the streamed message stays unfinished.
                if scenario=="reported-failure" {
                    if dir.join("continue").exists() {
                        notify("item/completed",json!({"threadId":thread,"turnId":turn,"item":item("work","commandExecution",&workspace,"completed")})).await;
                        notify("turn/completed",json!({"threadId":thread,"turn":{"id":turn,"status":"failed","error":{"message":REPORTED_FAILURE,"codexErrorInfo":null,"additionalDetails":null},"items":[]}})).await;
                        active=false;journal(&dir,"terminal",json!("failed"));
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
                let requires_approval=(scenario=="paged-history" && dir.join("paging-approval").exists()) || (!scenario.starts_with("detached-") && !matches!(scenario.as_str(),"ordinary"|"setup"|"running"|"closed-input"|"continuation-detached"|"older-version"|"newer-version"|"continuation-output"|"diff-large"|"diff-unavailable"|"large-content"|"large-output"|"paged-history"));
                if requires_approval && !approval_sent {
                    if approval_kind=="fileChange" {notify("item/started",json!({"threadId":thread,"turnId":turn,"item":item("approval-work","fileChange",&workspace,"inProgress")})).await;}
                    let mut params=json!({"threadId":thread,"turnId":turn,"itemId":if approval_kind=="fileChange"{"approval-work"}else{"work"},"startedAtMs":0,"reason":"Access requires a provider-native decision"});
                    if approval_kind=="commandExecution" {params["command"]=json!(if scenario=="paged-history" {std::fs::read_to_string(workspace.join("paging-approval-command.txt")).unwrap()} else {format!("write {}",workspace.join("approved.txt").display())});params["cwd"]=json!(workspace);params["kind"]=json!("command");params["networkApprovalContext"]=json!({"host":"example.invalid","protocol":"https"});}
                    else if approval_kind=="fileChange" {params["grantRoot"]=json!(workspace.join(".codex"));}
                    else {params["cwd"]=json!(workspace);params["permissions"]=json!({"fileSystem":{"write":[workspace.join("approved.txt")]}});}
                    if scenario=="correlation" {
                        params["proposedExecpolicyAmendment"]=json!(["fixture-command","--safe"]);
                        params["proposedNetworkPolicyAmendments"]=json!([{"host":"example.invalid","action":"deny"}]);
                        params["additionalPermissions"]=json!({"fileSystem":{"write":[workspace.join("first.txt")]}});
                        send(json!({"id":7,"method":"item/commandExecution/requestApproval","params":params})).await;
                        send(json!({"id":"7","method":"item/permissions/requestApproval","params":{"threadId":thread,"turnId":turn,"itemId":"work","startedAtMs":0,"cwd":workspace,"permissions":{"fileSystem":{"write":[workspace.join("second.txt")]}},"reason":"Independent permission request"}})).await;
                    } else {send(json!({"id":approval_id,"method":format!("item/{approval_kind}/requestApproval"),"params":params})).await;}
                    approval_sent=true;journal(&dir,"approval",json!({"id":approval_id,"kind":approval_kind}));
                }
                if scenario=="resolve-without-answer" {
                    if !request_closed && dir.join("resolve-without-answer").exists() {
                        notify("serverRequest/resolved",json!({"threadId":thread,"requestId":approval_id})).await;request_closed=true;
                    }
                    if request_closed && dir.join("continue").exists() {
                        notify("turn/completed",json!({"threadId":thread,"turn":{"id":turn,"status":"completed","items":[]}})).await;active=false;
                    }
                    continue;
                }
                                                if scenario=="correlation" {
                    if correlated.contains_key("7") && !first_resolved && dir.join("resolve-first").exists() {
                        assert_eq!(correlated["7"]["decision"]["acceptWithExecpolicyAmendment"]["execpolicy_amendment"],json!(["fixture-command","--safe"]));
                        std::fs::write(workspace.join("first.txt"),"approved").unwrap();
                        notify("serverRequest/resolved",json!({"threadId":thread,"requestId":7})).await;first_resolved=true;
                    }
                    continue;
                }
                if scenario=="failure" && dir.join("continue").exists(){
                    emit_failure_stderr(&dir);
                    std::process::exit(23);
                }
                // A blocking request no adapter path supports. Questions are supported
                // now, so a question here would test question validation instead.
                if scenario=="unsupported" && dir.join("continue").exists(){send(json!({"id":"unsupported","method":"fixture/unsupportedBlockingRequest","params":{"threadId":thread,"turnId":turn,"itemId":"unsupported-work"}})).await;active=false;continue;}
                if requires_approval && answered.is_none(){continue;}
                if requires_approval && !dir.join("resolution").exists(){continue;}
                if !requires_approval && !dir.join("continue").exists(){continue;}
                let allowed=answered.as_ref().map(|(_,r)|r["decision"]=="accept" || r["decision"]=="acceptForSession" || r["decision"].is_object() || r["permissions"].as_object().is_some_and(|o|!o.is_empty())).unwrap_or(true);
                if requires_approval {
                    if allowed {std::fs::write(workspace.join("approved.txt"),"approved\n").unwrap();
                        if approval_kind=="fileChange" {std::fs::write(workspace.join("updated.txt"),"++ count\nkeep\nfiller 3\nfiller 4\nfiller 5\nfiller 6\nfiller 7\nnew last\n").unwrap();std::fs::remove_file(workspace.join("deleted.txt")).unwrap();}
                    }
                    notify("serverRequest/resolved",json!({"threadId":thread,"requestId":approval_id})).await;
                } else {std::fs::write(workspace.join("ordinary.txt"),"ordinary\n").unwrap();}
                if !requires_approval {
                    let mut change=item("ordinary-change","fileChange",&workspace,"completed");change["changes"][0]["path"]=json!(workspace.join("ordinary.txt"));change["changes"][0]["diff"]=json!("ordinary\n");
                    if scenario=="diff-large" {change["changes"]=json!([large_file_change(&workspace)]);}
                    if scenario=="diff-unavailable" {change["changes"]=json!([{"path":workspace.join("ordinary.txt"),"kind":{"type":"update","move_path":null},"diff":"provider body without a valid patch hunk"}]);}
                    notify("item/completed",json!({"threadId":thread,"turnId":turn,"item":change})).await;
                    let mut recovered=item("recoverable-failure","commandExecution",&workspace,"completed");recovered["exitCode"]=json!(1);recovered["command"]=json!("Initial fixture attempt");recovered["aggregatedOutput"]=json!("The provider recovered from this command failure.");
                    notify("item/completed",json!({"threadId":thread,"turnId":turn,"item":recovered})).await;
                }
                if requires_approval && approval_kind=="fileChange" {notify("item/completed",json!({"threadId":thread,"turnId":turn,"item":item("approval-work","fileChange",&workspace,if allowed{"completed"}else{"declined"})})).await;}
                let mut completed_work=item("work","commandExecution",&workspace,if allowed{"completed"}else{"declined"});
                if scenario=="continuation-output" || scenario=="large-output" {completed_work["aggregatedOutput"]=Value::Null;}
                if scenario=="large-content" {completed_work["aggregatedOutput"]=json!(std::fs::read_to_string(workspace.join("large-command-source.txt")).unwrap());}
                notify("item/completed",json!({"threadId":thread,"turnId":turn,"item":completed_work})).await;
                let mut reply=item("assistant","agentMessage",&workspace,"completed");
                if scenario=="large-content" {reply["text"]=json!(std::fs::read_to_string(workspace.join("large-reply-source.md")).unwrap());}
                if scenario=="workspace-preview" {
                    reply["text"]=json!("[Field notes](specs/field%20notes%3Aphase%23draft.txt:7:3) and [TypeScript notes](src/notes.ts#L7).");
                }
                if scenario=="editor-links" {
                    reply["text"]=json!("[Field notes](specs/field%20notes%3Aphase%23draft.txt:7:3), [Readme](README.md:5), [Documentation](https://example.invalid/guide), and [Blocked](javascript:alert%281%29).");
                }
                notify("item/completed",json!({"threadId":thread,"turnId":turn,"item":reply})).await;
                notify("turn/completed",json!({"threadId":thread,"turn":{"id":turn,"status":"completed","error":null,"items":[]}})).await;
                active=false;journal(&dir,"terminal",json!("completed"));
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
