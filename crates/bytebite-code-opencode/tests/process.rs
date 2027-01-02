//! The OpenCode adapter against the scripted peer, through real owned
//! processes: its checks, and Turns over the production ACP client.
use bytebite_code_contracts::{
    CompactionState, InteractionMode, ItemKind, ModelSelection, ProviderCompatibility,
    QuestionAnswer, ToolActionKind, TurnUsageCoverage, TurnUsageSource, WorkModes, WorkStatus,
};
use bytebite_code_opencode::OpenCodeProvider;
use bytebite_code_provider::{
    Provider, ProviderControl, ResponsePermit, RuntimeGeneration, RuntimeLaunch, SteerPermit,
    TurnRequest,
    catalog_cancel::CatalogCancel,
    execution::{RuntimeTurnInput, drive_runtime_turn, run_single_turn},
    protocol::{Outcome, ProviderEvent, SteerResult, SubagentEvent},
};
use bytebite_code_provider_test_support::staged_provider::{
    LaunchField, StagedProvider, scripted_peer,
};
use serde_json::{Value, json};
use std::{path::PathBuf, sync::Arc, time::Duration};
use tokio::{sync::mpsc, time::timeout};

const SESSION: &str = "ses_scripted1";
const FREE_MODEL: &str = "opencode/deepseek-v4.1-flash-free";

type Controls = mpsc::UnboundedSender<ProviderControl>;
type Events = mpsc::UnboundedReceiver<ProviderEvent>;
type Task = tokio::task::JoinHandle<Result<(), String>>;

#[test]
fn only_a_bare_compact_is_a_compaction_and_every_compact_is_the_users() {
    let provider = OpenCodeProvider::new(PathBuf::from("unused"));
    assert!(provider.is_compaction(" /compact ", true));
    assert!(!provider.is_compaction("/compact", false));
    assert!(!provider.is_compaction("/compact focus on errors", true));
    for text in ["/compact", " /compact ", "/compact focus on errors"] {
        assert!(provider.is_user_compaction_command(text, true));
    }
    for text in ["/compactly", "explain /compact", ""] {
        assert!(!provider.is_user_compaction_command(text, true));
    }
}

struct Fixture {
    root: tempfile::TempDir,
    provider: Arc<OpenCodeProvider>,
}

