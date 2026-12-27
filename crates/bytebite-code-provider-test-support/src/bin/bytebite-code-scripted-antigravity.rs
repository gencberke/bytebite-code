//! Deterministic external peer for the Antigravity adapter; not an Antigravity implementation.
//!
//! It answers the ways the adapter runs `agy`: `--version`, `models`, `usage
//! --json` and `acp` (Agent Client Protocol, JSON-RPC 2.0 lines on stdio).
//! `usage --json` prints two quota groups as agy 1.5.30 does: Gemini with 60%
//! of its five hours and 25% of its week used, and an untouched Claude and
//! GPT group; each read is journaled to `usage-reads.jsonl`, and the control
//! file `usage-fails` makes it exit with an error instead. Message shapes
//! follow the probes recorded in the Antigravity protocol findings; the
//! scripted order and every failure are fixtures.
//!
//! Set `BYTEBITE_CODE_ANTIGRAVITY_SCENARIO` to what a prompt does: `text`,
//! `fragmented`, `progress`, `approval`, `approval-number-id`, `command`,
//! `question`, `question-interaction`, `stop-command`, `stop-exit-on-cancel`,
//! `stop-ignored` (a cancel never answered), `redundant-update`,
//! `exit-without-result`, `malformed`, `oversized`, `prompt-error`, `silent` or
//! `quota` (the first prompt ends with `refusal`, as a used-up quota does).
//! `steps` reports a checklist through `update_steps` and waits for `advance-progress`.
//! `pushed-prompt` runs a command until a second prompt arrives and hands the
//! Turn over to it (D-79); the control file `refuse-pushed-prompt` makes it
//! refuse that prompt instead, and `hold-pushed-prompt` keeps the Turn open
//! under it until a cancel. `end-before-handover` (its text a stop reason)
//! ends the running prompt with that reason instead of handing over and runs
//! the pushed prompt until a cancel, or forever with `ignore-cancel`.
//! `stop-with-push-in-flight` (`original` or `pushed`) answers neither prompt
//! until a cancel, then answers both `cancelled`, the named one first.
//! `subagents` runs one child that asks for permission; `subagent-outlives` ends
//! the prompt while that child's request is still open, and in `nested-launch`
//! a child launches its own child while the parent's reply streams. `question` asks as
//! Antigravity 1.5.20 does: a form elicitation when the client offered to
//! answer forms, else as text in the chat. `question-interaction` asks through
//! the permission method, as older runtimes are read to do. Launch scenarios: `old-protocol`,
//! `no-load-session`, `missing-conversation`, `refused-setting`, `signed-out`
//! and `old-version`; their prompts answer like `text`. `no-command-list`
//! opens conversations without sending the command list (GEN-75).
//!
//! `agent-endpoint` asks for the app's `mcp_bytebite-code_capabilities` and,
//! once allowed, calls the app's endpoint with the header the session's
//! `mcpServers` carried (GEN-300); `agent-endpoint-leak` also echoes that
//! header in its reply and failure, and its second prompt prints it to stderr
//! and exits.
//!
//! `BYTEBITE_CODE_ANTIGRAVITY_CONTROL_DIR` names an existing disposable directory.
//! Every received line is appended to `received` there, a request answered
//! with another id or an always-allow option creates `violation`, and an
//! allowed write creates `hello.txt` in the session's workspace. The
//! journals `launches.jsonl`, `agent-servers.jsonl` and `agent-calls.jsonl`
//! record each launch's arguments and the names of environment values holding
//! a credential, the servers each session received, and each endpoint reply.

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

const SESSION: &str = "scripted-session-1";
const TOOL: &str = "tool-1";
const QUESTION_TOOL: &str = "call_question_1";
const REPLAYED: &str = "REPLAYED HISTORY";

struct Peer {
    scenario: String,
    control: Option<PathBuf>,
    cwd: PathBuf,
    model: String,
    thought_level: String,
    mode: String,
    loaded: bool,
    prompts: u32,
    /// Whether the client offered to answer form elicitations.
    forms: bool,
    /// The `bytebite-code` entry of the session's `mcpServers`.
    agent_server: Value,
    /// An entry refused with the `refuse-agent-server` control file.
    refused_server: Value,
    input: io::Lines<io::StdinLock<'static>>,
}

