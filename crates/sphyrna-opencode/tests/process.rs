#![cfg(target_os = "macos")]
//! The OpenCode adapter against the scripted peer, through real owned
//! processes: its checks, and Turns over the production ACP client.
use serde_json::{Value, json};
use sphyrna_contracts::{
    InteractionMode, ItemKind, ModelSelection, ProviderCompatibility, QuestionAnswer,
    ToolActionKind, TurnUsageCoverage, TurnUsageSource, WorkModes, WorkStatus,
};
use sphyrna_opencode::{ExecutableSearch, OpenCodeProvider};
use sphyrna_provider::{
    Provider, ProviderControl, ResponsePermit, RuntimeGeneration, RuntimeLaunch, TurnRequest,
    execution::run_single_turn,
    protocol::{Outcome, ProviderEvent, SubagentEvent},
};
use std::{os::unix::fs::PermissionsExt, path::PathBuf, sync::Arc, time::Duration};
use tokio::{sync::mpsc, time::timeout};

const SESSION: &str = "ses_scripted1";
const FREE_MODEL: &str = "opencode/deepseek-v4.1-flash-free";

type Controls = mpsc::UnboundedSender<ProviderControl>;
type Events = mpsc::UnboundedReceiver<ProviderEvent>;
type Task = tokio::task::JoinHandle<Result<(), String>>;

struct Fixture {
    root: tempfile::TempDir,
    provider: Arc<OpenCodeProvider>,
}

impl Fixture {
    fn new(scenario: &str) -> Self {
        let root = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(root.path().join("workspace")).unwrap();
        let peer = std::env::var("SPHYRNA_TEST_OPENCODE").unwrap_or_else(|_| {
            let executable = std::env::current_exe().unwrap();
            let parent = executable.parent().unwrap();
            [
                parent.join("sphyrna-scripted-opencode"),
                parent.join("../sphyrna-scripted-opencode"),
            ]
            .into_iter()
            .find(|path| path.is_file())
            .expect("build the scripted OpenCode peer first")
            .canonicalize()
            .unwrap()
            .to_string_lossy()
            .into_owned()
        });
        let quote = |text: &str| format!("'{}'", text.replace('\'', "'\\''"));
        let executable = root.path().join("opencode");
        let script = format!(
            "#!/bin/sh\n\
             export SPHYRNA_OPENCODE_SCENARIO={}\n\
             export SPHYRNA_OPENCODE_CONTROL_DIR={}\n\
             printf '%s\\n' \"$*\" >> {}\n\
             exec {} \"$@\"\n",
            quote(scenario),
            quote(root.path().to_str().unwrap()),
            quote(root.path().join("launches").to_str().unwrap()),
            quote(&peer)
        );
        std::fs::write(&executable, script).unwrap();
        std::fs::set_permissions(&executable, std::fs::Permissions::from_mode(0o755)).unwrap();
        Self {
            provider: Arc::new(OpenCodeProvider::new(executable)),
            root,
        }
    }

    fn workspace(&self) -> PathBuf {
        self.root.path().join("workspace")
    }

    /// The arguments of every launch, in order.
    fn launches(&self) -> Vec<String> {
        self.lines("launches")
    }

    fn lines(&self, name: &str) -> Vec<String> {
        std::fs::read_to_string(self.root.path().join(name))
            .unwrap_or_default()
            .lines()
            .map(str::to_owned)
            .collect()
    }

    /// The `OPENCODE_CONFIG_CONTENT` each `acp` process received.
    fn launch_values(&self) -> Vec<Value> {
        self.lines("launches.jsonl")
            .iter()
            .map(|line| {
                let launch: Value = serde_json::from_str(line).unwrap();
                match launch["config_content"].as_str() {
                    Some(value) => serde_json::from_str(value).unwrap(),
                    None => Value::Null,
                }
            })
            .collect()
    }

    /// The settings the agent held at each prompt.
    fn prompted(&self) -> Vec<Value> {
        self.lines("prompts.jsonl")
            .iter()
            .map(|line| serde_json::from_str(line).unwrap())
            .collect()
    }

    /// The frames the peer received from the app, in order.
    fn received(&self) -> Vec<Value> {
        self.lines("received")
            .iter()
            .map(|line| serde_json::from_str(line).unwrap())
            .collect()
    }

    fn methods(&self) -> Vec<String> {
        self.received()
            .iter()
            .filter_map(|frame| frame["method"].as_str().map(str::to_owned))
            .collect()
    }

    /// The responses the app wrote to the agent's requests.
    fn responses(&self) -> Vec<Value> {
        self.received()
            .into_iter()
            .filter(|frame| frame.get("method").is_none())
            .collect()
    }

    fn settings(&self) -> Vec<String> {
        self.received()
            .iter()
            .filter(|frame| frame["method"] == "session/set_config_option")
            .map(|frame| {
                format!(
                    "{}={}",
                    frame["params"]["configId"].as_str().unwrap(),
                    frame["params"]["value"].as_str().unwrap()
                )
            })
            .collect()
    }

    fn violation(&self) -> Option<String> {
        std::fs::read_to_string(self.root.path().join("violation")).ok()
    }

    fn start(&self) -> (Controls, Events, Task) {
        self.start_turn(None, None, None)
    }

    fn start_in(
        &self,
        runtime_mode: &str,
        interaction_mode: InteractionMode,
    ) -> (Controls, Events, Task) {
        self.start_turn(Some(modes(runtime_mode, interaction_mode)), None, None)
    }

    fn start_turn(
        &self,
        work_modes: Option<WorkModes>,
        conversation_reference: Option<String>,
        selection: Option<ModelSelection>,
    ) -> (Controls, Events, Task) {
        let (controls, control_receiver) = mpsc::unbounded_channel();
        let (event_sender, events) = mpsc::unbounded_channel();
        let model_selection = selection.unwrap_or(ModelSelection {
            provider: "opencode".into(),
            model: FREE_MODEL.into(),
            effort: None,
        });
        let launch = RuntimeLaunch {
            provider_instance: "opencode".into(),
            generation: RuntimeGeneration::next(),
            model_selection: model_selection.clone(),
            work_modes: work_modes.clone(),
            workspace: self.workspace(),
            conversation_reference,
            runtime_registry: None,
            agent_endpoint: None,
        };
        let request = TurnRequest {
            skills: Vec::new(),
            model_selection,
            work_modes,
            attachments: vec![],
            text: "Hello".into(),
        };
        let provider = self.provider.clone();
        let task = tokio::spawn(async move {
            run_single_turn(
                provider.as_ref(),
                launch,
                request,
                control_receiver,
                event_sender,
            )
            .await
            .1
        });
        (controls, events, task)
    }
}

fn modes(runtime_mode: &str, interaction_mode: InteractionMode) -> WorkModes {
    WorkModes {
        runtime_mode: runtime_mode.into(),
        interaction_mode,
    }
}

