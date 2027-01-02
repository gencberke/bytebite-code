//! Deterministic external peer for a future Claude adapter; not a Claude implementation.
//!
//! Control envelopes follow the pinned Anthropic Python SDK cited in the Claude
//! protocol findings. The scripted ordering and unobserved frames are fixtures,
//! not a claim of compatibility with any installed Claude Code version.
//!
//! Set `BYTEBITE_CODE_CLAUDE_SCENARIO` to `text`, `approval`, `approval-cancel`,
//! `mcp-approval`, `question`, `question-cancel`, `interrupt`, `missing-terminal`,
//! `malformed-output`, or `resume`.
//! Additional scenarios: `initialize-error`, `mode-mismatch`, `cwd-mismatch`,
//! `model-mismatch`, `session-mismatch`, `oversized-output`, `fragmented-output`,
//! `tool-error`, `interrupt-no-terminal`, `descendant`, `bad-auth`, `auth-unknown`
//! (a sign-in status without `loggedIn`), and
//! `catalog-failure`, `interleaved-streams`, `invalid-stream-order`,
//! `early-permission`, `orphan-tool-result`, `child-plan` (a child proposes a
//! plan before its sibling reports), `child-malformed` (a child's reply
//! arrives without content), and `child-requests` (a child's requests name
//! only its task). Failure and interruption
//! frames are synthetic fixtures. Result correlation: `result-only` answers
//! with a result alone, `foreign-results` precedes this prompt's result with a
//! task notification's and another prompt's, `foreign-session` reports another
//! conversation, and `stop-success` completes as Stop arrives (touch
//! `omit-terminal-reason` for a result that does not confirm completion).
//! The received prompt uuid is saved as `prompt-uuid`. `usage-limit` and
//! `usage-limit-no-reset` stop the first prompt at a rejected window (its reset
//! is `limit-reset-seconds` from now, else an hour); `overloaded` fails with 529.
//! `steer` (GEN-69) runs a long command until a steer arrives, reports each
//! user message's `command_lifecycle` and takes a steer in at the command's
//! end; `steer-mode` holds `refuse` (Claude refuses it) or `late` (the Turn
//! ends first: `cancel_async_message` withdraws it, else it runs as its own
//! Turn after about a second; at once to its own result with `steer-continues`;
//! at once into a long command with `steer-runs-at-once`; never with
//! `steer-never-starts`). `steer-compacts` compacts at the end of the Turn,
//! never saying how it ended, and again in the next. `steer-result-fails`
//! makes the Turn's own result a failure. Steers are journaled in
//! `steers.jsonl`, withdrawals in `withdrawals.jsonl`, interrupt requests in
//! `interrupts.jsonl`.
//! `text` with a `report-parent` file (GEN-69) first sends that file's text to
//! the Session's parent through the app's `send_message`, journals the reply
//! in `agent-calls.jsonl` and replies once `release-report` exists.
//! `BYTEBITE_CODE_CLAUDE_CONTROL_DIR` names an existing disposable directory. Touch
//! `withdraw` then `complete` for request cancellation, or `terminal` after an
//! interrupt receipt, to release those stages. A late withdrawn answer creates
//! `late-answer-received`; resume state is stored only in that directory.

use serde_json::{Value, json};
use std::{
    env, fs,
    fs::OpenOptions,
    io::{self, BufRead, Write},
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    sync::{
        atomic::{AtomicU64, Ordering},
        mpsc::{self, RecvTimeoutError},
    },
    thread,
    time::Duration,
};

const SESSION: &str = "11111111-1111-4111-8111-111111111111";
const MESSAGE: &str = "22222222-2222-4222-8222-222222222222";
const INIT: &str = "44444444-4444-4444-8444-444444444444";
const RESULT: &str = "55555555-5555-4555-8555-555555555555";
const REQUEST: &str = "permission-1";
/// The app's tools, asked for one after another when Claude asks (GEN-300).
const APP_TOOLS: [&str; 13] = [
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
const TOOL: &str = "tool-1";
/// The `steer` scenario's long command.
const STEER_TOOL: &str = "steer-tool";
/// The reply of the turn a leftover steer begins (`steer-continues`).
const STEER_REPLY: &str = "Checked the tests too.";
const RESPONSE: &str = "Hello, world.";
static STREAM_SEQUENCE: AtomicU64 = AtomicU64::new(0);

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Scenario {
    Text,
    /// GEN-72: the first prompt stops at a rejected five-hour window; later prompts answer as `text`.
    UsageLimit,
    /// GEN-72: as `usage-limit`, without a reset time.
    UsageLimitNoReset,
    /// GEN-72: an overloaded API (529) is not a usage limit.
    Overloaded,
    /// Passive auth and catalog succeed, but the prompt is rejected.
    PromptAuthRejected,
    Approval,
    ApprovalCancel,
    McpApproval,
    Question,
    QuestionCancel,
    Interrupt,
    MissingTerminal,
    MalformedOutput,
    Resume,
    TurnProgress,
    InitializeError,
    ModeMismatch,
    CwdMismatch,
    ModelMismatch,
    SessionMismatch,
    OversizedOutput,
    FragmentedOutput,
    ToolError,
    InterruptNoTerminal,
    Descendant,
    BadAuth,
    CatalogFailure,
    InterleavedStreams,
    InvalidStreamOrder,
    EarlyPermission,
    OrphanToolResult,
    SnapshotOnlyChild,
    ChildPlan,
    ChildMalformed,
    BlocksEmpty,
    BlocksThinking,
    EnterPlan,
    ExitPlan,
    StatusMismatch,
    ResultOnly,
    ForeignResults,
    ForeignSession,
    StopSuccess,
    /// GEN-68: two `Agent` children, one backgrounded, with interleaved child streams, a
    /// child tool call and a child permission request; the backgrounded child ends after the Turn.
    Subagents,
    ChildRequests,
    /// GEN-300: each prompt calls the app's `capabilities` through the server
    /// `mcp_set_servers` handed over, asking first unless `--allowedTools`
    /// allows the app's tools, as Claude Code does.
    AgentEndpoint,
    /// GEN-300: as `agent-endpoint`, then echoes the header in text and an
    /// error; a second prompt prints it to stderr and exits.
    AgentEndpointLeak,
    /// GEN-73: `/compact`, as Claude Code 2.1.330 reported it live: the
    /// compacting status, its success, the boundary with its tokens and a
    /// result with no model turn. `hold-compaction` keeps it running until
    /// `release-compaction` or an interrupt. Any other message is a reply
    /// reporting 241,240 tokens of context, over the app's 200,000-token floor,
    /// and the command list includes `compact` (CP6).
    Compact,
    /// GEN-73: `/compact` that Claude Code reports as failed.
    CompactFailed,
    /// GEN-73: Claude compacts on its own before it answers, holding `init` back
    /// as `/compact` does, then replies. `hold-compaction` works as in `compact`.
    InlineCompact,
    /// GEN-69: guidance written into a working Turn.
    Steer,
}

impl Scenario {
    fn asks_question(self) -> bool {
        matches!(self, Self::Question | Self::QuestionCancel)
    }

    fn from_env() -> Result<Self, String> {
        match env::var("BYTEBITE_CODE_CLAUDE_SCENARIO").as_deref() {
            Ok("text") => Ok(Self::Text),
            Ok("usage-limit") => Ok(Self::UsageLimit),
            Ok("usage-limit-no-reset") => Ok(Self::UsageLimitNoReset),
            Ok("overloaded") => Ok(Self::Overloaded),
            Ok("prompt-auth-rejected") => Ok(Self::PromptAuthRejected),
            Ok("approval") => Ok(Self::Approval),
            Ok("approval-cancel") => Ok(Self::ApprovalCancel),
            Ok("mcp-approval") => Ok(Self::McpApproval),
            Ok("question") => Ok(Self::Question),
            Ok("question-cancel") => Ok(Self::QuestionCancel),
            Ok("interrupt") => Ok(Self::Interrupt),
            Ok("missing-terminal") => Ok(Self::MissingTerminal),
            Ok("malformed-output") => Ok(Self::MalformedOutput),
            Ok("resume") => Ok(Self::Resume),
            Ok("turn-progress") => Ok(Self::TurnProgress),
            Ok("refresh-catalog") => Ok(Self::Text),
            Ok("initialize-error") => Ok(Self::InitializeError),
            Ok("mode-mismatch") => Ok(Self::ModeMismatch),
            Ok("cwd-mismatch") => Ok(Self::CwdMismatch),
            Ok("model-mismatch") => Ok(Self::ModelMismatch),
            Ok("session-mismatch") => Ok(Self::SessionMismatch),
            Ok("oversized-output") => Ok(Self::OversizedOutput),
            Ok("fragmented-output") => Ok(Self::FragmentedOutput),
            Ok("tool-error") => Ok(Self::ToolError),
            Ok("interrupt-no-terminal") => Ok(Self::InterruptNoTerminal),
            Ok("descendant") => Ok(Self::Descendant),
            Ok("bad-auth") => Ok(Self::BadAuth),
            Ok("catalog-failure") => Ok(Self::CatalogFailure),
            Ok("interleaved-streams") => Ok(Self::InterleavedStreams),
            Ok("invalid-stream-order") => Ok(Self::InvalidStreamOrder),
            Ok("early-permission") => Ok(Self::EarlyPermission),
            Ok("orphan-tool-result") => Ok(Self::OrphanToolResult),
            Ok("snapshot-only-child") => Ok(Self::SnapshotOnlyChild),
            Ok("child-plan") => Ok(Self::ChildPlan),
            Ok("child-malformed") => Ok(Self::ChildMalformed),
            Ok("blocks-empty") => Ok(Self::BlocksEmpty),
            Ok("blocks-thinking") => Ok(Self::BlocksThinking),
            Ok("enter-plan") => Ok(Self::EnterPlan),
            Ok("exit-plan") => Ok(Self::ExitPlan),
            Ok("status-mismatch") => Ok(Self::StatusMismatch),
            Ok("result-only") => Ok(Self::ResultOnly),
            Ok("foreign-results") => Ok(Self::ForeignResults),
            Ok("foreign-session") => Ok(Self::ForeignSession),
            Ok("stop-success") => Ok(Self::StopSuccess),
            Ok("subagents") => Ok(Self::Subagents),
            Ok("child-requests") => Ok(Self::ChildRequests),
            Ok("agent-endpoint") => Ok(Self::AgentEndpoint),
            Ok("agent-endpoint-leak") => Ok(Self::AgentEndpointLeak),
            Ok("compact") => Ok(Self::Compact),
            Ok("compact-failed") => Ok(Self::CompactFailed),
            Ok("inline-compact") => Ok(Self::InlineCompact),
            Ok("steer") => Ok(Self::Steer),
            _ => Err("set a supported BYTEBITE_CODE_CLAUDE_SCENARIO".into()),
        }
    }
}

struct Options {
    model: String,
    effort: String,
    ultracode: bool,
    permission_mode: String,
    permission_prompts: String,
    disallowed_tools: String,
    allowed_tools: String,
    tools: Option<String>,
    resume: Option<String>,
    fork: bool,
    session: String,
    persist: bool,
}

fn valid_uuid(value: &str) -> bool {
    value.len() == 36
        && value.bytes().enumerate().all(|(i, byte)| {
            if matches!(i, 8 | 13 | 18 | 23) {
                byte == b'-'
            } else {
                byte.is_ascii_hexdigit()
            }
        })
}

fn options(args: &[String]) -> Result<Options, String> {
    let mut model = "scripted-model".to_owned();
    let mut effort = String::new();
    let mut ultracode = false;
    let mut permission_mode = "default".to_owned();
    let mut permission_prompts = "host".to_owned();
    let mut disallowed_tools = String::new();
    let mut allowed_tools = String::new();
    let mut tools = None;
    let mut resume = None;
    let mut fork = false;
    let mut session = SESSION.to_owned();
    let mut persist = true;
    let mut args = args.iter();
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--model"
            | "--permission-mode"
            | "--resume-session-at"
            | "--resume"
            | "--session-id"
            | "--effort"
            | "--input-format"
            | "--output-format"
            | "--tools"
            | "--settings"
            | "--permission-prompt-tool"
            | "--permission-prompts"
            | "--disallowedTools"
            | "--allowedTools" => {
                let value = args.next().ok_or_else(|| format!("{arg} needs a value"))?;
                match arg.as_str() {
                    "--model" => model.clone_from(value),
                    "--effort" => effort.clone_from(value),
                    "--permission-mode" => {
                        permission_mode = if value == "manual" {
                            "default".to_owned()
                        } else {
                            value.clone()
                        };
                    }
                    "--resume" => resume = Some(value.clone()),
                    "--session-id" => session.clone_from(value),
                    "--permission-prompts" => permission_prompts.clone_from(value),
                    "--disallowedTools" => disallowed_tools.clone_from(value),
                    "--allowedTools" => allowed_tools.clone_from(value),
                    "--tools" => tools = Some(value.clone()),
                    "--settings"
                        if serde_json::from_str::<Value>(value)
                            .is_ok_and(|settings| settings["ultracode"] == true) =>
                    {
                        ultracode = true;
                    }
                    "--settings"
                        if !serde_json::from_str::<Value>(value).is_ok_and(|settings| {
                            settings["env"]["CLAUDE_CODE_ENABLE_TODO_TOOLS"] == "1"
                        }) =>
                    {
                        return Err("expected inline settings to enable task tools".into());
                    }
                    "--input-format" | "--output-format" if value != "stream-json" => {
                        return Err(format!("{arg} must be stream-json for this peer"));
                    }
                    _ => {}
                }
            }
            "--fork-session" => fork = true,
            "--no-session-persistence" => persist = false,
            "-p"
            | "--print"
            | "--verbose"
            | "--include-partial-messages"
            | "--forward-subagent-text"
            | "--safe-mode"
            | "--strict-mcp-config"
            | "--replay-user-messages" => {}
            _ => return Err(format!("unsupported scripted-peer argument: {arg}")),
        }
    }
    if !valid_uuid(&session) || resume.as_deref().is_some_and(|value| !valid_uuid(value)) {
        return Err("session references must be UUIDs".into());
    }
    if !matches!(permission_prompts.as_str(), "host" | "none") {
        return Err("unsupported permission-prompts value".into());
    }
    Ok(Options {
        model,
        effort,
        ultracode,
        permission_mode,
        permission_prompts,
        disallowed_tools,
        allowed_tools,
        tools,
        resume,
        fork,
        session,
        persist,
    })
}

fn validate_scenario_options(scenario: Scenario, options: &Options) -> Result<(), String> {
    let required_tool = match scenario {
        Scenario::Approval | Scenario::ApprovalCancel | Scenario::EarlyPermission => "Write",
        Scenario::Question | Scenario::QuestionCancel => "AskUserQuestion",
        _ => return Ok(()),
    };
    if options.permission_prompts == "none"
        || (required_tool == "Write"
            && !matches!(options.permission_mode.as_str(), "default" | "auto"))
        || (required_tool == "AskUserQuestion" && options.permission_mode == "dontAsk")
    {
        return Err("scenario requires a permission mode that can prompt the host".into());
    }
    if let Some(tools) = &options.tools
        && tools != "default"
        && !tools
            .split(|character: char| character == ',' || character.is_whitespace())
            .any(|name| name == required_tool)
    {
        return Err("scenario tool is disabled by --tools".into());
    }
    Ok(())
}

fn send(frame: Value) -> Result<(), String> {
    let mut stdout = io::stdout().lock();
    writeln!(stdout, "{frame}").map_err(|error| format!("stdout: {error}"))?;
    stdout.flush().map_err(|error| format!("stdout: {error}"))
}

