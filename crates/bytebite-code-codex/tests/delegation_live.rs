//! Live evidence for delegated tasks on the installed providers (GEN-69,
//! D-79): what the flow costs the parent against Codex's own subagent, that
//! a pushed result enters a working Turn without ending or restarting it,
//! and that a child on another provider than its parent reports the same
//! way. Nothing here runs unless asked:
//! `cargo test -p bytebite-code-codex --test delegation_live -- --ignored --nocapture <name>`.
//! The owner's models only: Codex GPT-6 Luna at medium (D-63), Claude Code
//! Haiku at medium, OpenCode's free DeepSeek at low, Antigravity Gemini 4
//! Hydrogen at medium (D-73). No app window, and each
//! provider runs as a process of its own that this suite starts.
use async_trait::async_trait;
use bytebite_code_agent_endpoint::{AgentCallHandler, AgentEndpoint};
use bytebite_code_codex::CodexProvider;
use bytebite_code_contracts::agent_calls::{AgentCall, AgentCallFailure, AgentReply};
use bytebite_code_contracts::{Command, ItemKind, Session, TurnStatus, WorkModes};
use bytebite_code_engine::{AcceptedCredential, Engine, ProviderRegistry};
use std::{net::SocketAddr, sync::Arc, sync::Mutex};
use tempfile::TempDir;
use tokio::time::{Duration, sleep, timeout};

/// The engine's tools, with each call's name and how long it was held.
struct TimedCalls(Engine, Mutex<Vec<(String, u128)>>);

#[async_trait]
impl AgentCallHandler for TimedCalls {
    type Caller = AcceptedCredential;

    async fn accept(&self, token: &str, client: SocketAddr) -> Option<AcceptedCredential> {
        self.0.accept_agent_credential(token, client).await
    }

    async fn handle(
        &self,
        caller: &AcceptedCredential,
        call: Option<AgentCall>,
    ) -> Result<Option<AgentReply>, AgentCallFailure> {
        // The call and its arguments, without a long brief's tail.
        let name = call
            .as_ref()
            .map(|call| format!("{call:?}").chars().take(260).collect::<String>());
        let started = std::time::Instant::now();
        let reply = self.0.agent_call(caller, call).await;
        if let Some(name) = name {
            self.1
                .lock()
                .unwrap()
                .push((name, started.elapsed().as_millis()));
        }
        reply
    }

    async fn introduction(&self, caller: &AcceptedCredential) -> Option<String> {
        self.0.agent_introduction(caller).await
    }

    async fn pending(
        &self,
        caller: &AcceptedCredential,
    ) -> Option<bytebite_code_contracts::agent_calls::AgentPending> {
        self.0.agent_pending(caller).await
    }
}

/// A provider instance as the app registers it, with the owner's model.
#[derive(Clone, Copy)]
enum Agent {
    Codex,
    Claude,
    OpenCode,
    Antigravity,
}

impl Agent {
    fn instance(self) -> &'static str {
        match self {
            Self::Codex => "default",
            Self::Claude => "claude",
            Self::OpenCode => "opencode",
            Self::Antigravity => "antigravity",
        }
    }

    fn model(self) -> &'static str {
        match self {
            Self::Codex => "gpt-6-luna",
            Self::Claude => "haiku",
            Self::OpenCode => "opencode/deepseek-v4.1-flash-free",
            Self::Antigravity => "gemini-4-hydrogen",
        }
    }

    fn effort(self) -> &'static str {
        match self {
            Self::OpenCode => "low",
            _ => "medium",
        }
    }

    /// The arguments that send a `delegate` to this provider.
    fn target(self) -> String {
        format!(
            "provider_instance \"{}\", model \"{}\", effort \"{}\"",
            self.instance(),
            self.model(),
            self.effort()
        )
    }
}

struct Live {
    engine: Engine,
    endpoint: Arc<AgentEndpoint>,
    calls: Arc<TimedCalls>,
    _root: TempDir,
}