/// The launch value of Manual, Accept edits and Plan for the scripted
/// user's files: the app's asks, then the user's global and project rules in
/// order, then Plan's own policy and the user's `build` agent rules.
fn ask_rules() -> Value {
    json!({
        "permissions": [
            {"action":"edit","resource":"*","effect":"ask"},
            {"action":"shell","resource":"*","effect":"ask"},
            {"action":"shell","resource":"rm *","effect":"deny"},
            {"action":"webfetch","resource":"*","effect":"allow"},
            {"action":"shell","resource":"echo *","effect":"ask"},
            {"action":"edit","resource":"secret/*","effect":"deny"}
        ],
        "agents": {
            // The user's own edit denial follows Plan's policy, so it holds there.
            "plan": {"permissions": [
                {"action":"edit","resource":"*","effect":"deny"},
                {"action":"edit","resource":"~/.opencode/plan/*","effect":"allow"},
                {"action":"edit","resource":"secret/*","effect":"deny"}
            ]},
            "build": {"permissions": [
                {"action":"websearch","resource":"*","effect":"deny"}
            ]}
        }
    })
}

async fn next(events: &mut Events) -> ProviderEvent {
    timeout(Duration::from_secs(10), events.recv())
        .await
        .expect("the provider went quiet")
        .expect("the provider stopped before the event")
}

/// Read events until one matches, returning it with those before it.
async fn until(
    events: &mut Events,
    wanted: impl Fn(&ProviderEvent) -> bool,
) -> (Vec<ProviderEvent>, ProviderEvent) {
    let mut earlier = vec![];
    loop {
        let event = next(events).await;
        if wanted(&event) {
            return (earlier, event);
        }
        earlier.push(event);
    }
}

/// Wait for the Turn to end and return every remaining event.
async fn finish(mut events: Events, task: Task) -> (Vec<ProviderEvent>, Result<(), String>) {
    let mut all = vec![];
    while let Some(event) = timeout(Duration::from_secs(15), events.recv())
        .await
        .expect("the Turn did not end")
    {
        all.push(event);
    }
    (all, task.await.unwrap())
}

fn outcome(events: &[ProviderEvent]) -> Option<&Outcome> {
    events.iter().find_map(|event| match event {
        ProviderEvent::Terminal { outcome } => Some(outcome),
        _ => None,
    })
}

/// The completed assistant messages, in order.
fn replies(events: &[ProviderEvent]) -> Vec<&str> {
    events
        .iter()
        .filter_map(|event| match event {
            ProviderEvent::ItemUpdated {
                completed: true,
                item_kind: ItemKind::AssistantMessage,
                text,
                ..
            } => Some(text.as_str()),
            _ => None,
        })
        .collect()
}

fn notices(events: &[ProviderEvent]) -> Vec<&str> {
    events
        .iter()
        .filter_map(|event| match event {
            ProviderEvent::ItemUpdated {
                item_kind: ItemKind::Notice,
                text,
                ..
            } => Some(text.as_str()),
            _ => None,
        })
        .collect()
}

fn work<'a>(
    events: &'a [ProviderEvent],
    reference: &str,
) -> Vec<(&'a ItemKind, &'a sphyrna_contracts::WorkItem)> {
    events
        .iter()
        .filter_map(|event| match event {
            ProviderEvent::ItemUpdated {
                reference: item,
                item_kind,
                work: Some(work),
                ..
            } if item == reference => Some((item_kind, work)),
            _ => None,
        })
        .collect()
}

async fn approval(events: &mut Events) -> (Vec<ProviderEvent>, String) {
    let (earlier, approval) = until(events, |event| {
        matches!(event, ProviderEvent::Approval { .. })
    })
    .await;
    let ProviderEvent::Approval { reference, .. } = approval else {
        unreachable!()
    };
    (earlier, reference)
}

fn answer(controls: &Controls, reference: &str, option_id: &str) {
    controls
        .send(ProviderControl::Answer {
            reference: reference.into(),
            option_id: option_id.into(),
            permit: ResponsePermit::default(),
        })
        .unwrap();
}

#[tokio::test]
async fn a_first_turn_launches_with_the_ask_rules_and_streams_one_reply() {
    let fixture = Fixture::new("text");
    let (_controls, events, task) = fixture.start();
    let (events, result) = finish(events, task).await;
    assert_eq!(result, Ok(()));
    assert!(matches!(outcome(&events), Some(Outcome::Completed)));
    assert_eq!(replies(&events), ["Hello, Turn 1."]);
    assert!(events.iter().any(|event| matches!(
        event,
        ProviderEvent::VersionDetected { version } if version == "2.4.2"
    )));
    assert!(events.iter().any(|event| matches!(
        event,
        ProviderEvent::ModelResolved { model } if model == FREE_MODEL
    )));
    assert!(events.iter().any(|event| matches!(
        event,
        ProviderEvent::ConversationConfirmed { reference } if reference == SESSION
    )));
    // The prompt result's usage is the Turn's, with cached reads and
    // thinking counted inside the input and output totals.
    let usage = events
        .iter()
        .find_map(|event| match event {
            ProviderEvent::UsageFinalized { usage } => Some(*usage),
            _ => None,
        })
        .expect("Turn usage");
    assert_eq!(usage.source, TurnUsageSource::OpenCodePromptResult);
    assert_eq!(usage.coverage, TurnUsageCoverage::Complete);
    assert_eq!(
        (
            usage.counts.input_tokens,
            usage.counts.output_tokens,
            usage.counts.cached_input_tokens,
            usage.counts.reasoning_output_tokens
        ),
        (Some(550), Some(70), Some(450), Some(50))
    );

    // The Session's efforts and labels for the model it set are passed on
    // for the engine to learn (slice 5).
    let reported = events.iter().find_map(|event| match event {
        ProviderEvent::ModelOptionsReported {
            model,
            efforts,
            default_effort,
            labels,
        } => Some((model, efforts, default_effort, labels)),
        _ => None,
    });
    let (model, efforts, default_effort, labels) = reported.expect("a model options report");
    assert_eq!(model, FREE_MODEL);
    assert_eq!(efforts, &["low", "high", "max", "default"]);
    assert_eq!(default_effort.as_deref(), Some("default"));
    assert_eq!(labels[FREE_MODEL], "opencode/DeepSeek V4.1 Flash Free");
    assert_eq!(labels["opencode/big-pickle"], "opencode/Big Pickle");

    // The user's rules are read before the launch, which carries them after
    // the app's asks; no OpenCode file is written.
    assert_eq!(
        fixture.launches(),
        ["--version", "--standalone debug config", "acp"]
    );
    assert_eq!(fixture.launch_values(), [ask_rules()]);
    assert_eq!(
        std::fs::read_dir(fixture.workspace()).unwrap().count(),
        0,
        "the workspace holds no OpenCode configuration"
    );
    // Nothing is prompted before the protocol, the session and the model are
    // settled; a new session already runs `build` at the model's `default`.
    let received = fixture.received();
    assert_eq!(
        fixture.methods(),
        [
            "initialize",
            "session/new",
            "session/set_config_option",
            "session/prompt"
        ]
    );
    let initialize = &received[0]["params"];
    assert_eq!(initialize["protocolVersion"], 1);
    // The app opts in to child sessions' own updates (slice 4b).
    assert_eq!(
        initialize["clientCapabilities"],
        json!({"fs":{"readTextFile":false,"writeTextFile":false},"terminal":false,
               "elicitation":{"form":{}},
               "_meta":{"opencode/child-session-updates":true}})
    );
    assert_eq!(initialize["clientInfo"]["title"], "ByteBite Code");
    assert_eq!(received[1]["params"]["mcpServers"], json!([]));
    assert_eq!(fixture.settings(), [format!("model={FREE_MODEL}")]);
    assert_eq!(received[3]["params"]["prompt"][0]["text"], "Hello");
    assert_eq!(
        fixture.prompted(),
        [json!({"model": FREE_MODEL, "effort": "default", "mode": "build"})]
    );
    assert_eq!(fixture.violation(), None);
}