fn control_response(id: &str, response: Value) -> Result<(), String> {
    send(json!({"type":"control_response", "response":{
        "subtype":"success", "request_id":id, "response":response
    }}))
}

fn stream(session: &str, event: Value) -> Result<(), String> {
    let uuid = format!(
        "77777777-7777-4777-8777-{:012x}",
        STREAM_SEQUENCE.fetch_add(1, Ordering::Relaxed)
    );
    send(json!({"type":"stream_event", "session_id":session,
        "uuid":uuid, "parent_tool_use_id":null, "event":event}))
}

fn text_start(session: &str) -> Result<(), String> {
    stream(
        session,
        json!({"type":"message_start", "message":{"id":MESSAGE,
            "type":"message", "role":"assistant", "content":[]}}),
    )?;
    stream(
        session,
        json!({"type":"content_block_start", "index":0,
        "content_block":{"type":"text", "text":""}}),
    )?;
    stream(
        session,
        json!({"type":"content_block_delta", "index":0,
        "delta":{"type":"text_delta", "text":"Hello, "}}),
    )
}

fn result(session: &str, model: &str, text: &str) -> Result<(), String> {
    let mut model_usage = serde_json::Map::new();
    model_usage.insert(
        model.to_owned(),
        json!({"inputTokens":3,"outputTokens":2,
        "cacheReadInputTokens":0,"cacheCreationInputTokens":0,"webSearchRequests":0,
        "costUSD":0,"contextWindow":200000,"maxOutputTokens":4096}),
    );
    send(
        json!({"type":"result", "subtype":"success", "uuid":RESULT, "session_id":session,
        "duration_ms":1,"duration_api_ms":1,"num_turns":1,"total_cost_usd":0,
        "is_error":false, "stop_reason":"end_turn", "terminal_reason":"completed",
        "result":text,"permission_denials":[],
        "usage":{"input_tokens":3,"output_tokens":2,
            "cache_creation_input_tokens":0,"cache_read_input_tokens":0},
        "modelUsage":model_usage}),
    )
}

fn error_result(session: &str, message: &str, stop_reason: Option<&str>) -> Result<(), String> {
    send(
        json!({"type":"result", "subtype":"error_during_execution", "uuid":RESULT,
        "session_id":session,"duration_ms":1,"duration_api_ms":1,"num_turns":1,
        "total_cost_usd":0,"is_error":true,"stop_reason":stop_reason,
        "usage":{"input_tokens":0,"output_tokens":0,"cache_creation_input_tokens":0,
            "cache_read_input_tokens":0},"modelUsage":{},"permission_denials":[],
        "errors":[message]}),
    )
}

fn finish_text(session: &str, model: &str) -> Result<(), String> {
    stream(
        session,
        json!({"type":"content_block_delta", "index":0,
        "delta":{"type":"text_delta", "text":"world."}}),
    )?;
    send(
        json!({"type":"assistant", "uuid":MESSAGE, "session_id":session, "parent_tool_use_id":null,
        "message":{"id":MESSAGE,"role":"assistant","model":model,
        "content":[{"type":"text","text":RESPONSE}]}}),
    )?;
    stream(session, json!({"type":"content_block_stop", "index":0}))?;
    stream(
        session,
        json!({"type":"message_delta", "delta":{"stop_reason":"end_turn"},
            "usage":{"output_tokens":2}}),
    )?;
    stream(session, json!({"type":"message_stop"}))?;
    result(session, model, RESPONSE)
}

/// The text of a user message, whether its content is a string or blocks.
fn prompt_text(frame: &Value) -> String {
    let content = &frame["message"]["content"];
    match content.as_str() {
        Some(text) => text.to_owned(),
        None => content
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|block| block["text"].as_str())
            .collect(),
    }
}

fn questions() -> Value {
    json!([
        {"question":"Choose a format", "header":"Format", "multiSelect":false,
         "options":[{"label":"Brief","description":"Short"},
                    {"label":"Detailed","description":"Long"}]},
        {"question":"Which sections?", "header":"Sections", "multiSelect":true,
         "options":[{"label":"Header","description":"Heading"},
                    {"label":"Findings","description":"Details"}]}
    ])
}

struct Peer {
    scenario: Scenario,
    options: Options,
    directory: PathBuf,
    workspace: PathBuf,
    initialized: bool,
    active: bool,
    finished: bool,
    withdrawn: bool,
    stopping: bool,
    session: String,
    prompt: Option<String>,
    prompt_count: usize,
    settings_ack: Option<(String, String)>,
    background_live: bool,
    /// The subagents scenario's background child still runs after its Turn (GEN-68).
    subagent_b_live: bool,
    background_waking: bool,
    descendant: Option<Child>,
    /// The app's agent endpoint entry `mcp_set_servers` handed over (GEN-300).
    agent_server: Option<Value>,
    /// A `compact` compaction held by `hold-compaction` (GEN-73).
    compaction_held: bool,
    /// A delegated child reported to its parent and waits for `release-report`.
    report_held: bool,
    /// `steer`: steers queued and not yet taken in, those the Turn took in,
    /// whether the long command's end is due, the ticks before a leftover
    /// runs as its own Turn, and the steer such a stray Turn runs.
    steers_queued: Vec<String>,
    steers_started: Vec<String>,
    steer_boundary: bool,
    late_ticks: Option<u32>,
    stray: Option<String>,
}

impl Peer {
    fn init(&self) -> Result<(), String> {
        let tools = match self.scenario {
            Scenario::Approval | Scenario::ApprovalCancel | Scenario::ToolError => vec!["Write"],
            Scenario::Question | Scenario::QuestionCancel => vec!["AskUserQuestion"],
            _ => Vec::new(),
        };
        send(
            json!({"type":"system", "subtype":"init", "uuid":INIT,"session_id":if self.scenario == Scenario::SessionMismatch { "33333333-3333-4333-8333-333333333333" } else { &self.session },
            "model":if self.scenario == Scenario::ModelMismatch || self.directory.join("report-model-mismatch").exists() { "unexpected-model" } else if self.options.model == "haiku" { "claude-haiku-5-5" } else { &self.options.model }, "permissionMode":self.options.permission_mode,
            "claude_code_version":"2.1.311","apiKeySource":"none",
            "cwd":if self.scenario == Scenario::CwdMismatch { self.directory.as_path() } else { self.workspace.as_path() }, "tools":tools, "mcp_servers":[],
            "slash_commands":[],"output_style":"default","skills":[],"plugins":[],
            "capabilities":["interrupt_receipt_v1"]}),
        )
    }

    fn tool_input(&self) -> Value {
        if self.scenario == Scenario::ExitPlan {
            json!({"plan":"# Plan\n1. Inspect files"})
        } else if self.scenario == Scenario::EnterPlan {
            json!({})
        } else if self.scenario.asks_question() {
            json!({"questions":questions()})
        } else {
            json!({"file_path":self.workspace.join("approved.txt"), "content":"approved\n"})
        }
    }

    fn request_tool(&self) -> Result<(), String> {
        let name = if self.scenario == Scenario::EnterPlan {
            "EnterPlanMode"
        } else if self.scenario == Scenario::ExitPlan {
            "ExitPlanMode"
        } else if self.scenario.asks_question() {
            "AskUserQuestion"
        } else {
            "Write"
        };
        let input = self.tool_input();
        if self.scenario != Scenario::EarlyPermission {
            send(
                json!({"type":"assistant", "uuid":MESSAGE, "session_id":self.session,
            "parent_tool_use_id":null, "message":{"id":MESSAGE,"role":"assistant",
            "model":self.options.model,"content":[{"type":"tool_use","id":TOOL,
            "name":name,"input":input}]}}),
            )?;
        }
        if self.scenario == Scenario::ToolError {
            send(
                json!({"type":"user", "session_id":self.session, "parent_tool_use_id":null,
                "message":{"role":"user","content":[{"type":"tool_result", "tool_use_id":TOOL,
                "content":"scripted tool error", "is_error":true}]}}),
            )?;
            return result(&self.session, &self.options.model, "scripted tool error");
        }
        send(json!({"type":"control_request", "request_id":REQUEST,
            "request":{"subtype":"can_use_tool", "tool_name":name,
            "tool_use_id":TOOL, "input":input, "permission_suggestions":[],
            "requires_user_interaction":self.scenario.asks_question()}}))
    }

    /// GEN-300: call the app's `capabilities` as Claude Code does: directly
    /// when `--allowedTools` allows the app's tools, else after asking. Plan
    /// mode asks even with the rule, as the live Claude Code 2.1.330 did.
    fn agent_endpoint_turn(&mut self) -> Result<bool, String> {
        if self.options.allowed_tools != "mcp__bytebite-code__*"
            || self.options.permission_mode == "plan"
        {
            append_journal(
                &self.directory.join("agent-calls.jsonl"),
                &json!({"pid": std::process::id(), "mode": self.options.permission_mode, "asked": true}),
            )?;
            return self.ask_app_tool(0).map(|()| true);
        }
        self.call_agent_endpoint().map(|()| true)
    }

    /// GEN-69: with a `report-parent` file, send its text to this Session's
    /// parent as a delegated child's agent does, before the Turn's own work.
    fn report_to_parent(&mut self) -> Result<bool, String> {
        let Ok(message) = fs::read_to_string(self.directory.join("report-parent")) else {
            return Ok(false);
        };
        let server = self.agent_server.clone().unwrap_or_default();
        let reply = bytebite_code_provider_test_support::agent_endpoint::call(
            server["url"].as_str().unwrap_or_default(),
            server["headers"]["Authorization"]
                .as_str()
                .unwrap_or_default(),
            "send_message",
            json!({"session_id": "parent", "message": message.trim()}),
        );
        append_journal(
            &self.directory.join("agent-calls.jsonl"),
            &json!({"pid": std::process::id(), "report": reply}),
        )?;
        Ok(true)
    }

    /// Ask for each of the app's tools in turn; the call follows the last.
    fn ask_app_tool(&self, index: usize) -> Result<(), String> {
        send(
            json!({"type":"control_request", "request_id":format!("agent-tool-{index}"),
            "request":{"subtype":"can_use_tool",
            "tool_name":format!("mcp__bytebite-code__{}", APP_TOOLS[index]),
            "tool_use_id":TOOL, "input":{}, "permission_suggestions":[]}}),
        )
    }

    /// The call itself, with the header `mcp_set_servers` handed over.
    fn call_agent_endpoint(&mut self) -> Result<(), String> {
        let server = self.agent_server.clone().unwrap_or_default();
        let (url, header) = (
            server["url"].as_str().unwrap_or_default(),
            server["headers"]["Authorization"]
                .as_str()
                .unwrap_or_default(),
        );
        if self.scenario == Scenario::AgentEndpointLeak && self.prompt_count > 1 {
            eprintln!("Error: bytebite-code refused Authorization: {header}");
            std::process::exit(23);
        }
        let reply = bytebite_code_provider_test_support::agent_endpoint::capabilities(url, header);
        append_journal(
            &self.directory.join("agent-calls.jsonl"),
            &json!({"pid": std::process::id(), "mode": self.options.permission_mode, "reply": reply}),
        )?;
        if self.scenario == Scenario::AgentEndpointLeak {
            text_start(&self.session)?;
            stream(
                &self.session,
                json!({"type":"content_block_delta", "index":0,
                "delta":{"type":"text_delta", "text":format!("Connected with {header}.")}}),
            )?;
            error_result(
                &self.session,
                &format!("MCP server bytebite-code failed with header {header}"),
                None,
            )?;
        } else {
            text_start(&self.session)?;
            finish_text(&self.session, &self.options.model)?;
        }
        self.finished = true;
        Ok(())
    }

    fn request_elicitation(&self, id: &str, mut request: Value) -> Result<(), String> {
        request["subtype"] = json!("elicitation");
        request["mcp_server_name"] = json!("calendar-tools");
        send(json!({"type":"control_request", "request_id":id, "request":request}))
    }

    fn answer_elicitation(&mut self, response: &Value) -> Result<(), String> {
        if !self.active || self.finished || self.stopping || response["subtype"] != "success" {
            return Err("unexpected MCP control response".into());
        }
        let id = response["request_id"].as_str().unwrap_or_default();
        let choice = &response["response"];
        let decline = json!({"action":"decline"});
        let accept =
            json!({"action":"accept", "content":{"approval":"allow_once","persist":false}});
        let valid = match id {
            "mcp-url" | "mcp-input" => *choice == decline,
            "mcp-consent" => {
                *choice == accept || *choice == decline || *choice == json!({"action":"cancel"})
            }
            _ => false,
        };
        if !valid {
            return Err(format!("invalid response for {id}: {choice}"));
        }
        append_journal(&self.directory.join("mcp-answers.jsonl"), response)?;
        match id {
            "mcp-url" => self.request_elicitation(
                "mcp-input",
                json!({"mode":"form", "message":"Enter your email address",
                    "requested_schema":{"type":"object","required":["email"],
                    "properties":{"email":{"type":"string","default":"calendar@example.invalid"}}}}),
            ),
            "mcp-input" => self.request_elicitation(
                "mcp-consent",
                json!({"display_name":"Calendar", "message":"Allow Claude to use Calendar?",
                    "requested_schema":{"type":"object","required":["approval","persist"],
                    "properties":{"approval":{"type":"string","oneOf":[
                    {"const":"allow_once","title":"Allow once"}, {"const":"always_allow","title":"Always allow"}]},
                    "persist":{"type":"boolean","default":true},"notes":{"type":"string","default":"Private"}}}}),
            ),
            _ => {
                text_start(&self.session)?;
                finish_text(&self.session, &self.options.model)?;
                self.finished = true;
                Ok(())
            }
        }
    }

    fn turn_progress(&self) -> Result<(), String> {
        let resumed = self.options.resume.is_some();
        let report = !self.directory.join("no-progress").exists();
        let model = "claude-haiku-5-5";
        // The weekly window moved; every tracked window comes with it.
        send(
            json!({"type":"rate_limit_event","uuid":"88888888-8888-4888-8888-888888888888",
            "session_id":self.session,"rate_limit_info":{"status":"allowed","rateLimitType":"seven_day",
            "utilization":0.31,"resetsAt":1_900_400_000,"unifiedWindows":{
                "five_hour":{"utilization":0.12,"resetsAt":1_900_000_000},
                "seven_day":{"utilization":0.31,"resetsAt":1_900_400_000}}}}),
        )?;
        let assistant = |id: &str, parent: Value, usage: Value, content: Value| {
            send(
                json!({"type":"assistant","uuid":id,"session_id":self.session,"parent_tool_use_id": parent,
                "message":{"id":id,"role":"assistant","model":model,"usage":usage,"content":content}}),
            )
        };
        let task_call = |id: &str, name: &str, input: Value| {
            assistant(
                id,
                Value::Null,
                Value::Null,
                json!([{"type":"tool_use","id":id,"name":name,"input":input}]),
            )
        };
        let task_result = |id: &str, error: bool, result: Value| {
            send(
                json!({"type":"user","session_id":self.session,"parent_tool_use_id":null,
                "tool_use_result":result,"message":{"role":"user","content":[{"type":"tool_result","tool_use_id":id,
                "is_error":error,"content":"scripted task result"}]}}),
            )
        };
        if report {
            let reported = if resumed {
                json!({"input_tokens":7,"cache_read_input_tokens":3,"output_tokens":5})
            } else {
                json!({"input_tokens":4,"cache_read_input_tokens":12,"cache_creation_input_tokens":1,"output_tokens":7})
            };
            let text = json!([{"type":"text","text":"Reported progress"}]);
            assistant("root-usage", Value::Null, reported.clone(), text.clone())?;
            assistant("root-usage", Value::Null, reported, text.clone())?;
            assistant(
                "child-usage",
                json!("subagent"),
                json!({"input_tokens":999,"output_tokens":999}),
                text,
            )?;
            assistant(
                "placeholder",
                Value::Null,
                json!({"output_tokens":0}),
                json!([]),
            )?;
            if resumed {
                task_call(
                    "create",
                    "TaskCreate",
                    json!({"subject":"Write regression"}),
                )?;
                task_result(
                    "create",
                    false,
                    json!({"task":{"id":"42","subject":"Write regression"}}),
                )?;
                task_call(
                    "update",
                    "TaskUpdate",
                    json!({"taskId":"42","status":"in_progress"}),
                )?;
                task_result("update", false, json!({"taskId":"42","success":true}))?;
                task_call(
                    "denied-update",
                    "TaskUpdate",
                    json!({"taskId":"42","status":"completed"}),
                )?;
                task_result(
                    "denied-update",
                    true,
                    json!({"taskId":"42","success":false}),
                )?;
            } else {
                task_call(
                    "todo-1",
                    "TodoWrite",
                    json!({"todos":[{"content":"Read source","status":"in_progress"}]}),
                )?;
                while self.directory.join("hold-progress").exists()
                    && !self.directory.join("advance-progress").exists()
                {
                    thread::sleep(Duration::from_millis(10));
                }
                task_call(
                    "todo-2",
                    "TodoWrite",
                    json!({"todos":[{"content":"Read source","status":"completed"}]}),
                )?;
            }
        }
        let totals = if resumed {
            json!({"input_tokens":930,"cache_read_input_tokens":90,"output_tokens":114})
        } else {
            json!({"input_tokens":30,"cache_read_input_tokens":9,"cache_creation_input_tokens":2,
                "output_tokens":14,"output_tokens_details":{"thinking_tokens":5}})
        };
        send(
            json!({"type":"result","subtype":"success","session_id":self.session,"is_error":false,
            "usage":totals,"modelUsage":{(model):{"contextWindow":2000}}}),
        )
    }

