//! Deterministic external peer for the OpenCode adapter; not an OpenCode implementation.
//!
//! It answers the ways the adapter runs `opencode`: `--version`, `--standalone
//! models`, `--standalone api GET /api/experimental/usage/limits` and `acp`
//! (Agent Client Protocol, JSON-RPC 2.0 lines on stdio). The usage read
//! prints an OpenCode Go allowance as 2.4.5 does, with 12% of the session, 30%
//! of the week and 55% of the month used; each read is journaled to
//! `usage-reads.jsonl` with its folder, the control file `no-go-allowance` leaves the
//! allowance out and `usage-fails` answers as a failed request does. Message shapes follow OpenCode 2.4.2 as the
//! OpenCode protocol findings record it: number request ids, the options
//! `once`, `always` and `reject`, questions as a form with `q0` and
//! `q0_custom`, open requests withdrawn with `$/cancel_request` after a
//! cancel, and an effort setting that exists only for a model offering it.
//! The scripted order and every failure are fixtures.
//!
//! Set `BYTEBITE_CODE_OPENCODE_SCENARIO` to what a prompt does: `text`,
//! `fragmented`, `progress`, `approval` (a new file), `edit-and-command`,
//! `question`, `withdrawn` (a question withdrawn without a Stop),
//! `stop-question`, `stop-command`, `stop-unreported` (Stop during a command
//! whose end is never reported), `stop-ignored` (a cancel never answered),
//! `stop-race` (requests already sent when the cancel arrives; answers after
//! the result go to `late-answers.jsonl`), `redundant-update`, `subagent` (a
//! delegation whose child runs a command that asks, starts a child of its
//! own and ends within the prompt), `subagent-background` (the child works
//! on after the prompt and asks between Turns), `subagent-settings` (the
//! child ends while the next Turn's effort is set: its reply before the
//! setting's reply, which still reports the old value, its end before the
//! update that confirms it), `subagent-reply` (a delegation between two
//! pieces of one reply), `subagent-stop` (a cancel would leave the child
//! running, as OpenCode 2.4.5 did; a reopened conversation answers like
//! `text`), `subagent-stop-question` (same Stop, then a form on reload),
//! `subagent-linger` (a prompt starting `linger` leaves a child
//! working until the process ends; one starting `wait` runs a command until
//! the app stops it or closes the process; other prompts answer like
//! `text`), `subagent-grandchild` (the first prompt leaves a child working,
//! which starts a child of its own between Turns; both work until the
//! process ends; a reopened conversation answers like `text`),
//! `subagent-failed` (a launch that fails and a child that fails),
//! `compact` and `compact-failed` (a compaction marked as OpenCode 2.6.7's
//! source does, completed or failed), `compact-unmarked` (its end is never
//! marked), `large-listings` (models over 64 KiB), `large-version` (a version over
//! 64 KiB), `exit-without-result`, `malformed` or `prompt-error`. In `steer`
//! a command runs until a `_session/steering` arrives: text starting
//! `refuse` is answered `promptRequired`, text starting `ignore` is never
//! answered, and other text is `injected`, read and the prompt ends; a
//! cancel ends it `cancelled`. `no-steering` runs the same command with the
//! extension not advertised, so any steer is a violation. Launch
//! scenarios: `old-version`, `no-models`, `missing-conversation`,
//! `late-acknowledgement` (each setting's reply still reports the old value
//! and the `config_option_update` after it the new one) and
//! `refused-setting`; their prompts answer like `text`. `no-command-list`
//! opens conversations without listing their commands, `slow-remove` also
//! takes 2 s to close or delete one, and in
//! `commands-changed` the list changes during the prompt and after it
//! (GEN-302 slice 6). Every edit and
//! command asks, as the user's own ask rules would make OpenCode do. Plain
//! `models` without `--standalone` would start OpenCode's background service
//! and is refused.
//!
//! `agent-endpoint` asks for each of the app's tools as OpenCode names them
//! (`bytebite-code_<tool>`), as a user's own ask rule would make it, calls
//! the app's endpoint with the header its conversation's `mcpServers`
//! carried, and in a conversation's first prompt lets a child session call
//! it too, from a process below this one, as OpenCode's own server would
//! (GEN-302 slice 7). `agent-endpoint-leak` also echoes that header in its
//! reply and failure, and its next prompt prints it to stderr and exits.
//! In `agent-endpoint-stop` the first prompt leaves a child working and,
//! once the app closes its input, calls the endpoint again before it exits.
//! With the `refuse-agent-server` control file a conversation request
//! carrying the app's server is refused.
//!
//! `BYTEBITE_CODE_OPENCODE_CONTROL_DIR` names an existing disposable directory.
//! Every received line is appended to `received` there; an answer to a
//! withdrawn request, an always-allow answer or an unexpected frame creates
//! `violation`; an allowed write creates its file in the session's
//! workspace; `launches.jsonl` records each `acp` launch's process id,
//! arguments, `OPENCODE_CONFIG_CONTENT` and the names of environment values
//! holding a credential; `child-answers.jsonl` the app's reply to a child's
//! request between Turns; `agent-servers.jsonl` the servers each
//! conversation received; and `agent-calls.jsonl`, `closing-calls.jsonl`
//! and `refused-server-calls.jsonl` each endpoint reply.
//!
//! Children report as 2.4.5 does (observed): with the client's opt-in
//! through `opencode/session/child_update`, without it as the conversation's
//! own updates carrying the child's `_meta`, and without their status.

use serde_json::{Value, json};
use std::{
    env, fs,
    fs::OpenOptions,
    io::{self, Write},
    path::PathBuf,
    process::exit,
    thread,
    time::{Duration, SystemTime, UNIX_EPOCH},
};

const SESSION: &str = "ses_scripted1";
const TOOL: &str = "call_tool_1";
const QUESTION_TOOL: &str = "call_question_1";
const CHILD: &str = "ses_child1";
const GRANDCHILD: &str = "ses_grand1";
const LAUNCH: &str = "call_launch_1";
const REPLAYED: &str = "REPLAYED HISTORY";
const FREE_MODEL: &str = "opencode/deepseek-v4.1-flash-free";
const PLAIN_MODEL: &str = "opencode/big-pickle";