#[tokio::test]
async fn each_mode_launches_with_its_own_rules() {
    for (runtime_mode, interaction_mode, native) in [
        ("accept-edits", InteractionMode::Default, "build"),
        ("manual", InteractionMode::Plan, "plan"),
        ("full-access", InteractionMode::Plan, "plan"),
    ] {
        let fixture = Fixture::new("text");
        let (_controls, events, task) = fixture.start_in(runtime_mode, interaction_mode);
        let (events, result) = finish(events, task).await;
        assert_eq!(result, Ok(()), "{runtime_mode}");
        assert!(matches!(outcome(&events), Some(Outcome::Completed)));
        assert_eq!(fixture.launch_values(), [ask_rules()], "{runtime_mode}");
        assert_eq!(fixture.prompted()[0]["mode"], native, "{runtime_mode}");
    }
    // Full access launches without the app's rules and reads none.
    let fixture = Fixture::new("text");
    let (_controls, events, task) = fixture.start_in("full-access", InteractionMode::Default);
    let (events, result) = finish(events, task).await;
    assert_eq!(result, Ok(()));
    assert!(matches!(outcome(&events), Some(Outcome::Completed)));
    assert_eq!(fixture.launches(), ["--version", "acp"]);
    assert_eq!(fixture.launch_values(), [Value::Null]);
    assert_eq!(fixture.prompted()[0]["mode"], "build");

    // The two launches never share a runtime.
    let key = |runtime_mode: &str, interaction_mode| {
        fixture.provider.runtime_reuse_key(&RuntimeLaunch {
            provider_instance: "opencode".into(),
            generation: RuntimeGeneration::next(),
            model_selection: ModelSelection {
                provider: "opencode".into(),
                model: FREE_MODEL.into(),
                effort: None,
            },
            work_modes: Some(modes(runtime_mode, interaction_mode)),
            workspace: fixture.workspace(),
            conversation_reference: None,
            runtime_registry: None,
            agent_endpoint: None,
        })
    };
    let manual = key("manual", InteractionMode::Default);
    assert!(manual.is_some());
    assert_eq!(manual, key("accept-edits", InteractionMode::Default));
    assert_eq!(manual, key("full-access", InteractionMode::Plan));
    assert_ne!(manual, key("full-access", InteractionMode::Default));
}

#[tokio::test]
async fn lines_split_across_writes_and_sharing_a_write_read_whole() {
    let fixture = Fixture::new("fragmented");
    let (_controls, events, task) = fixture.start();
    let (events, result) = finish(events, task).await;
    assert_eq!(result, Ok(()));
    assert!(matches!(outcome(&events), Some(Outcome::Completed)));
    assert_eq!(replies(&events), ["Hello, world."]);
}

#[tokio::test]
async fn progress_becomes_reasoning_tool_work_and_context_use() {
    let fixture = Fixture::new("progress");
    let (_controls, events, task) = fixture.start();
    let (events, result) = finish(events, task).await;
    assert_eq!(result, Ok(()));
    assert!(events.iter().any(|event| matches!(
        event,
        ProviderEvent::ItemUpdated { completed: true, item_kind: ItemKind::Reasoning, text, .. }
            if text == "Thinking it over."
    )));
    let (kind, read) = *work(&events, "call_read").last().expect("the read");
    assert_eq!(*kind, ItemKind::Tool);
    assert_eq!(read.output, "# Notes");
    assert_eq!(read.status, WorkStatus::Succeeded);
    let action = read.action.as_ref().unwrap();
    assert_eq!(action.kind, ToolActionKind::Read);
    assert_eq!(action.path.as_deref(), Some("notes.md"));
    assert!(events.iter().any(|event| matches!(
        event,
        ProviderEvent::UsageUpdated { context: Some(context), .. }
            if context.used_tokens == 1200 && context.max_tokens == Some(163_840)
    )));
    assert_eq!(replies(&events), ["Done."]);
}

#[tokio::test]
async fn an_allowed_approval_writes_the_file_with_its_diff_and_echoes_the_number_id() {
    let fixture = Fixture::new("approval");
    let (controls, mut events, task) = fixture.start();
    let (earlier, approval) = until(&mut events, |event| {
        matches!(event, ProviderEvent::Approval { .. })
    })
    .await;
    let ProviderEvent::Approval {
        reference,
        item_reference,
        subject,
        options,
        is_command,
        ..
    } = approval
    else {
        unreachable!()
    };
    assert_eq!(reference, "permission:0");
    assert_eq!(item_reference, "call_tool_1");
    assert!(!is_command);
    assert!(subject.ends_with("/hello.txt"), "{subject}");
    // OpenCode's `always` is never shown.
    assert_eq!(
        options
            .iter()
            .map(|option| option.id.as_str())
            .collect::<Vec<_>>(),
        ["allow", "deny"]
    );
    // The edit is on screen before its approval, with the diff the request
    // carried.
    let (kind, pending) = *work(&earlier, "call_tool_1").last().expect("the edit");
    assert_eq!(*kind, ItemKind::FileChange);
    assert_eq!(pending.status, WorkStatus::Running);
    assert_eq!(pending.changes[0].diff, "hi\n");
    assert!(!fixture.workspace().join("hello.txt").exists());

    answer(&controls, &reference, "allow");
    let (events, result) = finish(events, task).await;
    assert_eq!(result, Ok(()));
    assert!(matches!(outcome(&events), Some(Outcome::Completed)));
    assert!(events.iter().any(|event| matches!(
        event,
        ProviderEvent::RequestResolved { reference: resolved } if *resolved == reference
    )));
    // The completed update carries no diff; the request's diff stays.
    let (_, done) = *work(&events, "call_tool_1").last().unwrap();
    assert_eq!(done.status, WorkStatus::Succeeded);
    assert_eq!(done.changes[0].change, "add");
    assert_eq!(done.changes[0].diff, "hi\n");
    assert_eq!(
        done.action.as_ref().unwrap().path.as_deref(),
        Some("hello.txt")
    );
    assert!(fixture.workspace().join("hello.txt").exists());
    assert_eq!(replies(&events), ["Wrote hello.txt."]);
    assert_eq!(
        fixture.responses(),
        [
            json!({"jsonrpc":"2.0","id":0,"result":{"outcome":{"outcome":"selected","optionId":"once"}}})
        ]
    );
    assert_eq!(fixture.violation(), None);
}