    /// The compaction's outcome: success with Claude's tokens, or `compact-failed`'s failure.
    fn finish_compaction(&mut self) -> Result<(), String> {
        self.compaction_held = false;
        if self.scenario != Scenario::CompactFailed {
            send(json!({"type":"system","subtype":"status","status":null,
                "compact_result":"success","session_id":self.session}))?;
        } else {
            send(json!({"type":"system","subtype":"status","status":null,
                "compact_result":"failed","compact_error":"Not enough messages to compact.",
                "session_id":self.session}))?;
        }
        self.init()?;
        if self.scenario != Scenario::CompactFailed {
            let trigger = if self.scenario == Scenario::Compact {
                "manual"
            } else {
                "auto"
            };
            send(
                json!({"type":"system","subtype":"compact_boundary","session_id":self.session,
                "compact_metadata":{"trigger":trigger,"pre_tokens":29516,"post_tokens":9196,
                    "duration_ms":8000}}),
            )?;
        }
        if self.scenario == Scenario::InlineCompact {
            text_start(&self.session)?;
            finish_text(&self.session, &self.options.model)?;
            self.finished = true;
            return Ok(());
        }
        send(
            json!({"type":"result","subtype":"success","uuid":RESULT,"session_id":self.session,
            "duration_ms":8000,"duration_api_ms":8000,"num_turns":0,"total_cost_usd":0.01,
            "is_error":false,"terminal_reason":"completed","result":"","permission_denials":[],
            "usage":{"input_tokens":0,"output_tokens":0,
                "cache_creation_input_tokens":0,"cache_read_input_tokens":0},
            "modelUsage":{}}),
        )?;
        self.finished = true;
        Ok(())
    }

    /// A reply whose reported context is 241,240 tokens of a one-million window (GEN-73 CP6).
    fn reply_over_the_floor(&self) -> Result<(), String> {
        let model = if self.options.model == "haiku" {
            "claude-haiku-5-5"
        } else {
            &self.options.model
        };
        text_start(&self.session)?;
        stream(
            &self.session,
            json!({"type":"content_block_delta", "index":0,
            "delta":{"type":"text_delta", "text":"world."}}),
        )?;
        send(
            json!({"type":"assistant", "uuid":MESSAGE, "session_id":self.session, "parent_tool_use_id":null,
            "message":{"id":MESSAGE,"role":"assistant","model":model,
            "usage":{"input_tokens":1200,"cache_read_input_tokens":240000,"output_tokens":40},
            "content":[{"type":"text","text":RESPONSE}]}}),
        )?;
        stream(
            &self.session,
            json!({"type":"content_block_stop", "index":0}),
        )?;
        stream(&self.session, json!({"type":"message_stop"}))?;
        send(
            json!({"type":"result", "subtype":"success", "uuid":RESULT, "session_id":self.session,
            "duration_ms":1,"duration_api_ms":1,"num_turns":1,"total_cost_usd":0,
            "is_error":false, "stop_reason":"end_turn", "terminal_reason":"completed",
            "result":RESPONSE,"permission_denials":[],
            "usage":{"input_tokens":1200,"output_tokens":40,
                "cache_creation_input_tokens":0,"cache_read_input_tokens":240000},
            "modelUsage":{(model):{"inputTokens":1200,"outputTokens":40,
                "cacheReadInputTokens":240000,"cacheCreationInputTokens":0,"webSearchRequests":0,
                "costUSD":0,"contextWindow":1000000,"maxOutputTokens":4096}}}),
        )
    }