/// An engine with the four providers, its draft on `parent` in Full
/// access with the owner's model.
async fn live(parent: Agent) -> Live {
    let root = TempDir::new().unwrap();
    let workspace = root.path().join("workspace");
    std::fs::create_dir_all(&workspace).unwrap();
    let mut providers = ProviderRegistry::new(
        "default",
        Arc::new(CodexProvider::installed(
            bytebite_code_codex::ExecutableSearch::environment(),
        )),
    )
    .unwrap();
    providers
        .register(
            "claude",
            Arc::new(bytebite_code_claude::ClaudeProvider::installed(
                bytebite_code_claude::ExecutableSearch::environment(),
            )),
        )
        .unwrap();
    providers
        .register(
            "opencode",
            Arc::new(bytebite_code_opencode::OpenCodeProvider::installed(
                bytebite_code_opencode::ExecutableSearch::environment(),
            )),
        )
        .unwrap();
    providers
        .register(
            "antigravity",
            Arc::new(bytebite_code_antigravity::AntigravityProvider::installed(
                bytebite_code_antigravity::ExecutableSearch::environment(),
            )),
        )
        .unwrap();
    let engine =
        Engine::open_with_registry(workspace.clone(), providers, root.path().join("store"));
    // What a first OpenCode Session would have taught the engine about the
    // free model's efforts, so that none runs at another effort than `low`.
    let seeded = engine.dispatch(Command::SaveSetting {
        command_id: "learned-free-model".into(),
        setting: bytebite_code_contracts::Setting {
            key: "bytebite-code.reportedModelOptions".into(),
            value: serde_json::json!({"opencode": {"efforts": {Agent::OpenCode.model(): {
                "efforts": ["low", "high", "max", "default"],
                "default_effort": "default"}}}}),
        },
    });
    assert!(seeded.accepted, "{seeded:?}");
    let endpoint = Arc::new(AgentEndpoint::bind().unwrap());
    engine.set_agent_endpoint(endpoint.url().to_string());
    let calls = Arc::new(TimedCalls(engine.clone(), Mutex::default()));
    let (serving, handler) = (endpoint.clone(), calls.clone());
    tokio::spawn(async move { serving.serve(handler).await });
    engine.start_provider_checks();
    let draft_ready = || async {
        timeout(Duration::from_secs(90), async {
            while !engine
                .snapshot()
                .draft
                .is_some_and(|setup| !setup.checking && setup.selection.is_some())
            {
                sleep(Duration::from_millis(50)).await;
            }
        })
        .await
        .unwrap_or_else(|_| {
            panic!(
                "draft not ready: {:?} {:?}",
                engine.snapshot().draft,
                engine.subscribe().snapshot.provider_checks
            )
        });
    };
    draft_ready().await;
    if !matches!(parent, Agent::Codex) {
        let selected = engine.dispatch(Command::SelectProvider {
            command_id: "live-provider".into(),
            provider_instance: parent.instance().into(),
        });
        assert!(selected.accepted, "{selected:?}");
        draft_ready().await;
    }
    let configured = engine.dispatch(Command::Configure {
        project_id: None,
        command_id: "live-model".into(),
        workspace: workspace.to_string_lossy().into(),
        model: Some(parent.model().into()),
        effort: Some(parent.effort().into()),
        modes: vec![],
        provider_instance: None,
    });
    assert!(configured.accepted, "{configured:?}");
    draft_ready().await;
    let setup = engine.subscribe().snapshot.draft.unwrap();
    assert_eq!(setup.provider_instance, parent.instance());
    let selection = setup.selection.clone().unwrap();
    assert_eq!(
        selection.effort.as_deref(),
        Some(parent.effort()),
        "{selection:?}"
    );
    let changed = engine.dispatch(Command::ConfigureWorkModes {
        command_id: "live-mode".into(),
        session_id: None,
        expected_provider_instance: setup.provider_instance,
        expected_draft_revision: Some(setup.work_mode_revision),
        modes: WorkModes {
            runtime_mode: "full-access".into(),
            interaction_mode: bytebite_code_contracts::InteractionMode::Default,
        },
    });
    assert!(changed.accepted, "{changed:?}");
    Live {
        engine,
        endpoint,
        calls,
        _root: root,
    }
}

impl Live {
    fn saved(&self, session: &str) -> Session {
        self.engine.detail(session).unwrap().session
    }

