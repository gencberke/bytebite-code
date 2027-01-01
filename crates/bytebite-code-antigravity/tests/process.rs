//! The production ACP client and Antigravity adapter against the scripted
//! peer, through a real owned process.
use bytebite_code_antigravity::AntigravityProvider;
use bytebite_code_contracts::{
    InteractionMode, ItemKind, ModelSelection, ProviderCompatibility, QuestionAnswer, TaskStatus,
    ToolActionKind, WorkModes, WorkStatus,
};
use bytebite_code_provider::{
    Provider, ProviderControl, ResponsePermit, RuntimeGeneration, RuntimeLaunch, SteerPermit,
    TurnRequest,
    catalog_cancel::CatalogCancel,
    execution::{
        RuntimeTurnInput, drive_runtime_turn, end_runtime, publish_terminal, run_single_turn,
    },
    protocol::{Outcome, ProviderEvent, SteerResult},
};
use bytebite_code_provider_test_support::staged_provider::{
    LaunchField, StagedProvider, scripted_peer,
};
use serde_json::Value;
use std::{path::PathBuf, sync::Arc, time::Duration};
use tokio::{sync::mpsc, time::timeout};

const SESSION: &str = "scripted-session-1";

type Controls = mpsc::UnboundedSender<ProviderControl>;
type Events = mpsc::UnboundedReceiver<ProviderEvent>;
type Task = tokio::task::JoinHandle<Result<(), String>>;
/// A Turn's result and whether it left its runtime reusable.
type ReusableTask = tokio::task::JoinHandle<(Result<(), String>, bool)>;

struct Fixture {
    root: PathBuf,
    provider: Arc<AntigravityProvider>,
}

impl Fixture {
    fn new(scenario: &str) -> Self {
        let root = std::env::temp_dir().join(format!(
            "bytebite-code-antigravity-test-{}",
            uuid::Uuid::new_v4()
        ));
        std::fs::create_dir_all(root.join("workspace")).unwrap();
        let peer = std::env::var_os("BYTEBITE_CODE_TEST_ANTIGRAVITY").map_or_else(
            || scripted_peer("bytebite-code-scripted-antigravity"),
            PathBuf::from,
        );
        let executable = StagedProvider::new(peer)
            .variable("BYTEBITE_CODE_ANTIGRAVITY_SCENARIO", scenario)
            .variable("BYTEBITE_CODE_ANTIGRAVITY_CONTROL_DIR", &root)
            .record(root.join("launches"), ' ', [LaunchField::Arguments])
            .stage(&root, "agy");
        Self {
            root,
            provider: Arc::new(AntigravityProvider::new(executable)),
        }
    }

    fn workspace(&self) -> PathBuf {
        self.root.join("workspace")
    }

    fn start(&self) -> (Controls, Events, Task) {
        self.start_turn(None, None)
    }

    fn start_turn(
        &self,
        work_modes: Option<WorkModes>,
        conversation_reference: Option<String>,
    ) -> (Controls, Events, Task) {
        self.start_request(work_modes, conversation_reference, false)
    }

    /// A compaction Turn of `/compact` (GEN-73).
    fn start_compaction(&self) -> (Controls, Events, Task) {
        self.start_request(None, None, true)
    }