impl Fixture {
    fn new(scenario: &str) -> Self {
        let root = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(root.path().join("workspace")).unwrap();
        let peer = std::env::var_os("BYTEBITE_CODE_TEST_OPENCODE").map_or_else(
            || scripted_peer("bytebite-code-scripted-opencode"),
            PathBuf::from,
        );
        let executable = StagedProvider::new(peer)
            .variable("BYTEBITE_CODE_OPENCODE_SCENARIO", scenario)
            .variable("BYTEBITE_CODE_OPENCODE_CONTROL_DIR", root.path())
            .record(root.path().join("launches"), ' ', [LaunchField::Arguments])
            .stage(root.path(), "opencode");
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

    fn start_turn(
        &self,
        work_modes: Option<WorkModes>,
        conversation_reference: Option<String>,
        selection: Option<ModelSelection>,
    ) -> (Controls, Events, Task) {
        let (controls, control_receiver) = mpsc::unbounded_channel();
        let (event_sender, events) = mpsc::unbounded_channel();
        let (launch, request) = self.turn_input(work_modes, conversation_reference, selection);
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

    fn turn_input(
        &self,
        work_modes: Option<WorkModes>,
        conversation_reference: Option<String>,
        selection: Option<ModelSelection>,
    ) -> (RuntimeLaunch, TurnRequest) {
        let model_selection = selection.unwrap_or(ModelSelection {
            provider: "opencode".into(),
            model: FREE_MODEL.into(),
            effort: None,
            modes: vec![],
        });
        let launch = RuntimeLaunch {
            fork: None,
            reviewed_transcript: None,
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
            compaction: false,
        };
        (launch, request)
    }
}

fn modes(runtime_mode: &str, interaction_mode: InteractionMode) -> WorkModes {
    WorkModes {
        runtime_mode: runtime_mode.into(),
        interaction_mode,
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

#[tokio::test]
async fn a_first_turn_launches_without_rules_and_streams_one_reply() {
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

    // Full access passes no rules of its own and reads none of the user's;
    // no OpenCode file is written.
    assert_eq!(fixture.launches(), ["--version", "acp"]);
    assert_eq!(fixture.launch_values(), [Value::Null]);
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

/// Plan and native Auto stay unavailable. Switching launch policies
/// requires a new process even on a resumed conversation.
#[tokio::test]
async fn manual_and_full_access_require_different_launches() {
    for (runtime_mode, interaction_mode) in [
        ("manual", InteractionMode::Plan),
        ("auto", InteractionMode::Default),
        ("accept-edits", InteractionMode::Default),
        ("full-access", InteractionMode::Plan),
    ] {
        let fixture = Fixture::new("text");
        let (_controls, events, task) =
            fixture.start_turn(Some(modes(runtime_mode, interaction_mode)), None, None);
        let (_, result) = finish(events, task).await;
        assert_eq!(
            result,
            Err(if interaction_mode == InteractionMode::Plan {
                "OpenCode does not support Plan"
            } else {
                "Unsupported OpenCode permission mode"
            }
            .into()),
            "{runtime_mode}"
        );
        assert!(fixture.launches().is_empty(), "{runtime_mode}");
    }
    let fixture = Fixture::new("text");
    let (_controls, events, task) = fixture.start_turn(
        Some(modes("full-access", InteractionMode::Default)),
        None,
        None,
    );
    let (events, result) = finish(events, task).await;
    assert_eq!(result, Ok(()));
    assert!(matches!(outcome(&events), Some(Outcome::Completed)));
    assert_eq!(fixture.prompted()[0]["mode"], "build");

    let key = |runtime_mode: &str, interaction_mode| {
        fixture.provider.runtime_reuse_key(&RuntimeLaunch {
            fork: None,
            reviewed_transcript: None,
            provider_instance: "opencode".into(),
            generation: RuntimeGeneration::next(),
            model_selection: ModelSelection {
                provider: "opencode".into(),
                model: FREE_MODEL.into(),
                effort: None,
                modes: vec![],
            },
            work_modes: Some(modes(runtime_mode, interaction_mode)),
            workspace: fixture.workspace(),
            conversation_reference: None,
            runtime_registry: None,
            agent_endpoint: None,
        })
    };
    let full_access = key("full-access", InteractionMode::Default);
    assert!(full_access.is_some());
    let manual = key("manual", InteractionMode::Default);
    assert!(manual.is_some());
    assert_ne!(manual, full_access);
    assert_eq!(key("full-access", InteractionMode::Plan), None);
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

/// A compaction OpenCode starts itself splits the answer around its own row
/// and never decides how the Turn ends.
#[tokio::test]
async fn a_compaction_inside_a_turn_keeps_its_place_and_the_turn_goes_on() {
    for (scenario, end) in [
        ("compact-inline", CompactionState::Completed),
        ("compact-inline-failed", CompactionState::Failed),
    ] {
        let fixture = Fixture::new(scenario);
        let (_controls, events, task) = fixture.start();
        let (events, result) = finish(events, task).await;
        assert_eq!(result, Ok(()), "{scenario}");
        assert!(matches!(outcome(&events), Some(Outcome::Completed)));
        assert_eq!(replies(&events), ["Before.", "After."], "{scenario}");
        let reported: Vec<_> = events
            .iter()
            .enumerate()
            .filter_map(|(index, event)| match event {
                ProviderEvent::InlineCompaction { reference, state } => {
                    Some((index, reference.as_str(), *state))
                }
                _ => None,
            })
            .collect();
        let [(start, first, running), (_, second, settled)] = reported[..] else {
            panic!("{scenario}: {reported:?}");
        };
        assert_eq!(first, second);
        assert_eq!((running, settled), (CompactionState::Running, end));
        // The first part is finished before the row, so the rest starts a new one.
        assert!(events[..start].iter().any(|event| matches!(event,
            ProviderEvent::ItemUpdated { completed: true, text, .. } if text == "Before.")));
    }
}

/// A failure OpenCode never announced shows no row, so it splits no answer.
#[tokio::test]
async fn a_compaction_that_only_fails_leaves_the_answer_whole() {
    let fixture = Fixture::new("compact-inline-unstarted");
    let (_controls, events, task) = fixture.start();
    let (events, result) = finish(events, task).await;
    assert_eq!(result, Ok(()));
    assert!(matches!(outcome(&events), Some(Outcome::Completed)));
    assert_eq!(replies(&events), ["Before.After."]);
}

/// GEN-73: OpenCode's own marker settles a compaction, never the prompt's
/// end alone.
#[tokio::test]
async fn a_compaction_ends_as_opencode_marks_it() {
    for (scenario, failure) in [
        ("compact", None),
        ("compact-failed", Some("The model is overloaded.")),
        (
            "compact-unmarked",
            Some("OpenCode did not compact the conversation."),
        ),
    ] {
        let fixture = Fixture::new(scenario);
        let (launch, mut request) = fixture.turn_input(None, None, None);
        request.text = "/compact".into();
        request.compaction = true;
        let (_controls, control_receiver) = mpsc::unbounded_channel();
        let (sender, events) = mpsc::unbounded_channel();
        let provider = fixture.provider.clone();
        let task = tokio::spawn(async move {
            run_single_turn(provider.as_ref(), launch, request, control_receiver, sender)
                .await
                .1
        });
        let (events, result) = finish(events, task).await;
        assert_eq!(result, Ok(()), "{scenario}");
        let compacted = events
            .iter()
            .any(|event| matches!(event, ProviderEvent::Compacted { .. }));
        assert_eq!(compacted, failure.is_none(), "{scenario}");
        let failed = events.iter().find_map(|event| match event {
            ProviderEvent::Terminal {
                outcome: Outcome::Failed { message, .. },
            } => Some(message.as_str()),
            _ => None,
        });
        assert_eq!(failed, failure, "{scenario}");
    }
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

/// The user's ask rules still send a request for the edit and the command,
/// which Full access answers itself.
#[tokio::test]
async fn full_access_answers_every_approval_once_without_asking() {
    let fixture = Fixture::new("edit-and-command");
    let (_controls, events, task) = fixture.start();
    let (events, result) = finish(events, task).await;
    assert_eq!(result, Ok(()));
    assert!(matches!(outcome(&events), Some(Outcome::Completed)));
    assert!(
        !events
            .iter()
            .any(|event| matches!(event, ProviderEvent::Approval { .. }))
    );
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
    assert_eq!(replies(&events), ["Wrote the file and ran the command."]);
    let allowed = |id| json!({"jsonrpc":"2.0","id":id,"result":{"outcome":{"outcome":"selected","optionId":"once"}}});
    assert_eq!(fixture.responses(), [allowed(0), allowed(1)]);
    let (kind, command) = *work(&events, "call_shell_1").last().unwrap();
    assert_eq!(*kind, ItemKind::CommandExecution);
    assert_eq!(command.output, "hi\n");
    assert_eq!(fixture.violation(), None);
}

#[tokio::test]
async fn a_question_form_is_one_card_answered_under_its_native_keys() {
    let fixture = Fixture::new("question");
    // Full access never answers a question for the user.
    let (controls, mut events, task) = fixture.start();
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
    assert_eq!(questions[0].header.as_deref(), Some("Color"));
    assert_eq!(questions[0].options[0].description.as_deref(), Some("Warm"));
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
    let (_, asked) = until(&mut events, |event| {
        matches!(event, ProviderEvent::Question { .. })
    })
    .await;
    let ProviderEvent::Question { reference, .. } = asked else {
        unreachable!()
    };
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

/// Stop sends `session/cancel`; OpenCode withdraws its open question, which
/// gets no answer, and ends the prompt `cancelled`.
#[tokio::test]
async fn stop_during_a_question_writes_no_answer() {
    {
        let scenario = "stop-question";
        let fixture = Fixture::new(scenario);
        let (controls, mut events, task) = fixture.start();
        let (_, asked) = until(&mut events, |event| {
            matches!(event, ProviderEvent::Question { .. })
        })
        .await;
        let ProviderEvent::Question { reference, .. } = asked else {
            unreachable!()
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
        None,
        None,
        Some(ModelSelection {
            provider: "opencode".into(),
            model: FREE_MODEL.into(),
            effort: Some("low".into()),
            modes: vec![],
        }),
    );
    let (events, result) = finish(events, task).await;
    assert_eq!(result, Ok(()));
    assert!(matches!(outcome(&events), Some(Outcome::Completed)));
    assert_eq!(
        fixture.settings(),
        [format!("model={FREE_MODEL}"), "effort=low".into()]
    );
    assert_eq!(
        fixture.prompted(),
        [json!({"model": FREE_MODEL, "effort": "low", "mode": "build"})]
    );
}

#[tokio::test]
async fn a_launch_the_agent_cannot_serve_writes_no_prompt() {
    let big_pickle = ModelSelection {
        provider: "opencode".into(),
        model: "opencode/big-pickle".into(),
        effort: Some("low".into()),
        modes: vec![],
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

// The install-folder half links the staged provider in under its Unix name.
#[cfg(unix)]
#[tokio::test]
async fn a_missing_executable_names_the_folders_searched() {
    let root = tempfile::tempdir().unwrap();
    let home = root.path().join("home");
    let on_path = root.path().join("bin");
    let system = root.path().join("system");
    let provider = OpenCodeProvider::installed(bytebite_code_opencode::ExecutableSearch::new(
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

/// A large setup lists more than an ordinary probe's 64 KiB of models; checks
/// still read them whole, while the version keeps the ordinary bound.
#[tokio::test]
async fn model_listings_over_64_kib_are_read() {
    let fixture = Fixture::new("large-listings");
    let availability = fixture
        .provider
        .inspect(fixture.workspace(), None)
        .await
        .unwrap();
    assert_eq!(availability.models.len(), 3003);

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
/// row. The child's thought, command, request and reply are its own, a child
/// it starts is its child, and nothing a child says joins the parent's reply,
/// also when an update naming the child arrives as the conversation's own.
#[tokio::test]
async fn a_subagent_is_a_child_whose_work_and_request_are_its_own() {
    use bytebite_code_contracts::SubagentState;
    let fixture = Fixture::new("subagent");
    let (_controls, events, task) = fixture.start();
    let (events, result) = finish(events, task).await;
    assert_eq!(result, Ok(()));
    assert!(matches!(outcome(&events), Some(Outcome::Completed)));
    // The child's request is answered on its own id, as Full access answers
    // every request, and never shown.
    assert!(!events.iter().any(|event| matches!(event,
        ProviderEvent::Child { event, .. } if matches!(**event, ProviderEvent::Approval { .. }))));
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
    use bytebite_code_contracts::SubagentState;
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

/// OpenCode's cancel ends the prompt but not a working child (observed with
/// 2.4.5), so Stop with a child working closes the process instead (D-76):
/// the child ends stopped, its running call interrupted, before the Turn
/// ends interrupted with its runtime closing; no cancel is sent.
#[tokio::test]
async fn stop_with_a_child_working_ends_it_and_closes_the_process() {
    use bytebite_code_contracts::SubagentState;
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
    let stopped = events
        .iter()
        .position(|event| {
            matches!(event, ProviderEvent::Subagent { event }
            if event.reference == "ses_child1" && event.state == Some(SubagentState::Stopped))
        })
        .expect("the child ends stopped");
    let terminal = events
        .iter()
        .position(|event| matches!(event, ProviderEvent::Terminal { .. }))
        .unwrap();
    assert!(stopped < terminal, "ended before the Turn");
    let command = child_work(&events, "ses_child1")
        .into_iter()
        .filter_map(|event| match event {
            ProviderEvent::ItemUpdated {
                reference,
                completed,
                work: Some(work),
                ..
            } if reference == "ses_child1:call_c1" => Some((*completed, work.status)),
            _ => None,
        })
        .next_back();
    assert_eq!(command, Some((true, WorkStatus::Interrupted)));
    assert!(
        !subagents(&events)
            .iter()
            .any(|report| report.background == Some(true)),
        "a stopped child is no background work"
    );
    assert!(!fixture.methods().contains(&"session/cancel".to_owned()));
    assert!(
        !format!("{events:?}").contains("slept"),
        "the child's later work never arrived"
    );
}

/// A child still working when its Turn completes is carried by a background
/// task of kind `agent`, named by the child, so the engine keeps its runtime
/// open while it works (D-76).
#[tokio::test]
async fn a_child_working_at_its_turns_end_is_carried_by_an_agent_task() {
    use bytebite_code_contracts::BackgroundTaskKind;
    use bytebite_code_provider::background_task::BackgroundEvent;
    let fixture = Fixture::new("subagent-background");
    let (_controls, events, task) = fixture.start();
    let (events, result) = finish(events, task).await;
    assert_eq!(result, Ok(()));
    assert!(matches!(outcome(&events), Some(Outcome::Completed)));
    let observed: Vec<_> = events
        .iter()
        .filter_map(|event| match event {
            ProviderEvent::BackgroundTask {
                event: BackgroundEvent::Observed(task),
            } => Some(task),
            _ => None,
        })
        .collect();
    assert_eq!(observed.len(), 1, "{observed:?}");
    assert_eq!(observed[0].id, "ses_child1");
    assert_eq!(observed[0].item_reference.as_deref(), Some("ses_child1"));
    assert_eq!(observed[0].kind, BackgroundTaskKind::Agent);
    assert_eq!(observed[0].label, "Echo probe");
}

/// Whether any report made a child background work or a task carry it.
fn carried(events: &[ProviderEvent]) -> bool {
    use bytebite_code_provider::background_task::BackgroundEvent;
    events.iter().any(|event| {
        matches!(
            event,
            ProviderEvent::BackgroundTask {
                event: BackgroundEvent::Observed(_)
            }
        ) || matches!(event, ProviderEvent::Subagent { event } if event.background == Some(true))
    })
}

/// A Turn that fails takes its children with its process: none is carried
/// as background work by a task the closing runtime could never hold
/// (GEN-302, sixth outside review).
#[tokio::test]
async fn a_child_of_a_failed_turn_is_not_carried_past_it() {
    let fixture = Fixture::new("subagent-crash");
    let (_controls, events, task) = fixture.start();
    let (events, result) = finish(events, task).await;
    assert_eq!(result, Ok(()));
    assert!(matches!(outcome(&events), Some(Outcome::Failed { .. })));
    assert!(!subagents(&events).is_empty(), "the child was recorded");
    assert!(!carried(&events), "{events:?}");
}

/// Stop with no child open cancels the prompt; a child created before the
/// cancelled result outlives the cancel, so the Stop ends it and closes the
/// process as for a child open at Stop (D-76; GEN-302, sixth outside
/// review).
#[tokio::test]
async fn a_child_created_after_the_cancel_still_ends_with_the_stop() {
    use bytebite_code_contracts::SubagentState;
    let fixture = Fixture::new("subagent-after-cancel");
    let (controls, mut events, task) = fixture.start();
    until(&mut events, |event| {
        matches!(event, ProviderEvent::ItemUpdated { reference, .. } if reference == "call_tool_1")
    })
    .await;
    controls.send(ProviderControl::Interrupt).unwrap();
    let (events, result) = finish(events, task).await;
    assert_eq!(result, Ok(()));
    assert!(matches!(outcome(&events), Some(Outcome::Interrupted)));
    assert!(fixture.methods().contains(&"session/cancel".to_owned()));
    assert!(
        subagents(&events)
            .iter()
            .any(|report| report.reference == "ses_child1"
                && report.state == Some(SubagentState::Stopped)),
        "the child ends stopped"
    );
    assert!(!carried(&events), "{events:?}");
}

/// The names of every slash menu list the Turn reported, in order.
fn listed(events: &[ProviderEvent]) -> Vec<Vec<String>> {
    events
        .iter()
        .filter_map(|event| match event {
            ProviderEvent::CommandsChanged {
                entries: Some(entries),
            } => Some(entries.iter().map(|entry| entry.name.clone()).collect()),
            _ => None,
        })
        .collect()
}

/// The conversation methods the slash menu read sent, in order.
fn removed(fixture: &Fixture) -> Vec<String> {
    fixture
        .received()
        .iter()
        .filter(|frame| {
            ["session/close", "session/delete"].contains(&frame["method"].as_str().unwrap_or(""))
                && frame["params"]["sessionId"] == SESSION
        })
        .map(|frame| frame["method"].as_str().unwrap().to_owned())
        .collect()
}

/// GEN-302 slice 6: the slash menu's list comes from a conversation opened
/// without a prompt, which is then closed and deleted, so OpenCode's own list
/// of conversations keeps nothing of the read. Every entry is a command,
/// Skills included, since OpenCode does not say which are.
#[tokio::test]
async fn the_command_list_is_read_from_a_conversation_it_then_removes() {
    let fixture = Fixture::new("text");
    let listed = timeout(
        Duration::from_secs(10),
        fixture
            .provider
            .read_command_catalog(fixture.workspace(), None, CatalogCancel::never()),
    )
    .await
    .expect("the list arrives with the conversation")
    .unwrap();
    let names: Vec<_> = listed.iter().map(|entry| entry.name.as_str()).collect();
    assert_eq!(names, ["init", "review", "compact", "probe-skill"]);
    assert!(
        listed
            .iter()
            .all(|entry| entry.kind == bytebite_code_contracts::ProviderCommandKind::Command)
    );
    assert_eq!(
        listed[2].description.as_deref(),
        Some("Compact the session")
    );
    assert_eq!(
        fixture.methods(),
        [
            "initialize",
            "session/new",
            "session/close",
            "session/delete"
        ],
        "no prompt and no setting reached the agent"
    );
    assert_eq!(fixture.launches(), ["acp"]);
    assert_eq!(fixture.violation(), None);
}

#[tokio::test]
async fn a_conversation_that_lists_nothing_in_time_is_still_removed() {
    let fixture = Fixture::new("no-command-list");
    let read = timeout(
        Duration::from_secs(30),
        fixture
            .provider
            .read_command_catalog(fixture.workspace(), None, CatalogCancel::never()),
    )
    .await
    .expect("the read gives up on its own");
    assert_eq!(
        read,
        Err("OpenCode did not list its commands in time.".into())
    );
    assert_eq!(removed(&fixture), ["session/close", "session/delete"]);
}

/// Quitting stops a slash menu read; its conversation is still removed.
#[tokio::test]
async fn a_stopped_list_read_ends_promptly_and_still_removes_its_conversation() {
    let fixture = Fixture::new("no-command-list");
    let (stop, cancel) = CatalogCancel::new();
    let read = fixture
        .provider
        .read_command_catalog(fixture.workspace(), None, cancel);
    let stopping = async {
        while !fixture
            .methods()
            .iter()
            .any(|method| method == "session/new")
        {
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        stop.stop();
    };
    let (read, ()) = timeout(Duration::from_secs(5), async {
        tokio::join!(read, stopping)
    })
    .await
    .expect("a stopped read does not wait out the list limit");
    assert_eq!(read, Err("The slash menu read was stopped.".into()));
    assert_eq!(removed(&fixture), ["session/close", "session/delete"]);
}

/// A read stopped before it starts launches nothing, so it can open no
/// conversation (GEN-302, sixth outside review).
#[tokio::test]
async fn a_list_read_stopped_before_it_starts_launches_nothing() {
    let fixture = Fixture::new("text");
    let (stop, cancel) = CatalogCancel::new();
    stop.stop();
    let read = fixture
        .provider
        .read_command_catalog(fixture.workspace(), None, cancel)
        .await;
    assert_eq!(read, Err("The slash menu read was stopped.".into()));
    assert!(fixture.methods().is_empty(), "{:?}", fixture.methods());
}

/// Quit waits 2 s for a stopped list read before it ends it. A stopped read
/// ends inside that wait even when OpenCode is slow to remove its
/// conversation, so it is never cut off half way (GEN-302, sixth outside
/// review).
#[tokio::test]
async fn a_stopped_list_read_ends_inside_quits_wait_however_slow_the_removal() {
    let fixture = Fixture::new("slow-remove");
    let (stop, cancel) = CatalogCancel::new();
    let read = fixture
        .provider
        .read_command_catalog(fixture.workspace(), None, cancel);
    let stopping = async {
        while !fixture
            .methods()
            .iter()
            .any(|method| method == "session/new")
        {
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        stop.stop();
        std::time::Instant::now()
    };
    let (read, stopped) = timeout(Duration::from_secs(10), async {
        tokio::join!(read, stopping)
    })
    .await
    .expect("the read ends");
    let took = stopped.elapsed();
    assert_eq!(read, Err("The slash menu read was stopped.".into()));
    assert!(took < Duration::from_secs(2), "took {took:?}");
}

/// A running runtime passes on each list its conversation reports: the one
/// OpenCode sends when the conversation opens and one that changes during
/// the Turn.
#[tokio::test]
async fn a_runtime_reports_the_list_as_its_conversation_changes_it() {
    let fixture = Fixture::new("commands-changed");
    let (_controls, events, task) = fixture.start();
    let (events, result) = finish(events, task).await;
    result.unwrap();
    assert!(matches!(outcome(&events), Some(Outcome::Completed)));
    let base = ["init", "review", "compact", "probe-skill"].map(String::from);
    let mut during = base.to_vec();
    during.push("during-turn".into());
    assert_eq!(listed(&events), [base.to_vec(), during]);
}

fn steer(command_id: &str, text: &str) -> (ProviderControl, SteerPermit) {
    let permit = SteerPermit::default();
    let control = ProviderControl::Steer {
        attachments: vec![],
        command_id: command_id.into(),
        text: text.into(),
        skills: vec![],
        permit: permit.clone(),
        origin: bytebite_code_provider::SteerOrigin::User,
    };
    (control, permit)
}

fn steer_result(event: &ProviderEvent, command: &str) -> Option<SteerResult> {
    match event {
        ProviderEvent::SteerResult { command_id, result } if command_id == command => {
            Some(result.clone())
        }
        _ => None,
    }
}

/// The `_session/steering` requests the peer received.
fn steers(fixture: &Fixture) -> Vec<Value> {
    fixture
        .received()
        .into_iter()
        .filter(|frame| frame["method"] == "_session/steering")
        .collect()
}

/// D-79: input into a running prompt goes as `_session/steering`, never a
/// second prompt, and the prompt's own response still ends the Turn.
#[tokio::test]
async fn a_steer_into_a_running_prompt_is_injected_and_the_prompt_ends_the_turn() {
    let fixture = Fixture::new("steer");
    // The capability is what offers the user's steer in the composer (D-83).
    assert!(fixture.provider.descriptor().capabilities.steering);
    let (controls, mut events, task) = fixture.start();
    until(&mut events, |event| {
        matches!(event, ProviderEvent::SteeringReady)
    })
    .await;
    controls
        .send(steer("s1", "Also check the tests.").0)
        .unwrap();
    let (_, result) = until(&mut events, |event| steer_result(event, "s1").is_some()).await;
    assert!(matches!(
        steer_result(&result, "s1"),
        Some(SteerResult::Applied)
    ));
    let (events, result) = finish(events, task).await;
    assert_eq!(result, Ok(()));
    assert!(matches!(outcome(&events), Some(Outcome::Completed)));
    assert_eq!(replies(&events), vec!["Noted: Also check the tests."]);
    let sent = steers(&fixture);
    assert_eq!(sent.len(), 1);
    assert_eq!(
        sent[0]["params"],
        json!({"sessionId": SESSION,
               "prompt": [{"type": "text", "text": "Also check the tests."}]})
    );
    assert_eq!(
        fixture
            .methods()
            .iter()
            .filter(|method| *method == "session/prompt")
            .count(),
        1
    );
    assert_eq!(fixture.violation(), None);
}

/// A steer OpenCode refuses is Rejected naming its outcome, and a steer
/// whose permit Stop revoked first is Rejected unsent; the Turn goes on.
#[tokio::test]
async fn a_refused_or_revoked_steer_is_rejected() {
    let fixture = Fixture::new("steer");
    let (controls, mut events, task) = fixture.start();
    until(&mut events, |event| {
        matches!(event, ProviderEvent::SteeringReady)
    })
    .await;
    let (revoked, permit) = steer("s0", "never sent");
    assert!(permit.revoke_before_submit());
    controls.send(revoked).unwrap();
    let (_, result) = until(&mut events, |event| steer_result(event, "s0").is_some()).await;
    assert!(matches!(
        steer_result(&result, "s0"),
        Some(SteerResult::Rejected { .. })
    ));
    controls.send(steer("s1", "refuse this").0).unwrap();
    let (_, result) = until(&mut events, |event| steer_result(event, "s1").is_some()).await;
    assert!(matches!(
        steer_result(&result, "s1"),
        Some(SteerResult::Rejected { reason }) if reason.contains("promptRequired")
    ));
    controls.send(ProviderControl::Interrupt).unwrap();
    let (events, result) = finish(events, task).await;
    assert_eq!(result, Ok(()));
    assert!(matches!(outcome(&events), Some(Outcome::Interrupted)));
    let sent = steers(&fixture);
    assert_eq!(sent.len(), 1, "only the live permit's steer is written");
    assert_eq!(sent[0]["params"]["prompt"][0]["text"], "refuse this");
    assert_eq!(fixture.violation(), None);
}

#[tokio::test]
async fn an_opencode_steer_can_be_refused_after_its_prompt_ends() {
    let fixture = Fixture::new("steer");
    let (controls, mut events, task) = fixture.start();
    until(&mut events, |event| {
        matches!(event, ProviderEvent::SteeringReady)
    })
    .await;
    controls.send(steer("s1", "refuse after prompt").0).unwrap();
    let (events, result) = finish(events, task).await;
    assert_eq!(result, Ok(()));
    assert!(matches!(outcome(&events), Some(Outcome::Completed)));
    let steer_index = events.iter().position(|event| {
        matches!(
            steer_result(event, "s1"),
            Some(SteerResult::Rejected { reason }) if reason.contains("promptRequired")
        )
    });
    let terminal_index = events
        .iter()
        .position(|event| matches!(event, ProviderEvent::Terminal { .. }));
    let steer_index = steer_index.expect("the refusal must survive the earlier prompt result");
    assert!(steer_index < terminal_index.unwrap());
    assert_eq!(steers(&fixture).len(), 1);
    assert_eq!(fixture.prompted().len(), 1);
    assert_eq!(fixture.violation(), None);
}

#[tokio::test]
async fn a_finished_prompt_rejects_new_steers_and_bounds_a_missing_receipt() {
    let fixture = Fixture::new("steer");
    let (controls, mut events, task) = fixture.start();
    until(&mut events, |event| {
        matches!(event, ProviderEvent::SteeringReady)
    })
    .await;
    let started = tokio::time::Instant::now();
    controls.send(steer("s1", "end without receipt").0).unwrap();
    until(&mut events, |event| {
        matches!(event, ProviderEvent::ItemUpdated {
            completed: true,
            item_kind: ItemKind::AssistantMessage,
            text,
            ..
        } if text == "Original prompt finished.")
    })
    .await;
    controls.send(ProviderControl::Interrupt).unwrap();
    controls.send(steer("s2", "must not be sent").0).unwrap();
    let (events, result) = finish(events, task).await;
    assert_eq!(result, Ok(()));
    assert!((Duration::from_secs(4)..Duration::from_secs(9)).contains(&started.elapsed()));
    assert!(matches!(outcome(&events), Some(Outcome::Completed)));
    assert!(events.iter().any(|event| {
        matches!(
            steer_result(event, "s1"),
            Some(SteerResult::Uncertain { .. })
        )
    }));
    assert!(events.iter().any(|event| {
        matches!(
            steer_result(event, "s2"),
            Some(SteerResult::Rejected { .. })
        )
    }));
    assert_eq!(steers(&fixture).len(), 1);
    assert!(
        !fixture
            .received()
            .iter()
            .any(|frame| frame["method"] == "session/cancel")
    );
}

#[tokio::test]
async fn a_finished_prompt_keeps_its_outcome_if_the_steer_connection_closes() {
    let fixture = Fixture::new("steer");
    let (controls, mut events, task) = fixture.start();
    until(&mut events, |event| {
        matches!(event, ProviderEvent::SteeringReady)
    })
    .await;
    controls
        .send(steer("s1", "disconnect after prompt").0)
        .unwrap();
    let (events, result) = finish(events, task).await;
    assert_eq!(result, Ok(()));
    assert!(matches!(outcome(&events), Some(Outcome::Completed)));
    assert!(events.iter().any(|event| {
        matches!(event, ProviderEvent::UsageFinalized { usage } if usage.counts.input_tokens == Some(550))
    }));
    assert_eq!(steers(&fixture).len(), 1);
    assert_eq!(fixture.prompted().len(), 1);
}

#[tokio::test]
async fn a_late_steer_retires_the_attachment_only_when_its_outcome_is_uncertain() {
    let mut reuse_mismatch = Vec::new();
    for (text, expected_reusable) in [
        ("refuse after prompt", true),
        ("start turn after prompt", false),
        ("end without receipt", false),
    ] {
        let fixture = Fixture::new("steer");
        let (launch, request) = fixture.turn_input(None, None, None);
        let (controls, receiver) = mpsc::unbounded_channel();
        let (sender, mut events) = mpsc::unbounded_channel();
        let mut runtime = fixture
            .provider
            .open_runtime(launch, &sender)
            .await
            .unwrap();
        // The single-Turn helper always closes. Exercise the real
        // attachment driver's reuse decision for subsequent Turns.
        let ((), (end, reusable)) = tokio::join!(
            async {
                until(&mut events, |event| {
                    matches!(event, ProviderEvent::SteeringReady)
                })
                .await;
                controls.send(steer("s1", text).0).unwrap();
                let (_, receipt) =
                    until(&mut events, |event| steer_result(event, "s1").is_some()).await;
                assert!(match steer_result(&receipt, "s1") {
                    Some(SteerResult::Rejected { .. }) => expected_reusable,
                    Some(SteerResult::Uncertain { .. }) => !expected_reusable,
                    _ => false,
                });
            },
            drive_runtime_turn(
                runtime.as_mut(),
                true,
                RuntimeTurnInput::Prompt(Box::new(request)),
                receiver,
                std::future::pending(),
                &sender,
            ),
        );
        runtime.close().await.unwrap();
        let end = end.unwrap().unwrap();
        assert!(matches!(end.outcome, Outcome::Completed), "{text}");
        assert_eq!(end.usage.unwrap().counts.input_tokens, Some(550));
        if reusable != expected_reusable {
            reuse_mismatch.push(text);
        }
        assert_eq!(fixture.prompted().len(), 1, "{text}");
        assert_eq!(steers(&fixture).len(), 1, "{text}");
        assert_eq!(fixture.violation(), None, "{text}");
    }
    assert!(
        reuse_mismatch.is_empty(),
        "Incorrect runtime reuse: {reuse_mismatch:?}"
    );
}

/// A steer OpenCode never answers is Uncertain after the receipt deadline,
/// and the Turn is unaffected.
#[tokio::test]
async fn an_unanswered_steer_is_uncertain_after_the_deadline() {
    let fixture = Fixture::new("steer");
    let (controls, mut events, task) = fixture.start();
    until(&mut events, |event| {
        matches!(event, ProviderEvent::SteeringReady)
    })
    .await;
    controls.send(steer("s1", "ignore me").0).unwrap();
    let sent = tokio::time::Instant::now();
    let (_, result) = until(&mut events, |event| steer_result(event, "s1").is_some()).await;
    assert!(sent.elapsed() >= Duration::from_secs(4));
    assert!(matches!(
        steer_result(&result, "s1"),
        Some(SteerResult::Uncertain { .. })
    ));
    controls.send(ProviderControl::Interrupt).unwrap();
    let (events, result) = finish(events, task).await;
    assert_eq!(result, Ok(()));
    assert!(matches!(outcome(&events), Some(Outcome::Interrupted)));
    assert_eq!(fixture.violation(), None);
}

/// An agent that does not advertise `_session/steering` never opens
/// steering, and a steer sent anyway is Rejected without a write.
#[tokio::test]
async fn an_agent_without_the_extension_never_opens_steering() {
    let fixture = Fixture::new("no-steering");
    let (controls, mut events, task) = fixture.start();
    let (earlier, _) = until(&mut events, |event| {
        matches!(event, ProviderEvent::ItemUpdated { reference, .. } if reference == "call_tool_1")
    })
    .await;
    controls
        .send(steer("s1", "Also check the tests.").0)
        .unwrap();
    let (before, result) = until(&mut events, |event| steer_result(event, "s1").is_some()).await;
    assert!(matches!(
        steer_result(&result, "s1"),
        Some(SteerResult::Rejected { .. })
    ));
    controls.send(ProviderControl::Interrupt).unwrap();
    let (rest, result) = finish(events, task).await;
    assert_eq!(result, Ok(()));
    assert!(
        !earlier
            .iter()
            .chain(&before)
            .chain(&rest)
            .any(|event| matches!(event, ProviderEvent::SteeringReady))
    );
    assert!(
        earlier
            .iter()
            .any(|event| matches!(event, ProviderEvent::SteeringUnavailable))
    );
    assert!(steers(&fixture).is_empty());
    assert_eq!(fixture.violation(), None);
}

#[tokio::test]
async fn manual_waits_for_an_edit_and_command_and_does_not_persist_grants() {
    let fixture = Fixture::new("edit-and-command");
    let (controls, mut events, task) =
        fixture.start_turn(Some(modes("manual", InteractionMode::Default)), None, None);
    for command in [false, true] {
        let (_, event) = until(&mut events, |e| matches!(e, ProviderEvent::Approval { .. })).await;
        let ProviderEvent::Approval {
            reference,
            options,
            is_command,
            ..
        } = event
        else {
            unreachable!()
        };
        assert_eq!(command, is_command);
        assert_eq!(
            options.iter().map(|o| o.id.as_str()).collect::<Vec<_>>(),
            ["allow", "deny"]
        );
        assert_eq!(fixture.workspace().join("hello.txt").exists(), command);
        controls
            .send(ProviderControl::Answer {
                reference,
                option_id: "allow".into(),
                permit: ResponsePermit::default(),
            })
            .unwrap();
    }
    let (events, result) = finish(events, task).await;
    assert_eq!(result, Ok(()));
    assert!(matches!(outcome(&events), Some(Outcome::Completed)));
    assert_eq!(
        fixture.launch_values()[0]["agents"]["build"]["permissions"],
        json!([
           {"action":"edit","resource":"*","effect":"ask"},{"action":"shell","resource":"*","effect":"ask"}
        ])
    );
    assert_eq!(fixture.responses().len(), 2);
    assert_eq!(fixture.violation(), None);
}

#[tokio::test]
async fn changed_manual_policy_prevents_the_first_prompt() {
    let fixture = Fixture::new("policy-changed");
    let (_controls, events, task) =
        fixture.start_turn(Some(modes("manual", InteractionMode::Default)), None, None);
    let (_, result) = finish(events, task).await;
    assert!(result.unwrap_err().contains("permissions changed"));
    assert_eq!(fixture.launch_values().len(), 1);
    assert!(fixture.prompted().is_empty());
}

#[tokio::test]
async fn read_only_child_permissions_are_declined_in_the_childs_work() {
    let fixture = Fixture::new("subagent-denied");
    let (_controls, events, task) = fixture.start_turn(
        Some(modes("read-only", InteractionMode::Default)),
        None,
        None,
    );
    let (events, result) = finish(events, task).await;
    result.unwrap();
    assert_eq!(fixture.violation(), None);
    let work = child_work(&events, "ses_child1");
    assert!(work.iter().any(|event| matches!(event, ProviderEvent::ItemUpdated { completed:true, work:Some(work), .. } if work.status == WorkStatus::Declined)), "{work:?}");
}

#[tokio::test]
async fn read_only_refuses_a_write_without_a_card() {
    let fixture = Fixture::new("approval");
    let (_controls, events, task) = fixture.start_turn(
        Some(modes("read-only", InteractionMode::Default)),
        None,
        None,
    );
    let (events, result) = finish(events, task).await;
    result.unwrap();
    assert!(
        !events
            .iter()
            .any(|e| matches!(e, ProviderEvent::Approval { .. }))
    );
    assert!(!fixture.workspace().join("hello.txt").exists());
    assert_eq!(
        fixture.responses()[0]["result"]["outcome"]["optionId"],
        "reject"
    );
    assert_eq!(fixture.violation(), None);
}

#[tokio::test]
async fn denying_a_manual_edit_leaves_the_file_untouched() {
    let fixture = Fixture::new("approval");
    let (controls, mut events, task) =
        fixture.start_turn(Some(modes("manual", InteractionMode::Default)), None, None);
    let (_, event) = until(&mut events, |e| matches!(e, ProviderEvent::Approval { .. })).await;
    let ProviderEvent::Approval { reference, .. } = event else {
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
    assert!(matches!(outcome(&events), Some(Outcome::Interrupted)));
    assert!(!fixture.workspace().join("hello.txt").exists());
    assert_eq!(
        fixture.responses()[0]["result"]["outcome"]["optionId"],
        "reject"
    );
    assert_eq!(fixture.violation(), None);
}