/// OpenCode ends the prompt `cancelled` after a denial although no Stop was
/// asked; the Turn settles Interrupted and says the denied step ended it.
#[tokio::test]
async fn a_denied_approval_ends_the_turn_interrupted_with_its_notice() {
    let fixture = Fixture::new("approval");
    let (controls, mut events, task) = fixture.start();
    let (_, reference) = approval(&mut events).await;
    answer(&controls, &reference, "deny");
    let (events, result) = finish(events, task).await;
    assert_eq!(result, Ok(()));
    assert!(matches!(outcome(&events), Some(Outcome::Interrupted)));
    assert_eq!(
        notices(&events),
        ["OpenCode ended this Turn because you denied a step."]
    );
    let (_, declined) = *work(&events, "call_tool_1").last().unwrap();
    assert_eq!(declined.status, WorkStatus::Declined);
    assert!(!fixture.workspace().join("hello.txt").exists());
    assert_eq!(
        fixture.responses()[0]["result"],
        json!({"outcome":{"outcome":"selected","optionId":"reject"}})
    );
    assert_eq!(fixture.violation(), None);
}

#[tokio::test]
async fn accept_edits_answers_the_edit_and_shows_the_command() {
    let fixture = Fixture::new("edit-and-command");
    let (controls, mut events, task) = fixture.start_in("accept-edits", InteractionMode::Default);
    let (earlier, approval) = until(&mut events, |event| {
        matches!(event, ProviderEvent::Approval { .. })
    })
    .await;
    let ProviderEvent::Approval {
        reference,
        subject,
        is_command,
        ..
    } = approval
    else {
        unreachable!()
    };
    assert!(is_command);
    assert_eq!(subject, "echo hi");
    assert_eq!(reference, "permission:1");
    assert!(
        !earlier
            .iter()
            .any(|event| matches!(event, ProviderEvent::Approval { .. })),
        "the edit was not shown"
    );
    let (_, edit) = *work(&earlier, "call_tool_1").last().expect("the edit");
    assert_eq!(edit.changes[0].diff, "hi\n");
    answer(&controls, &reference, "allow");
    let (events, result) = finish(events, task).await;
    assert_eq!(result, Ok(()));
    assert!(matches!(outcome(&events), Some(Outcome::Completed)));
    let (kind, command) = *work(&events, "call_shell_1").last().unwrap();
    assert_eq!(*kind, ItemKind::CommandExecution);
    assert_eq!(command.title, "echo hi");
    assert_eq!(command.output, "hi\n");
    assert_eq!(
        fixture
            .responses()
            .iter()
            .map(|response| (
                response["id"].clone(),
                response["result"]["outcome"]["optionId"].clone()
            ))
            .collect::<Vec<_>>(),
        [(json!(0), json!("once")), (json!(1), json!("once"))]
    );
    assert_eq!(fixture.violation(), None);
}

/// OpenCode's own policy allows the edit; the user's `echo *` ask still sends
/// a request, which Full access answers itself.
#[tokio::test]
async fn full_access_answers_every_approval_once_without_asking() {
    let fixture = Fixture::new("edit-and-command");
    let (_controls, events, task) = fixture.start_in("full-access", InteractionMode::Default);
    let (events, result) = finish(events, task).await;
    assert_eq!(result, Ok(()));
    assert!(matches!(outcome(&events), Some(Outcome::Completed)));
    assert!(
        !events
            .iter()
            .any(|event| matches!(event, ProviderEvent::Approval { .. }))
    );
    assert!(fixture.workspace().join("hello.txt").exists());
    assert_eq!(
        fixture
            .responses()
            .iter()
            .map(|response| (
                response["id"].clone(),
                response["result"]["outcome"]["optionId"].clone()
            ))
            .collect::<Vec<_>>(),
        [(json!(1), json!("once"))]
    );
    assert_eq!(fixture.violation(), None);
}

/// The user denies every command and then allows `echo`: their allow still
/// wins over their denial, and Manual asks before it instead of running it.
#[tokio::test]
async fn a_user_allow_after_their_denial_asks_in_manual() {
    let fixture = Fixture::new("allowlist/command");
    let (controls, mut events, task) = fixture.start();
    let (_, reference) = approval(&mut events).await;
    answer(&controls, &reference, "allow");
    let (events, result) = finish(events, task).await;
    assert_eq!(result, Ok(()));
    assert!(matches!(outcome(&events), Some(Outcome::Completed)));
    let (_, command) = *work(&events, "call_shell_1").last().unwrap();
    assert_eq!(command.status, WorkStatus::Succeeded);
    assert_eq!(command.output, "hi\n");
    assert_eq!(
        fixture.launch_values()[0]["permissions"],
        json!([
            {"action":"edit","resource":"*","effect":"ask"},
            {"action":"shell","resource":"*","effect":"ask"},
            {"action":"shell","resource":"*","effect":"deny"},
            {"action":"shell","resource":"echo *","effect":"ask"}
        ])
    );
    assert_eq!(fixture.violation(), None);
}

/// The user allows every command for their `build` agent: an agent's rules
/// rank after the app's asks, so the launch repeats them asking and Manual
/// still asks before the command.
#[tokio::test]
async fn a_user_agent_allow_asks_in_manual() {
    let fixture = Fixture::new("agent-allow/command");
    let (controls, mut events, task) = fixture.start();
    let (_, reference) = approval(&mut events).await;
    answer(&controls, &reference, "allow");
    let (events, result) = finish(events, task).await;
    assert_eq!(result, Ok(()));
    assert!(matches!(outcome(&events), Some(Outcome::Completed)));
    let (_, command) = *work(&events, "call_shell_1").last().unwrap();
    assert_eq!(command.status, WorkStatus::Succeeded);
    assert_eq!(
        fixture.launch_values()[0]["agents"]["build"]["permissions"],
        json!([{"action":"shell","resource":"*","effect":"ask"}])
    );
    assert_eq!(fixture.violation(), None);
}

/// The user denies every action and then allows some: what they allow stays
/// allowed (edits and commands asking), not denied by their wildcard.
#[tokio::test]
async fn a_user_wildcard_denial_followed_by_allows_asks_for_what_they_allow() {
    let fixture = Fixture::new("wildcard/edit-and-command");
    let (controls, mut events, task) = fixture.start();
    for expected in ["permission:0", "permission:1"] {
        let (_, reference) = approval(&mut events).await;
        assert_eq!(reference, expected);
        answer(&controls, &reference, "allow");
    }
    let (events, result) = finish(events, task).await;
    assert_eq!(result, Ok(()));
    assert!(matches!(outcome(&events), Some(Outcome::Completed)));
    assert!(fixture.workspace().join("hello.txt").exists());
    let (_, command) = *work(&events, "call_shell_1").last().unwrap();
    assert_eq!(command.status, WorkStatus::Succeeded);
    assert_eq!(fixture.violation(), None);
}

/// A user's denial of Plan's folder holds in Plan, whether it is their own
/// Plan rule or a global one denying that folder, every edit or every
/// action: each still wins over the app's repeat of Plan's policy, which
/// allows that folder (GEN-302, outside reviews 3 and 4).
#[tokio::test]
async fn a_user_plan_denial_holds_in_plan() {
    for user in [
        "plan-denial",
        "global-edit-denial",
        "global-denial",
        "global-plan-denial",
    ] {
        let fixture = Fixture::new(&format!("{user}/plan-file"));
        let (_controls, events, task) = fixture.start_in("manual", InteractionMode::Plan);
        let (events, result) = finish(events, task).await;
        assert_eq!(result, Ok(()), "{user}");
        assert!(
            matches!(outcome(&events), Some(Outcome::Completed)),
            "{user}"
        );
        assert!(
            !events
                .iter()
                .any(|event| matches!(event, ProviderEvent::Approval { .. })),
            "{user}"
        );
        let (_, write) = *work(&events, "call_tool_1").last().unwrap();
        assert_eq!(write.status, WorkStatus::Failed, "{user}");
        assert_eq!(fixture.prompted()[0]["mode"], "plan");
        assert_eq!(fixture.violation(), None, "{user}");
    }
}