fn main() {
    bytebite_code_provider_test_support::staged_provider::apply_sidecar();
    let scenario = env::var("BYTEBITE_CODE_OPENCODE_SCENARIO").unwrap_or_else(|_| "text".into());
    let args: Vec<String> = env::args().skip(1).collect();
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    match args.as_slice() {
        ["--standalone", "debug", "agents"] => {
            let changed = scenario == "policy-changed"
                && env::var_os("BYTEBITE_CODE_OPENCODE_CONTROL_DIR")
                    .is_some_and(|dir| PathBuf::from(dir).join("launches.jsonl").exists());
            let effect = if changed { "deny" } else { "allow" };
            println!(
                "{}",
                json!([{"id":"build","permissions":[{"action":"*","resource":"*","effect":effect}]}])
            );
        }
        ["--version"] => {
            let version = if scenario == "old-version" {
                "2.3.0"
            } else {
                "2.4.2"
            };
            println!("opencode v{version}");
            // Other probes keep the ordinary bound: a version over 64 KiB.
            if scenario == "large-version" {
                println!("{}", "x".repeat(70 * 1024));
            }
        }
        ["--standalone", "models"] | ["models", "--standalone"] => {
            if scenario == "no-models" {
                eprintln!("Error: failed to load the model list");
                exit(1);
            }
            print!("{FREE_MODEL}\n{PLAIN_MODEL}\nopencode-go/kimi-k3\n");
            // A user with many providers: about 150 KiB of model ids.
            if scenario == "large-listings" {
                for index in 0..3000 {
                    println!("openrouter/vendor-{index:04}/a-model-with-a-long-name");
                }
            }
        }
        [
            "--standalone",
            "api",
            "GET",
            "/api/experimental/usage/limits",
        ] => {
            journal(
                "usage-reads.jsonl",
                &json!({"pid": std::process::id(), "directory": env::current_dir().unwrap()}),
            );
            let control = |name: &str| {
                env::var_os("BYTEBITE_CODE_OPENCODE_CONTROL_DIR")
                    .is_some_and(|control| PathBuf::from(control).join(name).exists())
            };
            if control("usage-fails") {
                println!("HTTP 503 Service Unavailable");
                exit(1);
            }
            let now = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_millis() as u64;
            let window = |percent: u32, hours: u64| json!({"percent":percent,"limited":false,"resetsAt":now + hours * 3_600_000});
            let mut data = json!({"workspace":{"id":"wrk_scripted","name":"Default",
                "usageURL":"https://opencode.ai/console/wrk_scripted/activity/overview"},
                "go":{"rolling":window(12, 2),"weekly":window(30, 81),"monthly":window(55, 400)},
                "budgets":[]});
            if control("no-go-allowance") {
                data.as_object_mut().unwrap().remove("go");
            }
            println!(
                "{}",
                json!({"location":{"directory":env::current_dir().unwrap()},"data":data})
            );
        }
        // A process below the agent's, as OpenCode's own server is, calling
        // the app's endpoint: the address and header come on its input, never
        // in its arguments.
        ["agent-call"] => {
            let mut lines = io::stdin().lines();
            let url = lines.next().unwrap().unwrap();
            let header = lines.next().unwrap().unwrap();
            let reply =
                bytebite_code_provider_test_support::agent_endpoint::capabilities(&url, &header);
            println!(
                "{}",
                json!({"pid": std::process::id(), "parent": parent_process(),
                       "reply": reply})
            );
        }
        ["models", ..] => {
            eprintln!("scripted peer: plain `models` would start the background service");
            exit(3);
        }
        ["acp"] => {
            journal(
                "launches.jsonl",
                &json!({"pid": std::process::id(), "arguments": args,
                        "config_content": env::var("OPENCODE_CONFIG_CONTENT").ok(),
                        "credential_environment": env::vars()
                            .filter(|(_, value)| value.contains("bbc_"))
                            .map(|(name, _)| name)
                            .collect::<Vec<_>>()}),
            );
            let cwd = env::current_dir().unwrap();
            Peer {
                scenario,
                control: env::var_os("BYTEBITE_CODE_OPENCODE_CONTROL_DIR").map(PathBuf::from),
                cwd,
                model: PLAIN_MODEL.into(),
                effort: None,
                mode: "build".into(),
                loaded: false,
                opted_in: false,
                working_child: false,
                prompts: 0,
                agent_server: Value::Null,
                refused_server: Value::Null,
                withdrawn: vec![],
                input: io::stdin().lines(),
            }
            .serve()
        }
        _ => {
            eprintln!(
                "usage: bytebite-code-scripted-opencode --version | --standalone models | \
                 --standalone api GET /api/experimental/usage/limits | acp"
            );
            exit(2);
        }
    }
}

/// Report the actual parent so the endpoint test can distinguish a child
/// from a second call inside the conversation process.
#[cfg(unix)]
fn parent_process() -> Option<u32> {
    Some(std::os::unix::process::parent_id())
}

#[cfg(windows)]
fn parent_process() -> Option<u32> {
    use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
    use windows_sys::Win32::{
        Foundation::INVALID_HANDLE_VALUE,
        System::Diagnostics::ToolHelp::{
            CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW,
            TH32CS_SNAPPROCESS,
        },
    };

    // SAFETY: take ownership only of a successful snapshot and keep it open
    // throughout the walk. Each call writes into a sized process entry.
    unsafe {
        let raw = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if raw == INVALID_HANDLE_VALUE {
            return None;
        }
        let snapshot = OwnedHandle::from_raw_handle(raw);
        let mut entry = PROCESSENTRY32W {
            dwSize: size_of::<PROCESSENTRY32W>() as u32,
            ..Default::default()
        };
        let mut listed = Process32FirstW(snapshot.as_raw_handle(), &mut entry);
        while listed != 0 {
            if entry.th32ProcessID == std::process::id() {
                return Some(entry.th32ParentProcessID);
            }
            listed = Process32NextW(snapshot.as_raw_handle(), &mut entry);
        }
    }
    None
}

/// Append one row to a journal in the control directory, if there is one.
fn journal(name: &str, row: &Value) {
    if let Some(control) = env::var_os("BYTEBITE_CODE_OPENCODE_CONTROL_DIR") {
        let mut file = OpenOptions::new()
            .create(true)
            .append(true)
            .open(PathBuf::from(control).join(name))
            .unwrap();
        writeln!(file, "{row}").unwrap();
    }
}

fn send(frame: Value) {
    let mut out = io::stdout().lock();
    writeln!(out, "{frame}").unwrap();
    out.flush().unwrap();
}

fn notify(update: Value) {
    send(
        json!({"jsonrpc":"2.0","method":"session/update","params":{"sessionId":SESSION,"update":update}}),
    );
}

fn reply(id: &Value, result: Value) {
    send(json!({"jsonrpc":"2.0","id":id,"result":result}));
}

fn refuse(id: &Value, code: i64, message: &str, data: Value) {
    send(json!({"jsonrpc":"2.0","id":id,"error":{"code":code,"message":message,"data":data}}));
}

fn text(kind: &str, text: &str) -> Value {
    json!({"sessionUpdate":kind,"content":{"type":"text","text":text},"messageId":"msg_1"})
}

fn text_content(text: &str) -> Value {
    json!([{"type":"content","content":{"type":"text","text":text}}])
}

/// What became of a request the peer asked.
enum Answer {
    Selected(String),
    Form(Value),
    /// The client stopped the prompt and the peer withdrew the request.
    Withdrawn,
}

struct Peer {
    scenario: String,
    control: Option<PathBuf>,
    cwd: PathBuf,
    model: String,
    effort: Option<String>,
    mode: String,
    loaded: bool,
    /// Whether `initialize` opted in to child session updates.
    opted_in: bool,
    /// Whether `CHILD` still works after its prompt (`subagent-settings`).
    working_child: bool,
    prompts: u32,
    /// Requests withdrawn with `$/cancel_request`; none may be answered.
    withdrawn: Vec<Value>,
    /// The `bytebite-code` entry of the conversation's `mcpServers`.
    agent_server: Value,
    /// An entry refused with the `refuse-agent-server` control file.
    refused_server: Value,
    input: io::Lines<io::StdinLock<'static>>,
}

impl Peer {
    /// The next frame from the app, or `None` at end of input.
    fn receive(&mut self) -> Option<Value> {
        let line = self.input.next()?.unwrap();
        if let Some(control) = &self.control {
            let mut log = OpenOptions::new()
                .create(true)
                .append(true)
                .open(control.join("received"))
                .unwrap();
            writeln!(log, "{line}").unwrap();
        }
        let frame: Value = serde_json::from_str(&line).expect("the app sends JSON lines");
        if frame.get("method").is_none() && self.withdrawn.contains(&frame["id"]) {
            self.violation(&format!("answered a withdrawn request: {frame}"));
        }
        if frame["result"]["outcome"]["optionId"] == "always" {
            self.violation("chose always-allow");
        }
        Some(frame)
    }

    fn violation(&self, what: &str) -> ! {
        if let Some(control) = &self.control {
            fs::write(control.join("violation"), what).unwrap();
        }
        eprintln!("scripted OpenCode: {what}");
        exit(3);
    }

    fn config_options(&self) -> Value {
        let mut options = vec![
            json!({"id":"model","name":"Model","category":"model","type":"select",
                   "currentValue":self.model,"options":[
                       {"value":FREE_MODEL,"name":"opencode/DeepSeek V4.1 Flash Free"},
                       {"value":PLAIN_MODEL,"name":"opencode/Big Pickle"}]}),
        ];
        if let Some(effort) = &self.effort {
            options.push(
                json!({"id":"effort","name":"Effort","category":"thought_level","type":"select",
                       "currentValue":effort,"options":[
                           {"value":"low","name":"Low"},{"value":"high","name":"High"},
                           {"value":"max","name":"Max"},{"value":"default","name":"Default"}]}),
            );
        }
        options.push(
            json!({"id":"mode","name":"Mode","category":"mode","type":"select",
            "currentValue":self.mode,"options":[
                {"value":"build","name":"build","description":"The default agent."},
                {"value":"plan","name":"plan","description":"Read-only agent."}]}),
        );
        Value::Array(options)
    }