    fn user_message(&mut self, frame: &Value) -> Result<bool, String> {
        self.turn_wire(json!({"event":"prompt", "uuid":frame["uuid"]}))?;
        if self.settings_ack.is_some() {
            return Err("prompt received before settings acknowledgement".into());
        }
        if !self.initialized || (self.active && !self.finished) {
            return Err("user message outside initialized idle state".into());
        }
        self.finished = false;
        self.withdrawn = false;
        self.stopping = false;
        if frame["message"]["role"] != "user"
            || !(frame["message"]["content"].is_string() || frame["message"]["content"].is_array())
        {
            return Err("invalid user message".into());
        }
        // Checked per Turn, so a catalog probe that disables tools still initializes.
        validate_scenario_options(self.scenario, &self.options)?;
        if self.prompt_count == 0
            && let Some(reference) = &self.options.resume
        {
            let saved = fs::read_to_string(self.directory.join("session"));
            if saved.as_deref().ok().map(str::trim) != Some(reference.as_str()) {
                error_result(reference, "scripted session not found", None)?;
                return Err("scripted session not found".into());
            }
            if !self.options.fork {
                self.session.clone_from(reference);
            }
        } else if self.prompt_count == 0 && self.options.persist {
            publish(&self.directory.join("session"), &self.session)
                .map_err(|error| format!("save fixture session: {error}"))?;
        }
        if let Ok(old) = fs::read_to_string(self.directory.join("require-exited-before-prompt")) {
            let pid = old.trim().parse().map_err(|_| "invalid old Claude pid")?;
            if bytebite_code_provider_test_support::liveness::process_alive(pid) {
                return Err(format!(
                    "old Claude process {pid} was alive at the new prompt"
                ));
            }
        }
        append_journal(
            &self.directory.join("prompts.jsonl"),
            &json!({
                "pid": std::process::id(), "uuid": frame["uuid"],
                "session": self.session, "model": self.options.model, "effort": self.options.effort,
                "mode": self.options.permission_mode, "disallowedTools":self.options.disallowed_tools,
            }),
        )?;
        self.prompt_count += 1;
        self.active = true;
        self.prompt = frame["uuid"].as_str().map(str::to_owned);
        if let Some(prompt) = &self.prompt {
            publish(&self.directory.join("prompt-uuid"), prompt).map_err(|e| e.to_string())?;
        }
        publish(
            &self.directory.join("disallowed-tools"),
            &self.options.disallowed_tools,
        )
        .map_err(|e| e.to_string())?;
        publish(
            &self.directory.join("effective-mode"),
            &self.options.permission_mode,
        )
        .map_err(|e| e.to_string())?;
        publish(&self.directory.join("user-received"), "received")
            .map_err(|error| format!("record user message: {error}"))?;
        if frame["message"]["content"].is_array() {
            publish(
                &self.directory.join("attached-user-content"),
                frame["message"]["content"].to_string(),
            )
            .map_err(|error| format!("record attachment blocks: {error}"))?;
        }
        if self.background_live && self.directory.join("wake-before-user-init").exists() {
            self.end_background("completed")?;
            self.init()?;
            if self.directory.join("prompt-during-wake").exists() {
                send(
                    json!({"type":"assistant","uuid":"current","session_id":self.session,
                    "user_message_uuid":frame["uuid"],"parent_tool_use_id":null,
                    "message":{"id":"current","role":"assistant","model":self.options.model,
                    "content":[{"type":"text","text":"Working on this prompt."}]}}),
                )?;
                return Ok(true);
            }
            if self.directory.join("disconnect-after-wake").exists() {
                send(
                    json!({"type":"assistant","uuid":"earlier","session_id":self.session,"parent_tool_use_id":null,
                    "message":{"id":"earlier","role":"assistant","model":self.options.model,
                    "content":[{"type":"text","text":"Earlier background work."}]}}),
                )?;
                send(
                    json!({"type":"command_lifecycle","command_uuid":frame["uuid"],"state":"queued"}),
                )?;
                self.finish_wake()?;
                return Err("lost before the waiting prompt initialized".into());
            }
            self.finish_wake()?;
            if self.directory.join("result-after-wake").exists() {
                send(
                    json!({"type":"result","subtype":"success","is_error":false,"session_id":self.session,
                    "user_message_uuid":frame["uuid"],"num_turns":1,"terminal_reason":"completed",
                    "result":"Waiting prompt completed."}),
                )?;
                return Ok(true);
            }
            self.finished = false;
        }
        if self.scenario == Scenario::Subagents
            && self.subagent_b_live
            && self.directory.join("child-before-init").exists()
        {
            // The background child reports before the next Turn's own `init`.
            self.child_frame("agent-b", json!({"type":"assistant","uuid":"early-b","message":{"id":"early-b-message","role":"assistant","model":self.options.model,"content":[{"type":"text","text":"B before init."}]}}))?;
            if self.directory.join("child-agent-tool-before-init").exists() {
                // GEN-300: it asks for the app's own tool, as Plan mode asks.
                send(
                    json!({"type":"control_request","request_id":"child-agent-tool","request":{"subtype":"can_use_tool","tool_name":"mcp__bytebite-code__capabilities","tool_use_id":"b-capabilities","agent_id":"task-b","input":{},"permission_suggestions":[]}}),
                )?;
            }
        }
        if self.directory.join("pending-child-result").exists() {
            fs::remove_file(self.directory.join("pending-child-result"))
                .map_err(|e| e.to_string())?;
            send(
                json!({"type":"result","subtype":"success","is_error":false,"session_id":self.session,
                "origin":{"kind":"task-notification"},"num_turns":0,"result":""}),
            )?;
        }
        // Claude Code 2.1.358 sends init after compact_result, even on failure.
        if self.scenario != Scenario::InlineCompact
            && (!matches!(self.scenario, Scenario::Compact | Scenario::CompactFailed)
                || !prompt_text(frame).starts_with("/compact"))
        {
            self.init()?;
        }
        if matches!(
            self.scenario,
            Scenario::AgentEndpoint | Scenario::AgentEndpointLeak
        ) {
            return self.agent_endpoint_turn();
        }
        if self.directory.join("emit-stderr").exists() {
            if self.scenario == Scenario::MissingTerminal {
                let mut child = sleeper()
                    .stdin(Stdio::null())
                    .stdout(Stdio::null())
                    .stderr(Stdio::inherit())
                    .spawn()
                    .unwrap();
                publish(
                    &self.directory.join("stderr-child-pid"),
                    child.id().to_string(),
                )
                .unwrap();
                std::thread::spawn(move || {
                    let _ = child.wait();
                });
                eprintln!(
                    "Error: evicted diagnostic sentinel\n{}",
                    "é".repeat(132_000)
                );
                eprintln!(
                    "\x1b[31mError: permission denied while loading fixture 私\x1b[0m\n    at startup"
                );
                std::process::exit(23);
            }
            eprintln!("Error: successful diagnostic sentinel");
        }
        // A follow-up can lose authentication while this process still owns a task.
        if self.directory.join("background-tasks").exists()
            && !(self.background_live && self.scenario == Scenario::PromptAuthRejected)
        {
            if self.prompt_count == 1 && self.options.resume.is_none() {
                let tool = json!({"type":"tool_use","id":TOOL,"name":"Bash","input":{
                    "command":"fixture job","description":"Fixture background command","run_in_background":true
                }});
                send(
                    json!({"type":"assistant","uuid":INIT,"session_id":self.session,"parent_tool_use_id":null,
                        "message":{"id":"background-origin","role":"assistant","content":[tool]}
                    }),
                )?;
                send(
                    json!({"type":"system","subtype":"background_tasks_changed","session_id":self.session,
                        "tasks":[{"task_id":"background-1","task_type":"local_bash","description":"Fixture background command"}]
                    }),
                )?;
                send(
                    json!({"type":"system","subtype":"task_started","session_id":self.session,
                        "task_id":"background-1","task_type":"local_bash","description":"Fixture background command",
                        "is_backgrounded":true,"tool_use_id":TOOL
                    }),
                )?;
                send(
                    json!({"type":"user","session_id":self.session,"parent_tool_use_id":null,
                        "message":{"role":"user","content":[{"type":"tool_result","tool_use_id":TOOL,"content":"Background task started"}]}
                    }),
                )?;
                self.background_live = true;
            }
            if !self.directory.join("leave-turn-active").exists() {
                text_start(&self.session)?;
                finish_text(&self.session, &self.options.model)?;
                self.finished = true;
            }
            return Ok(true);
        }
        if self.scenario == Scenario::ChildRequests {
            self.child_requests_turn()?;
            return Ok(true);
        }
        if self.scenario == Scenario::Steer {
            self.steer_turn(frame)?;
            return Ok(true);
        }
        if self.scenario == Scenario::Subagents {
            if self.subagent_b_live {
                self.subagents_next_turn()?;
            } else {
                self.subagents_turn()?;
            }
            return Ok(true);
        }
        match self.scenario {
            // GEN-73 CP6: any other message is an ordinary reply whose context is over the
            // 200,000-token floor, so the Session can go stale and compact before the next one.
            Scenario::Compact if !prompt_text(frame).starts_with("/compact") => {
                self.reply_over_the_floor()?;
                self.finished = true;
            }
            Scenario::Compact | Scenario::CompactFailed | Scenario::InlineCompact => {
                send(
                    json!({"type":"system","subtype":"status","status":"compacting",
                    "session_id":self.session}),
                )?;
                // Touch `hold-compaction` to keep it running until `release-compaction`
                // (or an interrupt with `terminal`) ends it.
                if self.scenario != Scenario::CompactFailed
                    && self.directory.join("hold-compaction").exists()
                {
                    self.compaction_held = true;
                    publish(&self.directory.join("compaction-started"), "")
                        .map_err(|e| e.to_string())?;
                    return Ok(true);
                }
                self.finish_compaction()?;
            }
            Scenario::UsageLimit | Scenario::UsageLimitNoReset
                if !self.directory.join("limit-spent").exists() =>
            {
                publish(&self.directory.join("limit-spent"), "").map_err(|e| e.to_string())?;
                let children = self.directory.join("limit-children").exists();
                if children {
                    let launches: Vec<_> = (1..=3).map(|i| json!({"type":"tool_use","id":format!("agent-{i}"),"name":"Agent","input":{"description":format!("Review {i}"),"prompt":"Review the reader.","run_in_background":true}})).collect();
                    send(
                        json!({"type":"assistant","uuid":"launch","session_id":self.session,"parent_tool_use_id":null,
                        "message":{"id":"launch","role":"assistant","model":self.options.model,"content":launches}}),
                    )?;
                    for i in 1..=3 {
                        self.task("task_started",json!({"task_id":format!("task-{i}"),"tool_use_id":format!("agent-{i}"),"task_type":"local_agent","description":format!("Review {i}"),"is_backgrounded":true}))?;
                    }
                    text_start(&self.session)?;
                    finish_text(&self.session, &self.options.model)?;
                    self.failed_child(1)?;
                }
                let mut info = json!({"status":"rejected","rateLimitType":"five_hour",
                    "utilization":1.0,"unifiedWindows":{"five_hour":{"utilization":1.0}}});
                if self.scenario == Scenario::UsageLimit {
                    let seconds = fs::read_to_string(self.directory.join("limit-reset-seconds"))
                        .ok()
                        .and_then(|text| text.trim().parse::<u64>().ok())
                        .unwrap_or(3600);
                    let reset = std::time::SystemTime::now()
                        .duration_since(std::time::UNIX_EPOCH)
                        .map_err(|e| e.to_string())?
                        .as_secs()
                        + seconds;
                    info["resetsAt"] = json!(reset);
                    info["unifiedWindows"]["five_hour"]["resetsAt"] = json!(reset);
                }
                send(
                    json!({"type":"rate_limit_event","session_id":self.session,"rate_limit_info":info}),
                )?;
                send(
                    json!({"type":"assistant","uuid":MESSAGE,"session_id":self.session,
                    "parent_tool_use_id":null,"error":"rate_limit","message":{"id":MESSAGE,"role":"assistant",
                    "model":"<synthetic>","content":[{"type":"text","text":if children {"You've hit your 5-hour limit"} else {"Allowance exhausted"}}]}}),
                )?;
                send(
                    json!({"type":"result","subtype":"success","uuid":RESULT,"session_id":self.session,
                    "is_error":true,"terminal_reason":"api_error","api_error_status":429,
                    "num_turns":1,"result":"API Error: 429 You've hit your limit"}),
                )?;
                if children {
                    self.failed_child(2)?;
                    send(
                        json!({"type":"result","subtype":"success","is_error":false,"session_id":self.session,
                            "origin":{"kind":"task-notification"},"num_turns":0,"result":""}),
                    )?;
                    // The last result crosses a manual Resume.
                    self.failed_child(3)?;
                    publish(&self.directory.join("pending-child-result"), "")
                        .map_err(|e| e.to_string())?;
                }
                self.finished = true;
            }
            Scenario::PromptAuthRejected => {
                let message = "Not logged in · Please run /login";
                send(
                    json!({"type":"assistant","uuid":MESSAGE,"session_id":self.session,
                    "user_message_uuid":self.prompt,"parent_tool_use_id":null,
                    "error":"authentication_failed","message":{"id":MESSAGE,"role":"assistant",
                    "model":"<synthetic>","content":[{"type":"text","text":message}]}}),
                )?;
                send(
                    json!({"type":"result","subtype":"success","uuid":RESULT,"session_id":self.session,
                    "user_message_uuid":self.prompt,"is_error":true,"terminal_reason":"api_error",
                    "num_turns":1,"result":message}),
                )?;
                self.finished = true;
            }
            Scenario::Overloaded => {
                send(
                    json!({"type":"result","subtype":"success","uuid":RESULT,"session_id":self.session,
                    "is_error":true,"terminal_reason":"api_error","api_error_status":529,
                    "num_turns":1,"result":"API Error: 529 Overloaded"}),
                )?;
                self.finished = true;
            }
            Scenario::Text
            | Scenario::Resume
            | Scenario::BadAuth
            | Scenario::CatalogFailure
            | Scenario::UsageLimit
            | Scenario::UsageLimitNoReset => {
                if self.scenario == Scenario::Text && self.report_to_parent()? {
                    self.report_held = true;
                    return Ok(true);
                }
                text_start(&self.session)?;
                finish_text(&self.session, &self.options.model)?;
                if self.directory.join("idle-output").exists() {
                    let output = "outside a Turn".repeat(8192);
                    for _ in 0..24 {
                        send(
                            json!({"type":"system","subtype":"task_notification","output":output}),
                        )?;
                    }
                    publish(&self.directory.join("idle-after-result"), "")
                        .map_err(|e| e.to_string())?;
                    if self.directory.join("idle-oversized").exists() {
                        send(json!({"type":"system","output":"x".repeat(8 * 1024 * 1024)}))?;
                        self.finished = true;
                        return Ok(true);
                    }
                    return Ok(false);
                }
                self.finished = true;
            }
            Scenario::TurnProgress => {
                self.turn_progress()?;
                self.finished = true;
            }
            Scenario::ResultOnly => {
                if self.directory.join("echo-on-attachment").exists() {
                    if self.prompt_count == 2 {
                        send(
                            json!({"type":"result","subtype":"success","session_id":self.session,
                            "num_turns":1,"origin":{"kind":"task-notification"},"result":"background"}),
                        )?;
                        send(
                            json!({"type":"assistant","uuid":"after-background","session_id":self.session,
                            "parent_tool_use_id":null,"message":{"id":MESSAGE,"content":[
                                {"type":"thinking","thinking":"Waiting for the answer."}]}}),
                        )?;
                        while !self.directory.join("release-second-answer").exists() {
                            std::thread::sleep(std::time::Duration::from_millis(10));
                        }
                    }
                    send(
                        json!({"type":"result","subtype":"success","session_id":self.session,
                        "user_message_uuid":self.prompt,"result":"answer"}),
                    )?;
                } else if self.directory.join("hosted-tool").exists() {
                    for event in [
                        json!({"type":"message_start","message":{"id":"m1"}}),
                        json!({"type":"content_block_start","index":0,"content_block":{"type":"server_tool_use","id":"s1","name":"advisor","input":{}}}),
                        json!({"type":"content_block_delta","index":0,"delta":{"type":"input_json_delta","partial_json":"{}"}}),
                        json!({"type":"content_block_stop","index":0}),
                        json!({"type":"content_block_start","index":1,"content_block":{"type":"redacted_thinking","data":"opaque"}}),
                        json!({"type":"content_block_delta","index":1,"delta":{"type":"thinking_delta","estimated_tokens":4}}),
                        json!({"type":"content_block_stop","index":1}),
                        json!({"type":"message_stop"}),
                    ] {
                        stream(&self.session, event)?;
                    }
                    let snapshot = |id: &str, content: Value| {
                        send(
                            json!({"type":"assistant","uuid":id,"session_id":self.session,
                            "parent_tool_use_id":null,"message":{"id":id,"content":content}}),
                        )
                    };
                    let variants = self.directory.join("hosted-tool-variants").exists();
                    snapshot(
                        "m1",
                        json!([
                            {"type":"server_tool_use","id":"s1","name":"advisor","input":{}}
                        ]),
                    )?;
                    snapshot(
                        "hosted-tools",
                        json!([
                            {"type":"server_tool_use","id":"s2","name":"web_search","input":{"query":"Capital of France"}},
                            {"type":"server_tool_use","id":"s3","name":"advisor","input":{}},
                            {"type":"server_tool_use","id":"unknown","name":"Agent","input":{"description":"Not a local subagent"}},
                            {"type":"tool_use","id":"s1","name":"Read","input":{"file_path":"records"}}
                        ]),
                    )?;
                    if variants {
                        snapshot(
                            "hosted-variant",
                            json!([
                            {"type":"server_tool_use","id":"s4","name":"tool_search_tool_bm25","input":{"query":"lookup"}},
                            {"type":"server_tool_use","id":"s5","name":"bash_code_execution","input":{"command":"  echo \"Running check\"\nexit 7\n","signature":"hidden shell signature"}},
                            {"type":"server_tool_use","id":"s6","name":"text_editor_code_execution","input":{"command":"view","path":"notes.txt"}}
                            ]),
                        )?;
                        snapshot(
                            "hosted-malformed-results",
                            json!([
                            {"type":"advisor_tool_result","tool_use_id":"s3","content":{"type":"advisor_tool_result_error"}},
                            {"type":"text_editor_code_execution_tool_result","tool_use_id":"s6","content":{"type":"text_editor_code_execution_view_result"}}
                            ]),
                        )?;
                    }
                    snapshot(
                        "m1",
                        json!([
                            {"type":"advisor_tool_result","tool_use_id":"unrelated","content":{"type":"advisor_result","text":"Unrelated"}},
                            {"type":"web_search_tool_result","tool_use_id":"s1","content":[]},
                            {"type":"advisor_tool_result","tool_use_id":"s1","content":{"type":"advisor_result","signature":"missing readable text"}},
                            {"type":"advisor_tool_result","tool_use_id":"s1","content":{"type":"advisor_result","text":"Looks right.","signature":"hidden advisor signature"}},
                            {"type":"web_search_tool_result","tool_use_id":"s2","content":[{"type":"web_search_result","title":"Paris","url":"https://example.com/paris","encrypted_content":"hidden search data"}]},
                            {"type":"advisor_tool_result","tool_use_id":"s3","content":{"type":"advisor_tool_result_error","error_code":"overloaded"}},
                            {"type":"server_tool_use","id":"s1","name":"advisor","input":{}},
                            {"type":"advisor_tool_result","tool_use_id":"s1","content":{"type":"advisor_result","text":"Repeated result"}}
                        ]),
                    )?;
                    send(
                        json!({"type":"user","session_id":self.session,"parent_tool_use_id":null,
                        "message":{"content":[{"type":"tool_result","tool_use_id":"s1","content":"12"}]}}),
                    )?;
                    if variants {
                        snapshot(
                            "hosted-variant-result",
                            json!([
                            {"type":"tool_search_tool_result","tool_use_id":"s4","content":{"type":"tool_search_tool_search_result","tool_references":[{"type":"tool_reference","tool_name":"Lookup"}]}},
                            {"type":"bash_code_execution_tool_result","tool_use_id":"s5","content":{"type":"bash_code_execution_result","return_code":7,"stdout":"Running check","stderr":"Check failed"}},
                            {"type":"text_editor_code_execution_tool_result","tool_use_id":"s6","content":{"type":"text_editor_code_execution_view_result","file_content":"Notes"}}
                            ]),
                        )?;
                        snapshot("hosted-answer", json!([{"type":"text","text":"Checked."}]))?;
                        snapshot(
                            "hosted-answer-replay",
                            json!([
                            {"type":"server_tool_use","id":"s1","name":"advisor","input":{}},
                            {"type":"server_tool_use","id":"unknown","name":"Agent","input":{"description":"Not a local subagent"}}
                            ]),
                        )?;
                    }
                    result(&self.session, &self.options.model, "Checked.")?;
                } else if self.directory.join("delegate-result-block").exists() {
                    let receipt = json!({"task":{"result":"child report ".repeat(128)},
                        "task_id":"a1b2c3d4-0000-4000-8000-000000000001"});
                    let text_block = |text: String| json!({"type":"text","text":text});
                    let delegate = "mcp__bytebite-code__delegate";
                    let examples = [
                        (
                            "delegate",
                            delegate,
                            vec![text_block(receipt.to_string())],
                            false,
                        ),
                        (
                            "other",
                            "mcp__other__delegate",
                            vec![text_block("unchanged".into())],
                            false,
                        ),
                        (
                            "multi",
                            delegate,
                            vec![text_block("first".into()), text_block("second".into())],
                            false,
                        ),
                        ("failed", delegate, vec![text_block("denied".into())], true),
                    ];
                    let calls: Vec<_> = examples.iter().map(|(id, name, _, _)|
                        json!({"type":"tool_use","id":id,"name":name,"input":{"wait":true}})
                    ).collect();
                    let results: Vec<_> = examples.into_iter().map(|(id, _, content, failed)|
                        json!({"type":"tool_result","tool_use_id":id,"content":content,"is_error":failed})
                    ).collect();
                    send(
                        json!({"type":"assistant","uuid":"delegate-calls","session_id":self.session,
                        "parent_tool_use_id":null,"message":{"id":MESSAGE,"content":calls}}),
                    )?;
                    send(
                        json!({"type":"user","session_id":self.session,"parent_tool_use_id":null,
                        "message":{"content":results}}),
                    )?;
                    result(&self.session, &self.options.model, "Checked.")?;
                } else if self.directory.join("result-after-tool").exists() {
                    send(
                        json!({"type":"assistant","uuid":"records-snapshot","session_id":self.session,
                        "parent_tool_use_id":null,"message":{"id":MESSAGE,"content":[
                            {"type":"text","text":"I'll check"},
                            {"type":"tool_use","id":TOOL,"name":"Read","input":{"file_path":"records"}}]}}),
                    )?;
                    send(
                        json!({"type":"user","session_id":self.session,"parent_tool_use_id":null,
                        "message":{"content":[{"type":"tool_result","tool_use_id":TOOL,"content":"12"}]}}),
                    )?;
                    result(&self.session, &self.options.model, "There are 12 records.")?;
                } else if self.directory.join("model-error").exists() {
                    send(
                        json!({"type":"result","subtype":"error_during_execution","is_error":true,
                        "session_id":self.session,"terminal_reason":"model_error",
                        "result":"The selected model could not read this attachment."}),
                    )?;
                } else if self.directory.join("aborted-result").exists() {
                    send(json!({"type":"result","subtype":"success","is_error":false,
                        "terminal_reason":"aborted_streaming","session_id":self.session,"result":""}))?;
                } else {
                    let text = if self.directory.join("empty-result").exists() {
                        ""
                    } else {
                        "A reply carried only by result."
                    };
                    result(&self.session, &self.options.model, text)?;
                }
                self.finished = true;
            }
            Scenario::ForeignSession => {
                result(
                    "33333333-3333-4333-8333-333333333333",
                    &self.options.model,
                    "Another conversation's reply.",
                )?;
                self.finished = true;
            }
            Scenario::ForeignResults => {
                // A real task wake carries its own run ID even before the
                // provider echoes the user's prompt UUID.
                send(json!({"type":"result","subtype":"success","is_error":false,
                    "session_id":self.session,"num_turns":2,
                    "origin":{"kind":"task-notification","producer":"session-task","runId":"background-run"},
                    "terminal_reason":"completed","result":"A task's autonomous result."}))?;
                let prompt = self.prompt.clone().unwrap_or_default();
                send(
                    json!({"type":"command_lifecycle","command_uuid":prompt,"state":"started",
                    "session_id":self.session}),
                )?;
                send(json!({"type":"result","subtype":"success","is_error":false,
                    "session_id":self.session,"num_turns":0,"origin":{"kind":"task-notification"},
                    "terminal_reason":"completed","result":"Stale notification text."}))?;
                send(
                    json!({"type":"assistant","session_id":self.session,"parent_tool_use_id":null,
                    "uuid":"77777777-7777-4777-8777-777777777777",
                    "user_message_uuid":"88888888-8888-4888-8888-888888888888",
                    "message":{"id":"old","role":"assistant","model":self.options.model,
                    "content":[{"type":"text","text":"Stale assistant text."}]}}),
                )?;
                send(json!({"type":"result","subtype":"success","is_error":false,
                    "session_id":self.session,"num_turns":2,
                    "user_message_uuid":"88888888-8888-4888-8888-888888888888",
                    "terminal_reason":"completed","result":"Another prompt's reply."}))?;
                text_start(&self.session)?;
                stream(
                    &self.session,
                    json!({"type":"content_block_delta", "index":0,
                    "delta":{"type":"text_delta", "text":"world."}}),
                )?;
                stream(
                    &self.session,
                    json!({"type":"content_block_stop", "index":0}),
                )?;
                stream(&self.session, json!({"type":"message_stop"}))?;
                send(json!({"type":"result","subtype":"success","is_error":false,
                    "session_id":self.session,"num_turns":1,"user_message_uuid":prompt,
                    "terminal_reason":"completed","result":RESPONSE}))?;
                self.finished = true;
            }
            Scenario::BlocksEmpty | Scenario::BlocksThinking => {
                stream(
                    &self.session,
                    json!({"type":"message_start", "message":{"id":MESSAGE,"role":"assistant","content":[]}}),
                )?;
                for (index, kind, text) in [
                    (
                        0,
                        "thinking",
                        if self.scenario == Scenario::BlocksEmpty {
                            ""
                        } else {
                            "Reason"
                        },
                    ),
                    (1, "text", "First"),
                    (2, "text", "Second"),
                ] {
                    let field = if kind == "thinking" {
                        "thinking"
                    } else {
                        "text"
                    };
                    let delta = if kind == "thinking" {
                        "thinking_delta"
                    } else {
                        "text_delta"
                    };
                    stream(
                        &self.session,
                        json!({"type":"content_block_start", "index":index,"content_block":{"type":kind}}),
                    )?;
                    if !text.is_empty() {
                        stream(
                            &self.session,
                            json!({"type":"content_block_delta","index":index,"delta":{"type":delta,field:text}}),
                        )?;
                    }
                    let snapshot = json!({"type":"assistant","session_id":self.session,"parent_tool_use_id":null,"message":{"id":MESSAGE,"role":"assistant","content":[{"type":kind,field:text}]}});
                    send(snapshot.clone())?;
                    send(snapshot)?;
                    stream(
                        &self.session,
                        json!({"type":"content_block_stop","index":index}),
                    )?;
                }
                stream(&self.session, json!({"type":"message_stop"}))?;
                result(&self.session, &self.options.model, "FirstSecond")?;
                self.finished = true;
            }
            Scenario::InterleavedStreams => {
                const CHILD: &str = "66666666-6666-4666-8666-666666666666";
                // The child's launching `Agent` call, so its frames are its own (GEN-68).
                send(
                    json!({"type":"assistant","uuid":"launch-frame","session_id":self.session,"parent_tool_use_id":null,"message":{"id":"launch-message","role":"assistant","content":[{"type":"tool_use","id":"parent-tool","name":"Agent","input":{"description":"Child","prompt":"Say hello"}}]}}),
                )?;
                text_start(&self.session)?;
                let child = |event: Value| {
                    send(
                        json!({"type":"stream_event", "session_id":self.session, "parent_tool_use_id":"parent-tool", "event":event}),
                    )
                };
                child(
                    json!({"type":"message_start", "message":{"id":CHILD,"role":"assistant","content":[]}}),
                )?;
                child(
                    json!({"type":"content_block_start", "index":0,"content_block":{"type":"text","text":""}}),
                )?;
                child(
                    json!({"type":"content_block_delta", "index":0,"delta":{"type":"text_delta","text":"Child"}}),
                )?;
                stream(
                    &self.session,
                    json!({"type":"content_block_delta", "index":0,"delta":{"type":"text_delta","text":"world."}}),
                )?;
                send(
                    json!({"type":"assistant","session_id":self.session,"parent_tool_use_id":"parent-tool","message":{"id":CHILD,"role":"assistant","content":[{"type":"text","text":"Child"}]}}),
                )?;
                send(
                    json!({"type":"assistant","session_id":self.session,"parent_tool_use_id":null,"message":{"id":MESSAGE,"role":"assistant","content":[{"type":"text","text":RESPONSE}]}}),
                )?;
                child(json!({"type":"content_block_stop","index":0}))?;
                child(json!({"type":"message_stop"}))?;
                stream(
                    &self.session,
                    json!({"type":"content_block_stop","index":0}),
                )?;
                stream(&self.session, json!({"type":"message_stop"}))?;
                result(&self.session, &self.options.model, RESPONSE)?;
                self.finished = true;
            }
            Scenario::SnapshotOnlyChild => {
                // The child's launching `Agent` call, so its frames are its own (GEN-68).
                send(
                    json!({"type":"assistant","uuid":"launch-frame","session_id":self.session,"parent_tool_use_id":null,"message":{"id":"launch-message","role":"assistant","content":[{"type":"tool_use","id":"parent-tool","name":"Agent","input":{"description":"Child","prompt":"Say hello"}}]}}),
                )?;
                for (uuid, kind, text) in [
                    ("child-frame-1", "thinking", "Reason"),
                    ("child-frame-2", "text", "First"),
                    ("child-frame-3", "text", "Second"),
                ] {
                    let field = if kind == "thinking" {
                        "thinking"
                    } else {
                        "text"
                    };
                    let frame = json!({"type":"assistant","uuid":uuid,"session_id":self.session,"parent_tool_use_id":"parent-tool", "message":{"id":MESSAGE,"role":"assistant","content":[{"type":kind,field:text}]}});
                    send(frame.clone())?;
                    send(frame)?;
                }
                result(&self.session, &self.options.model, "FirstSecond")?;
                self.finished = true;
            }
            Scenario::ChildPlan => {
                // Two children; the first proposes a plan, then the second reports (GEN-68).
                let launch = |id: &str| json!({"type":"tool_use","id":id,"name":"Agent","input":{"description":id,"prompt":"Plan it"}});
                send(
                    json!({"type":"assistant","uuid":"launch-frame","session_id":self.session,"parent_tool_use_id":null,"message":{"id":"launch-message","role":"assistant","content":[launch("agent-a"),launch("agent-b")]}}),
                )?;
                self.child_frame(
                    "agent-a",
                    json!({"type":"control_request","request_id":"child-plan","request":{"subtype":"can_use_tool","tool_name":"ExitPlanMode","tool_use_id":"plan-tool","input":{"plan":"Child plan"},"permission_suggestions":[]}}),
                )?;
                self.child_frame("agent-b", json!({"type":"assistant","uuid":"b-frame","message":{"id":"b-message","role":"assistant","model":self.options.model,"content":[{"type":"text","text":"B reports."}]}}))?;
                result(&self.session, &self.options.model, "Done")?;
                self.finished = true;
            }
            Scenario::ChildMalformed => {
                // A child's reply without content, then its valid reply (GEN-68).
                send(
                    json!({"type":"assistant","uuid":"launch-frame","session_id":self.session,"parent_tool_use_id":null,"message":{"id":"launch-message","role":"assistant","content":[{"type":"tool_use","id":"agent-a","name":"Agent","input":{"description":"Child","prompt":"Say hello"}}]}}),
                )?;
                self.child_frame("agent-a", json!({"type":"assistant","uuid":"bad-frame","message":{"id":"bad-message","role":"assistant","model":self.options.model}}))?;
                self.child_frame("agent-a", json!({"type":"assistant","uuid":"a-frame","message":{"id":"a-message","role":"assistant","model":self.options.model,"content":[{"type":"text","text":"A reports."}]}}))?;
                result(&self.session, &self.options.model, "Done")?;
                self.finished = true;
            }
            Scenario::OrphanToolResult => {
                send(
                    json!({"type":"user", "session_id":self.session, "parent_tool_use_id":null,
                    "message":{"role":"user","content":[{"type":"tool_result", "tool_use_id":"orphan-tool", "content":"orphan output"}]}}),
                )?;
                result(&self.session, &self.options.model, "orphan output")?;
                self.finished = true;
            }
            Scenario::InvalidStreamOrder => {
                stream(
                    &self.session,
                    json!({"type":"content_block_delta", "index":0,"delta":{"type":"text_delta","text":"unexpected"}}),
                )?;
            }
            Scenario::StatusMismatch => {
                send(json!({"type":"system","subtype":"status","permissionMode":"unexpected"}))?;
            }
            Scenario::McpApproval => self.request_elicitation(
                "mcp-url",
                json!({"mode":"url","message":"Connect the calendar account",
                    "url":"https://example.invalid/connect","elicitation_id":"calendar-connect"}),
            )?,
            Scenario::EnterPlan
            | Scenario::ExitPlan
            | Scenario::Approval
            | Scenario::EarlyPermission
            | Scenario::ApprovalCancel
            | Scenario::Question
            | Scenario::QuestionCancel
            | Scenario::ToolError => {
                self.request_tool()?;
                if self.scenario == Scenario::ToolError {
                    self.finished = true;
                }
            }
            Scenario::Interrupt
                if (self.prompt_count > 1 || self.options.resume.is_some())
                    && self.directory.join("finish-resumed-interrupt").exists() =>
            {
                text_start(&self.session)?;
                finish_text(&self.session, &self.options.model)?;
                self.finished = true;
            }
            Scenario::Interrupt
            | Scenario::StopSuccess
            | Scenario::MissingTerminal
            | Scenario::InterruptNoTerminal
            | Scenario::Descendant => {
                if self.scenario == Scenario::Descendant {
                    let child = sleeper()
                        .stdin(Stdio::null())
                        .stdout(Stdio::null())
                        .stderr(Stdio::null())
                        .spawn()
                        .map_err(|error| error.to_string())?;
                    publish(
                        &self.directory.join("descendant-pid"),
                        child.id().to_string(),
                    )
                    .map_err(|error| error.to_string())?;
                    self.descendant = Some(child);
                }
                text_start(&self.session)?;
                if self.scenario == Scenario::MissingTerminal {
                    return Ok(false);
                }
            }
            Scenario::CwdMismatch | Scenario::ModelMismatch | Scenario::SessionMismatch => {
                text_start(&self.session)?;
            }
            Scenario::OversizedOutput => {
                send(json!({"type":"fixture_oversized", "data":"x".repeat(8 * 1024 * 1024 + 1)}))?;
            }
            Scenario::FragmentedOutput => {
                let frame = format!(
                    "{}\n",
                    json!({"type":"system", "subtype":"status", "status":"requesting"})
                );
                let mut stdout = io::stdout().lock();
                for chunk in frame.as_bytes().chunks(3) {
                    stdout.write_all(chunk).map_err(|error| error.to_string())?;
                    stdout.flush().map_err(|error| error.to_string())?;
                    thread::sleep(Duration::from_millis(1));
                }
                drop(stdout);
                text_start(&self.session)?;
                finish_text(&self.session, &self.options.model)?;
                self.finished = true;
            }
            Scenario::Subagents
            | Scenario::ChildRequests
            | Scenario::Steer
            | Scenario::AgentEndpoint
            | Scenario::AgentEndpointLeak => {
                unreachable!("answered before this match")
            }
            Scenario::InitializeError | Scenario::ModeMismatch => {
                return Err("unexpected user after failed initialize".into());
            }
            Scenario::MalformedOutput => {
                let mut stdout = io::stdout().lock();
                writeln!(stdout, "{{malformed").map_err(|error| error.to_string())?;
                stdout.flush().map_err(|error| error.to_string())?;
                return Ok(false);
            }
        }
        Ok(true)
    }