    /// Start a Session with `prompt` and wait until it has been quiet (no
    /// working Turn and nothing queued) for a few seconds, so a delivery
    /// Turn that should not exist would have started.
    async fn run(&self, prompt: &str) -> String {
        let receipt = self.engine.dispatch(Command::StartSession {
            command_id: "live-start".into(),
            text: prompt.into(),
            expected_draft_revision: None,
        });
        assert!(receipt.accepted, "{receipt:?}");
        let session = receipt.session_id.unwrap();
        timeout(Duration::from_secs(420), async {
            let mut quiet = 0;
            while quiet < 25 {
                sleep(Duration::from_millis(200)).await;
                let working =
                    self.saved(&session).turns.iter().any(|turn| {
                        matches!(turn.status, TurnStatus::Working | TurnStatus::Stopping)
                    });
                quiet = if working { 0 } else { quiet + 1 };
            }
        })
        .await
        .expect("live Session settled");
        session
    }

    /// Print what the flow cost the parent, and return its Session.
    fn report(&self, label: &str, session: &str) -> Session {
        let saved = self.saved(session);
        println!("LIVE {label}: {} Turn(s)", saved.turns.len());
        for turn in &saved.turns {
            let seconds = turn
                .settled_at_ms
                .map(|settled| (settled - turn.started_at_ms) / 1000.0);
            println!(
                "LIVE {label}:   turn {:?} origin {:?} seconds {seconds:?} usage {:?}",
                turn.status,
                turn.origin,
                turn.progress
                    .as_ref()
                    .and_then(|progress| progress.usage.as_ref()),
            );
        }
        for item in &saved.items {
            let text: String = item.text.chars().take(140).collect();
            match item.kind {
                ItemKind::McpToolCall | ItemKind::Tool | ItemKind::CommandExecution => println!(
                    "LIVE {label}:   {:?} {:?}",
                    item.kind,
                    item.work.as_ref().map(|work| &work.title)
                ),
                ItemKind::AssistantMessage | ItemKind::Notice | ItemKind::Subagent => {
                    println!("LIVE {label}:   {:?} {text:?}", item.kind)
                }
                _ => {}
            }
        }
        for child in self
            .engine
            .snapshot()
            .sessions
            .iter()
            .filter(|other| other.id != session)
        {
            let child = self.saved(&child.id);
            let turn = child.turns.last();
            println!(
                "LIVE {label}:   child {:?} {:?} seconds {:?} said {:?}",
                turn.map(|turn| &turn.model_selection.provider),
                turn.and_then(|turn| turn.resolved_model.as_ref()),
                turn.and_then(|turn| turn
                    .settled_at_ms
                    .map(|settled| (settled - turn.started_at_ms) / 1000.0)),
                reply(&child).chars().take(200).collect::<String>(),
            );
        }
        println!(
            "LIVE {label}:   tool calls held (ms) {:?}",
            self.calls.1.lock().unwrap()
        );
        println!(
            "LIVE {label}:   latest steer {:?}",
            saved_summary_steer(&self.engine, session)
        );
        saved
    }

    async fn close(self) {
        self.endpoint.close();
        self.engine.shutdown().await;
    }
}

fn saved_summary_steer(engine: &Engine, session: &str) -> Option<String> {
    engine
        .read_session_control(session)
        .ok()
        .and_then(|control| control.summary.latest_steer)
        .map(|steer| format!("{:?}", steer.status))
}

fn assert_delegated_result(saved: &Session, child: Agent, token: &str) {
    assert!(
        saved
            .items
            .iter()
            .filter_map(|item| item.subagent.as_ref())
            .any(|entry| {
                entry.child_session_id.is_some()
                    && entry.provider_instance.as_deref() == Some(child.instance())
                    && entry
                        .result
                        .as_deref()
                        .is_some_and(|result| result.contains(token))
            }),
        "expected a result from the delegated {} child",
        child.instance()
    );
}

fn reply(saved: &Session) -> String {
    saved
        .items
        .iter()
        .rev()
        .find(|item| item.kind == ItemKind::AssistantMessage)
        .map(|item| item.text.clone())
        .unwrap_or_default()
}

