//! Deterministic external peer for the OpenCode adapter; not an OpenCode implementation.
//!
//! It answers the ways the adapter runs `opencode`: `--version`, `--standalone
//! models`, `--standalone debug config` and `acp` (Agent Client Protocol,
//! JSON-RPC 2.0 lines on stdio). Message shapes follow OpenCode 2.4.2 as the
//! OpenCode protocol findings record it: number request ids, the options
//! `once`, `always` and `reject`, questions as a form with `q0` and
//! `q0_custom`, open requests withdrawn with `$/cancel_request` after a
//! cancel, and an effort setting that exists only for a model offering it.
//! The scripted order and every failure are fixtures.
//!
//! Set `SPHYRNA_OPENCODE_SCENARIO` to what a prompt does: `text`,
//! `fragmented`, `progress`, `approval` (a new file; `reject` ends the prompt
//! `cancelled`, as OpenCode does after a denial), `command`,
//! `edit-and-command`, `question`, `plan-file` (a write to Plan's own folder),
//! `withdrawn` (a request withdrawn without a
//! Stop), `stop-approval`, `stop-question`, `stop-command`, `stop-unreported`
//! (Stop during a command whose end is never reported), `stop-ignored` (a
//! cancel never answered), `stop-race` (requests already sent when the cancel
//! arrives; answers after the result go to `late-answers.jsonl`),
//! `redundant-update`, `subagent` (a delegation whose child runs a command
//! that asks, starts a child of its own and ends within the prompt),
//! `subagent-background` (the child works on after the prompt and asks
//! between Turns), `subagent-settings` (the child ends while the next
//! Turn's effort is set: its reply before the setting's reply, which still
//! reports the old value, its end before the update that confirms it),
//! `subagent-reply` (a delegation between two pieces of one reply),
//! `subagent-stop` (Stop leaves the child running, as
//! OpenCode 2.4.5 did), `subagent-failed` (a launch that fails and a child
//! that fails), `large-listings` (models and configuration over
//! 64 KiB), `large-version` (a version over 64 KiB), `slow-config` (`debug
//! config` takes 8 seconds),
//! `exit-without-result`, `malformed` or `prompt-error`. Launch scenarios:
//! `old-version`, `no-models`, `unreadable-rules` (`debug config` fails),
//! `missing-conversation`, `late-acknowledgement` (each setting's reply
//! still reports the old value and the `config_option_update` after it the
//! new one) and `refused-setting`; their prompts answer like `text`.
//! `<user rules>/<scenario>` gives the user other permission rules (see
//! `user_sources`). Before each permission request the peer evaluates the
//! rules as OpenCode does: an allowed call goes ahead without a request and
//! a denied one fails without one. Plain
//! `models` without `--standalone` would start OpenCode's background service
//! and is refused.
//!
//! `SPHYRNA_OPENCODE_CONTROL_DIR` names an existing disposable directory.
//! Every received line is appended to `received` there; an answer to a
//! withdrawn request, an always-allow answer or an unexpected frame creates
//! `violation`; an allowed write creates its file in the session's
//! workspace; `launches.jsonl` records each `acp` launch's
//! `OPENCODE_CONFIG_CONTENT`; and `child-answers.jsonl` the app's reply to
//! a child's request between Turns.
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
    time::Duration,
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
    let scenario = env::var("SPHYRNA_OPENCODE_SCENARIO").unwrap_or_else(|_| "text".into());
    // `<user rules>/<scenario>` gives the user other permission rules.
    let (user, scenario) = match scenario.split_once('/') {
        Some((user, scenario)) => (user.to_owned(), scenario.to_owned()),
        None => ("default".to_owned(), scenario),
    };
    let args: Vec<String> = env::args().skip(1).collect();
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    match args.as_slice() {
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
        ["models", ..] => {
            eprintln!("scripted peer: plain `models` would start the background service");
            exit(3);
        }
        ["--standalone", "debug", "config"] => {
            if scenario == "unreadable-rules" {
                eprintln!("Error: invalid configuration");
                exit(1);
            }
            // A configuration read that takes long, for Stop and Quit to race.
            if scenario == "slow-config" {
                thread::sleep(Duration::from_secs(8));
            }
            let cwd = env::current_dir().unwrap();
            // Providers and agents of a large setup: about 150 KiB more.
            let large: Vec<Value> = if scenario == "large-listings" {
                (0..1500)
                    .map(|index| {
                        json!({"type":"document","path":format!("/home/user/agents/{index}.md"),
                        "info":{"instructions":"x".repeat(80)}})
                    })
                    .collect()
            } else {
                vec![]
            };
            let mut sources = user_sources(&user, &cwd);
            sources.as_array_mut().unwrap().extend(large);
            println!("{sources}");
        }
        ["acp"] => {
            journal(
                "launches.jsonl",
                &json!({"pid": std::process::id(),
                        "config_content": env::var("OPENCODE_CONFIG_CONTENT").ok()}),
            );
            let cwd = env::current_dir().unwrap();
            let launch_rules = env::var("OPENCODE_CONFIG_CONTENT")
                .ok()
                .map(|value| serde_json::from_str(&value).unwrap())
                .unwrap_or(Value::Null);
            Peer {
                scenario,
                user: user_sources(&user, &cwd),
                launch_rules,
                control: env::var_os("SPHYRNA_OPENCODE_CONTROL_DIR").map(PathBuf::from),
                cwd,
                model: PLAIN_MODEL.into(),
                effort: None,
                mode: "build".into(),
                loaded: false,
                opted_in: false,
                working_child: false,
                prompts: 0,
                withdrawn: vec![],
                input: io::stdin().lines(),
            }
            .serve()
        }
        _ => {
            eprintln!(
                "usage: sphyrna-scripted-opencode --version | --standalone models | --standalone debug config | acp"
            );
            exit(2);
        }
    }
}