    fn answer(&mut self, frame: &Value) -> Result<(), String> {
        let response = &frame["response"];
        if response["request_id"] == "background-wake-approval" {
            if !self.background_waking || response["subtype"] != "success" {
                return Err("Claude background wake did not receive an actionable answer".into());
            }
            self.turn_wire(
                json!({"event":"wake-answer","decision":response["response"]["behavior"]}),
            )?;
            return self.finish_wake();
        }
        if self.scenario == Scenario::McpApproval {
            return self.answer_elicitation(response);
        }
        if self.scenario == Scenario::Subagents && response["request_id"] == "child-agent-tool" {
            return append_journal(&self.directory.join("child-agent-tool.jsonl"), response);
        }
        if self.scenario == Scenario::Subagents {
            return self.answer_subagent(response);
        }
        if self.scenario == Scenario::ChildRequests {
            return append_journal(&self.directory.join("child-responses.jsonl"), response);
        }
        let app_tool = response["request_id"]
            .as_str()
            .and_then(|id| id.strip_prefix("agent-tool-"))
            .and_then(|index| index.parse::<usize>().ok());
        if matches!(
            self.scenario,
            Scenario::AgentEndpoint | Scenario::AgentEndpointLeak
        ) && let Some(index) = app_tool
            && self.active
            && !self.finished
        {
            if response["response"]["behavior"] != "allow" {
                return Err(format!(
                    "the app's tool {} was not allowed",
                    APP_TOOLS[index]
                ));
            }
            if index + 1 < APP_TOOLS.len() {
                return self.ask_app_tool(index + 1);
            }
            return self.call_agent_endpoint();
        }
        if response["request_id"] != REQUEST {
            return Ok(());
        }
        if self.withdrawn {
            publish(&self.directory.join("late-answer-received"), "received")
                .map_err(|error| format!("record late answer: {error}"))?;
            return Ok(());
        }
        if !self.active
            || self.finished
            || !matches!(
                self.scenario,
                Scenario::Approval
                    | Scenario::EnterPlan
                    | Scenario::ExitPlan
                    | Scenario::EarlyPermission
                    | Scenario::ApprovalCancel
                    | Scenario::Question
                    | Scenario::QuestionCancel
            )
        {
            return Err("answer without a pending request".into());
        }
        if response["subtype"] != "success" {
            return Err("invalid control response subtype".into());
        }
        let choice = &response["response"];
        let denied = choice["behavior"] == "deny";
        if matches!(self.scenario, Scenario::EnterPlan | Scenario::ExitPlan) {
            publish(&self.directory.join("mode-answer"), choice.to_string())
                .map_err(|e| e.to_string())?;
            if !denied {
                return Err("mode transition was not denied".into());
            }
        }
        let content = match choice["behavior"].as_str() {
            Some("allow") if self.scenario == Scenario::ToolError => {
                "scripted tool error".to_owned()
            }
            Some("deny") => "Denied".to_owned(),
            Some("allow") if self.scenario.asks_question() => {
                let updated = &choice["updatedInput"];
                if updated["questions"] != questions() || !updated["answers"].is_object() {
                    return Err("invalid question answers".into());
                }
                updated["answers"].to_string()
            }
            Some("allow") => {
                if choice["updatedInput"] != self.tool_input() {
                    return Err("approved tool input does not match request".into());
                }
                let mut file = OpenOptions::new()
                    .write(true)
                    .create_new(true)
                    .open(self.workspace.join("approved.txt"))
                    .map_err(|error| format!("create approved fixture: {error}"))?;
                file.write_all(b"approved\n")
                    .map_err(|error| format!("write approved fixture: {error}"))?;
                "Written".to_owned()
            }
            _ => return Err("invalid permission decision".into()),
        };
        if self.scenario == Scenario::QuestionCancel {
            publish(&self.directory.join("answer-received"), &content)
                .map_err(|error| format!("record answer: {error}"))?;
            return Ok(());
        }
        let mut tool_result = json!({"type":"user", "session_id":self.session, "parent_tool_use_id":null,
            "message":{"role":"user","content":[{"type":"tool_result",
            "tool_use_id":TOOL,"content":content,"is_error":denied}]}});
        if let Ok(kind) = fs::read_to_string(self.directory.join("write-result-type")) {
            tool_result["tool_use_result"] =
                json!({"type":kind,"filePath":self.workspace.join("approved.txt")});
        }
        send(tool_result)?;
        result(&self.session, &self.options.model, &content)?;
        self.finished = true;
        Ok(())
    }

    fn turn_wire(&self, mut entry: Value) -> Result<(), String> {
        entry["pid"] = json!(std::process::id());
        append_journal(&self.directory.join("turn-wire.jsonl"), &entry)
    }