    fn start_request(
        &self,
        work_modes: Option<WorkModes>,
        conversation_reference: Option<String>,
        compaction: bool,
    ) -> (Controls, Events, Task) {
        let (controls, control_receiver) = mpsc::unbounded_channel();
        let (event_sender, events) = mpsc::unbounded_channel();
        let model_selection = ModelSelection {
            provider: "antigravity".into(),
            model: "scripted-model".into(),
            effort: Some("medium".into()),
            modes: vec![],
        };
        let launch = RuntimeLaunch {
            fork: None,
            reviewed_transcript: None,
            provider_instance: "antigravity".into(),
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
            text: if compaction { "/compact" } else { "Hello" }.into(),
            compaction,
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

    /// Run one Turn on a runtime that is closed afterwards, reporting whether
    /// the Turn left it reusable for another prompt.
    fn start_reusable(&self) -> (Controls, Events, ReusableTask) {
        let (controls, control_receiver) = mpsc::unbounded_channel();
        let (event_sender, events) = mpsc::unbounded_channel();
        let model_selection = ModelSelection {
            provider: "antigravity".into(),
            model: "scripted-model".into(),
            effort: Some("medium".into()),
            modes: vec![],
        };
        let launch = RuntimeLaunch {
            fork: None,
            reviewed_transcript: None,
            provider_instance: "antigravity".into(),
            generation: RuntimeGeneration::next(),
            model_selection: model_selection.clone(),
            work_modes: None,
            workspace: self.workspace(),
            conversation_reference: None,
            runtime_registry: None,
            agent_endpoint: None,
        };
        let request = TurnRequest {
            skills: Vec::new(),
            model_selection,
            work_modes: None,
            attachments: vec![],
            text: "Hello".into(),
            compaction: false,
        };
        let provider = self.provider.clone();
        let task = tokio::spawn(async move {
            let mut runtime = provider.open_runtime(launch, &event_sender).await?;
            let (result, reusable) = drive_runtime_turn(
                runtime.as_mut(),
                true,
                RuntimeTurnInput::Prompt(Box::new(request)),
                control_receiver,
                std::future::pending(),
                &event_sender,
            )
            .await;
            end_runtime(runtime, std::future::ready(())).await.1?;
            if let Some(end) = result? {
                publish_terminal(end, &event_sender);
            }
            Ok::<_, String>(reusable)
        });
        let task = tokio::spawn(async move {
            match task.await.unwrap() {
                Ok(reusable) => (Ok(()), reusable),
                Err(error) => (Err(error), false),
            }
        });
        (controls, events, task)
    }

    /// The frames the peer received from the app, in order.
    fn received(&self) -> Vec<Value> {
        std::fs::read_to_string(self.root.join("received"))
            .unwrap_or_default()
            .lines()
            .map(|line| serde_json::from_str(line).unwrap())
            .collect()
    }

    fn methods(&self) -> Vec<String> {
        self.received()
            .iter()
            .filter_map(|frame| frame["method"].as_str().map(str::to_owned))
            .collect()
    }

    fn launches(&self) -> Vec<String> {
        std::fs::read_to_string(self.root.join("launches"))
            .unwrap_or_default()
            .lines()
            .map(str::to_owned)
            .collect()
    }

    fn violated(&self) -> bool {
        self.root.join("violation").exists()
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.root);
    }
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

fn work<'a>(
    events: &'a [ProviderEvent],
    reference: &str,
) -> Vec<(&'a ItemKind, &'a bytebite_code_contracts::WorkItem)> {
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

fn full_access() -> Option<WorkModes> {
    Some(WorkModes {
        runtime_mode: "full-access".into(),
        interaction_mode: InteractionMode::Default,
    })
}

#[tokio::test]
async fn a_first_turn_opens_a_conversation_and_streams_one_reply() {
    let fixture = Fixture::new("text");
    let (_controls, events, task) = fixture.start();
    let (events, result) = finish(events, task).await;
    assert_eq!(result, Ok(()));
    assert!(matches!(outcome(&events), Some(Outcome::Completed)));
    assert_eq!(replies(&events), ["Hello, Turn 1."]);
    let deltas: Vec<_> = events
        .iter()
        .filter_map(|event| match event {
            ProviderEvent::ItemDelta {
                reference, text, ..
            } => Some((reference.as_str(), text.as_str())),
            _ => None,
        })
        .collect();
    assert_eq!(deltas, [("message:1", "Hello, "), ("message:1", "Turn 1.")]);
    assert!(events.iter().any(|event| matches!(
        event,
        ProviderEvent::VersionDetected { version } if version == "1.5.20"
    )));
    assert!(events.iter().any(|event| matches!(
        event,
        ProviderEvent::ModelResolved { model } if model == "scripted-model"
    )));
    assert!(events.iter().any(|event| matches!(
        event,
        ProviderEvent::ConversationConfirmed { reference } if reference == SESSION
    )));
    let usage = events
        .iter()
        .find_map(|event| match event {
            ProviderEvent::UsageFinalized { usage } => Some(usage.counts),
            _ => None,
        })
        .expect("the prompt result's usage");
    assert_eq!(
        (usage.input_tokens, usage.output_tokens),
        (Some(500), Some(70))
    );

    // Nothing is prompted before the protocol, the session and each setting are settled.
    let received = fixture.received();
    assert_eq!(
        fixture.methods(),
        [
            "initialize",
            "session/new",
            "session/set_config_option",
            "session/set_config_option",
            "session/prompt"
        ]
    );
    let initialize = &received[0]["params"];
    assert_eq!(initialize["protocolVersion"], 1);
    assert_eq!(initialize["clientCapabilities"]["terminal"], false);
    assert_eq!(
        initialize["clientCapabilities"]["fs"]["writeTextFile"],
        false
    );
    assert_eq!(initialize["clientInfo"]["title"], "ByteBite Code");
    assert_eq!(
        received[1]["params"]["cwd"],
        fixture.workspace().to_str().unwrap()
    );
    assert_eq!(received[1]["params"]["mcpServers"], serde_json::json!([]));
    let settings: Vec<_> = received[2..4]
        .iter()
        .map(|frame| {
            (
                frame["params"]["configId"].as_str().unwrap(),
                frame["params"]["value"].as_str().unwrap(),
            )
        })
        .collect();
    assert_eq!(
        settings,
        [("model", "scripted-model"), ("thought_level", "medium")]
    );
    assert_eq!(received[4]["params"]["sessionId"], SESSION);
    assert_eq!(received[4]["params"]["prompt"][0]["text"], "Hello");
    assert_eq!(fixture.launches(), ["--version", "acp"]);
}

/// GEN-75: the slash menu's list comes from a conversation opened without a
/// prompt. Antigravity sends it before answering `session/new`, so an update
/// dropped while that answer is awaited would leave the menu waiting forever.
#[tokio::test]
async fn the_command_list_is_read_from_a_conversation_without_a_prompt() {
    let fixture = Fixture::new("text");
    let skill = fixture
        .workspace()
        .join(".agents/skills/fixture-review/SKILL.md");
    std::fs::create_dir_all(skill.parent().unwrap()).unwrap();
    std::fs::write(&skill, "---\nname: fixture-review\n---\nReview.\n").unwrap();
    let listed = timeout(
        Duration::from_secs(6),
        fixture
            .provider
            .read_command_catalog(fixture.workspace(), None, CatalogCancel::never()),
    )
    .await
    .expect("the list arrives with the conversation")
    .unwrap();
    let names: Vec<_> = listed.iter().map(|entry| entry.name.as_str()).collect();
    assert_eq!(
        names,
        ["fixture-review"],
        "Antigravity's own plan is hidden"
    );
    assert_eq!(
        listed[0].kind,
        bytebite_code_contracts::ProviderCommandKind::Skill
    );
    assert!(
        !fixture.root.join("violation").exists(),
        "no prompt and no unexpected frame reached the agent"
    );
    assert!(closed_conversation(&fixture), "the conversation is closed");
}

fn closed_conversation(fixture: &Fixture) -> bool {
    std::fs::read_to_string(fixture.root.join("received"))
        .unwrap_or_default()
        .lines()
        .filter_map(|line| serde_json::from_str::<serde_json::Value>(line).ok())
        .any(|frame| {
            frame["method"] == "session/close"
                && frame["params"]["sessionId"] == "scripted-session-1"
        })
}

#[tokio::test]
async fn a_conversation_that_lists_nothing_in_time_is_still_closed() {
    let fixture = Fixture::new("no-command-list");
    let read = timeout(
        Duration::from_secs(20),
        fixture
            .provider
            .read_command_catalog(fixture.workspace(), None, CatalogCancel::never()),
    )
    .await
    .expect("the read gives up on its own");
    assert_eq!(
        read,
        Err("Antigravity did not list its commands in time.".into())
    );
    assert!(closed_conversation(&fixture), "the conversation is closed");
}

// GEN-75: quitting stops a slash menu read; its probe conversation is still closed.
#[tokio::test]
async fn a_stopped_list_read_ends_promptly_and_still_closes_its_conversation() {
    let fixture = Fixture::new("no-command-list");
    let (stop, cancel) = CatalogCancel::new();
    let read = fixture
        .provider
        .read_command_catalog(fixture.workspace(), None, cancel);
    let stopping = async {
        while !std::fs::read_to_string(fixture.root.join("received"))
            .unwrap_or_default()
            .contains("session/new")
        {
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        stop.stop();
    };
    let (read, ()) = timeout(Duration::from_secs(4), async {
        tokio::join!(read, stopping)
    })
    .await
    .expect("a stopped read does not wait out the list limit");
    assert_eq!(read, Err("The slash menu read was stopped.".into()));
    assert!(closed_conversation(&fixture), "the conversation is closed");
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
async fn progress_becomes_reasoning_tool_work_tasks_and_context_use() {
    let fixture = Fixture::new("progress");
    let (_controls, events, task) = fixture.start();
    let (events, result) = finish(events, task).await;
    assert_eq!(result, Ok(()));
    assert!(events.iter().any(|event| matches!(
        event,
        ProviderEvent::ItemUpdated { completed: true, item_kind: ItemKind::Reasoning, text, .. }
            if text == "Thinking it over."
    )));
    let read = work(&events, "read-1");
    let (kind, read) = read.last().expect("the read tool call");
    assert_eq!(**kind, ItemKind::Tool);
    assert_eq!(read.title, "Read notes.md");
    assert_eq!(read.output, "# Notes");
    assert_eq!(read.status, WorkStatus::Succeeded);
    let action = read.action.as_ref().unwrap();
    assert_eq!(action.kind, ToolActionKind::Read);
    assert_eq!(action.path.as_deref(), Some("notes.md"));
    let tasks = events
        .iter()
        .find_map(|event| match event {
            ProviderEvent::TasksUpdated { tasks } => Some(tasks),
            _ => None,
        })
        .expect("the plan");
    assert_eq!(
        tasks
            .steps
            .iter()
            .map(|step| (step.text.as_str(), step.status))
            .collect::<Vec<_>>(),
        [
            ("Read the notes", TaskStatus::Completed),
            ("Write the file", TaskStatus::InProgress)
        ]
    );
    assert!(events.iter().any(|event| matches!(
        event,
        ProviderEvent::UsageUpdated { context: Some(context), .. }
            if context.used_tokens == 1200 && context.max_tokens == Some(1_048_576)
    )));
    assert_eq!(replies(&events), ["Done."]);
}

#[tokio::test]
async fn an_allowed_approval_runs_the_edit_and_echoes_the_string_id() {
    let fixture = Fixture::new("approval");
    let (controls, mut events, task) = fixture.start();
    let (earlier, approval) = until(&mut events, |event| {
        matches!(event, ProviderEvent::Approval { .. })
    })
    .await;
    let ProviderEvent::Approval {
        reference,
        item_reference,
        options,
        is_command,
        ..
    } = approval
    else {
        unreachable!()
    };
    assert_eq!(item_reference, "tool-1");
    assert!(!is_command);
    // The always-allow option the agent offered is not shown.
    assert_eq!(
        options
            .iter()
            .map(|option| option.id.as_str())
            .collect::<Vec<_>>(),
        ["allow", "deny"]
    );
    // The edit is on screen before its approval, without a duplicate update
    // when the permission request repeats the same tool call unchanged.
    assert_eq!(work(&earlier, "tool-1").len(), 1);
    let (kind, pending) = *work(&earlier, "tool-1").last().expect("the edit item");
    assert_eq!(*kind, ItemKind::FileChange);
    assert_eq!(pending.status, WorkStatus::Running);
    assert!(!fixture.workspace().join("hello.txt").exists());

    controls
        .send(ProviderControl::Answer {
            reference: reference.clone(),
            option_id: "allow".into(),
            permit: ResponsePermit::default(),
        })
        .unwrap();
    let (events, result) = finish(events, task).await;
    assert_eq!(result, Ok(()));
    assert!(matches!(outcome(&events), Some(Outcome::Completed)));
    assert!(events.iter().any(|event| matches!(
        event,
        ProviderEvent::ResponseSubmitted { reference: submitted } if *submitted == reference
    )));
    assert!(events.iter().any(|event| matches!(
        event,
        ProviderEvent::RequestResolved { reference: resolved } if *resolved == reference
    )));
    let (_, done) = *work(&events, "tool-1").last().unwrap();
    assert_eq!(done.status, WorkStatus::Succeeded);
    assert_eq!(done.changes[0].change, "add");
    assert_eq!(done.changes[0].diff, "hi\n");
    assert_eq!(
        done.action.as_ref().unwrap().path.as_deref(),
        Some("hello.txt")
    );
    assert_eq!(
        std::fs::read_to_string(fixture.workspace().join("hello.txt")).unwrap(),
        "hi\n"
    );
    assert_eq!(replies(&events), ["Wrote hello.txt."]);

    let response = fixture
        .received()
        .into_iter()
        .find(|frame| frame.get("result").is_some())
        .expect("the permission response");
    assert_eq!(response["id"], serde_json::json!("1"));
    assert_eq!(
        response["result"],
        serde_json::json!({"outcome":{"outcome":"selected","optionId":"allow"}})
    );
    assert!(!fixture.violated());
}

#[tokio::test]
async fn a_denied_approval_leaves_the_file_alone_and_echoes_the_number_id() {
    let fixture = Fixture::new("approval-number-id");
    let (controls, mut events, task) = fixture.start();
    let (_, approval) = until(&mut events, |event| {
        matches!(event, ProviderEvent::Approval { .. })
    })
    .await;
    let ProviderEvent::Approval { reference, .. } = approval else {
        unreachable!()
    };
    controls
        .send(ProviderControl::Answer {
            reference,
            option_id: "deny".into(),
            permit: ResponsePermit::default(),
        })
        .unwrap();
    let (events, result) = finish(events, task).await;
    assert_eq!(result, Ok(()));
    assert!(matches!(outcome(&events), Some(Outcome::Completed)));
    let (_, declined) = *work(&events, "tool-1").last().unwrap();
    assert_eq!(declined.status, WorkStatus::Declined);
    assert!(!fixture.workspace().join("hello.txt").exists());
    assert_eq!(replies(&events), ["I did not write the file."]);
    let response = fixture
        .received()
        .into_iter()
        .find(|frame| frame.get("result").is_some())
        .unwrap();
    assert_eq!(response["id"], serde_json::json!(7));
    assert_eq!(response["result"]["outcome"]["optionId"], "deny");
    assert!(!fixture.violated());
}

#[tokio::test]
async fn an_answer_whose_permit_was_revoked_is_never_written() {
    let fixture = Fixture::new("approval");
    let (controls, mut events, task) = fixture.start();
    let (_, approval) = until(&mut events, |event| {
        matches!(event, ProviderEvent::Approval { .. })
    })
    .await;
    let ProviderEvent::Approval { reference, .. } = approval else {
        unreachable!()
    };
    let permit = ResponsePermit::default();
    permit.revoke();
    controls
        .send(ProviderControl::Answer {
            reference,
            option_id: "allow".into(),
            permit,
        })
        .unwrap();
    controls.send(ProviderControl::Interrupt).unwrap();
    let (events, result) = finish(events, task).await;
    assert_eq!(result, Ok(()));
    assert!(matches!(outcome(&events), Some(Outcome::Interrupted)));
    assert!(
        !events
            .iter()
            .any(|event| matches!(event, ProviderEvent::ResponseSubmitted { .. }))
    );
    assert!(!fixture.workspace().join("hello.txt").exists());
}

#[tokio::test]
async fn full_access_allows_once_without_asking() {
    let fixture = Fixture::new("approval");
    let (_controls, events, task) = fixture.start_turn(full_access(), None);
    let (events, result) = finish(events, task).await;
    assert_eq!(result, Ok(()));
    assert!(matches!(outcome(&events), Some(Outcome::Completed)));
    assert!(
        !events
            .iter()
            .any(|event| matches!(event, ProviderEvent::Approval { .. }))
    );
    assert!(fixture.workspace().join("hello.txt").exists());
    // The native mode stays `default`: no mode change is requested.
    let received = fixture.received();
    assert!(
        !received
            .iter()
            .any(|frame| frame["params"]["configId"] == "mode")
    );
    let response = received
        .iter()
        .find(|frame| frame.get("result").is_some())
        .unwrap();
    assert_eq!(response["result"]["outcome"]["optionId"], "allow");
    assert!(!fixture.violated());
}

#[tokio::test]
async fn a_command_approval_shows_the_command_and_its_output() {
    let fixture = Fixture::new("command");
    let (controls, mut events, task) = fixture.start();
    let (_, approval) = until(&mut events, |event| {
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
    controls
        .send(ProviderControl::Answer {
            reference,
            option_id: "allow".into(),
            permit: ResponsePermit::default(),
        })
        .unwrap();
    let (events, result) = finish(events, task).await;
    assert_eq!(result, Ok(()));
    let (kind, command) = *work(&events, "tool-1").last().unwrap();
    assert_eq!(*kind, ItemKind::CommandExecution);
    assert_eq!(command.title, "echo hi");
    assert_eq!(command.output, "hi\n");
    assert_eq!(command.status, WorkStatus::Succeeded);
    assert_eq!(replies(&events), ["The command printed hi."]);
}

/// The first question of a Turn, with its reference.
async fn question(events: &mut Events) -> (String, Vec<bytebite_code_contracts::Question>) {
    let (_, question) = until(events, |event| {
        matches!(event, ProviderEvent::Question { .. })
    })
    .await;
    let ProviderEvent::Question {
        reference,
        questions,
        ..
    } = question
    else {
        unreachable!()
    };
    (reference, questions)
}

#[tokio::test]
async fn a_question_form_is_one_card_answered_under_its_native_keys() {
    let fixture = Fixture::new("question");
    // Full access never answers a question for the user.
    let (controls, mut events, task) = fixture.start_turn(full_access(), None);
    let (reference, questions) = question(&mut events).await;
    assert_eq!(
        questions
            .iter()
            .map(|question| (
                question.prompt.as_str(),
                question.multi_select,
                question.allow_free_text,
                question
                    .options
                    .iter()
                    .map(|option| option.label.as_str())
                    .collect::<Vec<_>>()
            ))
            .collect::<Vec<_>>(),
        [
            ("Which color?", false, true, vec!["Amber", "Blue"]),
            ("Which sizes?", true, true, vec!["Small", "Medium", "Large"]),
        ]
    );
    controls
        .send(ProviderControl::AnswerQuestion {
            reference: reference.clone(),
            answers: vec![
                QuestionAnswer {
                    question_id: questions[0].id.clone(),
                    option_ids: vec![questions[0].options[1].id.clone()],
                    text: String::new(),
                },
                QuestionAnswer {
                    question_id: questions[1].id.clone(),
                    option_ids: vec![
                        questions[1].options[0].id.clone(),
                        questions[1].options[2].id.clone(),
                    ],
                    text: "and XL".into(),
                },
            ],
            permit: ResponsePermit::default(),
        })
        .unwrap();
    let (events, result) = finish(events, task).await;
    assert_eq!(result, Ok(()));
    assert!(matches!(outcome(&events), Some(Outcome::Completed)));
    assert_eq!(
        replies(&events),
        [r#"Answers: {"q1":"2","q2":["1","3"],"q2_other":"and XL"}"#]
    );
    assert!(events.iter().any(|event| matches!(
        event,
        ProviderEvent::RequestResolved { reference: resolved } if *resolved == reference
    )));
    // The client offered to answer forms, and the question is not tool work.
    let received = fixture.received();
    assert_eq!(
        received[0]["params"]["clientCapabilities"]["elicitation"],
        serde_json::json!({"form":{}})
    );
    assert!(work(&events, "call_question_1").is_empty());
    assert!(!fixture.violated());
}

#[tokio::test]
async fn stop_during_a_pending_question_form_cancels_it() {
    let fixture = Fixture::new("question");
    let (controls, mut events, task) = fixture.start();
    question(&mut events).await;
    controls.send(ProviderControl::Interrupt).unwrap();
    let (events, result) = finish(events, task).await;
    assert_eq!(result, Ok(()));
    assert!(matches!(outcome(&events), Some(Outcome::Interrupted)));
    let received = fixture.received();
    let cancel = received
        .iter()
        .position(|frame| frame["method"] == "session/cancel")
        .expect("the cancel");
    assert_eq!(received[cancel + 1]["id"], serde_json::json!("1"));
    assert_eq!(
        received[cancel + 1]["result"],
        serde_json::json!({"action":"cancel"})
    );
    assert!(!fixture.violated());
}

#[tokio::test]
async fn a_question_through_the_permission_method_is_answered_with_the_chosen_option() {
    let fixture = Fixture::new("question-interaction");
    // Full access never answers a question for the user.
    let (controls, mut events, task) = fixture.start_turn(full_access(), None);
    let (_, question) = until(&mut events, |event| {
        matches!(event, ProviderEvent::Question { .. })
    })
    .await;
    let ProviderEvent::Question {
        reference,
        questions,
        ..
    } = question
    else {
        unreachable!()
    };
    assert_eq!(questions.len(), 1);
    assert_eq!(questions[0].prompt, "Which color?");
    assert_eq!(
        questions[0]
            .options
            .iter()
            .map(|option| option.label.as_str())
            .collect::<Vec<_>>(),
        ["Red", "Blue"]
    );
    controls
        .send(ProviderControl::AnswerQuestion {
            reference: reference.clone(),
            answers: vec![QuestionAnswer {
                question_id: questions[0].id.clone(),
                option_ids: vec![questions[0].options[1].id.clone()],
                text: String::new(),
            }],
            permit: ResponsePermit::default(),
        })
        .unwrap();
    let (events, result) = finish(events, task).await;
    assert_eq!(result, Ok(()));
    assert!(matches!(outcome(&events), Some(Outcome::Completed)));
    assert_eq!(replies(&events), ["You chose color-blue."]);
    assert!(events.iter().any(|event| matches!(
        event,
        ProviderEvent::RequestResolved { reference: resolved } if *resolved == reference
    )));
    // A question is not tool work.
    assert!(work(&events, "interaction_1").is_empty());
    assert!(!fixture.violated());
}

#[tokio::test]
async fn stop_during_a_pending_approval_cancels_and_never_allows() {
    let fixture = Fixture::new("approval");
    let (controls, mut events, task) = fixture.start();
    until(&mut events, |event| {
        matches!(event, ProviderEvent::Approval { .. })
    })
    .await;
    controls.send(ProviderControl::Interrupt).unwrap();
    let (events, result) = finish(events, task).await;
    assert_eq!(result, Ok(()));
    assert!(matches!(outcome(&events), Some(Outcome::Interrupted)));
    assert!(!fixture.workspace().join("hello.txt").exists());
    let received = fixture.received();
    let cancel = received
        .iter()
        .position(|frame| frame["method"] == "session/cancel")
        .expect("the cancel");
    let response = &received[cancel + 1];
    assert_eq!(response["id"], serde_json::json!("1"));
    assert_eq!(
        response["result"],
        serde_json::json!({"outcome":{"outcome":"cancelled"}})
    );
    assert!(!fixture.violated());
}

#[tokio::test]
async fn stop_while_agent_exits_on_cancel_still_settles_interrupted() {
    let fixture = Fixture::new("stop-exit-on-cancel");
    let (controls, mut events, task) = fixture.start();
    until(&mut events, |event| {
        matches!(event, ProviderEvent::Approval { .. })
    })
    .await;
    controls.send(ProviderControl::Interrupt).unwrap();
    let (events, result) = finish(events, task).await;
    assert_eq!(result, Ok(()));
    assert!(matches!(outcome(&events), Some(Outcome::Interrupted)));
    assert!(!fixture.workspace().join("hello.txt").exists());
}

#[tokio::test]
async fn stop_during_a_running_command_settles_interrupted() {
    let fixture = Fixture::new("stop-command");
    let (controls, mut events, task) = fixture.start();
    let (_, running) = until(&mut events, |event| {
        matches!(event, ProviderEvent::ItemUpdated { reference, .. } if reference == "tool-1")
    })
    .await;
    assert!(matches!(
        running,
        ProviderEvent::ItemUpdated { completed: false, item_kind: ItemKind::CommandExecution, work: Some(work), .. }
            if work.title == "sleep 15" && work.status == WorkStatus::Running
    ));
    controls.send(ProviderControl::Interrupt).unwrap();
    let (events, result) = finish(events, task).await;
    assert_eq!(result, Ok(()));
    assert!(matches!(outcome(&events), Some(Outcome::Interrupted)));
    assert!(fixture.methods().contains(&"session/cancel".to_owned()));
    // Antigravity fails the command after the cancel, before its result; the
    // command ends interrupted, never left running.
    let last = events
        .iter()
        .rev()
        .find_map(|event| match event {
            ProviderEvent::ItemUpdated {
                completed,
                reference,
                work: Some(work),
                ..
            } if reference == "tool-1" => Some((*completed, work.status)),
            _ => None,
        })
        .expect("the command settles");
    assert_eq!(last, (true, WorkStatus::Interrupted));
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
    assert_eq!(message, "Antigravity ended without a result");
    assert!(detail.as_deref().unwrap().contains("fatal upstream error"));
}

#[tokio::test]
async fn frames_outside_the_protocol_fail_the_turn() {
    for (scenario, problem) in [
        ("malformed", "Antigravity protocol: invalid JSON"),
        ("oversized", "Antigravity protocol frame exceeds 8 MiB"),
    ] {
        let fixture = Fixture::new(scenario);
        let (_controls, events, task) = fixture.start();
        let (events, result) = finish(events, task).await;
        let error = result.expect_err(scenario);
        assert!(error.starts_with(problem), "{scenario}: {error}");
        assert!(outcome(&events).is_none());
    }
}

#[tokio::test]
async fn a_prompt_the_agent_refuses_fails_with_its_message() {
    let fixture = Fixture::new("prompt-error");
    let (_controls, events, task) = fixture.start();
    let (events, result) = finish(events, task).await;
    assert_eq!(result, Ok(()));
    assert!(matches!(
        outcome(&events),
        Some(Outcome::Failed { message, .. }) if message == "Quota exhausted. Resets in 2 hours."
    ));
}

#[tokio::test]
async fn a_refusal_is_a_used_up_quota_without_a_reset() {
    let fixture = Fixture::new("quota");
    let (_controls, events, task) = fixture.start();
    let (events, result) = finish(events, task).await;
    assert_eq!(result, Ok(()));
    let Some(Outcome::Failed { message, limit, .. }) = outcome(&events) else {
        panic!("expected a limited Turn, got {:?}", outcome(&events));
    };
    assert_eq!(
        message,
        "You have reached your Antigravity quota for this period."
    );
    assert_eq!(
        *limit,
        Some(bytebite_code_contracts::TurnLimit { resets_at_ms: None })
    );
}

#[tokio::test]
async fn a_turn_with_no_output_says_so() {
    let fixture = Fixture::new("silent");
    let (_controls, events, task) = fixture.start();
    let (events, result) = finish(events, task).await;
    assert_eq!(result, Ok(()));
    assert!(matches!(outcome(&events), Some(Outcome::Completed)));
    assert!(events.iter().any(|event| matches!(
        event,
        ProviderEvent::ItemUpdated { item_kind: ItemKind::Notice, text, .. }
            if text == "Antigravity completed without a reply."
    )));
}

#[tokio::test]
async fn a_saved_conversation_loads_without_replaying_its_history() {
    let fixture = Fixture::new("text");
    let (_controls, events, task) = fixture.start_turn(None, Some(SESSION.into()));
    let (events, result) = finish(events, task).await;
    assert_eq!(result, Ok(()));
    assert!(matches!(outcome(&events), Some(Outcome::Completed)));
    assert_eq!(replies(&events), ["Resumed. Turn 1."]);
    assert!(
        !format!("{events:?}").contains("REPLAYED"),
        "replayed history reached the Turn"
    );
    let methods = fixture.methods();
    assert!(methods.contains(&"session/load".to_owned()));
    assert!(!methods.contains(&"session/new".to_owned()));
    let load = fixture
        .received()
        .into_iter()
        .find(|frame| frame["method"] == "session/load")
        .unwrap();
    assert_eq!(load["params"]["sessionId"], SESSION);
}

#[tokio::test]
async fn a_missing_conversation_fails_without_opening_a_new_one() {
    let fixture = Fixture::new("missing-conversation");
    let (_controls, events, task) = fixture.start_turn(None, Some("gone".into()));
    let (events, result) = finish(events, task).await;
    assert_eq!(
        result,
        Err("Antigravity could not reopen this conversation: Session not found: gone".into())
    );
    assert!(outcome(&events).is_none());
    let methods = fixture.methods();
    assert!(!methods.contains(&"session/new".to_owned()));
    assert!(!methods.contains(&"session/prompt".to_owned()));
}

#[tokio::test]
async fn a_launch_the_agent_cannot_serve_writes_no_prompt() {
    for (scenario, problem) in [
        ("old-protocol", "speaks protocol version 0"),
        ("no-load-session", "cannot reopen saved conversations"),
        (
            "refused-setting",
            "did not apply model: requested scripted-model",
        ),
    ] {
        let fixture = Fixture::new(scenario);
        let (_controls, events, task) = fixture.start();
        let (_, result) = finish(events, task).await;
        let error = result.expect_err(scenario);
        assert!(error.contains(problem), "{scenario}: {error}");
        assert!(
            !fixture.methods().contains(&"session/prompt".to_owned()),
            "{scenario} wrote a prompt"
        );
    }
}

#[tokio::test]
async fn checks_read_the_version_and_catalog_without_a_conversation() {
    let fixture = Fixture::new("text");
    let availability = fixture
        .provider
        .inspect(fixture.workspace(), None)
        .await
        .unwrap();
    assert_eq!(availability.version, "1.5.20");
    assert_eq!(availability.compatibility, ProviderCompatibility::Supported);
    assert_eq!(
        availability
            .models
            .iter()
            .map(|model| (
                model.id.as_str(),
                model.label.as_str(),
                model.efforts.join(",")
            ))
            .collect::<Vec<_>>(),
        [
            (
                "scripted-model",
                "Scripted Model",
                "low,medium,high".to_string()
            ),
            ("gemini-4-neon", "Gemini 4 Neon", "high,xhigh".to_string())
        ]
    );
    // No ACP process, so no conversation and no login.
    assert_eq!(fixture.launches(), ["--version", "models"]);

    for scenario in ["signed-out", "signed-out-1.6.4"] {
        let signed_out = Fixture::new(scenario);
        let error = signed_out
            .provider
            .inspect_with_version(signed_out.workspace(), None, &mut None)
            .await
            .unwrap_err();
        assert_eq!(
            error.failure,
            bytebite_code_contracts::ProviderCheckFailure::SignedOut
        );
        assert_eq!(
            error.message,
            "Antigravity did not list its models. Sign in to Antigravity in a terminal, then retry."
        );
    }
    let old = Fixture::new("old-version");
    let availability = old.provider.inspect(old.workspace(), None).await.unwrap();
    assert!(matches!(
        availability.compatibility,
        ProviderCompatibility::Unsupported { .. }
    ));
    // An older release warns and still lists its models.
    assert!(!availability.models.is_empty());
}

/// Gemini round 2, 2.3: a child's permission request still open when the prompt ends is
/// answered as cancelled, never left waiting; its child ends with the Turn.
#[tokio::test]
async fn a_childs_open_request_is_cancelled_when_the_prompt_ends() {
    let fixture = Fixture::new("subagent-outlives");
    let (_controls, mut events, task) = fixture.start_turn(
        Some(WorkModes {
            runtime_mode: "auto".into(),
            interaction_mode: InteractionMode::Default,
        }),
        None,
    );
    loop {
        if let ProviderEvent::Terminal { outcome } = next(&mut events).await {
            assert!(matches!(outcome, Outcome::Completed), "{outcome:?}");
            break;
        }
    }
    task.await.unwrap().unwrap();
    let answered = || {
        fixture
            .received()
            .into_iter()
            .find(|frame| frame["id"] == "child-permission")
    };
    let mut answer = answered();
    for _ in 0..100 {
        if answer.is_some() {
            break;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
        answer = answered();
    }
    let answer = answer.expect("the child's request was answered");
    assert_eq!(
        answer["result"]["outcome"]["outcome"], "cancelled",
        "{answer}"
    );
}

/// Gemini round 2, partial #15: a child launching its own child does not split the parent's
/// streaming reply, as no other call of a child does.
#[tokio::test]
async fn a_childs_own_launch_never_splits_the_parents_reply() {
    let fixture = Fixture::new("nested-launch");
    let (_controls, mut events, task) = fixture.start();
    let mut replies = vec![];
    let mut nested = None;
    loop {
        match next(&mut events).await {
            ProviderEvent::ItemUpdated {
                completed: true,
                item_kind: ItemKind::AssistantMessage,
                text,
                ..
            } => replies.push(text),
            ProviderEvent::Subagent { event } if event.reference == "child-7:launch-2" => {
                nested = nested.or(event.parent);
            }
            ProviderEvent::Terminal { .. } => break,
            _ => {}
        }
    }
    task.await.unwrap().unwrap();
    assert_eq!(
        nested.as_deref(),
        Some("launch-1"),
        "the launch is the child's own"
    );
    assert_eq!(replies, ["Part one and part two."]);
}

/// Quit after Stop ends the Turn at once, though Antigravity never answers
/// the cancel: the Stop limit does not hold up shutdown.
#[tokio::test]
async fn quit_after_stop_does_not_wait_for_the_stop_limit() {
    let fixture = Fixture::new("stop-ignored");
    let (controls, mut events, task) = fixture.start();
    until(&mut events, |event| {
        matches!(event, ProviderEvent::ItemUpdated { reference, .. } if reference == "tool-1")
    })
    .await;
    controls.send(ProviderControl::Interrupt).unwrap();
    tokio::time::sleep(std::time::Duration::from_millis(200)).await;
    let quit = std::time::Instant::now();
    controls.send(ProviderControl::Shutdown).unwrap();
    let (events, result) = finish(events, task).await;
    assert!(
        quit.elapsed() < std::time::Duration::from_secs(5),
        "shutdown waited {:?}",
        quit.elapsed()
    );
    assert_eq!(result, Ok(()));
    assert!(outcome(&events).is_none(), "{:?}", outcome(&events));
}

/// An update that repeats what a call already holds leaves the reply that
/// streams around it whole.
#[tokio::test]
async fn a_repeated_tool_update_leaves_the_streaming_reply_whole() {
    let fixture = Fixture::new("redundant-update");
    let (_controls, events, task) = fixture.start();
    let (events, result) = finish(events, task).await;
    assert_eq!(result, Ok(()));
    let replies: Vec<_> = events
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
        .collect();
    assert_eq!(replies, ["Hello"]);
}

/// The compaction's confirmation and how its Turn ends (GEN-73).
async fn compaction_end(events: &mut Events) -> (bool, Outcome) {
    let mut compacted = false;
    loop {
        match next(events).await {
            ProviderEvent::Compacted { .. } => compacted = true,
            ProviderEvent::Terminal { outcome } => return (compacted, outcome),
            _ => {}
        }
    }
}

#[tokio::test]
async fn a_prompt_that_ends_without_a_reply_compacted() {
    let f = Fixture::new("silent");
    let (_controls, mut events, task) = f.start_compaction();
    let (compacted, outcome) = compaction_end(&mut events).await;
    assert!(compacted);
    assert!(matches!(outcome, Outcome::Completed), "{outcome:?}");
    task.await.unwrap().unwrap();
}

#[tokio::test]
async fn a_reply_to_compact_is_a_failed_compaction() {
    let f = Fixture::new("text");
    let (_controls, mut events, task) = f.start_compaction();
    let (compacted, outcome) = compaction_end(&mut events).await;
    assert!(!compacted);
    let Outcome::Failed {
        message, detail, ..
    } = outcome
    else {
        panic!("expected a failure, got {outcome:?}");
    };
    assert_eq!(message, "Antigravity did not compact the conversation.");
    assert_eq!(detail.as_deref(), Some("stopReason: end_turn"));
    task.await.unwrap().unwrap();
}

/// Push app-composed input into the Turn once it is seen running.
async fn push(controls: &Controls, events: &mut Events, text: &str) {
    until(events, |event| {
        matches!(event, ProviderEvent::SteeringReady)
    })
    .await;
    controls
        .send(ProviderControl::Steer {
            attachments: vec![],
            command_id: "push".into(),
            text: text.into(),
            skills: Default::default(),
            permit: SteerPermit::default(),
            origin: bytebite_code_provider::SteerOrigin::App,
        })
        .unwrap();
}

fn receipt(events: &[ProviderEvent]) -> &SteerResult {
    let mut results = events.iter().filter_map(|event| match event {
        ProviderEvent::SteerResult { command_id, result } if command_id == "push" => Some(result),
        _ => None,
    });
    let result = results.next().expect("push receipt");
    assert!(results.next().is_none());
    result
}

fn final_usage(events: &[ProviderEvent]) -> (Option<u32>, Option<u32>) {
    events
        .iter()
        .find_map(|event| match event {
            ProviderEvent::UsageFinalized { usage } => {
                Some((usage.counts.input_tokens, usage.counts.output_tokens))
            }
            _ => None,
        })
        .expect("the Turn's usage")
}

fn prompts(fixture: &Fixture) -> Vec<String> {
    fixture
        .received()
        .iter()
        .filter(|frame| frame["method"] == "session/prompt")
        .map(|frame| {
            frame["params"]["prompt"][0]["text"]
                .as_str()
                .unwrap()
                .to_owned()
        })
        .collect()
}

/// D-79: a second prompt steers the running Turn. The first prompt's early
/// `end_turn` hands the Turn over; it ends with the pushed prompt's response.
#[tokio::test]
async fn a_prompt_pushed_into_a_running_turn_is_taken_without_ending_it() {
    let fixture = Fixture::new("pushed-prompt");
    // The capability is what offers the user's steer in the composer (D-83).
    assert!(fixture.provider.descriptor().capabilities.steering);
    let (controls, mut events, task) = fixture.start();
    push(&controls, &mut events, "The child reported: 4 tests pass.").await;
    let (events, result) = finish(events, task).await;
    assert_eq!(result, Ok(()));
    let result = receipt(&events);
    assert!(matches!(result, SteerResult::Applied), "{result:?}");
    assert!(matches!(outcome(&events), Some(Outcome::Completed)));
    assert_eq!(
        prompts(&fixture),
        ["Hello", "The child reported: 4 tests pass."]
    );
    // The command the first prompt started ran to its end under the second.
    let (_, command) = work(&events, "tool-1").pop().expect("the command settles");
    assert_eq!(command.status, WorkStatus::Succeeded);
    assert_eq!(
        replies(&events),
        ["Noted.", "Read: The child reported: 4 tests pass."]
    );
    // Each prompt's result counts its own part; the Turn's usage is both.
    assert_eq!(final_usage(&events), (Some(1000), Some(140)));
    assert!(!fixture.methods().contains(&"session/cancel".to_owned()));
    assert!(!fixture.violated());
}

#[tokio::test]
async fn a_pushed_prompt_the_agent_refuses_leaves_the_turn_running_as_it_was() {
    let fixture = Fixture::new("pushed-prompt");
    std::fs::write(fixture.root.join("refuse-pushed-prompt"), "").unwrap();
    let (controls, mut events, task) = fixture.start();
    push(&controls, &mut events, "The child reported.").await;
    let (events, result) = finish(events, task).await;
    assert_eq!(result, Ok(()));
    let result = receipt(&events);
    assert!(
        matches!(&result, SteerResult::Rejected { reason }
            if reason.contains("waiting for a permission or question answer")),
        "{result:?}"
    );
    assert!(matches!(outcome(&events), Some(Outcome::Completed)));
    assert_eq!(replies(&events), ["Done."]);
    assert_eq!(final_usage(&events), (Some(500), Some(70)));
}

#[tokio::test]
async fn a_failure_after_handover_fails_the_turn_and_preserves_partial_usage() {
    let fixture = Fixture::new("pushed-prompt");
    std::fs::write(fixture.root.join("fail-after-handover"), "").unwrap();
    let (controls, mut events, task) = fixture.start();
    push(&controls, &mut events, "The child reported.").await;
    let (events, result) = finish(events, task).await;
    assert_eq!(result, Ok(()));
    let result = receipt(&events);
    assert!(matches!(result, SteerResult::Applied), "{result:?}");
    assert!(
        matches!(outcome(&events), Some(Outcome::Failed { message, .. }) if message == "model request failed")
    );
    assert_eq!(final_usage(&events), (Some(500), Some(70)));
    assert!(events.iter().any(|event| matches!(event, ProviderEvent::UsageFinalized {usage} if usage.coverage == bytebite_code_contracts::TurnUsageCoverage::Partial)));
}

#[tokio::test]
async fn losing_the_process_after_handover_keeps_the_previous_usage() {
    let fixture = Fixture::new("pushed-prompt");
    std::fs::write(fixture.root.join("exit-after-handover"), "").unwrap();
    let (controls, mut events, task) = fixture.start();
    push(&controls, &mut events, "First").await;
    let (events, result) = finish(events, task).await;
    assert!(result.is_err() || matches!(outcome(&events), Some(Outcome::Failed { .. })));
    assert!(matches!(receipt(&events), SteerResult::Applied));
    assert_eq!(final_usage(&events), (Some(500), Some(70)));
}

#[tokio::test]
async fn stop_after_a_pushed_prompt_is_confirmed_by_that_prompt() {
    let fixture = Fixture::new("pushed-prompt");
    std::fs::write(fixture.root.join("hold-pushed-prompt"), "").unwrap();
    let (controls, mut events, task) = fixture.start();
    push(&controls, &mut events, "The child reported.").await;
    let (earlier, _) = until(&mut events, |event| {
        matches!(event, ProviderEvent::ItemDelta { .. })
    })
    .await;
    assert!(matches!(receipt(&earlier), SteerResult::Applied));
    controls.send(ProviderControl::Interrupt).unwrap();
    let stopped = std::time::Instant::now();
    let (events, result) = finish(events, task).await;
    assert_eq!(result, Ok(()));
    assert!(matches!(outcome(&events), Some(Outcome::Interrupted)));
    // The pushed prompt's `cancelled` ended the Turn, not the Stop limit.
    assert!(stopped.elapsed() < Duration::from_secs(5));
    let (_, command) = work(&events, "tool-1").pop().expect("the command settles");
    assert_eq!(command.status, WorkStatus::Interrupted);
}

#[tokio::test]
async fn a_second_push_can_steer_the_handed_over_prompt_after_the_receipt_deadline() {
    let fixture = Fixture::new("pushed-prompt");
    std::fs::write(fixture.root.join("second-push"), "").unwrap();
    let (controls, mut events, task) = fixture.start();
    push(&controls, &mut events, "First").await;
    let (earlier, _) = until(&mut events, |event| {
        matches!(event, ProviderEvent::ItemDelta { .. })
    })
    .await;
    assert!(matches!(receipt(&earlier), SteerResult::Applied));
    tokio::time::sleep(Duration::from_millis(5200)).await;
    controls
        .send(ProviderControl::Steer {
            attachments: vec![],
            command_id: "second".into(),
            text: "Second".into(),
            skills: Default::default(),
            permit: SteerPermit::default(),
            origin: bytebite_code_provider::SteerOrigin::User,
        })
        .unwrap();
    let (events, result) = finish(events, task).await;
    assert_eq!(result, Ok(()));
    let receipts: Vec<_> = events
        .iter()
        .filter_map(|event| match event {
            ProviderEvent::SteerResult { command_id, result } => {
                Some((command_id.as_str(), result))
            }
            _ => None,
        })
        .collect();
    assert!(
        matches!(receipts.as_slice(), [("second", SteerResult::Applied)]),
        "{receipts:?}"
    );
    assert_eq!(prompts(&fixture), ["Hello", "First", "Second"]);
    assert_eq!(final_usage(&events), (Some(1500), Some(210)));
    assert!(matches!(outcome(&events), Some(Outcome::Completed)));
}

#[tokio::test]
async fn an_unrelated_session_does_not_open_steering() {
    let fixture = Fixture::new("foreign-update");
    let (_controls, events, task) = fixture.start();
    let (events, result) = finish(events, task).await;
    result.unwrap();
    assert!(
        !events
            .iter()
            .any(|event| matches!(event, ProviderEvent::SteeringReady))
    );
}

#[tokio::test]
async fn a_plan_turn_never_offers_steering() {
    let fixture = Fixture::new("text");
    let (_controls, events, task) = fixture.start_turn(
        Some(WorkModes {
            runtime_mode: "manual".into(),
            interaction_mode: InteractionMode::Plan,
        }),
        None,
    );
    let (events, result) = finish(events, task).await;
    assert_eq!(result, Ok(()));
    assert!(matches!(outcome(&events), Some(Outcome::Completed)));
    assert!(
        !events
            .iter()
            .any(|event| matches!(event, ProviderEvent::SteeringReady))
    );
}

/// Wait for a reusable-runtime Turn to end and return every remaining event.
async fn finish_reusable(
    mut events: Events,
    task: ReusableTask,
) -> (Vec<ProviderEvent>, Result<(), String>, bool) {
    let mut all = vec![];
    while let Some(event) = timeout(Duration::from_secs(15), events.recv())
        .await
        .expect("the Turn did not end")
    {
        all.push(event);
    }
    let (result, reusable) = task.await.unwrap();
    (all, result, reusable)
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

/// The running prompt ends at the model's output limit just as input is pushed
/// into it: nothing hands over, and the agent may run the pushed prompt as a
/// Turn of its own. It is cancelled and drained before the runtime is kept,
/// and the Turn keeps its own result.
#[tokio::test]
async fn a_prompt_pushed_as_the_turn_ends_is_cancelled_before_the_runtime_is_kept() {
    let fixture = Fixture::new("pushed-prompt");
    std::fs::write(fixture.root.join("end-before-handover"), "max_tokens").unwrap();
    let (controls, mut events, task) = fixture.start_reusable();
    push(&controls, &mut events, "The child reported.").await;
    let (events, result, reusable) = finish_reusable(events, task).await;
    assert_eq!(result, Ok(()));
    assert!(reusable, "the drained runtime has no work left");
    assert!(
        matches!(receipt(&events), SteerResult::Uncertain { .. }),
        "{:?}",
        receipt(&events)
    );
    assert!(matches!(outcome(&events), Some(Outcome::Completed)));
    assert_eq!(
        notices(&events),
        ["Antigravity stopped at the model's output limit."]
    );
    // The original prompt's usage; the pushed prompt's cancel adds none.
    assert_eq!(final_usage(&events), (Some(500), Some(70)));
    assert!(fixture.methods().contains(&"session/cancel".to_owned()));
    assert!(!fixture.violated());
}

/// An agent that never answers the pushed prompt cannot keep it running: the
/// Stop limit closes the runtime, and the Turn still settles with its result.
#[tokio::test]
async fn an_unanswered_pushed_prompt_closes_the_runtime_at_the_stop_limit() {
    let fixture = Fixture::new("pushed-prompt");
    std::fs::write(
        fixture.root.join("end-before-handover"),
        "max_turn_requests",
    )
    .unwrap();
    std::fs::write(fixture.root.join("ignore-cancel"), "").unwrap();
    let (controls, mut events, task) = fixture.start_reusable();
    push(&controls, &mut events, "The child reported.").await;
    let started = std::time::Instant::now();
    let (events, result, reusable) = finish_reusable(events, task).await;
    assert_eq!(result, Ok(()));
    assert!(
        !reusable,
        "a runtime that may still run the input is closed"
    );
    assert!(started.elapsed() < Duration::from_secs(14));
    assert!(matches!(receipt(&events), SteerResult::Uncertain { .. }));
    assert!(matches!(outcome(&events), Some(Outcome::Completed)));
    assert_eq!(
        notices(&events),
        ["Antigravity stopped at its limit of model requests for one turn."]
    );
    assert_eq!(final_usage(&events), (Some(500), Some(70)));
}

/// Stop while input pushed into the Turn is unanswered. Whichever prompt
/// answers `cancelled` first, the Turn ends stopped only once both have, and
/// the input's fate is unknown.
#[tokio::test]
async fn stop_with_a_push_in_flight_waits_for_both_prompts_in_either_order() {
    for first in ["original", "pushed"] {
        let fixture = Fixture::new("pushed-prompt");
        std::fs::write(fixture.root.join("stop-with-push-in-flight"), first).unwrap();
        let (controls, mut events, task) = fixture.start_reusable();
        push(&controls, &mut events, "The child reported.").await;
        controls.send(ProviderControl::Interrupt).unwrap();
        let (events, result, reusable) = finish_reusable(events, task).await;
        assert_eq!(result, Ok(()), "{first} first");
        assert!(reusable, "{first} first: both prompts answered");
        assert!(
            matches!(receipt(&events), SteerResult::Uncertain { .. }),
            "{first} first: {:?}",
            receipt(&events)
        );
        assert!(
            matches!(outcome(&events), Some(Outcome::Interrupted)),
            "{first} first"
        );
        assert!(!fixture.violated());
    }
}