#[tokio::test]
async fn a_question_form_is_one_card_answered_under_its_native_keys() {
    let fixture = Fixture::new("question");
    // Full access never answers a question for the user.
    let (controls, mut events, task) = fixture.start_in("full-access", InteractionMode::Default);
    let (_, question) = until(&mut events, |event| {
        matches!(event, ProviderEvent::Question { .. })
    })
    .await;
    let ProviderEvent::Question {
        reference,
        title,
        questions,
    } = question
    else {
        unreachable!()
    };
    assert_eq!(title, "OpenCode question");
    assert_eq!(
        questions
            .iter()
            .map(|question| (
                question.id.as_str(),
                question.prompt.as_str(),
                question.allow_free_text,
                question
                    .options
                    .iter()
                    .map(|option| option.label.as_str())
                    .collect::<Vec<_>>()
            ))
            .collect::<Vec<_>>(),
        [("q0", "Which color?", true, vec!["Red", "Blue"])]
    );
    controls
        .send(ProviderControl::AnswerQuestion {
            reference: reference.clone(),
            answers: vec![QuestionAnswer {
                question_id: "q0".into(),
                option_ids: vec!["option-1".into()],
                text: "navy, really".into(),
            }],
            permit: ResponsePermit::default(),
        })
        .unwrap();
    let (events, result) = finish(events, task).await;
    assert_eq!(result, Ok(()));
    assert!(matches!(outcome(&events), Some(Outcome::Completed)));
    assert_eq!(
        replies(&events),
        [r#"Answers: {"q0":"Blue","q0_custom":"navy, really"}"#]
    );
    assert!(events.iter().any(|event| matches!(
        event,
        ProviderEvent::RequestResolved { reference: resolved } if *resolved == reference
    )));
    // The `question` tool is a Request, not work.
    assert!(work(&events, "call_question_1").is_empty());
    assert_eq!(fixture.violation(), None);
}

#[tokio::test]
async fn a_request_the_agent_withdraws_closes_without_an_answer() {
    let fixture = Fixture::new("withdrawn");
    let (_controls, mut events, task) = fixture.start();
    let (_, reference) = approval(&mut events).await;
    let (_, withdrawn) = until(&mut events, |event| {
        matches!(event, ProviderEvent::RequestCancelled { .. })
    })
    .await;
    assert!(matches!(
        withdrawn,
        ProviderEvent::RequestCancelled { reference: cancelled } if cancelled == reference
    ));
    let (events, result) = finish(events, task).await;
    assert_eq!(result, Ok(()));
    assert!(matches!(outcome(&events), Some(Outcome::Completed)));
    assert_eq!(replies(&events), ["I no longer need that."]);
    assert!(fixture.responses().is_empty(), "{:?}", fixture.responses());
    assert_eq!(fixture.violation(), None);
}

/// Stop sends `session/cancel`; OpenCode withdraws its open request, which
/// gets no answer, and ends the prompt `cancelled`.
#[tokio::test]
async fn stop_during_an_approval_or_a_question_writes_no_answer() {
    for scenario in ["stop-approval", "stop-question"] {
        let fixture = Fixture::new(scenario);
        let (controls, mut events, task) = fixture.start();
        let (_, asked) = until(&mut events, |event| {
            matches!(
                event,
                ProviderEvent::Approval { .. } | ProviderEvent::Question { .. }
            )
        })
        .await;
        let reference = match asked {
            ProviderEvent::Approval { reference, .. }
            | ProviderEvent::Question { reference, .. } => reference,
            _ => unreachable!(),
        };
        controls.send(ProviderControl::Interrupt).unwrap();
        let (events, result) = finish(events, task).await;
        assert_eq!(result, Ok(()), "{scenario}");
        assert!(
            matches!(outcome(&events), Some(Outcome::Interrupted)),
            "{scenario}"
        );
        assert!(
            events.iter().any(|event| matches!(
                event,
                ProviderEvent::RequestCancelled { reference: cancelled } if *cancelled == reference
            )),
            "{scenario}"
        );
        assert!(fixture.methods().contains(&"session/cancel".to_owned()));
        assert!(
            fixture.responses().is_empty(),
            "{scenario}: {:?}",
            fixture.responses()
        );
        assert!(!fixture.workspace().join("hello.txt").exists());
        assert_eq!(fixture.violation(), None, "{scenario}");
    }
}

#[tokio::test]
async fn stop_during_a_running_command_settles_interrupted() {
    let fixture = Fixture::new("stop-command");
    let (controls, mut events, task) = fixture.start();
    let (_, running) = until(&mut events, |event| {
        matches!(event, ProviderEvent::ItemUpdated { reference, .. } if reference == "call_tool_1")
    })
    .await;
    assert!(matches!(
        running,
        ProviderEvent::ItemUpdated { completed: false, item_kind: ItemKind::CommandExecution, work: Some(work), .. }
            if work.title == "sleep 90" && work.status == WorkStatus::Running
    ));
    controls.send(ProviderControl::Interrupt).unwrap();
    let (events, result) = finish(events, task).await;
    assert_eq!(result, Ok(()));
    assert!(matches!(outcome(&events), Some(Outcome::Interrupted)));
    assert!(fixture.methods().contains(&"session/cancel".to_owned()));
    // OpenCode fails the command after the cancel, before its result; the
    // command ends interrupted, never left running.
    let ended = work(&events, "call_tool_1");
    let (_, last) = ended.last().expect("the command settles");
    assert_eq!(last.status, WorkStatus::Interrupted);
    assert_eq!(last.output, "Command interrupted by the user");
    assert!(events.iter().any(|event| matches!(
        event,
        ProviderEvent::ItemUpdated { completed: true, reference, .. } if reference == "call_tool_1"
    )));
}

/// A call OpenCode never ends before a stopped prompt's result is settled
/// interrupted with the Turn, not left running.
#[tokio::test]
async fn a_call_left_open_by_a_stopped_prompt_ends_interrupted() {
    let fixture = Fixture::new("stop-unreported");
    let (controls, mut events, task) = fixture.start();
    until(&mut events, |event| {
        matches!(event, ProviderEvent::ItemUpdated { reference, .. } if reference == "call_tool_1")
    })
    .await;
    controls.send(ProviderControl::Interrupt).unwrap();
    let (events, result) = finish(events, task).await;
    assert_eq!(result, Ok(()));
    assert!(matches!(outcome(&events), Some(Outcome::Interrupted)));
    let settled: Vec<_> = events
        .iter()
        .filter_map(|event| match event {
            ProviderEvent::ItemUpdated {
                completed,
                reference,
                work: Some(work),
                ..
            } if reference == "call_tool_1" => Some((*completed, work.status)),
            _ => None,
        })
        .collect();
    assert_eq!(settled, [(true, WorkStatus::Interrupted)]);
    let settled_at = events
        .iter()
        .position(|event| matches!(event, ProviderEvent::ItemUpdated { reference, .. } if reference == "call_tool_1"))
        .unwrap();
    let terminal_at = events
        .iter()
        .position(|event| matches!(event, ProviderEvent::Terminal { .. }))
        .unwrap();
    assert!(settled_at < terminal_at, "the call settles before the Turn");
}

/// `session/load` replays history before its reply and keeps the effort the
/// session last used; a Turn without an effort sets `default` again.
#[tokio::test]
async fn a_saved_conversation_loads_without_its_history_or_its_old_effort() {
    let fixture = Fixture::new("text");
    let (_controls, events, task) = fixture.start_turn(None, Some(SESSION.into()), None);
    let (events, result) = finish(events, task).await;
    assert_eq!(result, Ok(()));
    assert!(matches!(outcome(&events), Some(Outcome::Completed)));
    assert_eq!(replies(&events), ["Resumed. Turn 1."]);
    assert!(
        !format!("{events:?}").contains("REPLAYED"),
        "replayed history reached the Turn"
    );
    assert!(
        !events
            .iter()
            .any(|event| matches!(event, ProviderEvent::ConversationConfirmed { .. }))
    );
    let methods = fixture.methods();
    assert!(methods.contains(&"session/load".to_owned()));
    assert!(!methods.contains(&"session/new".to_owned()));
    assert_eq!(fixture.settings(), ["effort=default"]);
    assert_eq!(fixture.prompted()[0]["effort"], "default");
}

#[tokio::test]
async fn a_missing_conversation_fails_without_opening_a_new_one() {
    let fixture = Fixture::new("missing-conversation");
    let (_controls, events, task) = fixture.start_turn(None, Some("gone".into()), None);
    let (events, result) = finish(events, task).await;
    assert_eq!(
        result,
        Err(
            "OpenCode could not reopen this conversation: Invalid params: session not found: gone"
                .into()
        )
    );
    assert!(outcome(&events).is_none());
    let methods = fixture.methods();
    assert!(!methods.contains(&"session/new".to_owned()));
    assert!(!methods.contains(&"session/prompt".to_owned()));
}

/// OpenCode once reported a new effort only in the `config_option_update`
/// after its reply (GEN-288); every setting here is acknowledged that way.
#[tokio::test]
async fn settings_acknowledged_only_by_the_following_update_are_applied() {
    let fixture = Fixture::new("late-acknowledgement");
    let (_controls, events, task) = fixture.start_turn(
        Some(modes("manual", InteractionMode::Plan)),
        None,
        Some(ModelSelection {
            provider: "opencode".into(),
            model: FREE_MODEL.into(),
            effort: Some("low".into()),
        }),
    );
    let (events, result) = finish(events, task).await;
    assert_eq!(result, Ok(()));
    assert!(matches!(outcome(&events), Some(Outcome::Completed)));
    assert_eq!(
        fixture.settings(),
        [
            format!("model={FREE_MODEL}"),
            "effort=low".into(),
            "mode=plan".into()
        ]
    );
    assert_eq!(
        fixture.prompted(),
        [json!({"model": FREE_MODEL, "effort": "low", "mode": "plan"})]
    );
}

#[tokio::test]
async fn a_launch_the_agent_cannot_serve_writes_no_prompt() {
    let big_pickle = ModelSelection {
        provider: "opencode".into(),
        model: "opencode/big-pickle".into(),
        effort: Some("low".into()),
    };
    for (scenario, selection, problem) in [
        (
            "refused-setting",
            None,
            "did not apply model: requested opencode/deepseek-v4.1-flash-free",
        ),
        (
            "text",
            Some(big_pickle),
            "OpenCode model 'opencode/big-pickle' offers no effort levels",
        ),
        (
            "unreadable-rules",
            None,
            "Your OpenCode permission rules are needed before a Turn can start.",
        ),
    ] {
        let fixture = Fixture::new(scenario);
        let (_controls, events, task) = fixture.start_turn(None, None, selection);
        let (_, result) = finish(events, task).await;
        let error = result.expect_err(scenario);
        assert!(error.contains(problem), "{scenario}: {error}");
        assert!(
            !fixture.methods().contains(&"session/prompt".to_owned()),
            "{scenario} wrote a prompt"
        );
        if scenario == "unreadable-rules" {
            assert_eq!(
                fixture.launches(),
                ["--version", "--standalone debug config"]
            );
        }
    }
}

#[tokio::test]
async fn a_process_that_exits_without_a_result_fails_the_turn() {
    let fixture = Fixture::new("exit-without-result");
    let (_controls, events, task) = fixture.start();
    let (events, result) = finish(events, task).await;
    assert_eq!(result, Ok(()));
    let Some(Outcome::Failed {
        message, detail, ..
    }) = outcome(&events)
    else {
        panic!("expected a failed Turn, got {:?}", outcome(&events));
    };
    assert_eq!(message, "OpenCode ended without a result");
    assert!(detail.as_deref().unwrap().contains("fatal upstream error"));
}

#[tokio::test]
async fn a_malformed_frame_fails_the_turn() {
    let fixture = Fixture::new("malformed");
    let (_controls, events, task) = fixture.start();
    let (events, result) = finish(events, task).await;
    let error = result.expect_err("malformed");
    assert!(
        error.starts_with("OpenCode protocol: invalid JSON"),
        "{error}"
    );
    assert!(outcome(&events).is_none());
}

/// A provider failure fails the Turn with its message and is never read as a
/// usage limit, so no Resume is offered (decision 9).
#[tokio::test]
async fn a_provider_failure_fails_the_turn_without_a_usage_limit() {
    let fixture = Fixture::new("prompt-error");
    let (_controls, events, task) = fixture.start();
    let (events, result) = finish(events, task).await;
    assert_eq!(result, Ok(()));
    assert!(matches!(
        outcome(&events),
        Some(Outcome::Failed { message, limit: None, .. })
            if message == "Rate limit exceeded. Try again later."
    ));
}

#[tokio::test]
async fn checks_read_the_version_and_models_without_a_conversation() {
    let fixture = Fixture::new("text");
    let availability = fixture
        .provider
        .inspect(fixture.workspace(), None)
        .await
        .unwrap();
    assert_eq!(availability.version, "2.4.2");
    assert_eq!(availability.compatibility, ProviderCompatibility::Supported);
    assert_eq!(
        availability
            .models
            .iter()
            .map(|model| (model.id.as_str(), model.efforts.len(), model.is_default))
            .collect::<Vec<_>>(),
        [
            ("opencode/deepseek-v4.1-flash-free", 0, true),
            ("opencode/big-pickle", 0, false),
            ("opencode-go/kimi-k3", 0, false),
        ]
    );
    // No `acp` process, so no conversation and no login, and no plain
    // `models`, which would leave OpenCode's background service running.
    assert_eq!(fixture.launches(), ["--version", "--standalone models"]);

    let failing = Fixture::new("no-models");
    let error = failing
        .provider
        .inspect(failing.workspace(), None)
        .await
        .unwrap_err();
    assert_eq!(error, "OpenCode did not list its models.");
}

#[tokio::test]
async fn an_older_version_warns_and_still_lists_its_models() {
    let fixture = Fixture::new("old-version");
    let availability = fixture
        .provider
        .inspect(fixture.workspace(), None)
        .await
        .unwrap();
    assert_eq!(availability.version, "2.3.0");
    assert_eq!(
        availability.compatibility,
        ProviderCompatibility::Unsupported {
            message:
                "OpenCode 2.3.0 is outside the supported range. Install OpenCode 2.4.2 or newer."
                    .into()
        }
    );
    assert_eq!(availability.models.len(), 3);
}

#[tokio::test]
async fn a_missing_executable_names_the_folders_searched() {
    let root = tempfile::tempdir().unwrap();
    let home = root.path().join("home");
    let on_path = root.path().join("bin");
    let system = root.path().join("system");
    let provider = OpenCodeProvider::installed(ExecutableSearch::new(
        vec![on_path.clone()],
        Some(home.clone()),
        vec![system.clone()],
    ));
    let error = provider
        .inspect(root.path().into(), None)
        .await
        .unwrap_err();
    assert_eq!(
        error,
        format!(
            "OpenCode is not available in PATH or supported install locations. \
             Install OpenCode and retry setup. Searched: {}, {}, {}.",
            on_path.display(),
            home.join(".opencode/bin").display(),
            system.display()
        )
    );

    // An executable found in OpenCode's own install folder is used.
    std::fs::create_dir_all(home.join(".opencode/bin")).unwrap();
    let fixture = Fixture::new("text");
    std::os::unix::fs::symlink(
        fixture.root.path().join("opencode"),
        home.join(".opencode/bin/opencode"),
    )
    .unwrap();
    let availability = provider.inspect(root.path().into(), None).await.unwrap();
    assert_eq!(availability.version, "2.4.2");

    let configured = OpenCodeProvider::new(root.path().join("missing/opencode"));
    assert_eq!(
        configured
            .inspect(root.path().into(), None)
            .await
            .unwrap_err(),
        format!(
            "OpenCode is not available at {}. Install OpenCode or correct the executable path and retry setup.",
            root.path().join("missing/opencode").display()
        )
    );
}

/// Quit after Stop ends the Turn at once, though OpenCode never answers the
/// cancel: the Stop limit does not hold up shutdown.
#[tokio::test]
async fn quit_after_stop_does_not_wait_for_the_stop_limit() {
    let fixture = Fixture::new("stop-ignored");
    let (controls, mut events, task) = fixture.start();
    until(&mut events, |event| {
        matches!(event, ProviderEvent::ItemUpdated { reference, .. } if reference == "call_tool_1")
    })
    .await;
    controls.send(ProviderControl::Interrupt).unwrap();
    tokio::time::sleep(Duration::from_millis(200)).await;
    let quit = std::time::Instant::now();
    controls.send(ProviderControl::Shutdown).unwrap();
    let (events, result) = finish(events, task).await;
    assert!(
        quit.elapsed() < Duration::from_secs(5),
        "shutdown waited {:?}",
        quit.elapsed()
    );
    assert_eq!(result, Ok(()));
    assert!(outcome(&events).is_none(), "{:?}", outcome(&events));
}

/// Requests already on their way when Stop is sent are never shown; the one
/// OpenCode withdraws gets no answer, and the one still open at the result
/// is cancelled there.
#[tokio::test]
async fn requests_arriving_after_stop_are_held_until_withdrawn_or_the_result() {
    let fixture = Fixture::new("stop-race");
    let (controls, mut events, task) = fixture.start();
    until(&mut events, |event| {
        matches!(event, ProviderEvent::ItemUpdated { reference, .. } if reference == "call_tool_1")
    })
    .await;
    controls.send(ProviderControl::Interrupt).unwrap();
    let (events, result) = finish(events, task).await;
    assert_eq!(result, Ok(()));
    assert!(matches!(outcome(&events), Some(Outcome::Interrupted)));
    assert!(
        !events
            .iter()
            .any(|event| matches!(event, ProviderEvent::Approval { .. })),
        "a request after Stop was shown"
    );
    assert_eq!(fixture.violation(), None);
    let late: Vec<Value> = fixture
        .lines("late-answers.jsonl")
        .iter()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect();
    assert_eq!(late.len(), 1, "{late:?}");
    assert_eq!(late[0]["id"], 1);
    assert_eq!(
        late[0]["result"],
        json!({"outcome":{"outcome":"cancelled"}})
    );
    let responses = fixture.responses();
    assert_eq!(responses.len(), 1, "{responses:?}");
}

/// An update that repeats what a call already holds leaves the reply that
/// streams around it whole.
#[tokio::test]
async fn a_repeated_tool_update_leaves_the_streaming_reply_whole() {
    let fixture = Fixture::new("redundant-update");
    let (_controls, events, task) = fixture.start();
    let (events, result) = finish(events, task).await;
    assert_eq!(result, Ok(()));
    assert_eq!(replies(&events), ["Hello"]);
}

/// A large setup lists more than an ordinary probe's 64 KiB, both in its
/// models and in its configuration sources; checks and launches still read
/// them whole, while the version keeps the ordinary bound.
#[tokio::test]
async fn model_and_configuration_listings_over_64_kib_are_read() {
    let fixture = Fixture::new("large-listings");
    let availability = fixture
        .provider
        .inspect(fixture.workspace(), None)
        .await
        .unwrap();
    assert_eq!(availability.models.len(), 3003);
    let (_controls, events, task) = fixture.start();
    let (events, result) = finish(events, task).await;
    assert_eq!(result, Ok(()));
    assert!(matches!(outcome(&events), Some(Outcome::Completed)));
    assert_eq!(fixture.launch_values(), [ask_rules()]);

    let fixture = Fixture::new("large-version");
    assert_eq!(
        fixture
            .provider
            .inspect(fixture.workspace(), None)
            .await
            .unwrap_err(),
        "OpenCode check output exceeds 64 KiB"
    );
}

/// The updates of a `subagent` call that show nothing new leave the reply
/// open: text before and after a delegation is one reply (GEN-302, fourth
/// outside review).
#[tokio::test]
async fn a_delegation_does_not_split_the_reply_around_it() {
    let fixture = Fixture::new("subagent-reply");
    let (_controls, events, task) = fixture.start();
    let (events, result) = finish(events, task).await;
    assert_eq!(result, Ok(()));
    assert_eq!(replies(&events), ["Hello"]);
    assert_eq!(subagents(&events)[0].brief.as_deref(), Some("Run echo."));
    assert_eq!(fixture.violation(), None);
}

/// Every report about OpenCode's own subagents, in order.
fn subagents(events: &[ProviderEvent]) -> Vec<&SubagentEvent> {
    events
        .iter()
        .filter_map(|event| match event {
            ProviderEvent::Subagent { event } => Some(event),
            _ => None,
        })
        .collect()
}

/// The events a child's own work produced, unwrapped.
fn child_work<'a>(events: &'a [ProviderEvent], child: &str) -> Vec<&'a ProviderEvent> {
    events
        .iter()
        .filter_map(|event| match event {
            ProviderEvent::Child {
                child: owner,
                event,
            } if owner == child => Some(&**event),
            _ => None,
        })
        .collect()
}