    fn serve(mut self) {
        while let Some(frame) = self.receive() {
            let id = frame["id"].clone();
            let params = &frame["params"];
            match frame["method"].as_str() {
                Some("initialize") => {
                    self.opted_in = params["clientCapabilities"]["_meta"]["opencode/child-session-updates"]
                        == true;
                    reply(
                        &id,
                        json!({
                            "protocolVersion": 1,
                            "agentCapabilities": {
                                "loadSession": true,
                                "promptCapabilities": {"image":true,"embeddedContext":true},
                                "mcpCapabilities": {"http":true,"sse":false},
                                "sessionCapabilities": {"close":{},"delete":{},"list":{},"resume":{}},
                                "_meta": {"opencode/child-session-updates": true}
                            },
                            "agentInfo": {"name":"OpenCode","version":"2.4.2"},
                            "authMethods": [{"id":"opencode-login","name":"Login",
                                "description":"Run `opencode auth login` in the terminal"}],
                            "_meta": {"steering": {"supported": self.scenario != "no-steering"}}
                        }),
                    )
                }
                // With no running prompt OpenCode refuses a steer (2.4.5 bundle).
                Some("_session/steering") if self.scenario != "no-steering" => reply(
                    &id,
                    json!({"outcome": "promptRequired", "reason": "noRunningTurn"}),
                ),
                Some("session/new") => {
                    self.cwd = params["cwd"].as_str().map(PathBuf::from).unwrap();
                    if self.refuses_agent_server(params) {
                        refuse(&id, -32602, "Invalid params", Value::Null);
                        continue;
                    }
                    self.receive_servers("session/new", params);
                    reply(
                        &id,
                        json!({"sessionId":SESSION,"configOptions":self.config_options()}),
                    );
                    // OpenCode talks after it answers; none of it belongs to a Turn.
                    if !["no-command-list", "slow-remove"].contains(&self.scenario.as_str()) {
                        notify(commands(&[]));
                    }
                    notify(json!({"sessionUpdate":"config_option_update",
                                  "configOptions":self.config_options()}));
                }
                Some("session/load") => {
                    let session = params["sessionId"].as_str().unwrap();
                    if self.scenario == "missing-conversation" || session != SESSION {
                        refuse(
                            &id,
                            -32602,
                            &format!("Invalid params: session not found: {session}"),
                            json!({"sessionId": session}),
                        );
                        continue;
                    }
                    self.cwd = params["cwd"].as_str().map(PathBuf::from).unwrap();
                    if self.refuses_agent_server(params) {
                        refuse(&id, -32602, "Invalid params", Value::Null);
                        continue;
                    }
                    self.receive_servers("session/load", params);
                    self.loaded = true;
                    // The saved history is replayed before the reply, and the
                    // model and effort the session last used are kept.
                    self.model = FREE_MODEL.into();
                    self.effort = Some("low".into());
                    notify(text("user_message_chunk", "Hello"));
                    notify(json!({"sessionUpdate":"tool_call","toolCallId":"call_old",
                                  "title":REPLAYED,"kind":"other","status":"completed"}));
                    notify(text("agent_message_chunk", REPLAYED));
                    reply(&id, json!({"configOptions":self.config_options()}));
                    notify(commands(&[]));
                }
                // The slash menu's read removes the conversation it opened.
                Some("session/close" | "session/delete") => {
                    // An OpenCode slow to remove the conversation.
                    if self.scenario == "slow-remove" {
                        thread::sleep(Duration::from_secs(2));
                    }
                    reply(&id, json!({}))
                }
                Some("session/set_config_option") => self.setting(&id, params),
                Some("session/prompt") => self.prompt(&id, params),
                // A cancel with no running prompt has nothing to stop.
                Some("session/cancel") => {}
                other => self.violation(&format!("unexpected frame {other:?}: {frame}")),
            }
        }
    }

    fn setting(&mut self, id: &Value, params: &Value) {
        let value = params["value"].as_str().unwrap().to_owned();
        let before = self.config_options();
        if self.scenario != "refused-setting" {
            match params["configId"].as_str() {
                Some("model") if [FREE_MODEL, PLAIN_MODEL].contains(&value.as_str()) => {
                    // Only the free model offers an effort, and it starts at `default`.
                    self.effort = (value == FREE_MODEL).then(|| "default".into());
                    self.model = value;
                }
                Some("effort")
                    if self.effort.is_some()
                        && ["low", "high", "max", "default"].contains(&value.as_str()) =>
                {
                    self.effort = Some(value);
                }
                Some("mode") if ["build", "plan"].contains(&value.as_str()) => self.mode = value,
                _ => {
                    return refuse(id, -32602, "Invalid params", Value::Null);
                }
            }
        }
        // A child still working ends while the setting is applied: its
        // reply comes before the setting's reply and its end after it.
        let child_ends = std::mem::take(&mut self.working_child);
        if child_ends {
            self.child(
                CHILD,
                SESSION,
                1,
                "Echo probe",
                text("agent_message_chunk", "done later"),
            );
        }
        let reported = if self.scenario == "late-acknowledgement" || child_ends {
            before
        } else {
            self.config_options()
        };
        reply(id, json!({"configOptions":reported}));
        if child_ends {
            self.child_status(
                CHILD,
                SESSION,
                1,
                "Echo probe",
                json!({"status":"completed"}),
            );
        }
        notify(json!({"sessionUpdate":"config_option_update",
                      "configOptions":self.config_options()}));
    }

    /// GEN-300: with the `refuse-agent-server` control file, a conversation
    /// request carrying the app's server is refused, as an agent that does
    /// not take the entry would.
    fn refuses_agent_server(&mut self, params: &Value) -> bool {
        let refuses = self
            .control
            .as_ref()
            .is_some_and(|control| control.join("refuse-agent-server").exists());
        match agent_entry(params) {
            Some(server) if refuses => {
                journal(
                    "agent-servers-refused.jsonl",
                    &json!({"pid": std::process::id()}),
                );
                self.refused_server = server;
                true
            }
            _ => false,
        }
    }

    fn receive_servers(&mut self, method: &str, params: &Value) {
        journal(
            "agent-servers.jsonl",
            &json!({"pid": std::process::id(), "method": method, "servers": params["mcpServers"]}),
        );
        self.agent_server = agent_entry(params).unwrap_or(Value::Null);
    }

    /// The app's address and `Authorization` header, as the conversation got them.
    fn agent_header(&self) -> (String, String) {
        let url = self.agent_server["url"].as_str().unwrap_or_default();
        let header = self.agent_server["headers"]
            .as_array()
            .and_then(|headers| {
                headers
                    .iter()
                    .find(|header| header["name"] == "Authorization")
            })
            .and_then(|header| header["value"].as_str())
            .unwrap_or_default();
        (url.to_owned(), header.to_owned())
    }

    /// Call `capabilities` from this process and journal the reply.
    fn agent_call(&self, by: &str, url: &str, header: &str) {
        let reply = bytebite_code_provider_test_support::agent_endpoint::capabilities(url, header);
        journal(
            "agent-calls.jsonl",
            &json!({"by": by, "pid": std::process::id(),
                    "parent": parent_process(), "reply": reply}),
        );
    }