#[tokio::test]
#[ignore = "live: runs real Codex Turns"]
async fn live_a_waiting_delegate_returns_the_result_in_its_own_call() {
    let live = live(Agent::Codex).await;
    let session = live
        .run("Call the bytebite-code delegate tool once with wait set to true and the brief \"Reply with exactly: PINEAPPLE-42\". Then reply with the result it returned and nothing else.")
        .await;
    let saved = live.report("foreground", &session);
    assert_eq!(calls_of(&live, "Delegate"), 1);
    assert_delegated_result(&saved, Agent::Codex, "PINEAPPLE-42");
    assert_eq!(
        saved.turns.len(),
        1,
        "no delivery Turn follows a read result"
    );
    assert!(reply(&saved).contains("PINEAPPLE-42"), "{}", reply(&saved));
    live.close().await;
}

#[tokio::test]
#[ignore = "live: runs real Codex Turns"]
async fn live_a_result_is_pushed_into_the_working_turn_without_restarting_it() {
    let live = live(Agent::Codex).await;
    let session = live
        .run("Do these in order. (1) Call the bytebite-code delegate tool once, without wait, with the brief \"Reply with exactly: MANGO-77\". (2) Run the shell command `sleep 60` once. (3) Reply with the code word the delegated task returned and nothing else. Never call task_wait or task_status.")
        .await;
    let saved = live.report("pushed", &session);
    assert_eq!(saved.turns.len(), 1, "the push needs no delivery Turn");
    assert!(reply(&saved).contains("MANGO-77"), "{}", reply(&saved));
    assert!(
        saved
            .items
            .iter()
            .any(|item| item.kind == ItemKind::Notice && item.delegated_task_ids.is_some()),
        "the pushed result's notice is in the working Turn"
    );
    live.close().await;
}

#[tokio::test]
#[ignore = "live: runs real Codex Turns"]
async fn live_two_tasks_come_back_together_from_one_wait() {
    let live = live(Agent::Codex).await;
    let session = live
        .run("Call the bytebite-code delegate tool twice, without wait: once with the brief \"Reply with exactly: KIWI-1\" and once with the brief \"Reply with exactly: KIWI-2\". Then call task_wait once with all set to true. Then reply with both results on one line and nothing else.")
        .await;
    let saved = live.report("parallel", &session);
    assert_eq!(calls_of(&live, "Delegate"), 2);
    assert_eq!(calls_of(&live, "TaskWait"), 1);
    for token in ["KIWI-1", "KIWI-2"] {
        assert_delegated_result(&saved, Agent::Codex, token);
    }
    assert_eq!(saved.turns.len(), 1);
    let reply = reply(&saved);
    assert!(
        reply.contains("KIWI-1") && reply.contains("KIWI-2"),
        "{reply}"
    );
    live.close().await;
}

/// The baseline: the same small task through Codex's own subagent.
#[tokio::test]
#[ignore = "live: runs real Codex Turns"]
async fn live_codex_own_subagent_baseline() {
    let live = live(Agent::Codex).await;
    let session = live
        .run("Spawn one subagent of your own (not a bytebite-code tool) with the task \"Reply with exactly: PINEAPPLE-42\", wait for it, then reply with its result and nothing else.")
        .await;
    let saved = live.report("native", &session);
    assert_eq!(calls_of(&live, "Delegate"), 0);
    assert!(
        saved
            .items
            .iter()
            .filter_map(|item| item.subagent.as_ref())
            .any(|entry| entry.origin.is_none()),
        "expected a provider-native child"
    );
    assert!(reply(&saved).contains("PINEAPPLE-42"), "{}", reply(&saved));
    live.close().await;
}

/// A waiting `delegate` from `parent` to a child on `child`.
async fn waiting_delegate(label: &str, parent: Agent, child: Agent) {
    let live = live(parent).await;
    let session = live
        .run(&format!(
            "Call the bytebite-code delegate tool once with wait set to true, {} and the brief \"Reply with exactly: PINEAPPLE-42\". Then reply with the result it returned and nothing else.",
            child.target()
        ))
        .await;
    let saved = live.report(label, &session);
    assert_eq!(calls_of(&live, "Delegate"), 1);
    assert_delegated_result(&saved, child, "PINEAPPLE-42");
    assert_eq!(
        saved.turns.len(),
        1,
        "no delivery Turn follows a read result"
    );
    assert!(reply(&saved).contains("PINEAPPLE-42"), "{}", reply(&saved));
    live.close().await;
}