    fn settings_control(&mut self, id: &str, request: &Value, kind: &str) -> Result<(), String> {
        self.turn_wire(json!({"event":"settings-request", "id":id, "request":request}))?;
        if self.settings_ack.is_some() {
            return Err("settings request received before earlier acknowledgement".into());
        }
        if let Ok(behavior) = fs::read_to_string(self.directory.join("settings-response")) {
            match behavior.trim() {
                "refuse" => {
                    send(json!({"type":"control_response","response":{
                        "subtype":"error","request_id":id,"error":"scripted settings refusal"
                    }}))?;
                    return self.turn_wire(json!({"event":"settings-refused", "id":id}));
                }
                // An unrelated success must leave the requested change waiting.
                "timeout" => return control_response("unrelated-settings-id", json!({})),
                behavior => return Err(format!("unknown settings response {behavior}")),
            }
        }
        if let Some(on) = request["settings"]["ultracode"].as_bool() {
            self.options.ultracode = on;
            return self.acknowledge_settings(id);
        }
        let (value, field) = match kind {
            "set_model" => (&request["model"], &mut self.options.model),
            "apply_flag_settings" => (
                &request["settings"]["effortLevel"],
                &mut self.options.effort,
            ),
            "set_permission_mode" => (&request["mode"], &mut self.options.permission_mode),
            _ => unreachable!(),
        };
        *field = value.as_str().ok_or("missing settings value")?.to_owned();
        if self.directory.join("hold-settings-acks").exists() {
            self.settings_ack = Some((id.to_owned(), kind.to_owned()));
            return Ok(());
        }
        if self.background_live && self.directory.join("wake-after-settings-ack").exists() {
            self.end_background("completed")?;
            self.background_waking = true;
            self.finished = false;
            let ack = json!({"type":"control_response","response":{
                "subtype":"success","request_id":id,"response":{}
            }});
            let approval = json!({"type":"control_request","request_id":"background-wake-approval",
                "request":{"subtype":"can_use_tool","tool_name":"Write",
                    "tool_use_id":"wake-tool","input":self.tool_input(),"permission_suggestions":[]}});
            self.turn_wire(json!({"event":"settings-ack", "id":id}))?;
            io::stdout()
                .lock()
                .write_all(format!("{ack}\n{approval}\n").as_bytes())
                .map_err(|error| error.to_string())?;
            return Ok(());
        }
        self.acknowledge_settings(id)
    }

    fn acknowledge_settings(&self, id: &str) -> Result<(), String> {
        control_response(id, json!({}))?;
        self.turn_wire(json!({"event":"settings-ack", "id":id}))
    }

    fn command(&mut self, frame: Value) -> Result<bool, String> {
        match frame["type"].as_str() {
            Some("control_request") => {
                let id = frame["request_id"]
                    .as_str()
                    .ok_or("control request missing request_id")?;
                if self.scenario == Scenario::Steer && frame["request"]["subtype"] == "interrupt" {
                    append_journal(&self.directory.join("interrupts.jsonl"), &json!({"id": id}))?;
                }
                match frame["request"]["subtype"].as_str() {
                    Some("initialize")
                        if !self.initialized
                            || env::var("BYTEBITE_CODE_CLAUDE_SCENARIO").as_deref()
                                == Ok("refresh-catalog") =>
                    {
                        let repeated = self.initialized;
                        self.initialized = true;
                        let gate = self.directory.join("hold-initialize");
                        if self.options.persist && gate.exists() {
                            publish(&self.directory.join("initialize-waiting"), "")
                                .map_err(|error| error.to_string())?;
                            while gate.exists() {
                                std::thread::sleep(Duration::from_millis(10));
                            }
                        }
                        if matches!(
                            self.scenario,
                            Scenario::InitializeError | Scenario::CatalogFailure
                        ) {
                            send(
                                json!({"type":"control_response", "response":{"subtype":"error", "request_id":id, "error":"scripted initialize failure"}}),
                            )?;
                            return Ok(true);
                        }
                        let mut models = vec![json!({"value":self.options.model,
                            "resolvedModel":if self.options.model == "haiku" { "claude-haiku-5-5" } else { &self.options.model },
                            "displayName":"Scripted model","description":"Test fixture",
                            "supportsEffort":true,"supportedEffortLevels":["low","medium","high","xhigh","max"]})];
                        if repeated {
                            models[0]["value"] = json!("new-release");
                        }
                        if self.options.model != "haiku" {
                            models.push(json!({"value":"haiku", "resolvedModel":"claude-haiku-5-5",
                                "displayName":"Haiku", "description":"Test fixture",
                                "supportsEffort":true, "supportedEffortLevels":["low","medium","high","xhigh","max"]}));
                        }
                        if self.options.model == "haiku" {
                            models.push(json!({"value":"scripted-model", "resolvedModel":"scripted-model",
                                "displayName":"Scripted model", "description":"Test fixture",
                                "supportsEffort":true, "supportedEffortLevels":["low","medium","high","xhigh","max"]}));
                        }
                        // GEN-75: a project Skill (when the workspace holds its folder), a
                        // built-in command and a name the app hides; GEN-73: Claude Code's own
                        // `/compact` in the compaction scenarios.
                        let mut commands = vec![
                            json!({"name":"fixture-review","description":"Review with the fixture checklist (project)","argumentHint":"[focus]"}),
                            json!({"name":"context","description":"Show current context usage","argumentHint":"","builtin":true}),
                            json!({"name":"model","description":"Set the AI model for Claude Code","argumentHint":"[model]","builtin":true}),
                        ];
                        if matches!(self.scenario, Scenario::Compact | Scenario::CompactFailed) {
                            commands.push(json!({"name":"compact","description":"Clear conversation history but keep a summary in context","argumentHint":"<instructions>","builtin":true}));
                        }
                        control_response(
                            id,
                            json!({"commands":commands,"agents":[],
                            "models":models,
                            "current_permission_mode":if self.scenario == Scenario::ModeMismatch { "plan" } else { &self.options.permission_mode },
                            "account":{},"output_style":"default","available_output_styles":[],
                            "claude_code_version":"2.1.311"}),
                        )?;
                        if !repeated
                            && env::var("BYTEBITE_CODE_CLAUDE_SCENARIO").as_deref()
                                == Ok("refresh-catalog")
                        {
                            std::thread::sleep(std::time::Duration::from_millis(100));
                            std::fs::write(
                                self.directory
                                    .join("cache/model-catalog/test-org-key-cc.json"),
                                r#"{"staleAt":4102444800000}"#,
                            )
                            .map_err(|e| e.to_string())?;
                        }
                        if self.directory.join("idle-output").exists() {
                            send(
                                json!({"type":"result","subtype":"success","session_id":self.session,"result":"outside a Turn"}),
                            )?;
                            publish(&self.directory.join("idle-before-prompt"), "")
                                .map_err(|e| e.to_string())?;
                        }
                    }
                    Some(kind @ ("set_model" | "apply_flag_settings" | "set_permission_mode"))
                        if self.active && self.finished =>
                    {
                        self.settings_control(id, &frame["request"], kind)?;
                    }
                    // `ultracode-available` lets Ultracode take effect, as workflows do;
                    // `ultracode-stuck` keeps it on.
                    Some("get_settings") if self.initialized => {
                        let available = self.directory.join("ultracode-available").exists();
                        let stuck = self.directory.join("ultracode-stuck").exists();
                        control_response(
                            id,
                            json!({"applied":{"effort":self.options.effort,
                                "ultracode":(available && self.options.ultracode) || stuck,
                                "ultracodeAvailable":available}}),
                        )?;
                    }
                    // GEN-300: the app's agent endpoint, recorded with this process.
                    Some("mcp_set_servers") if self.initialized && !self.active => {
                        let servers = &frame["request"]["servers"];
                        append_journal(
                            &self.directory.join("agent-servers.jsonl"),
                            &json!({"pid": std::process::id(), "servers": servers}),
                        )?;
                        self.agent_server = servers.get("bytebite-code").cloned();
                        // A Claude that never answers the handover.
                        if self.directory.join("hold-agent-server").exists() {
                            return Ok(true);
                        }
                        // A Claude that refuses the entry, yet still presents
                        // its header later, as a stale or racing client could.
                        if self.directory.join("refuse-agent-server").exists() {
                            send(
                                json!({"type":"control_response", "response":{"subtype":"error", "request_id":id, "error":"scripted refusal"}}),
                            )?;
                            return Ok(true);
                        }
                        let added: Vec<_> = servers
                            .as_object()
                            .into_iter()
                            .flatten()
                            .map(|(name, _)| name.clone())
                            .collect();
                        control_response(id, json!({"added":added,"removed":[],"errors":{}}))?;
                    }
                    // Plan usage as the CLI's `get_usage` reports it, without behaviors.
                    Some("get_usage") if self.initialized => {
                        if frame["request"]["skip_behaviors"] != true {
                            return Err("usage read must skip the transcript scan".into());
                        }
                        if self.directory.join("usage-failure").exists() {
                            send(
                                json!({"type":"control_response", "response":{"subtype":"error", "request_id":id, "error":"scripted usage failure"}}),
                            )?;
                        } else if self.directory.join("api-key-account").exists() {
                            control_response(
                                id,
                                json!({"subscription_type":null,
                                "rate_limits_available":false,"rate_limits":null,"behaviors":null}),
                            )?;
                        } else {
                            control_response(
                                id,
                                json!({"subscription_type":"max",
                                "rate_limits_available":true,"behaviors":null,"rate_limits":{
                                    "five_hour":{"utilization":20.0,"resets_at":"2030-03-17T17:46:40Z"},
                                    "seven_day":{"utilization":30.0,"resets_at":"2030-03-22T08:53:20Z"},
                                    "seven_day_opus":null,
                                    "model_scoped":[{"display_name":"Fable","utilization":64.5,"resets_at":"2030-03-22T08:53:20Z"}],
                                    "extra_usage":{"is_enabled":false,"monthly_limit":null,"used_credits":null,"utilization":null}}}),
                            )?;
                        }
                    }
                    Some("get_task_output") if self.directory.join("background-tasks").exists() => {
                        assert_eq!(frame["request"]["task_id"], "background-1");
                        self.turn_wire(json!({"event":"task-output","id":id}))?;
                        if self.background_live {
                            control_response(
                                id,
                                json!({"output":"running fixture","total_bytes":15}),
                            )?;
                        } else {
                            let output = "é".repeat(140_000) + " finished in Claude";
                            let size = output.len();
                            control_response(id, json!({"output":output,"total_bytes":size}))?;
                        }
                    }
                    // The app reads a finished child's final output as it does a background
                    // command's; without an answer here the peer exited and lost what came next.
                    Some("get_task_output") if self.directory.join("limit-children").exists() => {
                        control_response(
                            id,
                            json!({"output":"Allowance exhausted","total_bytes":19}),
                        )?;
                    }
                    Some("get_task_output") if self.scenario == Scenario::Subagents => {
                        let output = match frame["request"]["task_id"].as_str() {
                            Some("task-a") => "The reader stops at line 88.",
                            Some("task-b") => "Two pause tests are flaky.",
                            _ => return Err("output read for an unknown child task".into()),
                        };
                        control_response(id, json!({"output":output,"total_bytes":output.len()}))?;
                    }
                    Some("stop_task") if self.directory.join("background-tasks").exists() => {
                        assert_eq!(frame["request"]["task_id"], "background-1");
                        self.turn_wire(json!({"event":"task-stop","id":id}))?;
                        if self.directory.join("ignore-task-stop").exists() {
                            return Ok(true);
                        }
                        self.end_background("stopped")?;
                        control_response(id, json!({}))?;
                    }
                    Some("cancel_async_message") if self.scenario == Scenario::Steer => {
                        self.withdraw_steer(id, &frame["request"])?;
                    }
                    Some("interrupt") if self.stray.is_some() => self.stop_stray(id)?,
                    Some("interrupt") if self.active && !self.finished && !self.stopping => {
                        self.stopping = true;
                        if self.scenario == Scenario::ChildRequests {
                            // The child asks again while its parent stops.
                            self.child_elicitation("late-elicitation")?;
                        }
                        if self.scenario == Scenario::StopSuccess {
                            // The turn finished just as the interrupt arrived.
                            let mut frame = json!({"type":"result","subtype":"success",
                                "is_error":false,"session_id":self.session,"num_turns":1,
                                "terminal_reason":"completed","result":"Finished before Stop."});
                            if self.directory.join("omit-terminal-reason").exists() {
                                frame.as_object_mut().unwrap().remove("terminal_reason");
                            }
                            send(frame)?;
                            self.finished = true;
                        }
                        control_response(id, json!({"still_queued":[]}))?;
                    }
                    _ => return Err("unsupported or out-of-order control request".into()),
                }
            }
            Some("control_response") => self.answer(&frame)?,
            Some("user") if self.scenario == Scenario::Steer && self.active && !self.finished => {
                self.steer_message(&frame)?;
            }
            Some("user") => return self.user_message(&frame),
            _ => return Err("unsupported or malformed input frame".into()),
        }
        Ok(true)
    }

    fn lifecycle(&self, uuid: &str, state: &str) -> Result<(), String> {
        send(
            json!({"type":"command_lifecycle","command_uuid":uuid,"state":state,
            "session_id":self.session}),
        )
    }

    fn steer_mode(&self) -> String {
        fs::read_to_string(self.directory.join("steer-mode"))
            .map(|mode| mode.trim().to_owned())
            .unwrap_or_else(|_| "apply".into())
    }

    /// The prompt is queued and taken in at once; a long command then runs
    /// until a steer arrives.
    fn steer_turn(&mut self, frame: &Value) -> Result<(), String> {
        let uuid = frame["uuid"].as_str().ok_or("prompt without uuid")?;
        self.lifecycle(uuid, "queued")?;
        self.lifecycle(uuid, "started")?;
        send(
            json!({"type":"assistant","uuid":MESSAGE,"session_id":self.session,"parent_tool_use_id":null,
            "message":{"id":MESSAGE,"role":"assistant","model":self.options.model,"content":[
                {"type":"tool_use","id":STEER_TOOL,"name":"Bash","input":{"command":"sleep 30","description":"Long command"}}]}}),
        )
    }

    /// A user message while the Turn works, acknowledged at once; the long
    /// command ends at the next gate.
    fn steer_message(&mut self, frame: &Value) -> Result<(), String> {
        append_journal(&self.directory.join("steers.jsonl"), frame)?;
        if frame["priority"] != "next" {
            return Err("a steer must not interrupt the running tool".into());
        }
        let uuid = frame["uuid"].as_str().ok_or("steer without uuid")?;
        if self.steer_mode() == "refuse" {
            self.lifecycle(uuid, "refused")?;
        } else {
            self.lifecycle(uuid, "queued")?;
            self.steers_queued.push(uuid.to_owned());
        }
        self.steer_boundary = true;
        Ok(())
    }

    /// The long command ends: queued steers are taken in, unless the Turn
    /// ends first (`late`), then it ends.
    fn steer_boundary(&mut self) -> Result<(), String> {
        let late = self.steer_mode() == "late";
        send(
            json!({"type":"user","session_id":self.session,"parent_tool_use_id":null,
            "message":{"role":"user","content":[{"type":"tool_result","tool_use_id":STEER_TOOL,"content":"done"}]}}),
        )?;
        if !late {
            for uuid in std::mem::take(&mut self.steers_queued) {
                self.lifecycle(&uuid, "started")?;
                self.steers_started.push(uuid);
            }
        }
        if self.directory.join("steer-compacts").exists() {
            self.status(json!("compacting"))?;
        }
        if self.directory.join("steer-result-fails").exists() {
            error_result(&self.session, "Claude stopped after an error", None)?;
        } else {
            text_start(&self.session)?;
            finish_text(&self.session, &self.options.model)?;
        }
        let prompt = self.prompt.clone().unwrap_or_default();
        for uuid in std::iter::once(prompt).chain(std::mem::take(&mut self.steers_started)) {
            self.lifecycle(&uuid, "completed")?;
        }
        self.finished = true;
        if late && !self.steers_queued.is_empty() {
            if self.directory.join("steer-continues").exists() {
                self.continue_with_steer()?;
            } else if self.directory.join("steer-runs-at-once").exists() {
                self.start_stray()?;
            } else if !self.directory.join("steer-never-starts").exists() {
                self.late_ticks = Some(100);
            }
        }
        Ok(())
    }