/// Append one row to a journal in the control directory, if there is one.
fn journal(name: &str, row: &Value) {
    if let Some(control) = env::var_os("SPHYRNA_OPENCODE_CONTROL_DIR") {
        let mut file = OpenOptions::new()
            .create(true)
            .append(true)
            .open(PathBuf::from(control).join(name))
            .unwrap();
        writeln!(file, "{row}").unwrap();
    }
}

/// The configuration sources `debug config` prints, in the shape 2.4.5
/// prints them (observed).
///
/// - `default`: a global file and a project file;
/// - `allowlist`: every command denied, then `echo` allowed;
/// - `wildcard`: every action denied, then reads, edits and `echo` allowed;
/// - `plan-denial`: the plan folder denied to Plan;
/// - `global-edit-denial`, `global-denial` and `global-plan-denial`: every
///   edit, every action (then reads allowed), or the plan folder denied in
///   the user's global rules;
/// - `agent-allow`: every command allowed to the `build` agent.
fn user_sources(user: &str, cwd: &std::path::Path) -> Value {
    let rule = |action: &str, resource: &str, effect: &str| json!({"action":action,"resource":resource,"effect":effect});
    let global = |info: Value| {
        json!([
            {"type":"document","path":"/home/user/.config/opencode/opencode.json","info":info},
            {"type":"directory","path":"/home/user/.config/opencode"}
        ])
    };
    match user {
        "default" => json!([
            {"type":"document","path":"/home/user/.config/opencode/opencode.json","info":{
                "permissions":[
                    rule("shell", "rm *", "deny"),
                    rule("webfetch", "*", "allow"),
                    rule("shell", "echo *", "ask")],
                "agents":{"build":{"permissions":[rule("websearch", "*", "deny")]}}}},
            {"type":"directory","path":"/home/user/.config/opencode"},
            {"type":"document","path":cwd.join("opencode.json"),"info":{
                "permissions":[rule("edit", "secret/*", "deny")]}}
        ]),
        "allowlist" => global(json!({"permissions":[
            rule("shell", "*", "deny"), rule("shell", "echo *", "allow")]})),
        "wildcard" => global(json!({"permissions":[
            rule("*", "*", "deny"), rule("read", "*", "allow"),
            rule("edit", "*", "allow"), rule("shell", "echo *", "allow")]})),
        "plan-denial" => global(json!({"agents":{"plan":{"permissions":[
            rule("edit", "~/.opencode/plan/*", "deny")]}}})),
        "global-edit-denial" => global(json!({"permissions":[rule("edit", "*", "deny")]})),
        "global-denial" => global(json!({"permissions":[
            rule("*", "*", "deny"), rule("read", "*", "allow")]})),
        "global-plan-denial" => global(json!({"permissions":[
            rule("edit", "~/.opencode/plan/*", "deny")]})),
        "agent-allow" => global(json!({"agents":{"build":{"permissions":[
            rule("shell", "*", "allow")]}}})),
        _ => panic!("unknown user rules {user}"),
    }
}

/// Whether wildcard `pattern` (`*` any text, `?` one character) matches all
/// of `text`.
fn wildcard(pattern: &str, text: &str) -> bool {
    match pattern.chars().next() {
        None => text.is_empty(),
        Some('*') => (0..=text.len())
            .filter(|index| text.is_char_boundary(*index))
            .any(|index| wildcard(&pattern[1..], &text[index..])),
        Some(first) => text.chars().next().is_some_and(|character| {
            (first == '?' || first == character)
                && wildcard(&pattern[first.len_utf8()..], &text[character.len_utf8()..])
        }),
    }
}