/// A result pushed into `parent`'s working Turn while it runs `command`.
async fn pushed_result(label: &str, parent: Agent, child: Agent, command: &str) {
    let live = live(parent).await;
    let session = live
        .run(&format!(
            "Do these in order. (1) Call the bytebite-code delegate tool once, without wait, with {} and the brief \"Reply with exactly: MANGO-77\". (2) Run this shell command once: `{command}`. (3) Reply with the code word the delegated task returned and nothing else. Never call task_wait or task_status.",
            child.target()
        ))
        .await;
    let saved = live.report(label, &session);
    assert!(reply(&saved).contains("MANGO-77"), "{}", reply(&saved));
    assert_eq!(saved.turns.len(), 1, "the push needs no delivery Turn");
    assert!(
        saved
            .items
            .iter()
            .any(|item| item.kind == ItemKind::Notice && item.delegated_task_ids.is_some()),
        "the pushed result's notice is in the working Turn"
    );
    live.close().await;
}

#[tokio::test]
#[ignore = "live: runs real Claude Code and Codex Turns"]
async fn live_claude_waits_for_a_codex_child() {
    waiting_delegate("claude>codex wait", Agent::Claude, Agent::Codex).await;
}

#[tokio::test]
#[ignore = "live: runs real Claude Code and Codex Turns"]
async fn live_claude_takes_a_codex_childs_result_between_its_tool_calls() {
    pushed_result(
        "claude>codex push",
        Agent::Claude,
        Agent::Codex,
        "python3 -c \"import time; time.sleep(40); print('slept')\"",
    )
    .await;
}

/// The result arrives while Claude writes its final answer: the steer waits
/// past the Turn's result, and the same Turn goes on into it (probe K5).
#[tokio::test]
#[ignore = "live: runs real Claude Code and Codex Turns"]
async fn live_claude_reads_a_result_that_arrived_during_its_final_answer() {
    let live = live(Agent::Claude).await;
    let session = live
        .run(&format!(
            "Call the bytebite-code delegate tool once, without wait, with {} and the brief \"Reply with exactly: PAPAYA-9\". Right after it returns, write a 500-word essay about lighthouses as your answer, with no further tool calls. If a delegated task's result reaches you afterwards, reply with its code word.",
            Agent::Codex.target()
        ))
        .await;
    let saved = live.report("claude>codex late", &session);
    assert_delegated_result(&saved, Agent::Codex, "PAPAYA-9");
    assert!(reply(&saved).contains("PAPAYA-9"), "{}", reply(&saved));
    live.close().await;
}

#[tokio::test]
#[ignore = "live: runs real OpenCode and Codex Turns"]
async fn live_opencode_waits_for_a_codex_child() {
    waiting_delegate("opencode>codex wait", Agent::OpenCode, Agent::Codex).await;
}

#[tokio::test]
#[ignore = "live: runs real OpenCode and Codex Turns"]
async fn live_opencode_takes_a_codex_childs_result_in_its_working_turn() {
    pushed_result(
        "opencode>codex push",
        Agent::OpenCode,
        Agent::Codex,
        "sleep 40",
    )
    .await;
}

#[tokio::test]
#[ignore = "live: runs real Codex and Claude Code Turns"]
async fn live_codex_waits_for_a_claude_child() {
    waiting_delegate("codex>claude wait", Agent::Codex, Agent::Claude).await;
}

#[tokio::test]
#[ignore = "live: runs real Codex and OpenCode Turns"]
async fn live_codex_waits_for_an_opencode_child() {
    waiting_delegate("codex>opencode wait", Agent::Codex, Agent::OpenCode).await;
}

#[tokio::test]
#[ignore = "live: runs real Antigravity and Codex Turns"]
async fn live_antigravity_waits_for_a_codex_child() {
    waiting_delegate("antigravity>codex wait", Agent::Antigravity, Agent::Codex).await;
}

/// The result enters as a second prompt while the first runs its command
/// (probes A1 and A2): one Turn, and the command is not cut.
#[tokio::test]
#[ignore = "live: runs real Antigravity and Codex Turns"]
async fn live_antigravity_takes_a_codex_childs_result_in_its_working_turn() {
    pushed_result(
        "antigravity>codex push",
        Agent::Antigravity,
        Agent::Codex,
        "sleep 40",
    )
    .await;
}