fn main() {
    bytebite_code_provider_test_support::staged_provider::apply_sidecar();
    let scenario = env::var("BYTEBITE_CODE_ANTIGRAVITY_SCENARIO").unwrap_or_else(|_| "text".into());
    let args: Vec<String> = env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        Some("--version") => {
            println!(
                "{}",
                if scenario == "old-version" {
                    "1.4.0"
                } else if scenario == "dashboard" {
                    "1.6.2"
                } else {
                    "1.5.20"
                }
            );
        }
        Some("models") => {
            eprintln!("Fetching available models...");
            if scenario == "signed-out-1.6.4" {
                eprintln!(
                    "Error: Please sign in to view available models. Launch the CLI without arguments to sign in."
                );
                exit(1);
            }
            if scenario == "signed-out" {
                eprintln!("Error: you are not signed in.");
                exit(1);
            }
            print!(
                "scripted-model-high\tScripted Model (High)\n\
                 scripted-model-medium\tScripted Model (Medium)\n\
                 scripted-model-low\tScripted Model (Low)\n\
                 gemini-4-neon-high\tGemini 4 Neon (High)\n\
                 gemini-4-neon-xhigh\tGemini 4 Neon (XHigh)\n\
                 gemini-pro-orchestrator\tOrchestrator (Carbon)\n"
            );
        }
        Some("usage") if args[1..] == ["--json"] => {
            journal("usage-reads.jsonl", &json!({"pid": std::process::id()}));
            let fails = env::var_os("BYTEBITE_CODE_ANTIGRAVITY_CONTROL_DIR")
                .is_some_and(|control| PathBuf::from(control).join("usage-fails").exists());
            if fails || scenario == "signed-out" {
                eprintln!("Error: could not fetch quota.");
                exit(1);
            }
            let now = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_secs() as i64;
            // An untouched window ends one whole window after each read.
            println!(
                "{}",
                json!({"conversation_id":"","status":"SUCCESS","num_turns":0,
                "command":{"name":"usage","data":{"groups":[
                    {"name":"Gemini Models","buckets":[
                        {"id":"gemini-weekly","name":"Weekly Limit Remaining","window":"weekly",
                         "description":"You have used some of your weekly limit.",
                         "remaining_fraction":0.75,"reset_time":iso(now + 3 * 86_400)},
                        {"id":"gemini-argon-5h","name":"Five Hour Limit Remaining","window":"5h",
                         "remaining_fraction":1},
                        {"id":"gemini-5h","name":"Five Hour Limit Remaining","window":"5h",
                         "description":"You have used some of your five hour limit.",
                         "remaining_fraction":0.4,"reset_time":iso(now + 2 * 3_600)}]},
                    {"name":"Claude and GPT models","buckets":[
                        {"id":"3p-weekly","name":"Weekly Limit Remaining","window":"weekly",
                         "remaining_fraction":1},
                        {"id":"3p-5h","name":"Five Hour Limit Remaining","window":"5h",
                         "remaining_fraction":1,"reset_time":iso(now + 5 * 3_600)}]}]}}})
            );
        }
        Some("--input-format") => {
            let mut lines = io::stdin().lines();
            let frame: Value = serde_json::from_str(&lines.next().unwrap().unwrap()).unwrap();
            assert!(lines.next().is_none());
            assert_eq!(frame["event"], "user");
            let prompt = frame["message"]["content"].as_str().unwrap();
            let payload: Value = serde_json::from_str(prompt.lines().last().unwrap()).unwrap();
            let conversation = args
                .windows(2)
                .find(|pair| pair[0] == "--conversation")
                .map(|pair| pair[1].clone());
            journal(
                "dashboard.jsonl",
                &json!({"args":args,"payload":payload,"cwd":env::current_dir().unwrap()}),
            );
            if payload["question"] == "Hold this question" {
                thread::sleep(Duration::from_secs(30));
                exit(1);
            }
            let id = conversation.unwrap_or_else(|| format!("chat-{}", std::process::id()));
            send(json!({"event":"init","conversation_id":id}));
            send(
                json!({"event":"result","result":{"conversation_id":id,"status":"SUCCESS",
                "structured_output":{"answer":"Scripted Antigravity answer","recaps":[],
                "suggestions":[],"draft":"Check changes","usedNotes":[]}}}),
            );
        }
        Some("acp") => {
            journal(
                "launches.jsonl",
                &json!({"pid": std::process::id(), "arguments": args,
                    "credential_environment": env::vars()
                        .filter(|(_, value)| value.contains("bbc_"))
                        .map(|(name, _)| name)
                        .collect::<Vec<_>>()}),
            );
            Peer {
                scenario,
                control: env::var_os("BYTEBITE_CODE_ANTIGRAVITY_CONTROL_DIR").map(PathBuf::from),
                cwd: env::current_dir().unwrap(),
                model: "gemini-4-neon".into(),
                thought_level: "high".into(),
                mode: "default".into(),
                loaded: false,
                prompts: 0,
                forms: false,
                agent_server: Value::Null,
                refused_server: Value::Null,
                input: io::stdin().lines(),
            }
            .serve()
        }
        _ => {
            eprintln!(
                "usage: bytebite-code-scripted-antigravity --version | models | usage --json | acp"
            );
            exit(2);
        }
    }
}

/// Epoch seconds as the `Z` time agy prints.
fn iso(seconds: i64) -> String {
    let (days, rest) = (seconds.div_euclid(86_400), seconds.rem_euclid(86_400));
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    format!(
        "{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}Z",
        rest / 3600,
        rest % 3600 / 60,
        rest % 60
    )
}