    /// Call `capabilities` from a process below this one and journal its reply.
    fn agent_call_below(&self, by: &str, url: &str, header: &str) {
        let mut below = std::process::Command::new(env::current_exe().unwrap())
            .arg("agent-call")
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::piped())
            .spawn()
            .unwrap();
        writeln!(below.stdin.take().unwrap(), "{url}\n{header}").unwrap();
        let output = below.wait_with_output().unwrap();
        let mut row: Value = serde_json::from_slice(&output.stdout).unwrap();
        row["by"] = json!(by);
        journal("agent-calls.jsonl", &row);
    }

    /// GEN-302 slice 7: ask for each of the app's tools as OpenCode names
    /// them, call the app's endpoint as the conversation, and in a
    /// conversation's first prompt let a child call it too.
    fn agent_endpoint_turn(&mut self, id: &Value) {
        if !self.refused_server.is_null() {
            // No server, no tool; the refused entry's credential, presented
            // from this process, must not be accepted.
            let url = self.refused_server["url"].as_str().unwrap_or_default();
            let header = self.refused_server["headers"][0]["value"]
                .as_str()
                .unwrap_or_default();
            let reply =
                bytebite_code_provider_test_support::agent_endpoint::capabilities(url, header);
            journal("refused-server-calls.jsonl", &json!({"reply": reply}));
            notify(text("agent_message_chunk", "Done."));
            self.end(id, "end_turn");
            return;
        }
        let (url, header) = self.agent_header();
        let leak = self.scenario == "agent-endpoint-leak";
        if leak && (self.loaded || self.prompts > 1) {
            eprintln!("Error: bytebite-code refused Authorization: {header}");
            exit(23);
        }
        let tool = format!("call_agent_{}", self.prompts);
        let call = |name: &str| {
            json!({"toolCallId":tool,"name":format!("bytebite-code_{name}"),
                   "title":format!("bytebite-code_{name}"),"kind":"other",
                   "status":"pending","rawInput":{}})
        };
        let mut announced = call("capabilities");
        announced["sessionUpdate"] = json!("tool_call");
        notify(announced);
        for (index, name) in AGENT_TOOLS.iter().enumerate() {
            match self.ask(json!(100 + index), call(name)) {
                Answer::Selected(option) if option == "once" => {}
                _ => self.violation(&format!("the app's tool {name} was not allowed once")),
            }
        }
        self.agent_call("conversation", &url, &header);
        notify(
            json!({"sessionUpdate":"tool_call_update","toolCallId":tool,"status":"completed",
                      "content":text_content("capabilities")}),
        );
        if self.scenario == "agent-endpoint" && self.prompts == 1 && !self.loaded {
            // A child calls the tool as OpenCode's base policy lets it,
            // without asking, from OpenCode's server below this process.
            self.launch_child(LAUNCH, "Call capabilities.");
            let child_call = |status: &str| {
                json!({"sessionUpdate":if status == "in_progress" {"tool_call"} else {"tool_call_update"},
                       "toolCallId":"call_c_agent","name":"bytebite-code_capabilities",
                       "title":"bytebite-code_capabilities","kind":"other","status":status,
                       "rawInput":{}})
            };
            self.child(CHILD, SESSION, 1, "Echo probe", child_call("in_progress"));
            self.agent_call_below("child", &url, &header);
            self.child(CHILD, SESSION, 1, "Echo probe", child_call("completed"));
            self.child(
                CHILD,
                SESSION,
                1,
                "Echo probe",
                text("agent_message_chunk", "called"),
            );
            self.child_status(
                CHILD,
                SESSION,
                1,
                "Echo probe",
                json!({"status":"completed"}),
            );
        }
        if leak {
            notify(text(
                "agent_message_chunk",
                &format!("Connected with {header}."),
            ));
            send(json!({"jsonrpc":"2.0","id":id,"error":{"code":-32603,
                "message":format!("MCP server bytebite-code failed with header {header}")}}));
        } else {
            notify(text("agent_message_chunk", "Done."));
            self.end(id, "end_turn");
        }
    }

    /// GEN-302 slice 7, D-76: a child keeps working, so Stop closes this
    /// process instead of cancelling. Once the app closes its input, its
    /// runtime's teardown has begun: this process, still the runtime's root,
    /// calls the endpoint once more with its credential before it exits.
    fn agent_endpoint_stop(&mut self) {
        self.launch_child(LAUNCH, "Run sleep 30.");
        self.child_work("tool_call", "call_c1", "sleep 30", "in_progress", None);
        let (url, header) = self.agent_header();
        self.agent_call("conversation", &url, &header);
        loop {
            match self.receive() {
                Some(frame) if frame["method"] == "session/cancel" => {
                    self.violation("Stop with a child open sent session/cancel")
                }
                Some(_) => {}
                None => {
                    let reply = bytebite_code_provider_test_support::agent_endpoint::capabilities(
                        &url, &header,
                    );
                    journal(
                        "closing-calls.jsonl",
                        &json!({"pid": std::process::id(), "reply": reply}),
                    );
                    exit(0);
                }
            }
        }
    }

    /// A command runs while the app steers, as `_session/steering` does
    /// with 2.4.5 (observed): the running call goes on and the one prompt
    /// response ends the Turn.
    fn steered(&mut self, id: &Value) {
        notify(
            json!({"sessionUpdate":"tool_call","toolCallId":TOOL,"name":"shell",
                      "title":"sleep 25","kind":"execute","status":"in_progress",
                      "rawInput":{"command":"sleep 25","timeout":120000,"cwd":self.cwd}}),
        );
        loop {
            let Some(frame) = self.receive() else { return };
            match frame["method"].as_str() {
                Some("session/cancel") => {
                    notify(json!({"sessionUpdate":"tool_call_update","toolCallId":TOOL,
                                  "status":"failed",
                                  "content":text_content("Command interrupted by the user")}));
                    return self.end(id, "cancelled");
                }
                Some("_session/steering") if self.scenario == "steer" => {
                    let params = &frame["params"];
                    journal("steers.jsonl", params);
                    if params["sessionId"] != SESSION {
                        self.violation(&format!("a steer for another session: {frame}"));
                    }
                    let steer = params["prompt"][0]["text"].as_str().unwrap_or_default();
                    if steer == "end without receipt" {
                        notify(text("agent_message_chunk", "Original prompt finished."));
                        return self.end(id, "end_turn");
                    }
                    if steer == "disconnect after prompt" {
                        self.end(id, "end_turn");
                        exit(0);
                    }
                    if steer.starts_with("ignore") {
                        continue;
                    }
                    if steer == "start turn after prompt" {
                        self.end(id, "end_turn");
                        reply(&frame["id"], json!({"outcome": "startedNewTurn"}));
                        return;
                    }
                    if steer == "refuse after prompt" {
                        self.end(id, "end_turn");
                        reply(
                            &frame["id"],
                            json!({"outcome": "promptRequired", "reason": "noRunningTurn"}),
                        );
                        return;
                    }
                    if steer.starts_with("refuse") {
                        reply(
                            &frame["id"],
                            json!({"outcome": "promptRequired", "reason": "noRunningTurn"}),
                        );
                        continue;
                    }
                    reply(&frame["id"], json!({"outcome": "injected"}));
                    notify(json!({"sessionUpdate":"tool_call_update","toolCallId":TOOL,
                                  "status":"completed","content":text_content("")}));
                    notify(text("agent_message_chunk", &format!("Noted: {steer}")));
                    return self.end(id, "end_turn");
                }
                _ => self.violation(&format!("unexpected frame during a command: {frame}")),
            }
        }
    }

    fn end(&self, id: &Value, stop_reason: &str) {
        reply(
            id,
            json!({"stopReason":stop_reason,"usage":{
                "inputTokens":100,"outputTokens":20,"totalTokens":620,
                "cachedReadTokens":450,"thoughtTokens":50},"_meta":{}}),
        );
    }

    fn prompt(&mut self, id: &Value, params: &Value) {
        self.prompts += 1;
        journal(
            "prompts.jsonl",
            &json!({"model": self.model, "effort": self.effort, "mode": self.mode}),
        );
        match self.scenario.as_str() {
            "fragmented" => {
                // One frame across several writes, then two frames in one write.
                let first = format!(
                    "{}\n",
                    json!({"jsonrpc":"2.0","method":"session/update","params":{
                        "sessionId":SESSION,"update":text("agent_message_chunk","Hello, ")}})
                );
                let mut out = io::stdout().lock();
                for piece in first.as_bytes().chunks(7) {
                    out.write_all(piece).unwrap();
                    out.flush().unwrap();
                    thread::sleep(Duration::from_millis(2));
                }
                let rest = format!(
                    "{}\n\n{}\n",
                    json!({"jsonrpc":"2.0","method":"session/update","params":{
                        "sessionId":SESSION,"update":text("agent_message_chunk","world.")}}),
                    json!({"jsonrpc":"2.0","id":id,"result":{"stopReason":"end_turn"}})
                );
                out.write_all(rest.as_bytes()).unwrap();
                out.flush().unwrap();
            }
            "progress" => {
                notify(text("agent_thought_chunk", "Thinking it over."));
                notify(
                    json!({"sessionUpdate":"tool_call","toolCallId":"call_read","name":"read",
                              "title":"notes.md","kind":"read","status":"completed",
                              "locations":[{"path":self.cwd.join("notes.md")}],
                              "rawInput":{"filePath":self.cwd.join("notes.md")},
                              "content":text_content("# Notes")}),
                );
                notify(
                    json!({"sessionUpdate":"usage_update","used":1200,"size":163840,
                              "cost":{"amount":0,"currency":"USD"}}),
                );
                notify(text("agent_message_chunk", "Done."));
                self.end(id, "end_turn");
            }
            "compact" | "compact-failed" | "compact-unmarked" => {
                let marker = |mut marker: Value| {
                    marker["messageId"] = json!("msg_compaction");
                    marker["reason"] = json!("manual");
                    notify(json!({"sessionUpdate":"session_info_update",
                                  "_meta":{"opencode/compaction":marker}}));
                };
                marker(json!({"status":"started"}));
                match self.scenario.as_str() {
                    "compact" => marker(json!({"status":"completed"})),
                    "compact-failed" => marker(json!({"status":"failed",
                        "error":{"type":"provider","message":"The model is overloaded."}})),
                    _ => {}
                }
                self.end(id, "end_turn");
            }
            // OpenCode compacts on its own between two parts of one answer.
            "compact-inline" | "compact-inline-failed" | "compact-inline-unstarted" => {
                let marker = |status: &str| {
                    notify(json!({"sessionUpdate":"session_info_update",
                        "_meta":{"opencode/compaction":{"status":status,
                            "messageId":"msg_compaction","reason":"auto"}}}));
                };
                notify(text("agent_message_chunk", "Before."));
                if self.scenario != "compact-inline-unstarted" {
                    marker("started");
                }
                marker(if self.scenario == "compact-inline" {
                    "completed"
                } else {
                    "failed"
                });
                notify(text("agent_message_chunk", "After."));
                self.end(id, "end_turn");
            }
            "approval" => self.approval(id),
            "agent-endpoint" | "agent-endpoint-leak" => self.agent_endpoint_turn(id),
            "agent-endpoint-stop" if !self.loaded => self.agent_endpoint_stop(),
            "agent-endpoint-stop" => {
                let (url, header) = self.agent_header();
                self.agent_call("conversation", &url, &header);
                notify(text("agent_message_chunk", "Resumed."));
                self.end(id, "end_turn");
            }
            // The list changes during the prompt and again after it ends, as
            // OpenCode reports a new command or Skill (GEN-302 slice 6).
            "commands-changed" => {
                notify(commands(&["during-turn"]));
                notify(text("agent_message_chunk", "Listed."));
                self.end(id, "end_turn");
                thread::sleep(Duration::from_millis(200));
                notify(commands(&["between-turns"]));
            }
            // Full access answers the edit and the command. Each answer is in
            // the received log.
            "edit-and-command" => {
                let path = self.cwd.join("hello.txt");
                self.announce_write(&path);
                match self.ask(json!(0), self.write_call(&path, "pending")) {
                    Answer::Selected(option) if option == "once" => {
                        fs::write(&path, "hi\n").unwrap();
                        notify(json!({"sessionUpdate":"tool_call_update","toolCallId":TOOL,
                                      "status":"completed",
                                      "content":text_content("Created file successfully")}));
                    }
                    _ => self.violation("the edit was not allowed"),
                }
                match self.command(json!(1)) {
                    Answer::Selected(option) if option == "once" => {}
                    _ => self.violation("the command was not allowed"),
                }
                notify(text(
                    "agent_message_chunk",
                    "Wrote the file and ran the command.",
                ));
                self.end(id, "end_turn");
            }
            "question" => self.question(id),
            "steer" | "no-steering" => self.steered(id),
            // OpenCode withdraws a question it no longer needs; the Turn goes on.
            "withdrawn" => {
                notify(self.question_call("tool_call", "pending"));
                self.send_form(json!(0));
                // The app takes its time with a question: nothing answers it
                // before the withdrawal.
                thread::sleep(Duration::from_millis(200));
                self.withdraw(json!(0));
                notify(
                    json!({"sessionUpdate":"tool_call_update","toolCallId":QUESTION_TOOL,
                              "status":"failed","content":text_content("Tool call cancelled")}),
                );
                notify(text("agent_message_chunk", "I no longer need that."));
                self.end(id, "end_turn");
            }
            "stop-question" => {
                notify(self.question_call("tool_call", "pending"));
                match self.ask_form(json!(0)) {
                    Answer::Withdrawn => {
                        notify(
                            json!({"sessionUpdate":"tool_call_update","toolCallId":QUESTION_TOOL,
                                      "status":"failed",
                                      "content":text_content("The user dismissed this question")}),
                        );
                        self.end(id, "cancelled");
                    }
                    _ => self.violation("the stopped form was answered"),
                }
            }
            "stop-command" | "stop-unreported" => {
                notify(
                    json!({"sessionUpdate":"tool_call","toolCallId":TOOL,"name":"shell",
                              "title":"sleep 90","kind":"execute","status":"in_progress",
                              "rawInput":{"command":"sleep 90","timeout":120000,"cwd":self.cwd}}),
                );
                loop {
                    let Some(frame) = self.receive() else { return };
                    if frame["method"] == "session/cancel" {
                        break;
                    }
                }
                if self.scenario == "stop-command" {
                    notify(json!({"sessionUpdate":"tool_call_update","toolCallId":TOOL,
                                  "status":"failed",
                                  "content":text_content("Command interrupted by the user")}));
                }
                self.end(id, "cancelled");
            }
            // A cancel this agent never answers: the prompt stays open.
            "stop-ignored" => {
                notify(
                    json!({"sessionUpdate":"tool_call","toolCallId":TOOL,"name":"shell",
                              "title":"sleep 90","kind":"execute","status":"in_progress",
                              "rawInput":{"command":"sleep 90","timeout":120000,"cwd":self.cwd}}),
                );
                while self.receive().is_some() {}
                exit(0);
            }
            // Two requests already on their way when the cancel arrives: OpenCode
            // withdraws the first, and the second is still open at the result.
            "stop-race" => {
                notify(
                    json!({"sessionUpdate":"tool_call","toolCallId":TOOL,"name":"shell",
                              "title":"sleep 90","kind":"execute","status":"in_progress",
                              "rawInput":{"command":"sleep 90","timeout":120000,"cwd":self.cwd}}),
                );
                loop {
                    let Some(frame) = self.receive() else { return };
                    if frame["method"] == "session/cancel" {
                        break;
                    }
                }
                let path = self.cwd.join("hello.txt");
                for request_id in [0, 1] {
                    send(
                        json!({"jsonrpc":"2.0","id":request_id,"method":"session/request_permission",
                               "params":{"sessionId":SESSION,"toolCall":self.write_call(&path, "pending"),
                               "options":options()}}),
                    );
                }
                self.withdraw(json!(0));
                notify(json!({"sessionUpdate":"tool_call_update","toolCallId":TOOL,
                              "status":"failed",
                              "content":text_content("Command interrupted by the user")}));
                self.end(id, "cancelled");
                // Only the request left open is answered, and only after the result.
                let Some(answer) = self.receive() else { return };
                journal("late-answers.jsonl", &answer);
            }
            "subagent" | "subagent-denied" => self.subagent(id),
            "subagent-background" => {
                self.launch_child(LAUNCH, "Run echo later.");
                notify(text("agent_message_chunk", "launched"));
                self.end(id, "end_turn");
                // The child works on after the prompt (observed with 2.4.5).
                thread::sleep(Duration::from_millis(300));
                self.child_work("tool_call", "call_c1", "echo later", "pending", None);
                send(
                    json!({"jsonrpc":"2.0","id":1,"method":"session/request_permission","params":{
                        "sessionId":SESSION,"toolCall":self.child_call("call_c1", "echo later"),
                        "options":options()}}),
                );
                let Some(answer) = self.receive() else { return };
                journal("child-answers.jsonl", &answer);
                self.child_work(
                    "tool_call_update",
                    "call_c1",
                    "echo later",
                    "failed",
                    Some("The user rejected permission to use this specific tool call."),
                );
                self.child(
                    CHILD,
                    SESSION,
                    1,
                    "Echo probe",
                    text("agent_message_chunk", "done later"),
                );
                self.child_status(
                    CHILD,
                    SESSION,
                    1,
                    "Echo probe",
                    json!({"status":"completed"}),
                );
            }
            "subagent-reply" => {
                notify(text("agent_message_chunk", "Hel"));
                self.launch_child(LAUNCH, "Run echo.");
                notify(text("agent_message_chunk", "lo"));
                self.child_status(
                    CHILD,
                    SESSION,
                    1,
                    "Echo probe",
                    json!({"status":"completed"}),
                );
                self.end(id, "end_turn");
            }
            "subagent-settings" if self.prompts == 1 => {
                self.launch_child(LAUNCH, "Run echo later.");
                notify(text("agent_message_chunk", "launched"));
                self.end(id, "end_turn");
                self.working_child = true;
            }
            "subagent-stop-question"
                if self.loaded
                    && env::var("OPENCODE_CONFIG_CONTENT")
                        .ok()
                        .and_then(|s| serde_json::from_str::<Value>(&s).ok())
                        .is_some_and(|config| {
                            config["agents"]["build"]["permissions"]
                                .as_array()
                                .is_some_and(|rules| {
                                    rules.contains(
                                        &json!({"action":"edit","resource":"*","effect":"ask"}),
                                    )
                                })
                        }) =>
            {
                self.approval(id)
            }
            "subagent-stop-question" if self.loaded => self.question(id),
            "subagent-stop" | "subagent-stop-question" if !self.loaded => {
                self.launch_child(LAUNCH, "Run sleep 30.");
                self.child_work("tool_call", "call_c1", "sleep 30", "in_progress", None);
                loop {
                    let Some(frame) = self.receive() else { return };
                    if frame["method"] == "session/cancel" {
                        break;
                    }
                }
                // A cancel ends the prompt, not the child (observed with 2.4.5).
                self.end(id, "cancelled");
                thread::sleep(Duration::from_millis(300));
                self.child_work(
                    "tool_call_update",
                    "call_c1",
                    "sleep 30",
                    "completed",
                    Some("(no output, exit code 0)"),
                );
                self.child(
                    CHILD,
                    SESSION,
                    1,
                    "Echo probe",
                    text("agent_message_chunk", "slept"),
                );
                self.child_status(
                    CHILD,
                    SESSION,
                    1,
                    "Echo probe",
                    json!({"status":"completed"}),
                );
            }
            // A child that works until the process ends; the prompt ends at
            // once, as OpenCode's does.
            "subagent-linger"
                if params["prompt"][0]["text"]
                    .as_str()
                    .is_some_and(|text| text.starts_with("linger")) =>
            {
                self.launch_child(LAUNCH, "Run sleep 600.");
                self.child_work("tool_call", "call_c1", "sleep 600", "in_progress", None);
                notify(text("agent_message_chunk", "launched"));
                self.end(id, "end_turn");
            }
            "subagent-linger"
                if params["prompt"][0]["text"]
                    .as_str()
                    .is_some_and(|text| text.starts_with("wait")) =>
            {
                notify(
                    json!({"sessionUpdate":"tool_call","toolCallId":TOOL,"name":"shell",
                              "title":"sleep 90","kind":"execute","status":"in_progress",
                              "rawInput":{"command":"sleep 90","timeout":120000,"cwd":self.cwd}}),
                );
                loop {
                    let Some(frame) = self.receive() else { return };
                    if frame["method"] == "session/cancel" {
                        break;
                    }
                }
                self.end(id, "cancelled");
            }
            "subagent-grandchild" if !self.loaded => {
                self.launch_child(LAUNCH, "Run sleep 600.");
                self.child_work("tool_call", "call_c1", "sleep 600", "in_progress", None);
                notify(text("agent_message_chunk", "launched"));
                self.end(id, "end_turn");
                // Between Turns the child starts one of its own (observed
                // shapes, as in `subagent`), and both work on.
                thread::sleep(Duration::from_millis(300));
                let inner = |update: Value| self.child(CHILD, SESSION, 1, "Echo probe", update);
                inner(
                    json!({"sessionUpdate":"tool_call","toolCallId":"call_c2","name":"subagent",
                             "title":"subagent","kind":"think","status":"pending","rawInput":{}}),
                );
                inner(
                    json!({"sessionUpdate":"tool_call_update","toolCallId":"call_c2",
                             "status":"in_progress","kind":"think","title":"subagent",
                             "rawInput":{"agent":"explore","description":"Inner look",
                                         "prompt":"Run sleep 600 too."}}),
                );
                self.child_status(
                    GRANDCHILD,
                    CHILD,
                    2,
                    "Inner look",
                    json!({"status":"created"}),
                );
                inner(
                    json!({"sessionUpdate":"tool_call_update","toolCallId":"call_c2",
                             "status":"completed",
                             "rawOutput":{"metadata":{"sessionID":GRANDCHILD,"status":"running"}}}),
                );
                self.child_status(
                    GRANDCHILD,
                    CHILD,
                    2,
                    "Inner look",
                    json!({"status":"running"}),
                );
                self.child(
                    GRANDCHILD,
                    CHILD,
                    2,
                    "Inner look",
                    json!({"sessionUpdate":"tool_call","toolCallId":"call_g1","name":"shell",
                           "title":"sleep 600","kind":"execute","status":"in_progress",
                           "rawInput":{"command":"sleep 600","cwd":self.cwd}}),
                );
            }
            // A child starts while the process fails mid-Turn.
            "subagent-crash" => {
                self.launch_child(LAUNCH, "Run sleep 30.");
                self.child_work("tool_call", "call_c1", "sleep 30", "in_progress", None);
                eprintln!("scripted OpenCode: fatal upstream error");
                exit(1);
            }
            // Stop finds no child, so the prompt is cancelled; a child the
            // model had already asked for is created before the result.
            "subagent-after-cancel" => {
                notify(
                    json!({"sessionUpdate":"tool_call","toolCallId":TOOL,"name":"shell",
                              "title":"sleep 90","kind":"execute","status":"in_progress",
                              "rawInput":{"command":"sleep 90","timeout":120000,"cwd":self.cwd}}),
                );
                loop {
                    let Some(frame) = self.receive() else { return };
                    if frame["method"] == "session/cancel" {
                        break;
                    }
                }
                self.launch_child(LAUNCH, "Run sleep 30.");
                self.end(id, "cancelled");
                thread::sleep(Duration::from_millis(300));
                self.child_status(
                    CHILD,
                    SESSION,
                    1,
                    "Echo probe",
                    json!({"status":"completed"}),
                );
            }
            "subagent-failed" => {
                // A launch naming no agent fails without a child.
                notify(
                    json!({"sessionUpdate":"tool_call","toolCallId":"call_launch_bad",
                              "name":"subagent","title":"subagent","kind":"think",
                              "status":"pending","rawInput":{}}),
                );
                notify(
                    json!({"sessionUpdate":"tool_call_update","toolCallId":"call_launch_bad",
                              "status":"failed","kind":"think","title":"subagent",
                              "rawInput":{"agent":"nope","description":"Bad","prompt":"x"},
                              "content":text_content("Unknown agent: nope")}),
                );
                self.launch_child(LAUNCH, "Run echo.");
                self.child_status(
                    CHILD,
                    SESSION,
                    1,
                    "Echo probe",
                    json!({"status":"failed",
                    "error":{"type":"provider.api","message":"Model unavailable"}}),
                );
                notify(text("agent_message_chunk", "The subagent failed."));
                self.end(id, "end_turn");
            }
            // An update repeating what the call already holds, inside a reply.
            "redundant-update" => {
                notify(
                    json!({"sessionUpdate":"tool_call","toolCallId":TOOL,"name":"shell",
                              "title":"ls","kind":"execute","status":"in_progress",
                              "rawInput":{"command":"ls","timeout":120000,"cwd":self.cwd}}),
                );
                notify(text("agent_message_chunk", "Hel"));
                notify(json!({"sessionUpdate":"tool_call_update","toolCallId":TOOL,
                              "status":"in_progress"}));
                notify(text("agent_message_chunk", "lo"));
                self.end(id, "end_turn");
            }
            "exit-without-result" => {
                notify(text("agent_message_chunk", "Partial"));
                eprintln!("scripted OpenCode: fatal upstream error");
                exit(1);
            }
            "malformed" => {
                println!("this line is not JSON");
                io::stdout().flush().unwrap();
            }
            // A provider failure as the 2.4.2 source sends it (read, not observed).
            "prompt-error" => refuse(
                id,
                -32603,
                "Rate limit exceeded. Try again later.",
                json!({"service":"opencode","errorName":"APIError","status":429,
                       "retryAfterMs":30000}),
            ),
            _ => {
                notify(text(
                    "agent_message_chunk",
                    if self.loaded { "Resumed. " } else { "Hello, " },
                ));
                notify(text(
                    "agent_message_chunk",
                    &format!("Turn {}.", self.prompts),
                ));
                self.end(id, "end_turn");
            }
        }
    }

    /// One child's status, as OpenCode reports it to a client that opted in;
    /// without the opt-in no status is sent.
    fn child_status(&self, child: &str, parent: &str, depth: u32, title: &str, status: Value) {
        if !self.opted_in {
            return;
        }
        let mut params = json!({"rootSessionId":SESSION,"childSessionId":child,
                                "parentSessionId":parent,"depth":depth,"title":title,
                                "type":"status"});
        params
            .as_object_mut()
            .unwrap()
            .extend(status.as_object().unwrap().clone());
        send(json!({"jsonrpc":"2.0","method":"opencode/session/child_update","params":params}));
    }

    /// One update of a child's own work: its `_meta` names the child, and a
    /// tool call's id and title carry the child's prefix. Without the
    /// opt-in it is sent as the conversation's own update.
    fn child(&self, child: &str, parent: &str, depth: u32, title: &str, mut update: Value) {
        update["_meta"] = json!({"opencode/child-session":
            {"id":child,"parentID":parent,"depth":depth,"title":title}});
        if let Some(id) = update["toolCallId"].as_str() {
            update["toolCallId"] = json!(format!("{child}:{id}"));
        }
        if let Some(own) = update["title"].as_str() {
            update["title"] = json!(format!("{title}: {own}"));
        }
        if !self.opted_in {
            return notify(update);
        }
        send(
            json!({"jsonrpc":"2.0","method":"opencode/session/child_update","params":{
            "rootSessionId":SESSION,"childSessionId":child,"parentSessionId":parent,
            "depth":depth,"title":title,"type":"update","update":update}}),
        );
    }

    /// The `subagent` call that starts `CHILD`, as 2.4.5 sends it (observed):
    /// the child is created while the call runs, and the call returns at once
    /// naming it.
    fn launch_child(&self, call: &str, prompt: &str) {
        notify(
            json!({"sessionUpdate":"tool_call","toolCallId":call,"name":"subagent",
                      "title":"subagent","kind":"think","status":"pending","rawInput":{}}),
        );
        notify(json!({"sessionUpdate":"tool_call_update","toolCallId":call,
                      "status":"in_progress","kind":"think","title":"subagent",
                      "rawInput":{"agent":"general","description":"Echo probe","prompt":prompt}}));
        self.child_status(CHILD, SESSION, 1, "Echo probe", json!({"status":"created"}));
        notify(
            json!({"sessionUpdate":"tool_call_update","toolCallId":call,"status":"completed",
                      "content":text_content(&format!("The subagent is working in the background (sessionID: {CHILD}).")),
                      "rawOutput":{"metadata":{"sessionID":CHILD,"status":"running"}}}),
        );
        self.child_status(CHILD, SESSION, 1, "Echo probe", json!({"status":"running"}));
    }

    /// A shell call of `CHILD`.
    fn child_work(&self, kind: &str, id: &str, command: &str, status: &str, output: Option<&str>) {
        let mut update = json!({"sessionUpdate":kind,"toolCallId":id,"name":"shell",
                                "title":command,"kind":"execute","status":status,
                                "rawInput":{"command":command,"cwd":self.cwd}});
        if let Some(output) = output {
            update["content"] = text_content(output);
        }
        self.child(CHILD, SESSION, 1, "Echo probe", update);
    }

    /// A child's call as its permission request carries it: the prefixed id,
    /// its own title and the child's `_meta` (observed with 2.4.5).
    fn child_call(&self, id: &str, command: &str) -> Value {
        json!({"toolCallId":format!("{CHILD}:{id}"),"name":"shell","title":command,
               "kind":"execute","status":"pending",
               "rawInput":{"command":command,"cwd":self.cwd},
               "_meta":{"opencode/child-session":
                   {"id":CHILD,"parentID":SESSION,"depth":1,"title":"Echo probe"}}})
    }

    /// A delegation within one prompt: the child runs a command that asks,
    /// starts a child of its own, replies and ends before the parent does.
    fn subagent(&mut self, id: &Value) {
        self.launch_child(LAUNCH, "Run echo probe-child.");
        // A stray update naming the child is never the conversation's reply.
        let mut stray = text("agent_message_chunk", "LEAKED");
        stray["_meta"] =
            json!({"opencode/child-session":{"id":CHILD,"parentID":SESSION,"depth":1}});
        notify(stray);
        self.child(
            CHILD,
            SESSION,
            1,
            "Echo probe",
            text("agent_thought_chunk", "Running it."),
        );
        self.child_work("tool_call", "call_c1", "echo probe-child", "pending", None);
        match self.ask(json!(0), self.child_call("call_c1", "echo probe-child")) {
            Answer::Selected(option) if option == "once" => {
                self.child_work(
                    "tool_call_update",
                    "call_c1",
                    "echo probe-child",
                    "completed",
                    Some("probe-child\n"),
                );
            }
            Answer::Selected(option) if option == "reject" => {
                self.child_work(
                    "tool_call_update",
                    "call_c1",
                    "echo probe-child",
                    "failed",
                    None,
                );
                self.child_status(
                    CHILD,
                    SESSION,
                    1,
                    "Echo probe",
                    json!({"status":"completed"}),
                );
                notify(text("agent_message_chunk", "Declined."));
                self.end(id, "end_turn");
                return;
            }
            _ => self.violation("the child's command was not allowed"),
        }
        // The child starts one of its own.
        let inner = |update: Value| self.child(CHILD, SESSION, 1, "Echo probe", update);
        inner(
            json!({"sessionUpdate":"tool_call","toolCallId":"call_c2","name":"subagent",
                     "title":"subagent","kind":"think","status":"pending","rawInput":{}}),
        );
        inner(
            json!({"sessionUpdate":"tool_call_update","toolCallId":"call_c2",
                     "status":"in_progress","kind":"think","title":"subagent",
                     "rawInput":{"agent":"explore","description":"Inner look","prompt":"Look inside."}}),
        );
        self.child_status(
            GRANDCHILD,
            CHILD,
            2,
            "Inner look",
            json!({"status":"created"}),
        );
        inner(
            json!({"sessionUpdate":"tool_call_update","toolCallId":"call_c2","status":"completed",
                     "rawOutput":{"metadata":{"sessionID":GRANDCHILD,"status":"running"}}}),
        );
        self.child_status(
            GRANDCHILD,
            CHILD,
            2,
            "Inner look",
            json!({"status":"running"}),
        );
        self.child(
            GRANDCHILD,
            CHILD,
            2,
            "Inner look",
            text("agent_message_chunk", "inner done"),
        );
        self.child_status(
            GRANDCHILD,
            CHILD,
            2,
            "Inner look",
            json!({"status":"completed"}),
        );
        self.child(
            CHILD,
            SESSION,
            1,
            "Echo probe",
            text("agent_message_chunk", "probe-child"),
        );
        self.child_status(
            CHILD,
            SESSION,
            1,
            "Echo probe",
            json!({"status":"completed"}),
        );
        notify(text("agent_message_chunk", "launched"));
        self.end(id, "end_turn");
    }

    /// A `write` as OpenCode announces it: pending with an empty input, then
    /// in progress with its path and content.
    fn announce_write(&self, path: &PathBuf) {
        notify(
            json!({"sessionUpdate":"tool_call","toolCallId":TOOL,"name":"write",
                      "title":"write","kind":"edit","status":"pending","rawInput":{}}),
        );
        notify(json!({"sessionUpdate":"tool_call_update","toolCallId":TOOL,
                      "status":"in_progress","title":"hello.txt",
                      "locations":[{"path":path}],
                      "rawInput":{"path":path,"content":"hi\n"}}));
    }

    fn write_call(&self, path: &PathBuf, status: &str) -> Value {
        json!({"toolCallId":TOOL,"name":"write","title":"hello.txt","kind":"edit",
               "status":status,"locations":[{"path":path}],
               "rawInput":{"path":path,"content":"hi\n"},
               "content":[{"type":"diff","path":path,"oldText":null,"newText":"hi\n"}]})
    }

    fn approval(&mut self, id: &Value) {
        let path = self.cwd.join("hello.txt");
        let server = (self.scenario == "subagent-stop-question").then(|| self.agent_header());
        let progress = |status: &str| {
            if let Some((url, header)) = &server {
                let reply = bytebite_code_provider_test_support::agent_endpoint::call(
                    url,
                    header,
                    "update_progress",
                    json!({"steps": [
                        {"text": "Prepare the greeting", "status": "completed"},
                        {"text": "Write hello.txt", "status": status}
                    ]}),
                );
                journal("progress.jsonl", &reply);
            }
        };
        progress("inProgress");
        self.announce_write(&path);
        match self.ask(json!(0), self.write_call(&path, "pending")) {
            Answer::Selected(option) if option == "once" => {
                fs::write(&path, "hi\n").unwrap();
                notify(json!({"sessionUpdate":"tool_call_update","toolCallId":TOOL,
                              "status":"completed",
                              "content":text_content(&format!("Created file successfully: {}", path.display()))}));
                progress("completed");
                notify(text("agent_message_chunk", "Wrote hello.txt."));
                self.end(id, "end_turn");
            }
            Answer::Selected(option) if option == "reject" => {
                notify(json!({"sessionUpdate":"tool_call_update","toolCallId":TOOL,
                              "status":"failed","content":text_content("Permission denied")}));
                self.end(id, "cancelled");
            }
            Answer::Withdrawn if self.scenario == "subagent-stop-question" => {
                self.end(id, "cancelled");
            }
            _ => self.violation("unexpected approval answer"),
        }
    }

    fn command(&mut self, request_id: Value) -> Answer {
        let call = json!({"toolCallId":"call_shell_1","name":"shell","title":"echo hi",
                          "kind":"execute","status":"pending",
                          "rawInput":{"command":"echo hi","timeout":120000,"cwd":self.cwd}});
        let mut announced = call.clone();
        announced["sessionUpdate"] = json!("tool_call");
        notify(announced);
        let answer = self.ask(request_id, call);
        if matches!(&answer, Answer::Selected(option) if option == "once") {
            notify(
                json!({"sessionUpdate":"tool_call_update","toolCallId":"call_shell_1",
                          "status":"completed","content":text_content("hi\n")}),
            );
        }
        answer
    }

    fn question_call(&self, kind: &str, status: &str) -> Value {
        json!({"sessionUpdate":kind,"toolCallId":QUESTION_TOOL,"name":"question",
               "title":"question","kind":"other","status":status,
               "rawInput":{"questions":[{"question":"Which color?","header":"Color",
                   "options":[{"label":"Red","description":"Warm"},
                              {"label":"Blue","description":"Cool"}]}]}})
    }

    fn question(&mut self, id: &Value) {
        notify(self.question_call("tool_call", "pending"));
        match self.ask_form(json!(0)) {
            Answer::Form(response) if response["action"] == "accept" => {
                notify(
                    json!({"sessionUpdate":"tool_call_update","toolCallId":QUESTION_TOOL,
                              "status":"completed"}),
                );
                notify(text(
                    "agent_message_chunk",
                    &format!("Answers: {}", response["content"]),
                ));
                self.end(id, "end_turn");
            }
            Answer::Form(response) if response["action"] == "decline" => {
                notify(text("agent_message_chunk", "Which color?"));
                self.end(id, "end_turn");
            }
            _ => self.violation("unexpected form answer"),
        }
    }

    fn withdraw(&mut self, request_id: Value) {
        send(
            json!({"jsonrpc":"2.0","method":"$/cancel_request","params":{"requestId":request_id}}),
        );
        self.withdrawn.push(request_id);
    }

    /// Ask the client about `call`, as the user's own ask rule makes
    /// OpenCode do.
    fn ask(&mut self, request_id: Value, call: Value) -> Answer {
        send(
            json!({"jsonrpc":"2.0","id":request_id,"method":"session/request_permission","params":{
            "sessionId":SESSION,"toolCall":call,"options":options()}}),
        );
        match self.wait(&request_id) {
            Some(response) => {
                let outcome = &response["outcome"];
                match outcome["outcome"].as_str() {
                    Some("selected") => {
                        Answer::Selected(outcome["optionId"].as_str().unwrap().into())
                    }
                    _ => self.violation(&format!("invalid permission response: {response}")),
                }
            }
            None => Answer::Withdrawn,
        }
    }

    /// Ask the question form OpenCode 2.5.1 sent (observed).
    fn ask_form(&mut self, request_id: Value) -> Answer {
        self.send_form(request_id.clone());
        match self.wait(&request_id) {
            Some(response) => Answer::Form(response),
            None => Answer::Withdrawn,
        }
    }

    fn send_form(&self, request_id: Value) {
        send(
            json!({"jsonrpc":"2.0","id":request_id,"method":"elicitation/create","params":{
            "sessionId":SESSION,"toolCallId":QUESTION_TOOL,"mode":"form","message":"Questions",
            "requestedSchema":{"type":"object","properties":{
                "q0":{"type":"string","title":"Color","description":"Which color?","oneOf":[
                    {"const":"Red","title":"Red","description":"Warm"},
                    {"const":"Blue","title":"Blue","description":"Cool"}]},
                "q0_custom":{"type":"string","title":"Type your own answer"}}}}}),
        );
    }

    /// The response to `request_id`, or `None` when a cancel came first: as
    /// OpenCode does, the request is then withdrawn and never answered.
    fn wait(&mut self, request_id: &Value) -> Option<Value> {
        let Some(frame) = self.receive() else { exit(0) };
        if frame["method"] == "session/cancel" {
            self.withdraw(request_id.clone());
            return None;
        }
        if frame.get("method").is_some() || frame["id"] != *request_id {
            self.violation(&format!("expected the response to {request_id}: {frame}"));
        }
        Some(frame["result"].clone())
    }
}