/// A child in Manual asks for approval while its parent works: the notice
/// is pushed into the parent's working Turn with the Request itself, and
/// the parent's agent allows it with `task_answer`, without a notice Turn.
async fn pushed_request(label: &str, parent: Agent, child: Agent) {
    let live = live(parent).await;
    let session = live
        .run(&format!(
            "Do these in order. (1) Call the bytebite-code delegate tool once, without wait, with {}, permission_level \"manual\" and the brief \"Create a new file named kiwi.txt that contains the text KIWI-5, then reply with exactly: KIWI-5\". (2) Run this shell command once: `sleep 30`. (3) Call task_wait for the task's result and reply with the code word it returned and nothing else. If the app tells you something about the task meanwhile, act on it.",
            child.target()
        ))
        .await;
    let saved = live.report(label, &session);
    assert!(reply(&saved).contains("KIWI-5"), "{}", reply(&saved));
    assert_eq!(saved.turns.len(), 1, "the notice needs no Turn of its own");
    assert!(
        saved
            .items
            .iter()
            .any(|item| item.kind == ItemKind::Notice && item.child_request.is_some()),
        "the pushed notice is in the working Turn"
    );
    assert!(
        live.calls
            .1
            .lock()
            .unwrap()
            .iter()
            .any(|(call, _)| call.starts_with("TaskAnswer")),
        "the parent's agent answered"
    );
    live.close().await;
}

#[tokio::test]
#[ignore = "live: runs real Codex and Claude Code Turns"]
async fn live_codex_is_pushed_its_claude_childs_approval_and_allows_it() {
    pushed_request("codex>claude asks", Agent::Codex, Agent::Claude).await;
}

/// The child is on Claude Code in each case: its Manual mode asks before it
/// writes a file, where Codex's narrower mode writes inside the workspace
/// unasked.
#[tokio::test]
#[ignore = "live: runs real Claude Code Turns"]
async fn live_claude_is_pushed_its_claude_childs_approval_and_allows_it() {
    pushed_request("claude>claude asks", Agent::Claude, Agent::Claude).await;
}

#[tokio::test]
#[ignore = "live: runs real Antigravity and Claude Code Turns"]
async fn live_antigravity_is_pushed_its_claude_childs_approval_and_allows_it() {
    pushed_request("antigravity>claude asks", Agent::Antigravity, Agent::Claude).await;
}

/// The tool calls the app took whose printed form starts with `name`.
fn calls_of(live: &Live, name: &str) -> usize {
    live.calls
        .1
        .lock()
        .unwrap()
        .iter()
        .filter(|(call, _)| call.starts_with(name))
        .count()
}

/// A parent gives its settled child a second task with `send_message`: the
/// child still knows what the first brief told it, and the second result
/// comes back in the same Turn.
async fn reused_child(label: &str, parent: Agent, child: Agent) {
    let live = live(parent).await;
    let session = live
        .run(&format!(
            "Do these in order. (1) Call the bytebite-code delegate tool once with wait set to true, {} and the brief \"Remember the code word QUINCE-9 for later. Reply with exactly: READY\". (2) Call the bytebite-code send_message tool once with the session_id that delegate returned and the message \"Reply with exactly the code word I asked you to remember and nothing else.\" (3) Call task_wait with the task_id that send_message returned, and reply with the result it returned and nothing else.",
            child.target()
        ))
        .await;
    let saved = live.report(label, &session);
    assert!(reply(&saved).contains("QUINCE-9"), "{}", reply(&saved));
    assert_eq!(saved.turns.len(), 1, "both results were read in the Turn");
    let entries: Vec<_> = saved
        .items
        .iter()
        .filter_map(|item| item.subagent.as_ref())
        .collect();
    assert_eq!(entries.len(), 2, "one child entry per task");
    assert_eq!(entries[0].child_session_id, entries[1].child_session_id);
    assert_ne!(entries[0].task_id, entries[1].task_id);
    let child = live.saved(entries[0].child_session_id.as_deref().unwrap());
    for turn in &child.turns {
        println!(
            "LIVE {label}:   child turn usage {:?}",
            turn.progress
                .as_ref()
                .and_then(|progress| progress.usage.as_ref())
        );
    }
    live.close().await;
}