/// The rules in `list`, if it is one.
fn rules_of(list: &Value) -> Vec<Value> {
    list.as_array().cloned().unwrap_or_default()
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
    /// A rule denied the call: no request was sent and the call failed.
    Denied,
}

struct Peer {
    scenario: String,
    /// The user's configuration sources, as `debug config` prints them.
    user: Value,
    /// The launch's `OPENCODE_CONFIG_CONTENT`, or null.
    launch_rules: Value,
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
                            "_meta": {"steering": {"supported": true}}
                        }),
                    )
                }
                Some("session/new") => {
                    self.cwd = params["cwd"].as_str().map(PathBuf::from).unwrap();
                    if params["mcpServers"] != json!([]) {
                        self.violation(&format!("unexpected servers {}", params["mcpServers"]));
                    }
                    reply(
                        &id,
                        json!({"sessionId":SESSION,"configOptions":self.config_options()}),
                    );
                    // OpenCode talks after it answers; none of it belongs to a Turn.
                    notify(
                        json!({"sessionUpdate":"available_commands_update","availableCommands":[
                        {"name":"init","description":"create/update AGENTS.md"},
                        {"name":"review","description":"review changes"}]}),
                    );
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
                }
                Some("session/set_config_option") => self.setting(&id, params),
                Some("session/prompt") => self.prompt(&id),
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

    fn end(&self, id: &Value, stop_reason: &str) {
        reply(
            id,
            json!({"stopReason":stop_reason,"usage":{
                "inputTokens":100,"outputTokens":20,"totalTokens":620,
                "cachedReadTokens":450,"thoughtTokens":50},"_meta":{}}),
        );
    }

    fn prompt(&mut self, id: &Value) {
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
            "approval" => self.approval(id),
            "command" => {
                match self.command(json!(0)) {
                    Answer::Selected(option) if option == "once" => {
                        notify(text("agent_message_chunk", "The command printed hi."));
                    }
                    Answer::Denied => notify(text("agent_message_chunk", "A rule denies it.")),
                    _ => self.violation("the command was not allowed"),
                }
                self.end(id, "end_turn");
            }
            // Accept edits and Full access answer the edit; Full access also
            // the command. Each answer is in the received log.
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
                    Answer::Denied => {}
                    _ => self.violation("the edit was not allowed"),
                }
                match self.command(json!(1)) {
                    Answer::Selected(option) if option == "once" => {}
                    Answer::Denied => {}
                    _ => self.violation("the command was not allowed"),
                }
                notify(text(
                    "agent_message_chunk",
                    "Wrote the file and ran the command.",
                ));
                self.end(id, "end_turn");
            }
            "question" => self.question(id),
            // In Plan: a write to the plan folder, which is never created.
            "plan-file" => {
                let path = PathBuf::from("~/.opencode/plan/notes.md");
                self.announce_write(&path);
                match self.ask(json!(0), self.write_call(&path, "pending")) {
                    Answer::Selected(option) if option == "once" => {
                        notify(json!({"sessionUpdate":"tool_call_update","toolCallId":TOOL,
                                      "status":"completed",
                                      "content":text_content("Wrote the plan")}));
                    }
                    Answer::Denied => {}
                    _ => self.violation("unexpected plan answer"),
                }
                self.end(id, "end_turn");
            }
            // OpenCode withdraws a request it no longer needs; the Turn goes on.
            "withdrawn" => {
                let path = self.cwd.join("hello.txt");
                self.announce_write(&path);
                send(
                    json!({"jsonrpc":"2.0","id":0,"method":"session/request_permission","params":{
                    "sessionId":SESSION,"toolCall":self.write_call(&path, "pending"),
                    "options":options()}}),
                );
                self.withdraw(json!(0));
                notify(json!({"sessionUpdate":"tool_call_update","toolCallId":TOOL,
                              "status":"failed","content":text_content("Tool call cancelled")}));
                notify(text("agent_message_chunk", "I no longer need that."));
                self.end(id, "end_turn");
            }
            "stop-approval" => {
                let path = self.cwd.join("hello.txt");
                self.announce_write(&path);
                match self.ask(json!(0), self.write_call(&path, "pending")) {
                    Answer::Withdrawn => {
                        notify(json!({"sessionUpdate":"tool_call_update","toolCallId":TOOL,
                                      "status":"failed",
                                      "content":text_content("The user declined this tool call")}));
                        self.end(id, "cancelled");
                    }
                    _ => self.violation("the stopped request was answered"),
                }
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
            "subagent" => self.subagent(id),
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
            "subagent-stop" => {
                self.launch_child(LAUNCH, "Run sleep 30.");
                self.child_work("tool_call", "call_c1", "sleep 30", "in_progress", None);
                loop {
                    let Some(frame) = self.receive() else { return };
                    if frame["method"] == "session/cancel" {
                        break;
                    }
                }
                // Stop ends the prompt, not the child (observed with 2.4.5).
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
        self.announce_write(&path);
        match self.ask(json!(0), self.write_call(&path, "pending")) {
            Answer::Selected(option) if option == "once" => {
                fs::write(&path, "hi\n").unwrap();
                notify(json!({"sessionUpdate":"tool_call_update","toolCallId":TOOL,
                              "status":"completed",
                              "content":text_content(&format!("Created file successfully: {}", path.display()))}));
                notify(text("agent_message_chunk", "Wrote hello.txt."));
                self.end(id, "end_turn");
            }
            // A rejected approval ends the prompt; the model gets no further step.
            Answer::Selected(option) if option == "reject" => {
                notify(json!({"sessionUpdate":"tool_call_update","toolCallId":TOOL,
                              "status":"failed",
                              "content":text_content("The user declined this tool call")}));
                self.end(id, "cancelled");
            }
            Answer::Denied => self.end(id, "end_turn"),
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

    /// What the rules say of `call` in the current mode, as OpenCode
    /// evaluates them: the last matching rule wins. They are its default
    /// allow, Plan's own policy in Plan, the user's global and project rules,
    /// the launch value's, then the user's and the launch value's rules for
    /// the mode's agent (the order resolved in P1 and the slice 4 build,
    /// observed with 2.4.5). A call other than an edit or a command asks.
    fn decide(&self, call: &Value) -> String {
        let action = match call["kind"].as_str() {
            Some("edit") => "edit",
            Some("execute") => "shell",
            _ => return "ask".into(),
        };
        let resource = if action == "edit" {
            let path = PathBuf::from(call["rawInput"]["path"].as_str().unwrap_or_default());
            path.strip_prefix(&self.cwd)
                .unwrap_or(&path)
                .to_string_lossy()
                .into_owned()
        } else {
            call["rawInput"]["command"]
                .as_str()
                .unwrap_or_default()
                .to_owned()
        };
        let rule = |action: &str, resource: &str, effect: &str| json!({"action":action,"resource":resource,"effect":effect});
        let sources = rules_of(&self.user);
        let mut rules = vec![rule("*", "*", "allow")];
        if self.mode == "plan" {
            rules.push(rule("edit", "*", "deny"));
            rules.push(rule("edit", "~/.opencode/plan/*", "allow"));
        }
        for source in &sources {
            rules.extend(rules_of(&source["info"]["permissions"]));
        }
        rules.extend(rules_of(&self.launch_rules["permissions"]));
        for source in &sources {
            rules.extend(rules_of(
                &source["info"]["agents"][&self.mode]["permissions"],
            ));
        }
        rules.extend(rules_of(
            &self.launch_rules["agents"][&self.mode]["permissions"],
        ));
        let matching = rules.iter().rev().find(|rule| {
            wildcard(rule["action"].as_str().unwrap(), action)
                && wildcard(rule["resource"].as_str().unwrap(), &resource)
        });
        matching.unwrap()["effect"].as_str().unwrap().to_owned()
    }

    /// Ask the client about `call`, unless the rules allow or deny it: an
    /// allowed call goes ahead as if allowed once, and a denied one fails
    /// without a request.
    fn ask(&mut self, request_id: Value, call: Value) -> Answer {
        match self.decide(&call).as_str() {
            "allow" => return Answer::Selected("once".into()),
            "deny" => {
                notify(
                    json!({"sessionUpdate":"tool_call_update","toolCallId":call["toolCallId"],
                              "status":"failed",
                              "content":text_content("The user has specified a rule which prevents you from using this specific tool call.")}),
                );
                return Answer::Denied;
            }
            _ => {}
        }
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

    /// Ask the question form OpenCode 2.4.2 sent (observed).
    fn ask_form(&mut self, request_id: Value) -> Answer {
        send(
            json!({"jsonrpc":"2.0","id":request_id,"method":"elicitation/create","params":{
            "sessionId":SESSION,"toolCallId":QUESTION_TOOL,"mode":"form","message":"Questions",
            "requestedSchema":{"type":"object","properties":{
                "q0":{"type":"string","title":"Which color?","oneOf":[
                    {"const":"Red","title":"Red","description":"Warm"},
                    {"const":"Blue","title":"Blue","description":"Cool"}]},
                "q0_custom":{"type":"string","title":"Type your own answer"}}}}}),
        );
        match self.wait(&request_id) {
            Some(response) => Answer::Form(response),
            None => Answer::Withdrawn,
        }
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

fn options() -> Value {
    json!([
        {"optionId":"once","name":"Allow once","kind":"allow_once"},
        {"optionId":"always","name":"Always allow","kind":"allow_always"},
        {"optionId":"reject","name":"Reject","kind":"reject_once"}
    ])
}