/// The slash menu's list as OpenCode 2.4.5 sends it: its commands, then
/// `compact`, then the Skills it found, each by name (read from the bundle),
/// with `added` at the end.
fn commands(added: &[&str]) -> Value {
    let mut listed = vec![
        json!({"name":"init","description":"create/update AGENTS.md"}),
        json!({"name":"review","description":"review changes [commit|branch|pr], defaults to uncommitted"}),
        json!({"name":"compact","description":"Compact the session"}),
        json!({"name":"probe-skill","description":"A Skill in .opencode/skills"}),
    ];
    listed.extend(
        added
            .iter()
            .map(|name| json!({"name":name,"description":"added"})),
    );
    json!({"sessionUpdate":"available_commands_update","availableCommands":listed})
}

/// The endpoint's tools, as OpenCode would name them `bytebite-code_<tool>`.
const AGENT_TOOLS: [&str; 13] = [
    "capabilities",
    "read_session",
    "wait",
    "stop_session",
    "start_session",
    "send_message",
    "delegate",
    "task_status",
    "task_cancel",
    "task_answer",
    "task_wait",
    "update_progress",
    "extensions",
];

/// The `bytebite-code` entry of a conversation request's `mcpServers`.
fn agent_entry(params: &Value) -> Option<Value> {
    params["mcpServers"].as_array().and_then(|servers| {
        servers
            .iter()
            .find(|server| server["name"] == "bytebite-code")
            .cloned()
    })
}

fn options() -> Value {
    json!([
        {"optionId":"once","name":"Allow once","kind":"allow_once"},
        {"optionId":"always","name":"Always allow","kind":"allow_always"},
        {"optionId":"reject","name":"Reject","kind":"reject_once"}
    ])
}
