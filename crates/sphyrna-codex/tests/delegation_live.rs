#![cfg(target_os = "macos")]
//! Live evidence for delegated tasks on the installed Codex (GEN-69, D-79):
//! what the flow costs the parent against Codex's own subagent, and that a
//! pushed result enters a working Turn without ending or restarting it.
//! Nothing here runs unless asked:
//! `cargo test -p sphyrna-codex --test delegation_live -- --ignored --nocapture <name>`.
//! GPT-6 Luna at medium (D-63), parent and child on Codex, no app window.
use async_trait::async_trait;
use sphyrna_agent_endpoint::{AgentCallHandler, AgentEndpoint};
use sphyrna_codex::CodexProvider;
use sphyrna_contracts::agent_calls::{AgentCall, AgentCallFailure, AgentReply};
use sphyrna_contracts::{Command, ItemKind, Session, TurnStatus, WorkModes};
use sphyrna_engine::{AcceptedCredential, Engine};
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
        let name = call.as_ref().map(|call| {
            let text = format!("{call:?}");
            text.split(['(', ' ', '{']).next().unwrap_or("").to_string()
        });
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
}

struct Live {
    engine: Engine,
    endpoint: Arc<AgentEndpoint>,
    calls: Arc<TimedCalls>,
    _root: TempDir,
}

async fn live() -> Live {
    let root = TempDir::new().unwrap();
    let workspace = root.path().join("workspace");
    std::fs::create_dir_all(&workspace).unwrap();
    let provider = CodexProvider::installed(sphyrna_codex::ExecutableSearch::environment());
    let engine = Engine::open(
        workspace.clone(),
        Arc::new(provider),
        root.path().join("store"),
    );
    let endpoint = Arc::new(AgentEndpoint::bind().unwrap());
    engine.set_agent_endpoint(endpoint.url().to_string());
    let calls = Arc::new(TimedCalls(engine.clone(), Mutex::default()));
    let (serving, handler) = (endpoint.clone(), calls.clone());
    tokio::spawn(async move { serving.serve(handler).await });
    engine.start_provider_checks();
    let configured = engine.dispatch(Command::Configure {
        project_id: None,
        command_id: "live-model".into(),
        workspace: workspace.to_string_lossy().into(),
        model: Some("gpt-6-luna".into()),
        effort: Some("medium".into()),
    });
    assert!(configured.accepted, "{configured:?}");
    timeout(Duration::from_secs(60), async {
        while !engine
            .snapshot()
            .draft
            .is_some_and(|setup| !setup.checking && setup.selection.is_some())
        {
            sleep(Duration::from_millis(50)).await;
        }
    })
    .await
    .expect("Codex draft ready");
    let setup = engine.subscribe().snapshot.draft.unwrap();
    let changed = engine.dispatch(Command::ConfigureWorkModes {
        command_id: "live-mode".into(),
        session_id: None,
        expected_provider_instance: setup.provider_instance,
        expected_draft_revision: Some(setup.work_mode_revision),
        modes: WorkModes {
            runtime_mode: "full-access".into(),
            interaction_mode: sphyrna_contracts::InteractionMode::Default,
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
    let live = live().await;
    let session = live
        .run("Call the bytebite-code delegate tool once with wait set to true and the brief \"Reply with exactly: PINEAPPLE-42\". Then reply with the result it returned and nothing else.")
        .await;
    let saved = live.report("foreground", &session);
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
    let live = live().await;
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
    let live = live().await;
    let session = live
        .run("Call the bytebite-code delegate tool twice, without wait: once with the brief \"Reply with exactly: KIWI-1\" and once with the brief \"Reply with exactly: KIWI-2\". Then call task_wait once with all set to true. Then reply with both results on one line and nothing else.")
        .await;
    let saved = live.report("parallel", &session);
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
    let live = live().await;
    let session = live
        .run("Spawn one subagent of your own (not a bytebite-code tool) with the task \"Reply with exactly: PINEAPPLE-42\", wait for it, then reply with its result and nothing else.")
        .await;
    let saved = live.report("native", &session);
    assert!(reply(&saved).contains("PINEAPPLE-42"), "{}", reply(&saved));
    live.close().await;
}