/// GEN-68 on OpenCode: a `subagent` call is the child it starts, not a tool
/// row. The child's thought, command, approval and reply are its own, a child
/// it starts is its child, and nothing a child says joins the parent's reply,
/// also when an update naming the child arrives as the conversation's own.
#[tokio::test]
async fn a_subagent_is_a_child_whose_work_and_approval_are_its_own() {
    use sphyrna_contracts::SubagentState;
    let fixture = Fixture::new("subagent");
    let (controls, mut events, task) = fixture.start();
    let (before, asked) = until(&mut events, |event| {
        matches!(event, ProviderEvent::Child { event, .. } if matches!(**event, ProviderEvent::Approval { .. }))
    })
    .await;
    let ProviderEvent::Child { child, event } = &asked else {
        unreachable!()
    };
    assert_eq!(child, "ses_child1", "the child's request is the child's");
    let ProviderEvent::Approval {
        reference,
        item_reference,
        ..
    } = &**event
    else {
        unreachable!()
    };
    assert_eq!(item_reference, "ses_child1:call_c1");
    answer(&controls, reference, "allow");
    let (after, result) = finish(events, task).await;
    assert_eq!(result, Ok(()));
    let events: Vec<_> = before
        .into_iter()
        .chain([asked.clone()])
        .chain(after)
        .collect();
    assert!(matches!(outcome(&events), Some(Outcome::Completed)));
    assert_eq!(replies(&events), ["launched"]);
    assert!(
        !format!("{events:?}").contains("LEAKED"),
        "an update naming the child never joins the parent's reply"
    );

    let reports = subagents(&events);
    let first = reports[0];
    assert_eq!(first.reference, "ses_child1");
    assert_eq!(first.parent, None);
    assert_eq!(first.title.as_deref(), Some("Echo probe"));
    assert_eq!(first.role.as_deref(), Some("general"));
    assert_eq!(first.brief.as_deref(), Some("Run echo probe-child."));
    assert_eq!(first.state, Some(SubagentState::Running));
    let inner = reports
        .iter()
        .find(|report| report.reference == "ses_grand1")
        .expect("the child's own child");
    assert_eq!(inner.parent.as_deref(), Some("ses_child1"));
    assert_eq!(inner.brief.as_deref(), Some("Look inside."));
    for child in ["ses_child1", "ses_grand1"] {
        assert_eq!(
            reports
                .iter()
                .filter(|report| report.reference == child)
                .filter_map(|report| report.state)
                .next_back(),
            Some(SubagentState::Completed),
            "{child}"
        );
    }
    assert!(
        reports.iter().all(|report| report.background.is_none()),
        "children that ended are no background work"
    );

    // The launch is no tool row, and the child's calls are not the parent's.
    assert!(work(&events, "call_launch_1").is_empty());
    assert!(work(&events, "ses_child1:call_c1").is_empty());
    let child = child_work(&events, "ses_child1");
    let command = child
        .iter()
        .filter_map(|event| match event {
            ProviderEvent::ItemUpdated {
                reference,
                work: Some(work),
                completed,
                ..
            } if reference == "ses_child1:call_c1" => Some((*completed, work)),
            _ => None,
        })
        .next_back()
        .expect("the child's command");
    assert!(command.0);
    assert_eq!(command.1.title, "echo probe-child");
    assert_eq!(command.1.status, WorkStatus::Succeeded);
    assert_eq!(command.1.output, "probe-child\n");
    let said = |events: &[&ProviderEvent], kind: ItemKind| -> Vec<String> {
        events
            .iter()
            .filter_map(|event| match event {
                ProviderEvent::ItemUpdated {
                    completed: true,
                    item_kind,
                    text,
                    ..
                } if *item_kind == kind => Some(text.clone()),
                _ => None,
            })
            .collect()
    };
    assert_eq!(said(&child, ItemKind::Reasoning), ["Running it."]);
    assert_eq!(said(&child, ItemKind::AssistantMessage), ["probe-child"]);
    assert_eq!(
        said(
            &child_work(&events, "ses_grand1"),
            ItemKind::AssistantMessage
        ),
        ["inner done"]
    );
    assert!(
        !child.iter().any(|event| matches!(event, ProviderEvent::ItemUpdated { reference, .. } if reference.ends_with("call_c2"))),
        "the child's own launch is no tool row either"
    );
    let answered = fixture.responses();
    assert_eq!(answered.len(), 1);
    assert_eq!(answered[0]["id"], 0);
    assert_eq!(answered[0]["result"]["outcome"]["optionId"], "once");
    assert_eq!(fixture.violation(), None);
}