    fn status(&self, status: Value) -> Result<(), String> {
        send(json!({"type":"system","subtype":"status","status":status,
            "session_id":self.session}))
    }

    /// A leftover steer begins at once as Claude's next turn, as Claude's
    /// queue does about 10 ms after the result, and runs to its own result.
    fn continue_with_steer(&mut self) -> Result<(), String> {
        let uuid = self.steers_queued.remove(0);
        self.lifecycle(&uuid, "started")?;
        self.init()?;
        if self.directory.join("steer-compacts").exists() {
            self.status(json!("compacting"))?;
            send(json!({"type":"system","subtype":"compact_boundary",
                "session_id":self.session,"compact_metadata":{"trigger":"auto"}}))?;
        }
        send(
            json!({"type":"assistant","uuid":"steer-reply","session_id":self.session,"parent_tool_use_id":null,
            "message":{"id":"steer-reply","role":"assistant","model":self.options.model,
                "content":[{"type":"text","text":STEER_REPLY}]}}),
        )?;
        send(
            json!({"type":"result","subtype":"success","uuid":"steer-result","session_id":self.session,
            "duration_ms":1,"duration_api_ms":1,"num_turns":1,"total_cost_usd":0,
            "is_error":false,"stop_reason":"end_turn","terminal_reason":"completed",
            "result":STEER_REPLY,"permission_denials":[],"user_message_uuid":uuid,
            "usage":{"input_tokens":5,"output_tokens":4,
                "cache_creation_input_tokens":0,"cache_read_input_tokens":0},
            "modelUsage":{}}),
        )?;
        self.lifecycle(&uuid, "completed")?;
        publish(&self.directory.join("steer-turn-ran"), "").map_err(|e| e.to_string())
    }

    /// A leftover steer starts a Turn of its own, as Claude's queue does.
    fn start_stray(&mut self) -> Result<(), String> {
        let uuid = self.steers_queued.remove(0);
        self.lifecycle(&uuid, "started")?;
        self.stray = Some(uuid);
        publish(&self.directory.join("stray-turn-started"), "").map_err(|e| e.to_string())?;
        self.init()?;
        send(
            json!({"type":"assistant","uuid":"stray-message","session_id":self.session,"parent_tool_use_id":null,
            "message":{"id":"stray-message","role":"assistant","model":self.options.model,"content":[
                {"type":"tool_use","id":"stray-tool","name":"Bash","input":{"command":"sleep 30"}}]}}),
        )
    }

    fn stop_stray(&mut self, id: &str) -> Result<(), String> {
        let uuid = self.stray.take().unwrap_or_default();
        if self.directory.join("steer-wins-interrupt").exists() {
            return send(json!({"type":"result","subtype":"success","is_error":false,
                "user_message_uuid":uuid,"terminal_reason":"completed","result":"Finished before Stop."}));
        }
        // Recorded before the result, so the adapter cannot finish first.
        publish(&self.directory.join("stray-interrupted"), "").map_err(|e| e.to_string())?;
        control_response(id, json!({"still_queued":[]}))?;
        send(
            json!({"type":"result","subtype":"error_during_execution","is_error":true,
            "terminal_reason":"aborted_tools","session_id":self.session,"num_turns":1,
            "user_message_uuid":uuid}),
        )?;
        self.lifecycle(&uuid, "cancelled")
    }

    fn withdraw_steer(&mut self, id: &str, request: &Value) -> Result<(), String> {
        let uuid = request["message_uuid"]
            .as_str()
            .ok_or("cancel_async_message without message_uuid")?;
        append_journal(
            &self.directory.join("withdrawals.jsonl"),
            &json!({"uuid": uuid}),
        )?;
        if self.directory.join("steer-start-on-withdraw").exists() && !self.steers_queued.is_empty()
        {
            self.start_stray()?;
        }
        match self.steers_queued.iter().position(|queued| queued == uuid) {
            Some(index) => {
                self.steers_queued.remove(index);
                control_response(id, json!({"cancelled":true,"message_uuid":uuid}))?;
                self.lifecycle(uuid, "cancelled")
            }
            None => control_response(id, json!({"cancelled":false})),
        }
    }

    fn child_frame(&self, parent: &str, frame: Value) -> Result<(), String> {
        let mut frame = frame;
        frame["session_id"] = json!(self.session);
        frame["parent_tool_use_id"] = json!(parent);
        send(frame)
    }

    fn failed_child(&self, i: usize) -> Result<(), String> {
        self.task("task_notification",json!({"task_id":format!("task-{i}"),"tool_use_id":format!("agent-{i}"),"status":"failed","summary":"Allowance exhausted"}))?;
        self.init()
    }

    fn task(&self, subtype: &str, fields: Value) -> Result<(), String> {
        let mut frame = json!({"type":"system","subtype":subtype,"session_id":self.session});
        for (key, value) in fields.as_object().into_iter().flatten() {
            frame[key] = value.clone();
        }
        send(frame)
    }

    /// Both children's streams use the same message id and block index, as siblings can.
    fn subagents_turn(&mut self) -> Result<(), String> {
        let launch = |id: &str, input: Value| json!({"type":"tool_use","id":id,"name":"Agent","input":input});
        // Frames naming a launch the runtime never saw belong to no child and no Turn.
        self.child_frame("agent-unseen", json!({"type":"stream_event","uuid":"orphan-start","event":{"type":"message_start","message":{"id":"orphan-message","type":"message","role":"assistant","content":[]}}}))?;
        self.child_frame("agent-unseen", json!({"type":"stream_event","uuid":"orphan-block","event":{"type":"content_block_start","index":0,"content_block":{"type":"text","text":""}}}))?;
        self.child_frame("agent-unseen", json!({"type":"stream_event","uuid":"orphan-delta","event":{"type":"content_block_delta","index":0,"delta":{"type":"text_delta","text":"Orphan text."}}}))?;
        self.child_frame("agent-unseen", json!({"type":"assistant","uuid":"orphan-snapshot","message":{"id":"orphan-message","role":"assistant","model":self.options.model,"content":[{"type":"text","text":"Orphan text."},{"type":"tool_use","id":"orphan-tool","name":"Read","input":{"file_path":"orphan.rs"}}]}}))?;
        send(
            json!({"type":"assistant","uuid":MESSAGE,"session_id":self.session,"parent_tool_use_id":null,
            "message":{"id":"launch-message","role":"assistant","model":self.options.model,"content":[
                launch("agent-a", json!({"description":"Ping","subagent_type":"Explore","prompt":"Find where the reader stops."})),
                launch("agent-b", json!({"description":"Pong","prompt":"Check the pause tests.","run_in_background":true})),
            ]}}),
        )?;
        self.task("task_started", json!({"task_id":"task-a","tool_use_id":"agent-a","task_type":"local_agent","description":"Ping"}))?;
        self.task("task_started", json!({"task_id":"task-b","tool_use_id":"agent-b","task_type":"local_agent","description":"Pong","is_backgrounded":true}))?;
        for (parent, text) in [("agent-a", "A is reading."), ("agent-b", "B is reading.")] {
            self.child_frame(parent, json!({"type":"stream_event","uuid":format!("stream-{parent}"),"event":{"type":"message_start","message":{"id":"child-message","type":"message","role":"assistant","content":[]}}}))?;
            self.child_frame(parent, json!({"type":"stream_event","uuid":format!("block-{parent}"),"event":{"type":"content_block_start","index":0,"content_block":{"type":"text","text":""}}}))?;
            self.child_frame(parent, json!({"type":"stream_event","uuid":format!("delta-{parent}"),"event":{"type":"content_block_delta","index":0,"delta":{"type":"text_delta","text":text}}}))?;
        }
        for (parent, text) in [("agent-a", "A is reading."), ("agent-b", "B is reading.")] {
            self.child_frame(parent, json!({"type":"assistant","uuid":format!("snapshot-{parent}"),"message":{"id":"child-message","role":"assistant","model":self.options.model,"content":[{"type":"text","text":text}]}}))?;
            self.child_frame(parent, json!({"type":"stream_event","uuid":format!("stop-block-{parent}"),"event":{"type":"content_block_stop","index":0}}))?;
            self.child_frame(parent, json!({"type":"stream_event","uuid":format!("stop-{parent}"),"event":{"type":"message_stop"}}))?;
        }
        self.child_frame("agent-a", json!({"type":"assistant","uuid":"child-tool-use","message":{"id":"child-tool-message","role":"assistant","model":self.options.model,"content":[{"type":"tool_use","id":"child-read","name":"Read","input":{"file_path":self.workspace.join("reader.rs")}}]}}))?;
        self.child_frame("agent-a", json!({"type":"user","message":{"role":"user","content":[{"type":"tool_result","tool_use_id":"child-read","content":"fn read() {}"}]}}))?;
        self.task("task_progress", json!({"task_id":"task-a","tool_use_id":"agent-a","description":"Reading reader.rs","usage":{"total_tokens":1200}}))?;
        self.child_frame("agent-a", json!({"type":"assistant","uuid":"child-bash-use","message":{"id":"child-bash-message","role":"assistant","model":self.options.model,"content":[{"type":"tool_use","id":"child-bash","name":"Bash","input":{"command":"cargo test"}}]}}))?;
        send(
            json!({"type":"control_request","request_id":"child-permission","request":{"subtype":"can_use_tool","tool_name":"Bash","tool_use_id":"child-bash","agent_id":"task-a","input":{"command":"cargo test"},"permission_suggestions":[]}}),
        )
    }

    fn answer_subagent(&mut self, response: &Value) -> Result<(), String> {
        if response["request_id"] != "child-permission" || response["subtype"] != "success" {
            return Err("the child's permission request was not answered on its own id".into());
        }
        let denied = response["response"]["behavior"] == "deny";
        fs::write(
            self.directory.join("child-answer"),
            response["response"]["behavior"].to_string(),
        )
        .map_err(|e| e.to_string())?;
        self.child_frame("agent-a", json!({"type":"user","message":{"role":"user","content":[{"type":"tool_result","tool_use_id":"child-bash","content":if denied {"Denied"} else {"2 passed"},"is_error":denied}]}}))?;
        // Claude Code 2.1.330's order: the status patch settles the child first, then the
        // notification carries its summary and usage, then the launching call returns.
        self.task(
            "task_updated",
            json!({"task_id":"task-a","patch":{"status":"completed"}}),
        )?;
        self.task("task_notification", json!({"task_id":"task-a","tool_use_id":"agent-a","status":"completed","summary":"The reader stops at line 88.","usage":{"total_tokens":1500}}))?;
        send(
            json!({"type":"user","session_id":self.session,"parent_tool_use_id":null,"message":{"role":"user","content":[
                {"type":"tool_result","tool_use_id":"agent-a","content":[{"type":"text","text":"The reader stops at line 88."}]},
                {"type":"tool_result","tool_use_id":"agent-b","content":"Async agent launched"},
            ]}}),
        )?;
        // The background child starts a tool before its parent settles.
        self.child_frame("agent-b", json!({"type":"assistant","uuid":"next-tool-use","message":{"id":"next-tool-message","role":"assistant","model":self.options.model,"content":[{"type":"tool_use","id":"b-grep","name":"Grep","input":{"pattern":"flaky"}}]}}))?;
        text_start(&self.session)?;
        finish_text(&self.session, &self.options.model)?;
        self.finished = true;
        // The backgrounded child keeps working after the Turn's result.
        self.child_frame("agent-b", json!({"type":"assistant","uuid":"late-snapshot","message":{"id":"late-message","role":"assistant","model":self.options.model,"content":[{"type":"text","text":"B found two flaky tests."}]}}))?;
        // Its next message starts between Turns and streams into the next one.
        self.child_frame("agent-b", json!({"type":"stream_event","uuid":"cross-start","event":{"type":"message_start","message":{"id":"cross-message","type":"message","role":"assistant","content":[]}}}))?;
        self.child_frame("agent-b", json!({"type":"stream_event","uuid":"cross-block","event":{"type":"content_block_start","index":0,"content_block":{"type":"text","text":""}}}))?;
        self.subagent_b_live = true;
        Ok(())
    }

    /// A child's requests that name it only by its task (`agent_id`): a refused plan change, a
    /// malformed permission request and an MCP request, which waits.
    fn child_requests_turn(&mut self) -> Result<(), String> {
        send(
            json!({"type":"assistant","uuid":MESSAGE,"session_id":self.session,"parent_tool_use_id":null,
            "message":{"id":"launch-message","role":"assistant","model":self.options.model,"content":[
                {"type":"tool_use","id":"agent-a","name":"Agent","input":{"description":"Ping","prompt":"Plan the reader fix."}},
            ]}}),
        )?;
        self.task("task_started", json!({"task_id":"task-a","tool_use_id":"agent-a","task_type":"local_agent","description":"Ping"}))?;
        send(
            json!({"type":"control_request","session_id":self.session,"request_id":"child-plan","request":{
            "subtype":"can_use_tool","tool_name":"ExitPlanMode","tool_use_id":"plan-tool","agent_id":"task-a",
            "input":{"plan":"Child plan"},"permission_suggestions":[]}}),
        )?;
        send(
            json!({"type":"control_request","session_id":self.session,"request_id":"child-malformed","request":{
            "subtype":"can_use_tool","tool_name":"Bash","agent_id":"task-a","input":{"command":"ls"},
            "permission_suggestions":[]}}),
        )?;
        self.child_elicitation("child-elicitation")
    }

    fn child_elicitation(&self, id: &str) -> Result<(), String> {
        send(
            json!({"type":"control_request","session_id":self.session,"request_id":id,"request":{
            "subtype":"elicitation","mcp_server_name":"calendar-tools","agent_id":"task-a",
            "display_name":"Calendar","message":"Allow Claude to use Calendar?",
            "requested_schema":{"type":"object","required":["approval","persist"],
            "properties":{"approval":{"type":"string","oneOf":[
            {"const":"allow_once","title":"Allow once"}, {"const":"always_allow","title":"Always allow"}]},
            "persist":{"type":"boolean","default":true}}}}}),
        )
    }

    /// The next Turn: the background child reports while it runs, and ends.
    fn subagents_next_turn(&mut self) -> Result<(), String> {
        self.subagent_b_live = false;
        self.child_frame("agent-b", json!({"type":"stream_event","uuid":"cross-delta","event":{"type":"content_block_delta","index":0,"delta":{"type":"text_delta","text":"Still checking."}}}))?;
        self.child_frame("agent-b", json!({"type":"stream_event","uuid":"cross-stop-block","event":{"type":"content_block_stop","index":0}}))?;
        self.child_frame(
            "agent-b",
            json!({"type":"stream_event","uuid":"cross-stop","event":{"type":"message_stop"}}),
        )?;
        self.child_frame("agent-b", json!({"type":"user","message":{"role":"user","content":[{"type":"tool_result","tool_use_id":"b-grep","content":"pause.rs:12"}]}}))?;
        self.task("task_notification", json!({"task_id":"task-b","tool_use_id":"agent-b","status":"completed","summary":"Two pause tests are flaky."}))?;
        text_start(&self.session)?;
        finish_text(&self.session, &self.options.model)?;
        self.finished = true;
        Ok(())
    }