/// Append one row to a journal in the control directory, if there is one.
fn journal(name: &str, row: &Value) {
    if let Some(control) = env::var_os("BYTEBITE_CODE_ANTIGRAVITY_CONTROL_DIR") {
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

fn text(kind: &str, text: &str) -> Value {
    json!({"sessionUpdate":kind,"content":{"type":"text","text":text}})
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
        Some(serde_json::from_str(&line).expect("the app sends JSON lines"))
    }

    /// Whether the control directory holds the file `name`.
    /// The text of a control file, when it exists.
    fn control_text(&self, name: &str) -> Option<String> {
        let control = self.control.as_ref()?;
        fs::read_to_string(control.join(name))
            .ok()
            .map(|text| text.trim().to_owned())
    }

    fn controlled(&self, name: &str) -> bool {
        self.control
            .as_ref()
            .is_some_and(|control| control.join(name).exists())
    }

    fn violation(&self, what: &str) -> ! {
        if let Some(control) = &self.control {
            fs::write(control.join("violation"), what).unwrap();
        }
        eprintln!("scripted Antigravity: {what}");
        exit(3);
    }

    fn config_options(&self) -> Value {
        let choices = |values: &[&str]| -> Value {
            values
                .iter()
                .map(|value| json!({"value":value,"name":value}))
                .collect()
        };
        json!([
            {"id":"model","name":"Model","category":"model","type":"select",
             "currentValue":self.model,
             "options":[{"group":"all","name":"Models","options":choices(&["gemini-4-neon","scripted-model"])}]},
            {"id":"thought_level","name":"Thinking","category":"thought_level","type":"select",
             "currentValue":self.thought_level,"options":choices(&["low","medium","high","xhigh"])},
            {"id":"mode","name":"Mode","category":"mode","type":"select",
             "currentValue":self.mode,"options":choices(&["default","accept-edits","auto","plan"])}
        ])
    }

    fn serve(mut self) {
        let mut forked = false;
        while let Some(frame) = self.receive() {
            let id = frame["id"].clone();
            let params = &frame["params"];
            match frame["method"].as_str() {
                Some("initialize") => {
                    self.forms = params["clientCapabilities"]["elicitation"]["form"].is_object();
                    reply(
                        &id,
                        json!({
                            "protocolVersion": if self.scenario == "old-protocol" { 0 } else { 1 },
                            "agentCapabilities": {
                                "loadSession": self.scenario != "no-load-session",
                                "promptCapabilities": {"image":true,"audio":false,"embeddedContext":true},
                                "sessionCapabilities": {"close": {}}
                            },
                            "agentInfo": {"name":"Antigravity ACP Server","version":"1.5.20"},
                            "authMethods": [{"id":"oauth-personal","name":"Personal"}]
                        }),
                    )
                }
                Some("session/new" | "session/load" | "session/fork")
                    if self.refuses_agent_server(params) =>
                {
                    send(json!({"jsonrpc":"2.0","id":id,"error":{
                        "code":-32602,"message":"Invalid mcpServers: unsupported transport"}}));
                }
                Some("session/fork") => {
                    assert_eq!(params["sessionId"], SESSION);
                    self.cwd = params["cwd"].as_str().map(PathBuf::from).unwrap();
                    self.receive_servers("session/fork", params);
                    forked = true;
                    reply(
                        &id,
                        json!({"sessionId":"forked-session","configOptions":self.config_options()}),
                    );
                }
                Some("session/new") => {
                    self.cwd = params["cwd"].as_str().map(PathBuf::from).unwrap();
                    self.receive_servers("session/new", params);
                    // The agent talks before it answers; none of it belongs to a Turn.
                    // GEN-75: a project Skill's name, and Antigravity's own `plan` the app hides.
                    if self.scenario != "no-command-list" {
                        notify(
                            json!({"sessionUpdate":"available_commands_update","availableCommands":[
                                {"name":"fixture-review","description":"Review with the fixture checklist"},
                                {"name":"plan","description":"Plan before making changes"}
                            ]}),
                        );
                    }
                    reply(
                        &id,
                        json!({"sessionId":SESSION,"configOptions":self.config_options()}),
                    );
                }
                Some("session/load") => {
                    if self.scenario == "missing-conversation" {
                        send(json!({"jsonrpc":"2.0","id":id,"error":{
                            "code":-32002,
                            "message":format!("Session not found: {}", params["sessionId"].as_str().unwrap())
                        }}));
                        continue;
                    }
                    self.cwd = params["cwd"].as_str().map(PathBuf::from).unwrap();
                    self.receive_servers("session/load", params);
                    self.loaded = true;
                    notify(text("user_message_chunk", "Hello"));
                    notify(json!({"sessionUpdate":"tool_call","toolCallId":"old-tool",
                                  "title":REPLAYED,"kind":"other","status":"completed"}));
                    notify(text("agent_message_chunk", REPLAYED));
                    reply(&id, json!({"configOptions":self.config_options()}));
                }
                Some("session/set_config_option") => {
                    let value = params["value"].as_str().unwrap().to_owned();
                    if self.scenario != "refused-setting" {
                        match params["configId"].as_str() {
                            Some("model") => self.model = value,
                            Some("thought_level") => self.thought_level = value,
                            Some("mode") => self.mode = value,
                            other => self.violation(&format!("unknown setting {other:?}")),
                        }
                    }
                    reply(&id, json!({"configOptions":self.config_options()}));
                    notify(json!({"sessionUpdate":"config_option_update",
                                  "configOptions":self.config_options()}));
                }
                Some("session/prompt") if forked => {
                    assert_eq!(params["sessionId"], "forked-session");
                    send(json!({"jsonrpc":"2.0","method":"session/update","params":{
                        "sessionId":"forked-session","update":text("agent_message_chunk","Independent answer.")}}));
                    self.end(&id, "end_turn");
                }
                Some("session/prompt") => self.prompt(&id),
                Some("session/close") => reply(&id, json!({})),
                // A cancel with no running prompt has nothing to stop.
                Some("session/cancel") => {}
                other => self.violation(&format!("unexpected frame {other:?}: {frame}")),
            }
        }
    }

    /// GEN-300: with the `refuse-agent-server` control file, a session
    /// request carrying the app's server is refused, as an agent that does
    /// not support the entry would.
    fn refuses_agent_server(&mut self, params: &Value) -> bool {
        let refuses = self
            .control
            .as_ref()
            .is_some_and(|control| control.join("refuse-agent-server").exists());
        let server = params["mcpServers"].as_array().and_then(|servers| {
            servers
                .iter()
                .find(|server| server["name"] == "bytebite-code")
        });
        match server {
            Some(server) if refuses => {
                journal(
                    "agent-servers-refused.jsonl",
                    &json!({"pid": std::process::id()}),
                );
                self.refused_server = server.clone();
                true
            }
            _ => false,
        }
    }

    fn receive_servers(&mut self, method: &str, params: &Value) {
        journal(
            "agent-servers.jsonl",
            &json!({"pid": std::process::id(), "method": method, "servers": params["mcpServers"],
                 "instructions": params["_meta"]["antigravity"]["systemPrompt"]["append"]}),
        );
        self.agent_server = params["mcpServers"]
            .as_array()
            .and_then(|servers| {
                servers
                    .iter()
                    .find(|server| server["name"] == "bytebite-code")
            })
            .cloned()
            .unwrap_or(Value::Null);
    }

    /// GEN-300: ask for the app's tool as Antigravity does, then call the
    /// app's endpoint from this process with the header the session received.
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
            // A lookalike call after fallback has no attached endpoint.
            let input =
                json!({"ServerName":"bytebite-code","ToolName":"capabilities","Arguments":{}});
            let call = json!({"toolCallId":"after-refusal","title":"MCP Tool capabilities",
                "kind":"execute","name":"call_mcp_tool","args":input,"rawInput":input});
            let Answer::Selected(answer) = self.ask(json!("after-refusal"), call, false) else {
                self.violation("missing decision after endpoint fallback")
            };
            journal("fallback-decision.jsonl", &json!({"answer":answer}));
            notify(
                json!({"sessionUpdate":"tool_call_update","toolCallId":"after-refusal","status":"failed"}),
            );
            notify(text("agent_message_chunk", "Done."));
            self.end(id, "end_turn");
            return;
        }
        let url = self.agent_server["url"]
            .as_str()
            .unwrap_or_default()
            .to_owned();
        let header = self.agent_server["headers"]
            .as_array()
            .and_then(|headers| {
                headers
                    .iter()
                    .find(|header| header["name"] == "Authorization")
            })
            .and_then(|header| header["value"].as_str())
            .unwrap_or_default()
            .to_owned();
        let leak = self.scenario == "agent-endpoint-leak";
        if leak && self.prompts > 1 {
            eprintln!("Error: bytebite-code refused Authorization: {header}");
            exit(23);
        }
        // Ask for each of the app's tools as Antigravity names them; the
        // call that follows is `capabilities` (GEN-300).
        let tool = format!("agent-call-{}", self.prompts);
        for name in [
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
        ] {
            let call = json!({"toolCallId":tool,"title":name,"kind":"other",
                              "status":"pending","name":format!("mcp_bytebite-code_{name}"),"rawInput":{}});
            let mut announced = call.clone();
            announced["sessionUpdate"] = json!("tool_call");
            notify(announced);
            match self.ask(
                json!(format!("agent-permission-{}-{name}", self.prompts)),
                call,
                false,
            ) {
                Answer::Selected(option) if option == "allow" => {}
                _ => self.violation(&format!("the app's tool {name} was not allowed")),
            }
        }
        let reply =
            bytebite_code_provider_test_support::agent_endpoint::capabilities(&url, &header);
        journal(
            "agent-calls.jsonl",
            &json!({"pid": std::process::id(), "mode": self.mode, "reply": reply}),
        );
        notify(json!({"sessionUpdate":"tool_call_update","toolCallId":tool,"status":"completed"}));
        if leak {
            notify(text(
                "agent_message_chunk",
                &format!("Connected with {header}."),
            ));
            send(json!({"jsonrpc":"2.0","id":id,"error":{"code":-32000,
                "message":format!("MCP server bytebite-code failed with header {header}")}}));
        } else {
            notify(text("agent_message_chunk", "Done."));
            self.end(id, "end_turn");
        }
    }

    /// A pushed prompt the agent began as its own Turn: it runs until a cancel
    /// ends it, unless `ignore-cancel` leaves it unanswered.
    fn settle_pushed_after_cancel(&mut self, pushed: &Value) {
        loop {
            let Some(frame) = self.receive() else { return };
            if frame["method"] == "session/cancel" && !self.controlled("ignore-cancel") {
                break;
            }
        }
        notify(json!({"sessionUpdate":"tool_call_update","toolCallId":TOOL,
                      "status":"failed","rawOutput":"cancelled"}));
        self.end(pushed, "cancelled");
    }

    fn end(&self, id: &Value, stop_reason: &str) {
        reply(
            id,
            json!({"stopReason":stop_reason,"usage":{
                "inputTokens":100,"outputTokens":70,"cachedReadTokens":400,
                "cachedWriteTokens":0,"thoughtTokens":50,"totalTokens":570
            }}),
        );
    }

    fn prompt(&mut self, id: &Value) {
        self.prompts += 1;
        match self.scenario.as_str() {
            // GEN-72: the first prompt ends as the agent ends a used-up quota;
            // later prompts answer like `text`.
            "quota" if self.prompts == 1 => self.end(id, "refusal"),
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
            "steps" => {
                // agy 1.5.25 reports steps as a tool call, not an ACP plan.
                notify(json!({"sessionUpdate":"tool_call","toolCallId":"steps-1",
                              "name":"update_steps","status":"in_progress","kind":"other",
                              "title":"Run update_steps","rawInput":{"steps":[
                                  {"status":"done","title":"Read the notes"},
                                  {"status":"in_progress","title":"Write the file"},
                                  {"status":"pending","title":"Check the output"}]}}));
                while !self.controlled("advance-progress") {
                    thread::sleep(Duration::from_millis(25));
                }
                // A partial update without a name advances the saved checklist.
                notify(
                    json!({"sessionUpdate":"tool_call_update","toolCallId":"steps-1",
                              "status":"completed","rawInput":{"steps":[
                                  {"status":"done","title":"Read the notes"},
                                  {"status":"done","title":"Write the file"},
                                  {"status":"in_progress","title":"Check the output"}]}}),
                );
                notify(text("agent_message_chunk", "File written."));
                self.end(id, "end_turn");
            }
            "progress" => {
                notify(json!({"sessionUpdate":"usage_update","used":1200,"size":1048576}));
                notify(json!({"sessionUpdate":"plan","entries":[
                    {"content":"Read the notes","priority":"high","status":"completed"},
                    {"content":"Write the file","priority":"medium","status":"in_progress"}]}));
                notify(text("agent_thought_chunk", "Thinking it over."));
                notify(json!({"sessionUpdate":"tool_call","toolCallId":"read-1",
                              "title":"Read notes.md","kind":"read","status":"completed",
                              "locations":[{"path":self.cwd.join("notes.md")}],
                              "content":[{"type":"content","content":{"type":"text","text":"# Notes"}}]}));
                notify(text("agent_message_chunk", "Done."));
                notify(json!({"sessionUpdate":"session_info_update","title":"Scripted"}));
                self.end(id, "end_turn");
            }
            // GEN-68: one `invoke_subagent` launch whose call completes at once, then the
            // child's prefixed calls, one of which asks for permission.
            "subagents" => {
                notify(
                    json!({"sessionUpdate":"tool_call","toolCallId":"launch-1","name":"invoke_subagent",
                              "title":"Invoke subagent","kind":"other","status":"pending",
                              "rawInput":{"Prompt":"Map the pause tests.","Role":"Researcher","TypeName":"research"}}),
                );
                notify(
                    json!({"sessionUpdate":"tool_call_update","toolCallId":"launch-1","status":"completed",
                              "content":[{"type":"content","content":{"type":"text","text":"Subagent started"}}]}),
                );
                notify(
                    json!({"sessionUpdate":"tool_call","toolCallId":"child-7:read-1","name":"view_file",
                              "title":"Read pause.rs","kind":"read","status":"completed",
                              "locations":[{"path":self.cwd.join("pause.rs")}]}),
                );
                let call = json!({"toolCallId":"child-7:run-1","title":"Running run_command","kind":"execute",
                                  "status":"pending","name":"run_command",
                                  "rawInput":{"CommandLine":"cargo test pause","Cwd":self.cwd}});
                let mut announced = call.clone();
                announced["sessionUpdate"] = json!("tool_call");
                notify(announced);
                match self.ask(json!("child-permission"), call, false) {
                    Answer::Selected(option) if option == "allow" => {
                        notify(
                            json!({"sessionUpdate":"tool_call_update","toolCallId":"child-7:run-1",
                                      "status":"completed","rawOutput":{"combinedOutput":"ok\n","exitCode":0}}),
                        );
                        notify(text("agent_message_chunk", "The researcher is done."));
                        self.end(id, "end_turn");
                    }
                    _ => self.violation("the child's permission was not allowed"),
                }
            }
            // GEN-68: the prompt ends while a child's permission request is still open.
            "subagent-outlives" => {
                notify(
                    json!({"sessionUpdate":"tool_call","toolCallId":"launch-1","name":"invoke_subagent",
                              "title":"Invoke subagent","kind":"other","status":"completed",
                              "rawInput":{"Prompt":"Map the pause tests.","Role":"Researcher","TypeName":"research"}}),
                );
                let call = json!({"toolCallId":"child-7:run-1","title":"Running run_command","kind":"execute",
                                  "status":"pending","name":"run_command",
                                  "rawInput":{"CommandLine":"cargo test pause","Cwd":self.cwd}});
                let mut announced = call.clone();
                announced["sessionUpdate"] = json!("tool_call");
                notify(announced);
                send(
                    json!({"jsonrpc":"2.0","id":"child-permission","method":"session/request_permission",
                            "params":{"sessionId":SESSION,"toolCall":call,"options":[
                                {"optionId":"allow","name":"Allow","kind":"allow_once"},
                                {"optionId":"deny","name":"Deny","kind":"reject_once"}]}}),
                );
                notify(text("agent_message_chunk", "The researcher keeps going."));
                self.end(id, "end_turn");
                // The open request's answer, if any, is in the received log.
                while let Some(frame) = self.receive() {
                    if frame["id"] == "child-permission" {
                        break;
                    }
                }
            }
            // GEN-68: a child launches its own child while the parent's reply streams.
            "foreign-update" => {
                send(
                    json!({"jsonrpc":"2.0","method":"session/update","params":{"sessionId":"different","update":text("agent_message_chunk","Elsewhere")}}),
                );
                self.end(id, "end_turn");
            }
            "nested-launch" => {
                notify(
                    json!({"sessionUpdate":"tool_call","toolCallId":"launch-1","name":"invoke_subagent",
                              "title":"Invoke subagent","kind":"other","status":"completed",
                              "rawInput":{"Prompt":"Map the pause tests.","Role":"Researcher"}}),
                );
                notify(text("agent_message_chunk", "Part one"));
                notify(
                    json!({"sessionUpdate":"tool_call","toolCallId":"child-7:launch-2","name":"invoke_subagent",
                              "title":"Invoke subagent","kind":"other","status":"in_progress",
                              "rawInput":{"Prompt":"Check one test.","Role":"Checker"}}),
                );
                notify(
                    json!({"sessionUpdate":"tool_call_update","toolCallId":"child-7:launch-2","status":"completed"}),
                );
                notify(text("agent_message_chunk", " and part two."));
                self.end(id, "end_turn");
            }
            "approval" => self.approval(id, json!("1")),
            "approval-number-id" => self.approval(id, json!(7)),
            "command" => {
                let call = json!({"toolCallId":TOOL,"title":"Running run_command","kind":"execute",
                                  "status":"pending","name":"run_command",
                                  "rawInput":{"CommandLine":"echo hi","Cwd":self.cwd}});
                let mut announced = call.clone();
                announced["sessionUpdate"] = json!("tool_call");
                notify(announced);
                match self.ask(json!("2"), call, false) {
                    Answer::Selected(option) if option == "allow" => {
                        notify(json!({"sessionUpdate":"tool_call_update","toolCallId":TOOL,
                                      "status":"completed",
                                      "rawOutput":{"combinedOutput":"hi\n","exitCode":0}}));
                        notify(text("agent_message_chunk", "The command printed hi."));
                        self.end(id, "end_turn");
                    }
                    Answer::Selected(_) => {
                        notify(json!({"sessionUpdate":"tool_call_update","toolCallId":TOOL,
                                      "status":"failed","rawOutput":"user denied permission"}));
                        notify(text("agent_message_chunk", "I did not run the command."));
                        self.end(id, "end_turn");
                    }
                    Answer::Cancelled => self.end(id, "cancelled"),
                }
            }
            "question" => self.question(id),
            "question-interaction" => {
                let call = json!({"toolCallId":"interaction_1","title":"Which color?"});
                let options = json!([
                    {"optionId":"color-red","name":"Red","kind":"allow_once"},
                    {"optionId":"color-blue","name":"Blue","kind":"allow_once"}]);
                match self.ask_with(json!("q-1"), call, options) {
                    Answer::Selected(option) => {
                        notify(text("agent_message_chunk", &format!("You chose {option}.")));
                        self.end(id, "end_turn");
                    }
                    Answer::Cancelled => self.end(id, "cancelled"),
                }
            }
            "stop-command" => {
                notify(json!({"sessionUpdate":"tool_call","toolCallId":TOOL,
                              "title":"Running run_command","kind":"execute","status":"in_progress",
                              "rawInput":{"CommandLine":"sleep 15"}}));
                loop {
                    let Some(frame) = self.receive() else { return };
                    if frame["method"] == "session/cancel" {
                        break;
                    }
                }
                notify(json!({"sessionUpdate":"tool_call_update","toolCallId":TOOL,
                              "status":"failed","rawOutput":"cancelled"}));
                self.end(id, "cancelled");
            }
            // D-79: a prompt sent while this one runs a command steers the
            // Turn, as agy 1.5.25 does it. This prompt ends at once, the
            // command goes on, and the pushed prompt's response ends the Turn.
            "pushed-prompt" => {
                if self.controlled("parallel-children") {
                    for i in 0..5 {
                        notify(
                            json!({"sessionUpdate":"tool_call","toolCallId":format!("launch-{i}"),
                            "name":"invoke_subagent","status":"pending","rawInput":{"Role":format!("Researcher {i}")}}),
                        );
                    }
                    for i in 0..5 {
                        let body = format!(
                            "Created the following subagent:\n{{\"conversationId\":  \"worker-{i}\"}}"
                        );
                        notify(
                            json!({"sessionUpdate":"tool_call_update","toolCallId":format!("launch-{i}"),
                            "status":"completed","content":[{"type":"content","content":{"type":"text","text":body}}]}),
                        );
                    }
                    for i in (0..5).rev() {
                        notify(
                            json!({"sessionUpdate":"tool_call","toolCallId":format!("worker-{i}:read"),
                            "title":format!("Read file-{i}"),"name":"view_file","kind":"read","status":"completed"}),
                        );
                    }
                }
                notify(json!({"sessionUpdate":"tool_call","toolCallId":TOOL,
                              "title":"Running run_command","kind":"execute","status":"in_progress",
                              "rawInput":{"CommandLine":"sleep 15"}}));
                let pushed = loop {
                    let Some(frame) = self.receive() else { return };
                    if frame["method"] == "session/prompt" {
                        break frame;
                    }
                };
                let finish_command = || {
                    notify(json!({"sessionUpdate":"tool_call_update","toolCallId":TOOL,
                                  "status":"completed",
                                  "rawOutput":{"combinedOutput":"","exitCode":0}}));
                };
                // While a request is open the agent refuses the prompt and
                // the running one goes on.
                if self.controlled("refuse-pushed-prompt") {
                    send(
                        json!({"jsonrpc":"2.0","id":pushed["id"],"error":{"code":-32603,
                        "message":format!("Can't add this prompt to session {SESSION}: the running \
                            prompt is waiting for a permission or question answer; answer it or \
                            send session/cancel, then send this prompt again")}}),
                    );
                    finish_command();
                    notify(text("agent_message_chunk", "Done."));
                    self.end(id, "end_turn");
                    return;
                }
                // The running prompt ends on its own as the pushed one
                // arrives, so nothing hands over; with `ignore-cancel` the
                // pushed prompt is never answered.
                if let Some(reason) = self.control_text("end-before-handover") {
                    self.end(id, &reason);
                    self.settle_pushed_after_cancel(&pushed["id"]);
                    return;
                }
                // A Stop arrives while the pushed prompt is unanswered; the
                // control's text names which prompt answers `cancelled` first.
                if let Some(first) = self.control_text("stop-with-push-in-flight") {
                    loop {
                        let Some(frame) = self.receive() else { return };
                        if frame["method"] == "session/cancel" {
                            break;
                        }
                    }
                    notify(json!({"sessionUpdate":"tool_call_update","toolCallId":TOOL,
                                  "status":"failed","rawOutput":"cancelled"}));
                    if first == "pushed" {
                        self.end(&pushed["id"], "cancelled");
                        self.end(id, "cancelled");
                    } else {
                        self.end(id, "cancelled");
                        self.end(&pushed["id"], "cancelled");
                    }
                    return;
                }
                self.end(id, "end_turn");
                if self.controlled("exit-after-handover") {
                    std::process::exit(1);
                }
                if self.controlled("fail-after-handover") {
                    notify(text("agent_message_chunk", "Working on the new input."));
                    finish_command();
                    send(
                        json!({"jsonrpc":"2.0","id":pushed["id"],"error":{"code":-32603,"message":"model request failed"}}),
                    );
                    return;
                }
                notify(text("agent_message_chunk", "Noted."));
                if self.controlled("parallel-children") {
                    notify(
                        json!({"sessionUpdate":"tool_call","toolCallId":"stop-all","name":"manage_subagents",
                        "title":"Run manage_subagents","status":"pending","rawInput":{"Action":"kill_all"}}),
                    );
                    notify(
                        json!({"sessionUpdate":"tool_call_update","toolCallId":"stop-all","status":"completed"}),
                    );
                }
                let pushed = if self.controlled("second-push") {
                    let Some(next) = self.receive() else { return };
                    assert_eq!(next["method"], "session/prompt");
                    self.end(&pushed["id"], "end_turn");
                    next
                } else {
                    pushed
                };
                if self.controlled("hold-pushed-prompt") {
                    loop {
                        let Some(frame) = self.receive() else { return };
                        if frame["method"] == "session/cancel" {
                            break;
                        }
                    }
                    notify(json!({"sessionUpdate":"tool_call_update","toolCallId":TOOL,
                                  "status":"failed","rawOutput":"cancelled"}));
                    self.end(&pushed["id"], "cancelled");
                    return;
                }
                finish_command();
                notify(text(
                    "agent_message_chunk",
                    &format!(
                        "Read: {}",
                        pushed["params"]["prompt"][0]["text"].as_str().unwrap()
                    ),
                ));
                self.end(&pushed["id"], "end_turn");
            }
            "stop-exit-on-cancel" => {
                let path = self.cwd.join("hello.txt");
                let call = json!({"toolCallId":TOOL,"title":"Write hello.txt","kind":"edit",
                                  "status":"pending","name":"write_file",
                                  "locations":[{"path":path}]});
                send(
                    json!({"jsonrpc":"2.0","id":"1","method":"session/request_permission",
                           "params":{"sessionId":SESSION,"toolCall":call,"options":[
                               {"optionId":"allow","name":"Allow","kind":"allow_once"},
                               {"optionId":"deny","name":"Deny","kind":"reject_once"}]}}),
                );
                loop {
                    let Some(frame) = self.receive() else { return };
                    if frame["method"] == "session/cancel" {
                        exit(0);
                    }
                }
            }
            // A cancel this agent never answers: the prompt stays open.
            "stop-ignored" => {
                notify(json!({"sessionUpdate":"tool_call","toolCallId":TOOL,
                              "title":"Running run_command","kind":"execute","status":"in_progress",
                              "rawInput":{"CommandLine":"sleep 15"}}));
                while self.receive().is_some() {}
            }
            // An update repeating what the call already holds, inside a reply.
            "redundant-update" => {
                let call = json!({"sessionUpdate":"tool_call","toolCallId":TOOL,
                                  "title":"Running run_command","kind":"execute",
                                  "status":"in_progress","rawInput":{"CommandLine":"ls"}});
                notify(call);
                notify(text("agent_message_chunk", "Hel"));
                notify(json!({"sessionUpdate":"tool_call_update","toolCallId":TOOL,
                              "status":"in_progress"}));
                notify(text("agent_message_chunk", "lo"));
                self.end(id, "end_turn");
            }
            "exit-without-result" => {
                notify(text("agent_message_chunk", "Partial"));
                eprintln!("scripted Antigravity: fatal upstream error");
                exit(1);
            }
            "malformed" => {
                println!("this line is not JSON");
                io::stdout().flush().unwrap();
            }
            "oversized" => {
                let mut out = io::stdout().lock();
                out.write_all(&vec![b'x'; 8 * 1024 * 1024 + 1]).unwrap();
                out.write_all(b"\n").unwrap();
                out.flush().unwrap();
            }
            "prompt-error" => send(json!({"jsonrpc":"2.0","id":id,"error":{
                "code":-32000,"message":"Quota exhausted. Resets in 2 hours."}})),
            "silent" => self.end(id, "end_turn"),
            "agent-endpoint" | "agent-endpoint-leak" => self.agent_endpoint_turn(id),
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

    fn approval(&mut self, id: &Value, request_id: Value) {
        let path = self.cwd.join("hello.txt");
        let call = json!({"toolCallId":TOOL,"title":"Write hello.txt","kind":"edit",
                          "status":"pending","name":"write_file",
                          "locations":[{"path":path}],
                          "content":[{"type":"diff","path":path,"newText":"hi\n"}]});
        let mut announced = call.clone();
        announced["sessionUpdate"] = json!("tool_call");
        notify(announced);
        match self.ask(request_id, call, true) {
            Answer::Selected(option) if option == "allow" => {
                fs::write(&path, "hi\n").unwrap();
                notify(json!({"sessionUpdate":"tool_call_update","toolCallId":TOOL,
                              "status":"completed",
                              "content":[{"type":"diff","path":path,"newText":"hi\n"}]}));
                notify(text("agent_message_chunk", "Wrote hello.txt."));
                self.end(id, "end_turn");
            }
            Answer::Selected(option) if option == "deny" => {
                notify(json!({"sessionUpdate":"tool_call_update","toolCallId":TOOL,
                              "status":"failed","rawOutput":"user denied permission"}));
                notify(text("agent_message_chunk", "I did not write the file."));
                self.end(id, "end_turn");
            }
            Answer::Selected(option) => self.violation(&format!("selected {option}")),
            Answer::Cancelled => {
                notify(json!({"sessionUpdate":"tool_call_update","toolCallId":TOOL,
                              "status":"failed","rawOutput":"user denied permission"}));
                self.end(id, "cancelled");
            }
        }
    }

    /// Ask two questions with the `ask_question` tool, in the frames observed
    /// from Antigravity 1.5.20.
    fn question(&mut self, id: &Value) {
        let call = json!({"toolCallId":QUESTION_TOOL,"name":"ask_question","kind":"other",
            "title":"Run ask_question","status":"in_progress",
            "rawInput":{"questions":[
                {"is_multi_select":false,"options":["Amber","Blue"],"question":"Which color?"},
                {"is_multi_select":true,"options":["Small","Medium","Large"],
                 "question":"Which sizes?"}]}});
        let progress = |status: &str| {
            let mut update = call.clone();
            update["sessionUpdate"] = json!(if status == "in_progress" {
                "tool_call"
            } else {
                "tool_call_update"
            });
            update["status"] = json!(status);
            notify(update);
        };
        progress("in_progress");
        progress("pending");
        let in_chat = "\nWhich color?\n- [1] Amber\n- [2] Blue\n";
        if !self.forms {
            notify(text("agent_message_chunk", in_chat));
            return self.end(id, "end_turn");
        }
        let request_id = json!("1");
        send(
            json!({"jsonrpc":"2.0","id":request_id,"method":"elicitation/create","params":{
            "sessionId":SESSION,"toolCallId":QUESTION_TOOL,"mode":"form",
            "message":"The agent has 2 questions.",
            "requestedSchema":{"type":"object","properties":{
                "q1":{"type":"string","title":"Which color?","oneOf":[
                    {"const":"1","title":"Amber"},{"const":"2","title":"Blue"}]},
                "q1_other":{"type":"string","title":"Other",
                    "description":"Optional free-form answer to: Which color?"},
                "q2":{"type":"array","title":"Which sizes?","items":{"anyOf":[
                    {"const":"1","title":"Small"},{"const":"2","title":"Medium"},
                    {"const":"3","title":"Large"}]}},
                "q2_other":{"type":"string","title":"Other",
                    "description":"Optional free-form answer to: Which sizes?"}}}}}),
        );
        let response = loop {
            let Some(frame) = self.receive() else { exit(0) };
            if frame["method"] == "session/cancel" {
                continue;
            }
            if frame.get("method").is_some() || frame["id"] != request_id {
                self.violation(&format!("expected the response to {request_id}: {frame}"));
            }
            break frame["result"].clone();
        };
        match response["action"].as_str() {
            Some("accept") => {
                progress("in_progress");
                // Partial ACP update omitting `name`: the question stays hidden as work.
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
            Some("decline") => {
                notify(text("agent_message_chunk", in_chat));
                self.end(id, "end_turn");
            }
            Some("cancel") => self.end(id, "cancelled"),
            _ => self.violation(&format!("invalid elicitation response: {response}")),
        }
    }

    fn ask(&mut self, request_id: Value, call: Value, with_always: bool) -> Answer {
        let mut options = vec![];
        if with_always {
            options.push(
                json!({"optionId":"allow_always","name":"Always allow","kind":"allow_always"}),
            );
        }
        options.push(json!({"optionId":"allow","name":"Allow","kind":"allow_once"}));
        options.push(json!({"optionId":"deny","name":"Deny","kind":"reject_once"}));
        self.ask_with(request_id, call, Value::Array(options))
    }

    /// Send a permission request and wait for its response. A cancel may come
    /// before it; the response must carry the request's id unchanged.
    fn ask_with(&mut self, request_id: Value, call: Value, options: Value) -> Answer {
        send(
            json!({"jsonrpc":"2.0","id":request_id,"method":"session/request_permission",
                    "params":{"sessionId":SESSION,"toolCall":call,"options":options}}),
        );
        loop {
            let Some(frame) = self.receive() else { exit(0) };
            if frame["method"] == "session/cancel" {
                continue;
            }
            if frame.get("method").is_some() || frame["id"] != request_id {
                self.violation(&format!("expected the response to {request_id}: {frame}"));
            }
            let outcome = &frame["result"]["outcome"];
            return match outcome["outcome"].as_str() {
                Some("selected") => Answer::Selected(outcome["optionId"].as_str().unwrap().into()),
                Some("cancelled") => Answer::Cancelled,
                _ => self.violation(&format!("invalid permission response: {frame}")),
            };
        }
    }
}

enum Answer {
    Selected(String),
    Cancelled,
}