/// A launch that fails starts no child and is shown as the failed call it
/// is; a child OpenCode reports failed ends failed with OpenCode's reason.
#[tokio::test]
async fn a_failed_launch_is_its_call_and_a_failed_child_keeps_its_reason() {
    use sphyrna_contracts::SubagentState;
    let fixture = Fixture::new("subagent-failed");
    let (_controls, events, task) = fixture.start();
    let (events, result) = finish(events, task).await;
    assert_eq!(result, Ok(()));
    assert!(matches!(outcome(&events), Some(Outcome::Completed)));
    let (_, launch) = *work(&events, "call_launch_bad").last().unwrap();
    assert_eq!(launch.status, WorkStatus::Failed);
    assert_eq!(launch.output, "Unknown agent: nope");
    let reports = subagents(&events);
    assert!(
        reports
            .iter()
            .all(|report| report.reference == "ses_child1")
    );
    let ended = reports.last().unwrap();
    assert_eq!(ended.state, Some(SubagentState::Failed));
    assert_eq!(ended.failure.as_deref(), Some("Model unavailable"));
    assert_eq!(replies(&events), ["The subagent failed."]);
}

/// OpenCode ends the prompt on Stop and keeps its child working (observed
/// with 2.4.5), so the child is not stopped with the Turn: it is marked as
/// background work before the Turn ends, its running call still its own.
#[tokio::test]
async fn stop_leaves_a_working_child_in_the_background() {
    use sphyrna_contracts::SubagentState;
    let fixture = Fixture::new("subagent-stop");
    let (controls, mut events, task) = fixture.start();
    until(&mut events, |event| {
        matches!(event, ProviderEvent::Child { event, .. }
            if matches!(&**event, ProviderEvent::ItemUpdated { reference, .. } if reference == "ses_child1:call_c1"))
    })
    .await;
    controls.send(ProviderControl::Interrupt).unwrap();
    let (events, result) = finish(events, task).await;
    assert_eq!(result, Ok(()));
    assert!(matches!(outcome(&events), Some(Outcome::Interrupted)));
    let background = events
        .iter()
        .position(|event| {
            matches!(event, ProviderEvent::Subagent { event }
            if event.reference == "ses_child1" && event.background == Some(true))
        })
        .expect("the child is background work");
    let terminal = events
        .iter()
        .position(|event| matches!(event, ProviderEvent::Terminal { .. }))
        .unwrap();
    assert!(background < terminal, "marked before the Turn ends");
    assert!(
        !subagents(&events)
            .iter()
            .any(|report| report.state == Some(SubagentState::Stopped)),
        "Stop does not end the child"
    );
    assert!(fixture.methods().contains(&"session/cancel".to_owned()));
}