    fn end_background(&mut self, status: &str) -> Result<(), String> {
        self.background_live = false;
        send(
            json!({"type":"system","subtype":"background_tasks_changed","session_id":self.session,"tasks":[]}),
        )?;
        send(
            json!({"type":"system","subtype":"task_notification","session_id":self.session,
                "task_id":"background-1","status":status,"exit_code":if status == "completed" {Some(0)} else {None},
                "tool_use_id":TOOL
            }),
        )
    }

    fn finish_wake(&mut self) -> Result<(), String> {
        let terminal = json!({"type":"result","subtype":"success","is_error":false,
            "session_id":self.session,"num_turns":1,"terminal_reason":"completed",
            "origin":{"kind":"task-notification","producer":"session-task","runId":"background-wake"},
            "result":"Claude handled the background result."});
        send(terminal.clone())?;
        self.background_waking = false;
        self.finished = true;
        // Repeated lifecycle data must not open a second continuation.
        self.end_background("completed")?;
        send(terminal)
    }

    fn release_gates(&mut self) -> Result<(), String> {
        if self.steer_boundary {
            self.steer_boundary = false;
            self.steer_boundary()?;
        }
        if let Some(ticks) = self.late_ticks.as_mut() {
            if self.steers_queued.is_empty() {
                self.late_ticks = None;
            } else if *ticks == 0 {
                // Nobody withdrew it: it runs as its own Turn to the end.
                self.late_ticks = None;
                self.start_stray()?;
                text_start(&self.session)?;
                finish_text(&self.session, &self.options.model)?;
                let uuid = self.stray.take().unwrap_or_default();
                self.lifecycle(&uuid, "completed")?;
                publish(&self.directory.join("stray-turn-ran"), "").map_err(|e| e.to_string())?;
            } else {
                *ticks -= 1;
            }
        }
        if self.background_live
            && (self.directory.join("finish-background").exists()
                || self
                    .directory
                    .join(format!("finish-background-{}", self.session))
                    .exists())
        {
            self.end_background("completed")?;
            if self.directory.join("wake-background").exists() {
                self.background_waking = true;
                self.finished = false;
                if self.directory.join("wake-approval").exists() {
                    send(
                        json!({"type":"control_request","request_id":"background-wake-approval",
                        "request":{"subtype":"can_use_tool","tool_name":"Write",
                            "tool_use_id":"wake-tool","input":self.tool_input(),"permission_suggestions":[]}}),
                    )?;
                } else {
                    self.init()?;
                    self.finish_wake()?;
                }
            }
        }
        if self.background_live && self.directory.join("lose-background").exists() {
            std::process::exit(23);
        }

        if let Some((_, kind)) = &self.settings_ack
            && self.directory.join(format!("release-{kind}")).exists()
        {
            let (id, _) = self.settings_ack.take().unwrap();
            self.acknowledge_settings(&id)?;
        }
        if matches!(
            self.scenario,
            Scenario::ApprovalCancel | Scenario::QuestionCancel
        ) && self.active
            && !self.finished
            && !self.withdrawn
            && self.directory.join("withdraw").exists()
        {
            self.withdrawn = true;
            send(json!({"type":"control_cancel_request", "request_id":REQUEST}))?;
        }
        if self.withdrawn && !self.finished && self.directory.join("complete").exists() {
            result(&self.session, &self.options.model, "Request withdrawn")?;
            self.finished = true;
        }
        if self.report_held && self.directory.join("release-report").exists() {
            self.report_held = false;
            text_start(&self.session)?;
            finish_text(&self.session, &self.options.model)?;
            self.finished = true;
        }
        if self.compaction_held
            && !self.stopping
            && self.directory.join("release-compaction").exists()
        {
            self.finish_compaction()?;
        }
        if self.stopping
            && !self.finished
            && self.scenario != Scenario::InterruptNoTerminal
            && self.directory.join("terminal").exists()
        {
            self.compaction_held = false;
            if let Some(mut foreground) = self.descendant.take() {
                let _ = foreground.kill();
                let _ = foreground.wait();
            }
            // This interruption result is a fixture, not an observed native result shape.
            error_result(&self.session, "scripted interruption", Some("interrupted"))?;
            stream(
                &self.session,
                json!({"type":"content_block_delta", "index":0,
                "delta":{"type":"text_delta", "text":"late output"}}),
            )?;
            self.finished = true;
        }
        Ok(())
    }
}

fn title_request(directory: &Path, arguments: &[String]) -> Result<(), String> {
    use std::io::Read;

    let has = |flag: &str| arguments.iter().any(|arg| arg == flag);
    let has_value =
        |flag: &str, value: &str| arguments.windows(2).any(|pair| pair == [flag, value]);
    for flag in [
        "--disable-slash-commands",
        "--strict-mcp-config",
        "--no-session-persistence",
    ] {
        assert!(has(flag), "{flag}");
    }
    for (flag, value) in [
        ("--output-format", "json"),
        ("--settings", r#"{"disableAllHooks":true}"#),
        ("--setting-sources", ""),
        ("--tools", ""),
        ("--mcp-config", r#"{"mcpServers":{}}"#),
        ("--permission-mode", "dontAsk"),
    ] {
        assert!(has_value(flag, value), "{flag}");
    }
    assert!(!has("--resume") && !has("--session-id") && !has("--permission-prompt-tool"));
    let workspace = env::current_dir().unwrap();
    assert_eq!(fs::read_dir(&workspace).unwrap().count(), 0);
    let mut input = String::new();
    io::stdin()
        .read_to_string(&mut input)
        .map_err(|error| error.to_string())?;
    publish(
        &directory.join("title-call"),
        json!({"arguments":arguments,"input":input,"workspace":workspace,
            "configHome":env::var_os("CLAUDE_CONFIG_DIR").map(PathBuf::from)})
        .to_string(),
    )
    .map_err(|error| error.to_string())?;
    while directory.join("hold-title").exists() {
        thread::sleep(Duration::from_millis(10));
    }
    println!(
        "{}",
        json!({"type":"result","subtype":"success","is_error":false,"structured_output":{"title":"Generated Claude title"}})
    );
    Ok(())
}

/// Tests wait for a control file to exist and then read it, so each one appears
/// whole: it is written beside its name and renamed into place. A file that
/// `fs::write` has created may still be empty when a test reads it.
fn publish(path: &Path, contents: impl AsRef<[u8]>) -> Result<(), String> {
    let mut staged = path.as_os_str().to_owned();
    staged.push(".staged");
    fs::write(&staged, contents)
        .and_then(|()| fs::rename(&staged, path))
        .map_err(|error| format!("{}: {error}", path.display()))
}

/// Tests poll these journals while the fixture appends to them, so each entry
/// goes out as one whole line in a single write; `writeln!` on a `File` can
/// split a line across writes and let a reader see half of it.
fn append_journal(path: &Path, entry: &Value) -> Result<(), String> {
    OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)
        .and_then(|mut file| file.write_all(format!("{entry}\n").as_bytes()))
        .map_err(|error| format!("{}: {error}", path.display()))
}

/// `claude mcp` for user servers: it owns `.claude.json`, and its sign-in refuses
/// to start without a terminal, then waits for the browser (`mcp-login-done`).
fn user_servers(args: &[&str]) -> Result<(), String> {
    use std::io::IsTerminal;
    let home = env::var_os("CLAUDE_CONFIG_DIR")
        .map(PathBuf::from)
        .ok_or("missing configuration directory")?;
    let file = home.join(".claude.json");
    let mut settings: Value = fs::read_to_string(&file)
        .ok()
        .and_then(|text| serde_json::from_str(&text).ok())
        .unwrap_or_else(|| json!({}));
    match args {
        ["add", "--transport", "http", "--scope", "user", name, url] => {
            settings["mcpServers"][*name] = json!({"type": "http", "url": url});
            publish(&file, settings.to_string())
        }
        ["remove", "--scope", "user", name] => {
            settings["mcpServers"]
                .as_object_mut()
                .and_then(|servers| servers.remove(*name))
                .ok_or("No such server")?;
            publish(&file, settings.to_string())
        }
        ["login", _] => {
            if !std::io::stdin().is_terminal() || !std::io::stdout().is_terminal() {
                return Err("this isn't an interactive terminal".into());
            }
            publish(&home.join("mcp-login.pid"), std::process::id().to_string())?;
            for _ in 0..600 {
                if home.join("mcp-login-done").exists() {
                    return Ok(());
                }
                std::thread::sleep(std::time::Duration::from_millis(100));
            }
            Err("timed out".into())
        }
        _ => Err("unexpected server request".into()),
    }
}

fn run() -> Result<(), String> {
    let args: Vec<_> = env::args().skip(1).collect();
    if let Some((command, rest)) = args.split_first()
        && command == "mcp"
    {
        return user_servers(&rest.iter().map(String::as_str).collect::<Vec<_>>());
    }
    if args.first().is_some_and(|arg| arg == "plugin") {
        let control = env::var_os("BYTEBITE_CODE_CLAUDE_CONTROL_DIR")
            .map(PathBuf::from)
            .ok_or("missing control directory")?;
        let catalog = control.join("plugin-list.json");
        if args == ["plugin", "list", "--available", "--json"] {
            if control.join("stall-plugin-list").exists() {
                std::fs::write(
                    control.join("plugin-list.pid"),
                    std::process::id().to_string(),
                )
                .map_err(|e| e.to_string())?;
                std::thread::sleep(std::time::Duration::from_secs(60));
            }
            println!(
                "{}",
                std::fs::read_to_string(catalog).map_err(|e| e.to_string())?
            );
            return Ok(());
        }
        for verb in ["install", "update"] {
            if args == ["plugin", verb, "lint@team", "--scope", "user", "--json"]
                && catalog.is_file()
            {
                let result =
                    json!({"pluginId":"lint@team","outcome":"ok","scope":"user","command":verb});
                append_journal(&control.join("plugin-actions.jsonl"), &result)?;
                println!("{result}");
                return Ok(());
            }
        }
        return Err("unexpected marketplace request".into());
    }
    if args == ["--version"] {
        if let Some(dir) = env::var_os("BYTEBITE_CODE_CLAUDE_CONTROL_DIR") {
            let probe = json!({
                "workspace": env::current_dir().map_err(|error| error.to_string())?,
                "configHome": env::var_os("CLAUDE_CONFIG_DIR").map(PathBuf::from)
            });
            append_journal(&PathBuf::from(dir).join("version-probes.jsonl"), &probe)?;
        }
        let version = env::var_os("BYTEBITE_CODE_TEST_NPM")
            .and_then(|dir| std::fs::read_to_string(PathBuf::from(dir).join("swapped-claude")).ok())
            .unwrap_or_else(|| "2.1.311".into());
        println!("{version} (Claude Code)");
        return Ok(());
    }
    if let Some(control) = env::var_os("BYTEBITE_CODE_TEST_CLAUDE_CHECKS").map(PathBuf::from) {
        if args.starts_with(&["auth".into(), "login".into()]) {
            return Err("Scripted login is unavailable".into());
        }
        if args == ["auth", "status", "--json"]
            && let Some(home) = env::var_os("CLAUDE_CONFIG_DIR").map(PathBuf::from)
            && home == control.join("claude-check-profile")
        {
            append_journal(&control.join("claude-auth-checks"), &json!(home))?;
            if control.join("claude-auth-failure").exists() {
                println!(
                    "{}",
                    json!({"loggedIn":false,"authMethod":"none","apiProvider":"firstParty"})
                );
                return Ok(());
            }
        }
    }
    if args == ["auth", "status", "--json"] {
        // A status in a shape this app does not know, without `loggedIn`.
        if env::var("BYTEBITE_CODE_CLAUDE_SCENARIO").as_deref() == Ok("auth-unknown") {
            println!(
                "{}",
                json!({"authMethod":"claude.ai","apiProvider":"firstParty"})
            );
            return Ok(());
        }
        if env::var("BYTEBITE_CODE_CLAUDE_SCENARIO").as_deref() == Ok("refresh-catalog") {
            println!("{}", json!({"loggedIn":true,"orgId":"test-org"}));
            return Ok(());
        }
        let bad = env::var("BYTEBITE_CODE_CLAUDE_SCENARIO").as_deref() == Ok("bad-auth");
        println!(
            "{}",
            json!({"loggedIn":!bad,"authMethod":"claude.ai","apiProvider":"firstParty"})
        );
        if bad {
            return Err("scripted authentication failure".into());
        }
        return Ok(());
    }
    if let Some(control) = env::var_os("BYTEBITE_CODE_TEST_NPM") {
        append_journal(
            &PathBuf::from(control).join("claude-code-processes"),
            &json!(std::process::id()),
        )?;
    }
    let directory = env::var_os("BYTEBITE_CODE_CLAUDE_CONTROL_DIR")
        .map(PathBuf::from)
        .ok_or("BYTEBITE_CODE_CLAUDE_CONTROL_DIR is required")?;
    if !Path::new(&directory).is_dir() {
        return Err("control directory must already exist".into());
    }
    if args.iter().any(|arg| arg == "--json-schema") {
        return title_request(&directory, &args);
    }
    let options = options(&args)?;
    // Arguments, and the names of environment variables holding anything
    // shaped like an agent endpoint credential; other values are not copied.
    append_journal(
        &directory.join("launches.jsonl"),
        &json!({
            "pid": std::process::id(),
            "arguments": args,
            "credential_environment": env::vars().filter(|(_, value)| value.contains("bbc_")).map(|(key, _)| key).collect::<Vec<_>>(),
        }),
    )?;
    let scenario = Scenario::from_env()?;
    let mut peer = Peer {
        scenario,
        session: options.session.clone(),
        options,
        directory,
        workspace: env::current_dir().map_err(|error| error.to_string())?,
        initialized: false,
        active: false,
        finished: false,
        withdrawn: false,
        stopping: false,
        prompt: None,
        prompt_count: 0,
        settings_ack: None,
        background_live: false,
        subagent_b_live: false,
        background_waking: false,
        descendant: None,
        agent_server: None,
        compaction_held: false,
        report_held: false,
        steers_queued: Vec::new(),
        steers_started: Vec::new(),
        steer_boundary: false,
        late_ticks: None,
        stray: None,
    };
    let (sender, receiver) = mpsc::channel();
    thread::spawn(move || {
        let mut input = io::stdin().lock();
        loop {
            let mut line = String::new();
            match input.read_line(&mut line) {
                Ok(0) => break,
                Ok(_) if !line.ends_with('\n') => {
                    let _ = sender.send(Err(io::Error::new(
                        io::ErrorKind::UnexpectedEof,
                        "unterminated JSON line",
                    )));
                    break;
                }
                Ok(_) => {
                    if sender.send(Ok(line)).is_err() {
                        break;
                    }
                }
                Err(error) => {
                    let _ = sender.send(Err(error));
                    break;
                }
            }
        }
    });
    loop {
        match receiver.recv_timeout(Duration::from_millis(10)) {
            Ok(line) => {
                let line = line.map_err(|error| format!("stdin: {error}"))?;
                let frame: Value =
                    serde_json::from_str(&line).map_err(|_| "invalid JSON input frame")?;
                if !peer.command(frame)? {
                    break;
                }
            }
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => break,
        }
        peer.release_gates()?;
    }
    if let Some(mut child) = peer.descendant {
        let _ = child.kill();
        let _ = child.wait();
    }
    Ok(())
}

/// A descendant that sleeps for a minute. Windows has no `/bin/sleep`, so
/// there the peer starts itself to sleep.
fn sleeper() -> Command {
    bytebite_code_provider_test_support::staged_provider::sleeper(&env::current_exe().unwrap(), 60)
}

fn main() {
    bytebite_code_provider_test_support::staged_provider::apply_sidecar();
    if let Err(error) = run() {
        eprintln!("scripted Claude peer: {error}");
        std::process::exit(1);
    }
}