#[tokio::test]
#[ignore = "live: runs real Codex and Claude Code Turns"]
async fn live_codex_gives_its_claude_child_a_second_task() {
    reused_child("codex>claude again", Agent::Codex, Agent::Claude).await;
}

#[tokio::test]
#[ignore = "live: runs real Claude Code and Codex Turns"]
async fn live_claude_gives_its_codex_child_a_second_task() {
    reused_child("claude>codex again", Agent::Claude, Agent::Codex).await;
}

/// A running child reports on the way with `send_message` to `parent`: the
/// parent's agent reads the report in its working Turn, and the result
/// when the child ends.
async fn progress_report(label: &str, parent: Agent, child: Agent, command: &str) {
    let live = live(parent).await;
    let session = live
        .run(&format!(
            "Do these in order. (1) Call the bytebite-code delegate tool once, without wait, with {} and the brief \"Do these in order. First call the bytebite-code send_message tool with session_id parent and the message HALFWAY-3. Then run the shell command `sleep 12`. Then reply with exactly: DONE-8\". (2) Run this shell command once, in the foreground: `{command}`. (3) Reply with two code words and nothing else: the one the delegated task sent you while it worked, then the one it returned. Never call task_wait or task_status.",
            child.target()
        ))
        .await;
    let saved = live.report(label, &session);
    let answer = reply(&saved);
    assert!(
        answer.contains("HALFWAY-3") && answer.contains("DONE-8"),
        "{answer}"
    );
    assert_eq!(
        saved.turns.len(),
        1,
        "the report and the result were pushed"
    );
    assert_eq!(calls_of(&live, "SendMessage"), 1);
    live.close().await;
}

#[tokio::test]
#[ignore = "live: runs real Codex and Claude Code Turns"]
async fn live_codex_reads_its_claude_childs_report_on_the_way() {
    progress_report(
        "codex<claude reports",
        Agent::Codex,
        Agent::Claude,
        "sleep 40",
    )
    .await;
}

#[tokio::test]
#[ignore = "live: runs real Claude Code and Codex Turns"]
async fn live_claude_reads_its_codex_childs_report_on_the_way() {
    // Claude Code refuses a bare `sleep` this long in the foreground.
    progress_report(
        "claude<codex reports",
        Agent::Claude,
        Agent::Codex,
        "python3 -c \"import time; time.sleep(40); print('slept')\"",
    )
    .await;
}

/// A child asks a question while its parent works: the question is pushed
/// into the parent's working Turn and the parent's agent answers it.
async fn pushed_question(label: &str, parent: Agent, child: Agent) {
    let live = live(parent).await;
    let session = live
        .run(&format!(
            "Do these in order. (1) Call the bytebite-code delegate tool once, without wait, with {} and the brief \"Ask one question with your question tool before anything else: Which fruit? with the two options APPLE-1 and PEAR-2. Then reply with exactly the option that was chosen and nothing else.\" (2) Run this shell command once: `sleep 30`. (3) Call task_wait for the task's result and reply with the code word it returned and nothing else. If the app tells you the task asks a question meanwhile, answer it yourself with PEAR-2.",
            child.target()
        ))
        .await;
    let saved = live.report(label, &session);
    assert!(reply(&saved).contains("PEAR-2"), "{}", reply(&saved));
    assert_eq!(saved.turns.len(), 1, "the notice needs no Turn of its own");
    assert!(
        calls_of(&live, "TaskAnswer") >= 1,
        "the parent's agent answered"
    );
    live.close().await;
}

#[tokio::test]
#[ignore = "live: runs real Codex and Claude Code Turns"]
async fn live_codex_is_pushed_its_claude_childs_question_and_answers_it() {
    pushed_question("codex>claude question", Agent::Codex, Agent::Claude).await;
}

#[tokio::test]
#[ignore = "live: runs real OpenCode and Claude Code Turns"]
async fn live_opencode_is_pushed_its_claude_childs_approval_and_allows_it() {
    pushed_request("opencode>claude asks", Agent::OpenCode, Agent::Claude).await;
}
