//! The agent endpoint's tools against the real engine (GEN-300): each call
//! passes the gate and the answer as the endpoint makes them, with scripted
//! peers whose Turns are held working until a test releases them.
use super::agent_credentials::{TestEndpoint, this_process};
use super::*;
use async_trait::async_trait;
use bytebite_code_contracts::agent_calls::{
    AGENT_RESULT_BYTES, AgentCall, AgentCallFailure, AgentErrorCode, AgentMessageRole, AgentReply,
    AgentSessionRead, AgentSessionStatus, AgentStart, AgentStop, AgentStopResult, AgentWait,
    ReadSessionCall, StartSessionCall, StopSessionCall, WaitCall,
};
use bytebite_code_contracts::{ApprovalOptionKind, Command, TurnStatus};
use bytebite_code_provider::execution::RuntimeReuseKey;
use bytebite_code_provider::{AgentEndpointGrant, ProviderRuntime, TurnEnd};
use std::collections::HashMap;
use std::sync::Mutex;
use std::time::Duration;
use tokio::sync::Notify;

static ENDPOINT: std::sync::LazyLock<TestEndpoint> = std::sync::LazyLock::new(TestEndpoint::bind);
/// The listener a relaunched app binds, on another port.
static RELAUNCHED: std::sync::LazyLock<TestEndpoint> = std::sync::LazyLock::new(TestEndpoint::bind);

/// A prompt starting with this is held working until released or stopped.
const HOLD: &str = "hold:";
/// A held prompt starting with this also accepts guidance, as a Codex Turn
/// does, and applies every steer it receives.
const STEERABLE: &str = "hold:steerable";
/// A steerable prompt starting with this takes each steer and never answers.
const SILENT: &str = "hold:steerable-silent";
/// A steerable prompt starting with this refuses each steer.
const REFUSING: &str = "hold:steerable-refusing";
/// A steerable prompt starting with this takes each steer and applies the
/// oldest one it has not answered whenever `Script::answer_steer` is called.
const DEFERRED: &str = "hold:steerable-deferred";
/// A steerable prompt starting with this takes each steer and reports it
/// unconfirmed while the Turn still works.
const UNSURE: &str = "hold:steerable-unsure";
/// A prompt starting with this asks as `hold:asking` does, in a Turn that
/// takes steering.
const ASKING_STEERABLE: &str = "hold:asking-steerable";
/// A prompt starting with this replies `partial work`, then fails.
const FAIL: &str = "fail:";
/// A held prompt starting with this first reports a running read of
/// `src/lib.rs`, then asks to run `cargo test`; an answer resolves it.
const ASKING: &str = "hold:asking";
/// A prompt starting with this asks which crate to test, a choice or the
/// user's own words, and completes replying with the answer once one comes.
const QUESTION: &str = "question:";
/// How a delegated child's Request notice to its parent's agent begins; held
/// as a `hold:` prompt is while `Script::hold_notices` is set.
const NOTICE: &str = "[ByteBite Code] Your delegated task ";
/// A prompt that reports a context large enough for idle compaction.
const LARGE_CONTEXT: &str = "large context";

#[derive(Clone, Copy, PartialEq, Eq)]
enum DeliveryRace {
    Settings,
    LeadingWake,
    WakeAtWrite,
    PromptAtWrite,
    AfterWrite,
}

#[derive(Default)]
struct Script {
    grants: Mutex<HashMap<RuntimeGeneration, AgentEndpointGrant>>,
    prompts: Mutex<Vec<(RuntimeGeneration, String)>>,
    releases: Mutex<HashMap<String, Arc<Notify>>>,
    /// When set, the next version check waits for `probe_release`.
    hold_probe: std::sync::atomic::AtomicBool,
    // Stop or fail after the queue committed but before the peer takes input.
    block_delivery: std::sync::atomic::AtomicBool,
    /// The next delivery holds after the peer takes input, before reporting work.
    hold_delivery_after_write: std::sync::atomic::AtomicBool,
    delivery_race: Mutex<Option<DeliveryRace>>,
    delivery_entered: Notify,
    fail_delivery: Notify,
    limit_delivery: Notify,
    /// Whether the peer asks for a provider check, which lists its models.
    checked: bool,
    probe_entered: Notify,
    probe_release: Notify,
    /// The first message of every title generation that started.
    titles: Mutex<Vec<String>>,
    /// The text of every steer a steerable Turn applied.
    steers: Mutex<Vec<String>>,
    /// Whether each of those steers was marked as the app's own text.
    app_composed_steers: Mutex<Vec<bool>>,
    /// Every answer a peer took for a Request: the option chosen, or the
    /// answers to a question.
    answers: Mutex<Vec<String>>,
    /// A runtime mode the first instance no longer offers, as OpenCode
    /// dropped all but Full access (D-76).
    dropped_mode: Option<&'static str>,
    /// Whether the first instance's default modes are in Plan.
    plan_by_default: std::sync::atomic::AtomicBool,
    /// Whether a child's Request notice is held working until released.
    hold_notices: std::sync::atomic::AtomicBool,
    /// The seconds the peer holds one agent endpoint call open; 0 for the
    /// default.
    call_seconds: std::sync::atomic::AtomicU32,
    /// Where the instances keep `first.json` and `second.json` (GEN-386).
    extensions: Mutex<Option<std::path::PathBuf>>,
    server_sign_ins: Mutex<Vec<String>>,
}

impl Script {
    fn release_of(&self, prompt: &str) -> Arc<Notify> {
        self.releases
            .lock()
            .unwrap()
            .entry(prompt.to_string())
            .or_default()
            .clone()
    }

    /// Let the held Turn of `prompt` complete.
    fn release(&self, prompt: &str) {
        self.release_of(prompt).notify_one();
    }

    /// Let the `DEFERRED` Turn of `prompt` apply its oldest unanswered steer.
    fn answer_steer(&self, prompt: &str) {
        self.release_of(&format!("{prompt}#steer")).notify_one();
    }

    /// The credential of the attachment that received `prompt`.
    fn token(&self, prompt: &str) -> String {
        let generation = self
            .prompts
            .lock()
            .unwrap()
            .iter()
            .find(|(_, text)| text == prompt)
            .map(|(generation, _)| *generation)
            .expect("peer received prompt");
        self.grants.lock().unwrap()[&generation]
            .authorization
            .strip_prefix("Bearer ")
            .expect("a bearer credential")
            .to_string()
    }
}

/// The second instance offers two runtime modes and no Plan, other efforts,
/// and like Claude Code and Antigravity refuses a Turn without an effort.
#[derive(Clone)]
struct Peer(Arc<Script>, bool);

#[async_trait]
impl Provider for Peer {
    fn for_turn(&self) -> Arc<dyn Provider> {
        Arc::new(self.clone())
    }

    fn extension_home(&self) -> Option<std::path::PathBuf> {
        self.0.extensions.lock().unwrap().clone()
    }

    fn extension_sources(&self) -> &'static [bytebite_code_provider::extensions::ExtensionSource] {
        extension_proposals_tests::sources(self.1)
    }

    fn signs_in_to_servers(&self) -> bool {
        self.0.extensions.lock().unwrap().is_some()
    }

    async fn sign_in_to_server(
        &self,
        _: &std::path::Path,
        name: &str,
        _: bytebite_code_provider::sign_in::SignInRequest,
    ) -> Result<(), String> {
        self.0.server_sign_ins.lock().unwrap().push(name.into());
        Ok(())
    }

    fn is_compaction(&self, text: &str, only_text: bool) -> bool {
        only_text && text == "/compact"
    }

    fn runtime_reuse_key(&self, _: &RuntimeLaunch) -> Option<RuntimeReuseKey> {
        Some(RuntimeReuseKey::default())
    }

    fn agent_call_seconds(&self) -> u32 {
        match self
            .0
            .call_seconds
            .load(std::sync::atomic::Ordering::Relaxed)
        {
            0 => bytebite_code_contracts::agent_calls::AGENT_WAIT_MAX_SECONDS,
            seconds => seconds,
        }
    }

    /// Three runtime modes, one per permission level, and Plan; the second
    /// instance has no mode at the middle level and no Plan.
    fn work_mode_catalog(&self) -> Option<WorkModeCatalog> {
        let levels: &[(&str, PermissionLevel)] = if self.1 {
            &[
                ("ask", PermissionLevel::ReadOnly),
                ("auto", PermissionLevel::FullAccess),
            ]
        } else {
            &[
                ("safe", PermissionLevel::ReadOnly),
                ("manual", PermissionLevel::ApprovalRequired),
                ("edits", PermissionLevel::Auto),
                ("full", PermissionLevel::FullAccess),
            ]
        };
        let mut default_modes = modes(levels[0].0);
        if !self.1
            && self
                .0
                .plan_by_default
                .load(std::sync::atomic::Ordering::Relaxed)
        {
            default_modes.interaction_mode = InteractionMode::Plan;
        }
        Some(WorkModeCatalog {
            plan_runtime_label: None,
            default_modes,
            runtime_modes: levels
                .iter()
                .copied()
                .filter(|(id, _)| self.0.dropped_mode != Some(*id))
                .map(|(id, level)| WorkModeInfo {
                    id: id.into(),
                    label: id.into(),
                    description: id.into(),
                    warning: false,
                    level,
                })
                .collect(),
            supports_plan: !self.1,
        })
    }

    fn descriptor(&self) -> bytebite_code_provider::ProviderDescriptor {
        bytebite_code_provider::ProviderDescriptor {
            name: "Peer".into(),
            requires_setup: self.0.checked,
            runtime_mode: "Peer-defined".into(),
            capabilities: bytebite_code_contracts::ProviderCapabilities {
                title_generation: Some(true),
                continuation: true,
                ..Default::default()
            },
        }
    }

    /// Records that a title generation started and never finishes, so its
    /// job stays with its Session; a first message naming its title with
    /// `named:` is titled so at once.
    async fn generate_title(
        &self,
        request: bytebite_code_provider::title::TitleRequest,
    ) -> Result<String, String> {
        let named = request
            .first_message
            .split_once("named:")
            .map(|(_, title)| title.to_string());
        self.0.titles.lock().unwrap().push(request.first_message);
        match named {
            Some(title) => Ok(title),
            None => std::future::pending().await,
        }
    }

    async fn inspect(
        &self,
        _: PathBuf,
        _: Option<Arc<dyn RuntimeRegistry>>,
    ) -> Result<ProviderAvailability, String> {
        let model = |id: &str, efforts: &[&str]| ModelInfo {
            id: id.into(),
            label: id.into(),
            efforts: efforts.iter().map(|effort| effort.to_string()).collect(),
            default_effort: efforts.first().unwrap_or(&"").to_string(),
            is_default: id == "model-a",
            modes: vec![],
            source: None,
        };
        Ok(ProviderAvailability {
            executable: "peer".into(),
            version: "1.0.0".into(),
            compatibility: Default::default(),
            title_unavailable_reason: None,
            models: vec![
                model(
                    "model-a",
                    if self.1 {
                        &["medium", "high"]
                    } else {
                        &["low", "high"]
                    },
                ),
                model("model-b", &[]),
            ],
        })
    }

    async fn prepare_version_owned(
        self: Arc<Self>,
        _: PathBuf,
        _: Option<Arc<dyn RuntimeRegistry>>,
    ) -> Result<Option<ProviderVersion>, String> {
        if self
            .0
            .hold_probe
            .swap(false, std::sync::atomic::Ordering::SeqCst)
        {
            self.0.probe_entered.notify_one();
            self.0.probe_release.notified().await;
        }
        Ok(None)
    }

    async fn open_runtime(
        &self,
        launch: RuntimeLaunch,
        events: &mpsc::UnboundedSender<ProviderEvent>,
    ) -> Result<Box<dyn ProviderRuntime + '_>, String> {
        if self.1 && launch.model_selection.effort.is_none() {
            return Err("Peer requires an explicit effort".into());
        }
        if launch.conversation_reference.is_none() {
            events
                .send(ProviderEvent::ConversationConfirmed { reference: id() })
                .unwrap();
        }
        if let Some(grant) = launch.agent_endpoint {
            grant.origin.bind(this_process());
            self.0
                .grants
                .lock()
                .unwrap()
                .insert(launch.generation, grant);
        }
        Ok(Box::new(Connection {
            generation: launch.generation,
            script: self.0.clone(),
        }))
    }
}

fn modes(runtime_mode: &str) -> WorkModes {
    WorkModes {
        runtime_mode: runtime_mode.into(),
        interaction_mode: InteractionMode::Default,
    }
}

struct Connection {
    generation: RuntimeGeneration,
    script: Arc<Script>,
}

impl Connection {
    fn launch_child(events: &mpsc::UnboundedSender<ProviderEvent>) {
        let _ = events.send(ProviderEvent::Subagent {
            event: bytebite_code_provider::protocol::SubagentEvent {
                reference: "spawn-1".into(),
                title: Some("Native check".into()),
                state: Some(bytebite_code_contracts::SubagentState::Running),
                ..Default::default()
            },
        });
    }
}

#[async_trait]
impl ProviderRuntime for Connection {
    async fn apply_followup_settings(
        &mut self,
        request: &TurnRequest,
        _: &mut mpsc::UnboundedReceiver<ProviderControl>,
        events: &mpsc::UnboundedSender<ProviderEvent>,
    ) -> Result<bytebite_code_provider::execution::FollowupSettings, String> {
        if request.text.starts_with("[ByteBite Code] Delegated task ")
            && *self.script.delivery_race.lock().unwrap() == Some(DeliveryRace::Settings)
        {
            Self::launch_child(events);
            return Err("lost during settings".into());
        }
        Ok(bytebite_code_provider::execution::FollowupSettings::Ready)
    }

    async fn send_turn(
        &mut self,
        request: TurnRequest,
        controls: &mut mpsc::UnboundedReceiver<ProviderControl>,
        events: &mpsc::UnboundedSender<ProviderEvent>,
    ) -> Result<Option<TurnEnd>, String> {
        let race = self.script.delivery_race.lock().unwrap().take();
        if race == Some(DeliveryRace::LeadingWake) {
            let _ = events.send(ProviderEvent::AwaitingPrompt);
            let _ = events.send(ProviderEvent::LeadingContinuation {
                observed_at: std::time::Instant::now(),
            });
            let _ = events.send(ProviderEvent::TextCompleted {
                text: "Earlier work".into(),
            });
            Self::launch_child(events);
            return Err("lost before writing".into());
        }
        if (request.text.starts_with("[ByteBite Code] Delegated task ")
            || request.text.starts_with(NOTICE))
            && self
                .script
                .block_delivery
                .swap(false, std::sync::atomic::Ordering::SeqCst)
        {
            self.script.delivery_entered.notify_one();
            tokio::select! {
                _ = self.script.limit_delivery.notified() => return Ok(Some(Outcome::Failed {
                    message: "quota".into(), detail: None, limit: Some(Default::default()),
                }.into())),
                _ = self.script.fail_delivery.notified() => return Err("failed before writing".into()),
                _ = controls.recv() => return Ok(Some(Outcome::Interrupted.into())),
            }
        }
        self.script
            .prompts
            .lock()
            .unwrap()
            .push((self.generation, request.text.clone()));
        if request.compaction {
            let _ = events.send(ProviderEvent::Compacted {
                tokens_before: None,
                tokens_after: Some(40_000),
            });
            return Ok(Some(Outcome::Completed.into()));
        }
        if request.text == LARGE_CONTEXT {
            let _ = events.send(ProviderEvent::UsageUpdated {
                usage: None,
                context: Some(bytebite_code_contracts::TurnContextUsage {
                    used_tokens: 245_000,
                    max_tokens: Some(1_000_000),
                    prompt_cache_minutes: None,
                }),
            });
        }
        if matches!(
            race,
            Some(DeliveryRace::WakeAtWrite | DeliveryRace::PromptAtWrite)
        ) {
            let _ = events.send(ProviderEvent::PossibleWake);
            Self::launch_child(events);
            if race == Some(DeliveryRace::WakeAtWrite) {
                let _ = events.send(ProviderEvent::AwaitingPrompt);
            }
            let _ = events.send(ProviderEvent::ModelResolved {
                model: request.model_selection.model.clone(),
            });
            return Err("disconnected after init".into());
        }
        if race == Some(DeliveryRace::AfterWrite) {
            Self::launch_child(events);
            return Err("disconnected after spawn".into());
        }
        if request
            .text
            .starts_with("[ByteBite Code] This may repeat a result")
        {
            let _ = events.send(ProviderEvent::ModelResolved {
                model: request.model_selection.model.clone(),
            });
        }
        if request.text.starts_with(NOTICE) {
            let _ = events.send(ProviderEvent::Text {
                text: "Considering request".into(),
            });
        }
        if request.text.starts_with(STEERABLE) || request.text.starts_with(ASKING_STEERABLE) {
            let _ = events.send(ProviderEvent::SteeringReady);
        }
        if request.text.starts_with(ASKING) {
            let _ = events.send(ProviderEvent::ItemUpdated {
                completed: false,
                reference: "read".into(),
                item_kind: ItemKind::Tool,
                text: String::new(),
                work: Some(WorkItem {
                    title: "Read src/lib.rs".into(),
                    status: WorkStatus::Running,
                    output: String::new(),
                    output_dropped_bytes: 0,
                    changes: vec![],
                    action: None,
                }),
            });
            let _ = events.send(ProviderEvent::Approval {
                reference: "approval".into(),
                item_reference: String::new(),
                title: "Run this command?".into(),
                subject: request
                    .text
                    .strip_prefix("hold:asking command ")
                    .unwrap_or("cargo test")
                    .into(),
                is_command: true,
                reason: String::new(),
                scope: "workspace".into(),
                details: String::new(),
                options: vec![
                    ApprovalOption {
                        id: "allow".into(),
                        label: "Allow".into(),
                        detail: String::new(),
                        kind: Some(ApprovalOptionKind::AllowOnce),
                    },
                    ApprovalOption {
                        id: "deny".into(),
                        label: "Deny".into(),
                        detail: String::new(),
                        kind: Some(ApprovalOptionKind::Deny),
                    },
                    ApprovalOption {
                        id: "always".into(),
                        label: "Allow always".into(),
                        detail: String::new(),
                        kind: None,
                    },
                ],
            });
        }
        if request.text.starts_with(QUESTION) {
            let _ = events.send(ProviderEvent::Question {
                reference: "question".into(),
                title: "Peer question".into(),
                questions: vec![bytebite_code_contracts::Question {
                    id: "crate".into(),
                    header: Some("Crate".into()),
                    prompt: "Which crate should I test?".into(),
                    options: if request.text == "question: oversized" {
                        (0..40)
                            .map(|i| bytebite_code_contracts::QuestionOption {
                                id: i.to_string(),
                                label: format!("Choice {i}"),
                                description: Some("a".repeat(490)),
                            })
                            .collect()
                    } else {
                        vec![bytebite_code_contracts::QuestionOption {
                            id: "engine".into(),
                            label: "bytebite-code-engine".into(),
                            description: None,
                        }]
                    },
                    multi_select: false,
                    allow_free_text: true,
                    optional: false,
                }],
            });
            while let Some(control) = controls.recv().await {
                match control {
                    ProviderControl::Interrupt => return Ok(Some(Outcome::Interrupted.into())),
                    ProviderControl::AnswerQuestion {
                        reference,
                        answers,
                        permit,
                    } if permit.try_submit() => {
                        let answer = answers
                            .iter()
                            .map(|answer| format!("{}{}", answer.option_ids.join(","), answer.text))
                            .collect::<Vec<_>>()
                            .join(";");
                        self.script.answers.lock().unwrap().push(answer.clone());
                        let _ = events.send(ProviderEvent::ResponseSubmitted {
                            reference: reference.clone(),
                        });
                        let _ = events.send(ProviderEvent::RequestResolved { reference });
                        let _ = events.send(ProviderEvent::TextCompleted {
                            text: format!("tested {answer}"),
                        });
                        return Ok(Some(Outcome::Completed.into()));
                    }
                    _ => {}
                }
            }
            return Ok(Some(Outcome::Interrupted.into()));
        }
        if request.text.starts_with("hold:stream-") {
            self.script
                .release_of(&format!("{}#stream", request.text))
                .notified()
                .await;
            for part in 0..32 {
                let _ = events.send(ProviderEvent::Text {
                    text: format!("{part} "),
                });
            }
            self.script.release(&format!("{}#sent", request.text));
        }
        if request.text.starts_with(HOLD)
            || (request.text.starts_with("[ByteBite Code] Delegated task ")
                && self
                    .script
                    .hold_delivery_after_write
                    .swap(false, std::sync::atomic::Ordering::SeqCst))
            || (request.text.starts_with(NOTICE)
                && self
                    .script
                    .hold_notices
                    .load(std::sync::atomic::Ordering::Relaxed))
        {
            let release = self.script.release_of(&request.text);
            let answer = self.script.release_of(&format!("{}#steer", request.text));
            let mut unanswered = std::collections::VecDeque::new();
            loop {
                tokio::select! {
                    _ = release.notified() => break,
                    _ = answer.notified(), if !unanswered.is_empty() => {
                        let command_id = unanswered.pop_front().unwrap();
                        let _ = events.send(ProviderEvent::SteerResult {
                            command_id,
                            result: bytebite_code_provider::protocol::SteerResult::Applied,
                        });
                    }
                    control = controls.recv() => match control {
                        Some(ProviderControl::Interrupt) | None => {
                            return Ok(Some(Outcome::Interrupted.into()));
                        }
                        Some(ProviderControl::Steer { command_id, text, permit, origin, .. })
                            if permit.try_submit() =>
                        {
                            self.script.steers.lock().unwrap().push(text);
                            self.script.app_composed_steers.lock().unwrap().push(origin == bytebite_code_provider::SteerOrigin::App);
                            if request.text.starts_with(SILENT) {
                                continue;
                            }
                            if request.text.starts_with(DEFERRED) {
                                unanswered.push_back(command_id);
                                continue;
                            }
                            let result = if request.text.starts_with("hold:steerable-late") {
                                bytebite_code_provider::protocol::SteerResult::StartedNextTurn {
                                    previous_usage: None,
                                }
                            } else if request.text.starts_with(REFUSING) {
                                bytebite_code_provider::protocol::SteerResult::Rejected {
                                    reason: "no active turn".into(),
                                }
                            } else if request.text.starts_with(UNSURE) {
                                unanswered.push_back(command_id.clone());
                                bytebite_code_provider::protocol::SteerResult::Uncertain {
                                    reason: "no answer in time".into(),
                                }
                            } else {
                                bytebite_code_provider::protocol::SteerResult::Applied
                            };
                            let _ = events.send(ProviderEvent::SteerResult { command_id, result });
                        }
                        Some(ProviderControl::Answer { reference, option_id, permit })
                            if permit.try_submit() =>
                        {
                            self.script.answers.lock().unwrap().push(option_id);
                            let _ = events.send(ProviderEvent::ResponseSubmitted {
                                reference: reference.clone(),
                            });
                            let _ = events.send(ProviderEvent::RequestResolved { reference });
                        }
                        Some(_) => {}
                    },
                }
            }
        }
        if request.text == "large result" {
            let _ = events.send(ProviderEvent::TextCompleted {
                text: "x".repeat(15_998),
            });
            return Ok(Some(Outcome::Completed.into()));
        }
        if request.text.starts_with(FAIL) {
            let _ = events.send(ProviderEvent::TextCompleted {
                text: "partial work".into(),
            });
            return Ok(Some(
                Outcome::Failed {
                    message: format!("failed on {}", request.text),
                    detail: None,
                    limit: (request.text == "fail:future reset").then(|| TurnLimit {
                        resets_at_ms: Some(now() + 60_000.0),
                    }),
                }
                .into(),
            ));
        }
        let _ = events.send(ProviderEvent::TextCompleted {
            text: format!("reply to {}", request.text),
        });
        Ok(Some(Outcome::Completed.into()))
    }

    async fn wait_for_exit(&mut self) -> String {
        std::future::pending().await
    }

    async fn close(self: Box<Self>) -> Result<(), String> {
        Ok(())
    }
}

struct Fixture {
    engine: Engine,
    script: Arc<Script>,
    /// The listener this app instance bound.
    endpoint: &'static TestEndpoint,
    _workspace: Option<tempfile::TempDir>,
}

fn fixture() -> Fixture {
    let workspace = tempfile::tempdir().unwrap();
    fixture_in(workspace.path(), None).keeping(workspace)
}

/// A fixture whose two instances pass their provider checks, with history
/// on disk.
async fn checked_fixture() -> (Fixture, tempfile::TempDir) {
    let store = tempfile::tempdir().unwrap();
    let workspace = tempfile::tempdir().unwrap();
    let fixture = fixture_in(workspace.path(), Some(store.path())).keeping(workspace);
    fixture.checked().await;
    (fixture, store)
}

/// Two instances of the scripted peer, with history in `store` when given.
fn fixture_in(workspace: &std::path::Path, store: Option<&std::path::Path>) -> Fixture {
    fixture_on(workspace, store, &ENDPOINT)
}

/// As `fixture_in`, with the agent endpoint listening on `endpoint`.
fn fixture_on(
    workspace: &std::path::Path,
    store: Option<&std::path::Path>,
    endpoint: &'static TestEndpoint,
) -> Fixture {
    fixture_offering(workspace, store, endpoint, None)
}

/// As `fixture_on`, with the first instance no longer offering `dropped_mode`.
fn fixture_offering(
    workspace: &std::path::Path,
    store: Option<&std::path::Path>,
    endpoint: &'static TestEndpoint,
    dropped_mode: Option<&'static str>,
) -> Fixture {
    let script = Arc::new(Script {
        checked: store.is_some(),
        dropped_mode,
        ..Script::default()
    });
    let mut providers =
        ProviderRegistry::new("default", Arc::new(Peer(script.clone(), false))).unwrap();
    providers
        .register("second", Arc::new(Peer(script.clone(), true)))
        .unwrap();
    let path = workspace.to_path_buf();
    let engine = match store {
        Some(store) => Engine::open_with_registry(path, providers, store.to_path_buf()),
        None => Engine::new_with_registry(path, providers),
    };
    engine.set_agent_endpoint(endpoint.url.clone());
    Fixture {
        engine,
        script,
        endpoint,
        _workspace: None,
    }
}

impl Fixture {
    fn keeping(mut self, workspace: tempfile::TempDir) -> Self {
        self._workspace = Some(workspace);
        self
    }

    fn start(&self, text: &str) -> String {
        let receipt = self.engine.dispatch(Command::StartSession {
            command_id: id(),
            text: text.into(),
            expected_draft_revision: None,
        });
        assert!(receipt.accepted, "{receipt:?}");
        receipt.session_id.unwrap()
    }

    fn follow(&self, session: &str, text: &str) {
        let receipt = self.engine.dispatch(Command::SendMessage {
            command_id: id(),
            session_id: session.into(),
            text: text.into(),
        });
        assert!(receipt.accepted, "{receipt:?}");
    }

    /// Both instances checked, as at startup, so their models are known.
    async fn checked(&self) {
        self.engine.start_provider_checks();
        until(|| {
            let state = self.engine.0.lock_state().unwrap();
            ["default", "second"].iter().all(|instance| {
                state.provider_checks.get(*instance).is_some_and(|check| {
                    check.availability.is_some() && !check.checking && check.error.is_none()
                })
            })
        })
        .await;
    }

    fn session_count(&self) -> usize {
        self.engine.0.lock_state().unwrap().sessions.len()
    }

    async fn start_session(
        &self,
        token: &str,
        start: StartSessionCall,
    ) -> Result<AgentStart, AgentCallFailure> {
        match self.call(token, AgentCall::StartSession(start)).await {
            Ok(Some(AgentReply::StartSession(reply))) => Ok(reply),
            Ok(other) => panic!("unexpected answer {other:?}"),
            Err(failure) => Err(failure),
        }
    }

    /// The modes the Session's next Turn starts in.
    fn configure(&self, session: &str, modes: WorkModes) {
        let receipt = self.engine.dispatch(Command::ConfigureWorkModes {
            command_id: id(),
            expected_provider_instance: "default".into(),
            expected_draft_revision: None,
            session_id: Some(session.into()),
            modes,
        });
        assert!(receipt.accepted, "{receipt:?}");
    }

    /// A Session whose second Turn, `text`, works in `runtime_mode`.
    async fn session_in(&self, runtime_mode: &str, text: &str) -> (String, String) {
        self.session_with(modes(runtime_mode), text).await
    }

    async fn session_with(&self, modes: WorkModes, text: &str) -> (String, String) {
        let session = self.start(&format!("open {text}"));
        self.settled(&session, 0).await;
        self.configure(&session, modes);
        self.follow(&session, text);
        until(|| {
            self.script
                .prompts
                .lock()
                .unwrap()
                .iter()
                .any(|(_, prompt)| prompt == text)
        })
        .await;
        (session, self.script.token(text))
    }

    async fn stop(
        &self,
        token: &str,
        session: &str,
        turn: Option<&str>,
    ) -> Result<AgentStop, AgentCallFailure> {
        let call = AgentCall::StopSession(StopSessionCall {
            session_id: session.into(),
            turn_id: turn.map(str::to_owned),
        });
        match self.call(token, call).await {
            Ok(Some(AgentReply::StopSession(reply))) => Ok(reply),
            Ok(other) => panic!("unexpected answer {other:?}"),
            Err(failure) => Err(failure),
        }
    }

    /// A Session started with `text` whose credential has reached the peer.
    async fn session(&self, text: &str) -> (String, String) {
        let session = self.start(text);
        until(|| {
            self.script
                .prompts
                .lock()
                .unwrap()
                .iter()
                .any(|(_, prompt)| prompt == text)
        })
        .await;
        (session, self.script.token(text))
    }

    async fn settled(&self, session: &str, position: u32) {
        // A pending result can start another Turn before the next poll.
        // Check the requested Turn itself even if it is no longer latest.
        until(|| {
            self.engine
                .read_session_history(session, bytebite_code_contracts::HistoryWindow::Latest)
                .is_ok_and(|page| {
                    page.entries
                        .iter()
                        .any(|turn| turn.position == position && !turn.status.is_active())
                })
        })
        .await;
    }

    fn latest_status(&self, session: &str) -> TurnStatus {
        self.engine
            .read_session_control(session)
            .unwrap()
            .latest_turn
            .unwrap()
            .status
    }

    /// One request as the endpoint makes it: the gate, then the answer.
    async fn call(
        &self,
        token: &str,
        call: AgentCall,
    ) -> Result<Option<AgentReply>, AgentCallFailure> {
        let accepted = self
            .engine
            .accept_agent_credential(token, self.endpoint.connect())
            .await
            .ok_or(AgentCallFailure::InvalidCredential)?;
        self.engine.agent_call(&accepted, Some(call)).await
    }

    async fn read(&self, token: &str, read: ReadSessionCall) -> AgentSessionRead {
        match self.call(token, AgentCall::ReadSession(read)).await {
            Ok(Some(AgentReply::ReadSession(reply))) => *reply,
            other => panic!("unexpected answer {other:?}"),
        }
    }

    async fn wait(&self, token: &str, wait: WaitCall) -> Result<AgentWait, AgentCallFailure> {
        match self.call(token, AgentCall::Wait(wait)).await {
            Ok(Some(AgentReply::Wait(reply))) => Ok(reply),
            Ok(other) => panic!("unexpected answer {other:?}"),
            Err(failure) => Err(failure),
        }
    }
}

/// Wait up to 5 s for `done`; a timeout names the caller that waited.
#[track_caller]
fn until(mut done: impl FnMut() -> bool) -> impl std::future::Future<Output = ()> {
    let caller = std::panic::Location::caller();
    async move {
        let deadline = std::time::Instant::now() + Duration::from_secs(5);
        while !done() {
            assert!(
                std::time::Instant::now() < deadline,
                "engine did not reach the expected state, waited for at {caller}"
            );
            tokio::time::sleep(Duration::from_millis(2)).await;
        }
    }
}

fn lookup_cursor(hint: &str) -> String {
    hint.split_once("after `")
        .expect("exact message cursor")
        .1
        .split('`')
        .next()
        .unwrap()
        .into()
}

impl Fixture {
    async fn read_report(&self, token: &str, session: &str, first: String) -> String {
        let mut after = first;
        let mut whole = String::new();
        for _ in 0..32 {
            let page = self
                .read(token, read_call(session, Some(after), None))
                .await;
            assert!(result_bytes(&page) <= AGENT_RESULT_BYTES);
            assert_eq!(page.messages.len(), 1);
            assert!(!page.messages[0].text.is_empty());
            whole.push_str(&page.messages[0].text);
            let Some(next) = page.next else { return whole };
            after = next;
        }
        panic!("message cursor did not finish")
    }
}

fn read_call(session: &str, after: Option<String>, limit: Option<u32>) -> ReadSessionCall {
    ReadSessionCall {
        session_id: session.into(),
        after,
        limit,
    }
}

fn wait_call(session: &str, turn: Option<&str>, seconds: Option<u32>) -> WaitCall {
    WaitCall {
        session_id: session.into(),
        turn_id: turn.map(str::to_owned),
        timeout_seconds: seconds,
    }
}

fn code(failure: Result<impl std::fmt::Debug, AgentCallFailure>) -> AgentErrorCode {
    match failure {
        Err(AgentCallFailure::Refused(error)) => error.code,
        other => panic!("expected a refusal, got {other:?}"),
    }
}

fn result_bytes(value: &impl serde::Serialize) -> usize {
    serde_json::to_vec(value).unwrap().len()
}

#[tokio::test]
async fn progress_belongs_to_the_working_turn_at_the_gate_even_on_reuse() {
    use bytebite_code_contracts::TaskStatus::{Completed, InProgress};
    use bytebite_code_contracts::agent_calls::{ProgressStep, UpdateProgressCall};
    let (fixture, _store) = checked_fixture().await;
    let (session, token) = fixture.session("hold:first").await;
    let (other, _) = fixture.session("hold:other").await;
    let report = |text: &str, status| {
        AgentCall::UpdateProgress(UpdateProgressCall {
            steps: vec![ProgressStep {
                text: text.into(),
                status,
            }],
        })
    };
    let tasks = |session: &str| {
        fixture
            .engine
            .read_session_control(session)
            .unwrap()
            .latest_turn
            .unwrap()
            .progress
            .and_then(|progress| progress.tasks)
    };
    let first = report("Check archive settings", InProgress);
    assert_eq!(
        fixture.call(&token, first.clone()).await.unwrap(),
        Some(AgentReply::UpdateProgress { updated: true })
    );
    assert_eq!(
        fixture.call(&token, first.clone()).await.unwrap(),
        Some(AgentReply::UpdateProgress { updated: false })
    );
    assert_eq!(
        code(fixture.call(&token, report(" ", Completed)).await),
        AgentErrorCode::InvalidRequest
    );
    assert_eq!(
        code(
            fixture
                .call(&token, report(&"ş".repeat(300), InProgress))
                .await
        ),
        AgentErrorCode::InvalidRequest
    );
    let before = tasks(&session).unwrap();
    assert_eq!(before.steps[0].status, InProgress);
    assert!(tasks(&other).is_none());
    let delayed = fixture
        .engine
        .accept_agent_credential(&token, fixture.endpoint.connect())
        .await
        .unwrap();
    fixture
        .call(&token, report("Check archive settings", Completed))
        .await
        .unwrap();
    fixture.script.release("hold:first");
    fixture.settled(&session, 0).await;
    let saved = tasks(&session).unwrap();
    assert_eq!(saved.steps[0].id, before.steps[0].id);
    assert_eq!(saved.steps[0].status, Completed);
    assert_eq!(
        code(fixture.call(&token, first.clone()).await),
        AgentErrorCode::CallerNotActive
    );
    fixture.follow(&session, "hold:second");
    until(|| {
        fixture
            .script
            .prompts
            .lock()
            .unwrap()
            .iter()
            .any(|(_, text)| text == "hold:second")
    })
    .await;
    assert_eq!(
        code(fixture.engine.agent_call(&delayed, Some(first)).await),
        AgentErrorCode::CallerNotActive
    );
    assert!(tasks(&session).is_none());
    fixture
        .call(&token, report("Verify archive retention", InProgress))
        .await
        .unwrap();
    assert_eq!(
        tasks(&session).unwrap().steps[0].text,
        "Verify archive retention"
    );
    // A native child shares the token. A call accepted while it works
    // stays ambiguous even after the provider announces the child's exit.
    let child = |status| {
        fixture.engine.ingest_subagent(
            &session,
            Some(&fixture.working_turn(&session)),
            Some(delayed.scope.generation),
            ProviderEvent::Subagent {
                event: bytebite_code_provider::protocol::SubagentEvent {
                    reference: "native".into(),
                    state: Some(status),
                    ..Default::default()
                },
            },
        );
    };
    child(bytebite_code_contracts::SubagentState::Running);
    let ambiguous = fixture
        .engine
        .accept_agent_credential(&token, fixture.endpoint.connect())
        .await
        .unwrap();
    child(bytebite_code_contracts::SubagentState::Completed);
    assert_eq!(
        code(
            fixture
                .engine
                .agent_call(&ambiguous, Some(report("Child", Completed)))
                .await
        ),
        AgentErrorCode::InvalidRequest
    );
    fixture
        .call(&token, report("Verify archive retention", Completed))
        .await
        .unwrap();
    fixture.script.release("hold:second");
    fixture.script.release("hold:other");
}

#[tokio::test]
async fn read_session_pages_the_messages_and_keeps_each_result_within_its_bound() {
    let fixture = fixture();
    let (_, token) = fixture.session("caller").await;
    let long = format!("first {}", "x".repeat(9_000));
    let target = fixture.start(&long);
    fixture.settled(&target, 0).await;
    for (position, text) in ["second", "third"].into_iter().enumerate() {
        fixture.follow(&target, text);
        fixture.settled(&target, position as u32 + 1).await;
    }

    let mut messages = Vec::new();
    let mut after = None;
    loop {
        let page = fixture
            .read(&token, read_call(&target, after, Some(4)))
            .await;
        assert!(result_bytes(&page) <= AGENT_RESULT_BYTES);
        assert_eq!(page.status, AgentSessionStatus::Idle);
        assert_eq!(page.active_turn, None);
        assert_eq!(
            page.latest_settled_turn.unwrap().status,
            TurnStatus::Completed
        );
        assert!(!page.messages.is_empty() && page.messages.len() <= 4);
        messages.extend(page.messages);
        match page.next {
            Some(next) => after = Some(next),
            None => break,
        }
    }
    let texts: Vec<_> = messages
        .iter()
        .map(|message| {
            (
                message.role,
                message.text.chars().count(),
                message.truncated,
            )
        })
        .collect();
    assert_eq!(
        texts,
        [
            (AgentMessageRole::User, 4_000, true),
            (AgentMessageRole::Assistant, 4_000, true),
            (AgentMessageRole::User, 6, false),
            (AgentMessageRole::Assistant, 15, false),
            (AgentMessageRole::User, 5, false),
            (AgentMessageRole::Assistant, 14, false),
        ]
    );
    assert!(long.starts_with(&messages[0].text));

    // Text that grows when written as JSON is cut to the bound as well.
    let escaped = fixture.start(&"\u{1}".repeat(5_000));
    fixture.settled(&escaped, 0).await;
    let page = fixture
        .read(&token, read_call(&escaped, None, Some(50)))
        .await;
    assert!(result_bytes(&page) <= AGENT_RESULT_BYTES);
    assert_eq!(page.messages.len(), 1);
    assert!(page.messages[0].truncated);
    let rest = fixture
        .read(&token, read_call(&escaped, page.next, None))
        .await;
    assert_eq!(rest.messages.len(), 1);
    assert_eq!(rest.messages[0].role, AgentMessageRole::Assistant);
    assert_eq!(rest.next, None);

    assert_eq!(
        code(
            fixture
                .call(
                    &token,
                    AgentCall::ReadSession(read_call("nope", None, None))
                )
                .await
        ),
        AgentErrorCode::SessionNotFound
    );
    for bad in [
        read_call(&target, Some("x".into()), None),
        read_call(&target, None, Some(51)),
    ] {
        assert_eq!(
            code(fixture.call(&token, AgentCall::ReadSession(bad)).await),
            AgentErrorCode::InvalidRequest
        );
    }
}

#[tokio::test]
async fn read_session_reports_a_running_session_and_its_active_turn() {
    let fixture = fixture();
    let (_, token) = fixture.session("caller").await;
    let (target, _) = fixture.session("hold:target").await;
    let page = fixture.read(&token, read_call(&target, None, None)).await;
    assert_eq!(page.status, AgentSessionStatus::Running);
    assert_eq!(page.active_turn.unwrap().status, TurnStatus::Working);
    assert_eq!(page.latest_settled_turn, None);
    assert_eq!(page.messages.len(), 1);
    assert_eq!(page.messages[0].role, AgentMessageRole::User);
    fixture.script.release("hold:target");
}

#[tokio::test]
async fn wait_cannot_cross_a_side_chat_boundary() {
    let fixture = fixture();
    let (parent, main_token) = fixture.session("parent").await;
    let (side, side_token) = fixture.session("side").await;
    fixture
        .engine
        .0
        .lock_state()
        .unwrap()
        .sessions
        .get_mut(&side)
        .unwrap()
        .summary
        .side_chat_parent_id = Some(parent.clone());
    for (token, target) in [(&main_token, &side), (&side_token, &parent)] {
        assert_eq!(
            code(fixture.wait(token, wait_call(target, None, Some(1))).await),
            AgentErrorCode::SessionNotFound
        );
    }
}

#[tokio::test]
async fn wait_returns_when_the_turn_settles_with_its_final_reply() {
    let fixture = fixture();
    let (_, token) = fixture.session("caller").await;
    let (target, _) = fixture.session("hold:target").await;
    let script = fixture.script.clone();
    let release = tokio::spawn(async move {
        tokio::time::sleep(Duration::from_millis(100)).await;
        script.release("hold:target");
    });
    let wait = fixture
        .wait(&token, wait_call(&target, None, Some(10)))
        .await
        .unwrap();
    release.await.unwrap();
    assert!(wait.settled && !wait.timed_out, "{wait:?}");
    assert_eq!(wait.status, TurnStatus::Completed);
    assert_eq!(wait.final_reply.as_deref(), Some("reply to hold:target"));
    assert_eq!(wait.open_requests, 0);
}

#[tokio::test]
async fn wait_returns_at_its_deadline_and_leaves_the_work_running() {
    let fixture = fixture();
    let (_, token) = fixture.session("caller").await;
    let (target, _) = fixture.session("hold:target").await;
    let started = tokio::time::Instant::now();
    let wait = fixture
        .wait(&token, wait_call(&target, None, Some(1)))
        .await
        .unwrap();
    assert!(started.elapsed() >= Duration::from_secs(1));
    assert!(wait.timed_out && !wait.settled, "{wait:?}");
    assert_eq!(wait.status, TurnStatus::Working);
    assert_eq!(wait.final_reply, None);
    assert_eq!(fixture.latest_status(&target), TurnStatus::Working);
    fixture.script.release("hold:target");
    fixture.settled(&target, 0).await;
}

#[tokio::test]
async fn wait_on_an_idle_session_returns_at_once_and_refuses_bad_targets() {
    let fixture = fixture();
    let (caller, token) = fixture.session("caller").await;
    let target = fixture.start("target");
    fixture.settled(&target, 0).await;
    let started = tokio::time::Instant::now();
    let wait = fixture
        .wait(&token, wait_call(&target, None, None))
        .await
        .unwrap();
    assert!(started.elapsed() < Duration::from_secs(1));
    assert!(wait.settled && !wait.timed_out);
    assert_eq!(wait.final_reply.as_deref(), Some("reply to target"));

    assert_eq!(
        code(fixture.wait(&token, wait_call(&caller, None, None)).await),
        AgentErrorCode::InvalidRequest
    );
    assert_eq!(
        code(
            fixture
                .wait(&token, wait_call(&target, Some("nope"), None))
                .await
        ),
        AgentErrorCode::TurnNotFound
    );
    assert_eq!(
        code(fixture.wait(&token, wait_call("nope", None, None)).await),
        AgentErrorCode::SessionNotFound
    );
    assert_eq!(
        code(
            fixture
                .wait(&token, wait_call(&target, None, Some(0)))
                .await
        ),
        AgentErrorCode::InvalidRequest
    );
    // Past the caller's cap is clamped to it, not refused.
    let clamped = fixture
        .wait(&token, wait_call(&target, None, Some(10_000)))
        .await
        .unwrap();
    assert!(clamped.settled && !clamped.timed_out);
}

/// A wait that falls more than the broadcast's capacity behind misses the
/// change that settled its Turn; it reads again rather than waiting on.
#[tokio::test]
async fn wait_reads_again_after_falling_behind_the_events() {
    let fixture = fixture();
    let (_, token) = fixture.session("caller").await;
    let (target, _) = fixture.session("hold:target").await;
    let other = fixture.start("other");
    fixture.settled(&other, 0).await;
    let mut wait = Box::pin(fixture.wait(&token, wait_call(&target, None, Some(50))));
    // Polled until it has read the Turn working and waits for events.
    assert!(
        tokio::time::timeout(Duration::from_millis(300), &mut wait)
            .await
            .is_err()
    );
    // Not polled while its Turn settles and many later events pass it by.
    fixture.script.release("hold:target");
    fixture.settled(&target, 0).await;
    for round in 0..SUBSCRIPTION_CAPACITY + 10 {
        let receipt = fixture.engine.dispatch(Command::PinSession {
            command_id: id(),
            session_id: other.clone(),
            pinned: round % 2 == 0,
        });
        assert!(receipt.accepted);
    }
    let wait = tokio::time::timeout(Duration::from_secs(5), wait)
        .await
        .expect("the wait read again after falling behind")
        .unwrap();
    assert!(wait.settled && !wait.timed_out, "{wait:?}");
}

/// Dropping a wait, as the endpoint does when its client goes away, lets go
/// of everything it held and leaves the target's work as it was.
#[tokio::test]
async fn a_dropped_wait_holds_nothing() {
    let fixture = fixture();
    let (_, token) = fixture.session("caller").await;
    let (target, _) = fixture.session("hold:target").await;
    let subscribers = fixture.engine.0.waited.receiver_count();
    let mut wait = Box::pin(fixture.wait(&token, wait_call(&target, None, Some(50))));
    assert!(
        tokio::time::timeout(Duration::from_millis(300), &mut wait)
            .await
            .is_err()
    );
    assert_eq!(fixture.engine.0.waited.receiver_count(), subscribers + 1);
    drop(wait);
    assert_eq!(fixture.engine.0.waited.receiver_count(), subscribers);
    assert_eq!(fixture.latest_status(&target), TurnStatus::Working);
    fixture.script.release("hold:target");
    fixture.settled(&target, 0).await;
}

/// Quit while a wait is in flight (GEN-300 slice 4). The host's listener
/// drops the call as it closes; without that, the engine ends it too: the
/// shutdown settles the target's Turn, and the wait's read then finds Quit
/// begun and refuses, letting go of everything it held.
#[tokio::test]
async fn a_wait_in_flight_when_quit_begins_ends_at_once_and_holds_nothing() {
    let fixture = fixture();
    let (_, token) = fixture.session("caller").await;
    let (target, _) = fixture.session("hold:target").await;
    let subscribers = fixture.engine.0.waited.receiver_count();
    let mut wait = Box::pin(fixture.wait(&token, wait_call(&target, None, Some(50))));
    assert!(
        tokio::time::timeout(Duration::from_millis(300), &mut wait)
            .await
            .is_err()
    );
    assert_eq!(fixture.engine.0.waited.receiver_count(), subscribers + 1);
    let quit = tokio::spawn(fixture.engine.shutdown_within(Duration::from_secs(10)));
    let ended = tokio::time::timeout(Duration::from_secs(2), wait)
        .await
        .expect("the wait ended when Quit began");
    assert!(
        matches!(ended, Err(AgentCallFailure::InvalidCredential)),
        "{ended:?}"
    );
    assert_eq!(fixture.engine.0.waited.receiver_count(), subscribers);
    assert!(quit.await.unwrap());
}

/// A `start_session` whose version check is running when Quit begins
/// commits nothing: no Session, no Turn and no receipt (GEN-300 slice 4).
/// One committed before Quit stays whole across the relaunch
/// (`a_request_id_returns_the_first_receipt_also_after_a_restart`).
#[tokio::test]
async fn a_start_session_racing_quit_commits_nothing() {
    let (fixture, _store) = checked_fixture().await;
    let fixture = Arc::new(fixture);
    let (_, token) = fixture.session("hold:caller").await;
    let sessions = fixture.session_count();
    fixture
        .script
        .hold_probe
        .store(true, std::sync::atomic::Ordering::SeqCst);
    let start = tokio::spawn({
        let fixture = fixture.clone();
        async move {
            fixture
                .start_session(
                    &token,
                    StartSessionCall {
                        request_id: Some("request-1".into()),
                        ..start_call("during quit")
                    },
                )
                .await
        }
    });
    fixture.script.probe_entered.notified().await;
    let quit = tokio::spawn(fixture.engine.shutdown_within(Duration::from_secs(10)));
    fixture.script.probe_release.notify_one();
    assert_eq!(code(start.await.unwrap()), AgentErrorCode::CallerNotActive);
    assert!(quit.await.unwrap());
    assert_eq!(fixture.session_count(), sessions);
    let state = fixture.engine.0.lock_state().unwrap();
    let receipts: i64 = state
        .store
        .as_ref()
        .unwrap()
        .connection
        .query_row("SELECT COUNT(*) FROM agent_requests", [], |row| row.get(0))
        .unwrap();
    assert_eq!(receipts, 0);
}

#[tokio::test]
async fn stop_session_is_the_users_stop_on_another_session() {
    let fixture = fixture();
    let (_, token) = fixture.session("hold:caller").await;
    let (target, _) = fixture.session("hold:target").await;
    let stop = fixture.stop(&token, &target, None).await.unwrap();
    assert_eq!(stop.result, AgentStopResult::Stopping);
    fixture.settled(&target, 0).await;
    assert_eq!(fixture.latest_status(&target), TurnStatus::Interrupted);
    // The same Turn again, now settled.
    let again = fixture
        .stop(&token, &target, Some(&stop.turn_id))
        .await
        .unwrap();
    assert_eq!(again.result, AgentStopResult::AlreadySettled);
    assert_eq!(
        code(fixture.stop(&token, &target, None).await),
        AgentErrorCode::NoActiveTurn
    );
    assert_eq!(
        code(fixture.stop(&token, &target, Some("nope")).await),
        AgentErrorCode::TurnNotFound
    );
    assert_eq!(
        code(fixture.stop(&token, "nope", None).await),
        AgentErrorCode::SessionNotFound
    );
    fixture.script.release("hold:caller");
}

#[tokio::test]
async fn stop_session_refuses_a_session_wider_than_the_caller() {
    let fixture = fixture();
    let (_, narrow) = fixture.session_in("safe", "hold:narrow").await;
    let (wide_session, wide) = fixture.session_in("full", "hold:wide").await;
    let (narrow_session, _) = fixture.session_in("edits", "hold:target").await;
    assert_eq!(
        code(fixture.stop(&narrow, &wide_session, None).await),
        AgentErrorCode::PermissionEscalationDenied
    );
    assert_eq!(fixture.latest_status(&wide_session), TurnStatus::Working);
    // A wider caller may stop a narrower Session.
    let stop = fixture.stop(&wide, &narrow_session, None).await.unwrap();
    assert_eq!(stop.result, AgentStopResult::Stopping);
    fixture.script.release("hold:narrow");
    fixture.script.release("hold:wide");
}

/// A request accepted at the gate while the caller's Turn worked, and
/// answered after that Turn settled, changes nothing.
#[tokio::test]
async fn stop_session_refuses_a_caller_whose_turn_settled_after_the_gate() {
    let fixture = fixture();
    let (caller, token) = fixture.session("hold:caller").await;
    let (target, _) = fixture.session("hold:target").await;
    let accepted = fixture
        .engine
        .accept_agent_credential(&token, ENDPOINT.connect())
        .await
        .unwrap();
    fixture.script.release("hold:caller");
    fixture.settled(&caller, 0).await;
    let call = AgentCall::StopSession(StopSessionCall {
        session_id: target.clone(),
        turn_id: None,
    });
    assert_eq!(
        code(fixture.engine.agent_call(&accepted, Some(call)).await),
        AgentErrorCode::CallerNotActive
    );
    assert_eq!(fixture.latest_status(&target), TurnStatus::Working);
    fixture.script.release("hold:target");
}

fn start_call(message: &str) -> StartSessionCall {
    StartSessionCall {
        message: message.into(),
        provider_instance: None,
        model: None,
        effort: None,
        permission_level: None,
        title: None,
        request_id: None,
    }
}

#[tokio::test]
async fn start_session_starts_an_independent_session_with_the_callers_settings() {
    let (fixture, _store) = checked_fixture().await;
    let (caller, token) = fixture.session_in("edits", "hold:caller").await;
    let (selected, draft) = {
        let state = fixture.engine.0.lock_state().unwrap();
        (state.selected_session.clone(), state.draft.clone())
    };
    let caller_model = fixture
        .engine
        .read_session_control(&caller)
        .unwrap()
        .summary
        .latest_model_selection;
    let started = fixture
        .start_session(&token, start_call("hold:child"))
        .await
        .unwrap();
    assert_eq!(started.provider_instance, "default");
    assert_eq!(started.model, caller_model.model);
    assert_eq!(started.effort, caller_model.effort);
    assert_eq!(started.runtime_mode.as_deref(), Some("edits"));
    assert_eq!(started.interaction_mode, Some(InteractionMode::Default));
    assert!(!started.replayed);
    until(|| {
        fixture
            .script
            .prompts
            .lock()
            .unwrap()
            .iter()
            .any(|(_, prompt)| prompt == "hold:child")
    })
    .await;
    let child = fixture
        .engine
        .read_session_control(&started.session_id)
        .unwrap();
    assert_eq!(
        child.summary.created_by_session_id.as_deref(),
        Some(caller.as_str())
    );
    assert_eq!(child.latest_turn.unwrap().id, started.turn_id);
    let read = fixture
        .read(&token, read_call(&started.session_id, None, None))
        .await;
    assert_eq!(read.created_by_session_id.as_deref(), Some(caller.as_str()));
    assert_eq!(read.status, AgentSessionStatus::Running);
    {
        let state = fixture.engine.0.lock_state().unwrap();
        assert_eq!(state.selected_session, selected);
        assert_eq!(state.draft, draft);
    }
    // Stopping the creator leaves the started Session working.
    let caller_turn = fixture
        .engine
        .read_session_control(&caller)
        .unwrap()
        .latest_turn
        .unwrap()
        .id;
    let receipt = fixture.engine.dispatch(Command::Interrupt {
        command_id: id(),
        session_id: caller.clone(),
        turn_id: caller_turn,
    });
    assert!(receipt.accepted);
    fixture.settled(&caller, 1).await;
    assert_eq!(
        fixture.latest_status(&started.session_id),
        TurnStatus::Working
    );
    fixture.script.release("hold:child");
}

#[tokio::test]
async fn start_session_steps_down_never_widens_and_refuses_what_it_cannot_start() {
    let (fixture, _store) = checked_fixture().await;
    let (_, token) = fixture.session_in("edits", "hold:caller").await;
    let refused = |start: StartSessionCall| {
        let fixture = &fixture;
        let token = token.clone();
        async move { code(fixture.start_session(&token, start).await) }
    };
    let before = fixture.session_count();
    for (start, expected) in [
        (
            StartSessionCall {
                permission_level: Some("full".into()),
                ..start_call("wider")
            },
            AgentErrorCode::PermissionEscalationDenied,
        ),
        (
            StartSessionCall {
                permission_level: Some("nope".into()),
                ..start_call("unknown level")
            },
            AgentErrorCode::InvalidRequest,
        ),
        (
            StartSessionCall {
                model: Some("nope".into()),
                ..start_call("unknown model")
            },
            AgentErrorCode::ModelUnavailable,
        ),
        (
            StartSessionCall {
                model: Some("model-a".into()),
                effort: Some("max".into()),
                ..start_call("unknown effort")
            },
            AgentErrorCode::ModelUnavailable,
        ),
        (
            StartSessionCall {
                provider_instance: Some("nope".into()),
                ..start_call("unknown provider")
            },
            AgentErrorCode::ProviderUnavailable,
        ),
        (start_call("  "), AgentErrorCode::InvalidRequest),
        (start_call("/compact"), AgentErrorCode::InvalidRequest),
    ] {
        assert_eq!(refused(start).await, expected);
    }
    assert_eq!(fixture.session_count(), before);

    // A narrower level and an explicit model are taken as given.
    let narrow = fixture
        .start_session(
            &token,
            StartSessionCall {
                permission_level: Some("safe".into()),
                model: Some("model-a".into()),
                effort: Some("high".into()),
                title: Some("Narrow child".into()),
                ..start_call("narrow")
            },
        )
        .await
        .unwrap();
    assert_eq!(narrow.runtime_mode.as_deref(), Some("safe"));
    assert_eq!(
        (narrow.model.as_str(), narrow.effort.as_deref()),
        ("model-a", Some("high"))
    );
    assert_eq!(
        fixture
            .engine
            .read_session_control(&narrow.session_id)
            .unwrap()
            .summary
            .title,
        "Narrow child"
    );
    // Another instance without the caller's level steps down to the
    // broadest it offers below it, on its first model.
    let other = fixture
        .start_session(
            &token,
            StartSessionCall {
                provider_instance: Some("second".into()),
                ..start_call("other")
            },
        )
        .await
        .unwrap();
    assert_eq!(other.provider_instance, "second");
    assert_eq!(other.runtime_mode.as_deref(), Some("ask"));
    assert_eq!(other.model, "model-a");

    // Plan is inherited, and refused where the target has none.
    let plan = WorkModes {
        runtime_mode: "safe".into(),
        interaction_mode: InteractionMode::Plan,
    };
    let (_, planner) = fixture.session_with(plan, "hold:planner").await;
    let planned = fixture
        .start_session(&planner, start_call("planned"))
        .await
        .unwrap();
    assert_eq!(planned.interaction_mode, Some(InteractionMode::Plan));
    assert_eq!(
        code(
            fixture
                .start_session(
                    &planner,
                    StartSessionCall {
                        provider_instance: Some("second".into()),
                        ..start_call("planned elsewhere")
                    },
                )
                .await
        ),
        AgentErrorCode::PermissionEscalationDenied
    );
    fixture.script.release("hold:caller");
    fixture.script.release("hold:planner");
}

/// The version check runs without the lock: a draft that changes meanwhile
/// does not refuse the start, and a caller whose Turn settles meanwhile
/// commits nothing.
#[tokio::test]
async fn start_session_ignores_the_draft_and_keeps_its_turn_fence() {
    let (fixture, _store) = checked_fixture().await;
    let fixture = Arc::new(fixture);
    let during_check = |token: String, message: &'static str| {
        let fixture = fixture.clone();
        fixture
            .script
            .hold_probe
            .store(true, std::sync::atomic::Ordering::SeqCst);
        tokio::spawn(async move { fixture.start_session(&token, start_call(message)).await })
    };

    let (_, token) = fixture.session("hold:first caller").await;
    let start = during_check(token, "despite the draft");
    fixture.script.probe_entered.notified().await;
    fixture.engine.0.lock_state().unwrap().draft_generation += 1;
    fixture.script.probe_release.notify_one();
    let started = start.await.unwrap().unwrap();
    assert!(!started.replayed);

    let (caller, token) = fixture.session("hold:second caller").await;
    let before = fixture.session_count();
    let start = during_check(token, "after the caller settled");
    fixture.script.probe_entered.notified().await;
    fixture.script.release("hold:second caller");
    fixture.settled(&caller, 0).await;
    fixture.script.probe_release.notify_one();
    assert_eq!(code(start.await.unwrap()), AgentErrorCode::CallerNotActive);
    assert_eq!(fixture.session_count(), before);
    fixture.script.release("hold:first caller");
}

/// Quit and relaunch (GEN-300 slice 4): a start committed before Quit stays
/// whole, with its Session, creator, Turn and receipt; the relaunched app
/// listens on another port, refuses every credential from before and gives
/// the resumed caller a new one there; the receipt still replays.
#[tokio::test]
async fn a_request_id_returns_the_first_receipt_also_after_a_restart() {
    let store = tempfile::tempdir().unwrap();
    let workspace = tempfile::tempdir().unwrap();
    let fixture = fixture_in(workspace.path(), Some(store.path()));
    fixture.checked().await;
    let (caller, token) = fixture.session("hold:caller").await;
    let call = StartSessionCall {
        request_id: Some("request-1".into()),
        ..start_call("hold:child")
    };
    let first = fixture.start_session(&token, call.clone()).await.unwrap();
    assert!(!first.replayed);
    let again = fixture.start_session(&token, call.clone()).await.unwrap();
    assert_eq!(
        again,
        AgentStart {
            replayed: true,
            ..first.clone()
        }
    );
    assert_eq!(
        code(
            fixture
                .start_session(
                    &token,
                    StartSessionCall {
                        title: Some("Changed".into()),
                        ..call.clone()
                    },
                )
                .await
        ),
        AgentErrorCode::RequestConflict
    );
    let sessions = fixture.session_count();
    // Quit while the started Session still works.
    fixture.engine.shutdown().await;
    drop(fixture);

    let fixture = fixture_on(workspace.path(), Some(store.path()), &RELAUNCHED);
    fixture.checked().await;
    assert_eq!(fixture.session_count(), sessions);
    let child = fixture.engine.0.lock_state().unwrap().sessions[&first.session_id]
        .summary
        .clone();
    assert_eq!(
        child.created_by_session_id.as_deref(),
        Some(caller.as_str())
    );
    assert_eq!(
        fixture.latest_status(&first.session_id),
        TurnStatus::Interrupted
    );
    assert!(matches!(
        fixture
            .call(&token, AgentCall::Capabilities(Default::default()))
            .await,
        Err(AgentCallFailure::InvalidCredential)
    ));
    fixture.follow(&caller, "hold:caller again");
    until(|| {
        fixture
            .script
            .prompts
            .lock()
            .unwrap()
            .iter()
            .any(|(_, prompt)| prompt == "hold:caller again")
    })
    .await;
    let before = token;
    let token = fixture.script.token("hold:caller again");
    assert_ne!(token, before);
    assert!(
        fixture
            .script
            .grants
            .lock()
            .unwrap()
            .values()
            .all(|grant| grant.url == RELAUNCHED.url && grant.url != ENDPOINT.url)
    );
    assert!(matches!(
        fixture
            .call(&before, AgentCall::Capabilities(Default::default()))
            .await,
        Err(AgentCallFailure::InvalidCredential)
    ));
    let replayed = fixture.start_session(&token, call).await.unwrap();
    assert_eq!(
        replayed,
        AgentStart {
            replayed: true,
            ..first
        }
    );
    assert_eq!(fixture.session_count(), sessions);
    fixture.script.release("hold:caller again");
}

/// Claude Code and Antigravity fail a Turn without an effort, so a start
/// never commits one its target cannot run: an inherited effort the target's
/// model does not offer steps to the model's default, as the user's own
/// selection does (GEN-300, second outside review item 1).
#[tokio::test]
async fn start_session_never_commits_an_effort_its_target_cannot_run() {
    let (fixture, _store) = checked_fixture().await;
    let (_, token) = fixture.session_in("edits", "hold:caller").await;
    // The caller works at `low`, which the second instance's model lacks.
    let elsewhere = fixture
        .start_session(
            &token,
            StartSessionCall {
                provider_instance: Some("second".into()),
                ..start_call("elsewhere")
            },
        )
        .await
        .unwrap();
    assert_eq!(elsewhere.effort.as_deref(), Some("medium"));
    fixture.settled(&elsewhere.session_id, 0).await;
    assert_eq!(
        fixture.latest_status(&elsewhere.session_id),
        TurnStatus::Completed
    );
    // Named explicitly, an effort the model lacks is refused.
    assert_eq!(
        code(
            fixture
                .start_session(
                    &token,
                    StartSessionCall {
                        provider_instance: Some("second".into()),
                        effort: Some("low".into()),
                        ..start_call("explicit low")
                    },
                )
                .await
        ),
        AgentErrorCode::ModelUnavailable
    );
    // A model that offers no effort (OpenCode's until a Session reports
    // them) runs without one, as the user's own selection does; naming an
    // effort for it is refused.
    let plain = fixture
        .start_session(
            &token,
            StartSessionCall {
                model: Some("model-b".into()),
                ..start_call("plain")
            },
        )
        .await
        .unwrap();
    assert_eq!(
        (plain.model.as_str(), plain.effort.as_deref()),
        ("model-b", None)
    );
    fixture.settled(&plain.session_id, 0).await;
    assert_eq!(
        fixture.latest_status(&plain.session_id),
        TurnStatus::Completed
    );
    assert_eq!(
        code(
            fixture
                .start_session(
                    &token,
                    StartSessionCall {
                        model: Some("model-b".into()),
                        effort: Some("low".into()),
                        ..start_call("plain low")
                    },
                )
                .await
        ),
        AgentErrorCode::ModelUnavailable
    );
    // The caller's own model, gone from the catalog: only the effort its
    // Turn runs with is known to work there.
    fixture
        .engine
        .0
        .lock_state()
        .unwrap()
        .provider_checks
        .get_mut("default")
        .and_then(|check| check.availability.as_mut())
        .unwrap()
        .models
        .retain(|model| model.id != "model-a");
    let before = fixture.session_count();
    assert_eq!(
        code(
            fixture
                .start_session(
                    &token,
                    StartSessionCall {
                        effort: Some("high".into()),
                        ..start_call("unlisted high")
                    },
                )
                .await
        ),
        AgentErrorCode::ModelUnavailable
    );
    assert_eq!(fixture.session_count(), before);
    let inherited = fixture
        .start_session(&token, start_call("unlisted inherited"))
        .await
        .unwrap();
    assert_eq!(
        (inherited.model.as_str(), inherited.effort.as_deref()),
        ("model-a", Some("low"))
    );
    fixture.script.release("hold:caller");
}

/// A Turn in Plan works read-only on Claude Code and Antigravity whatever its
/// runtime mode says; a caller in Plan has the narrowest ceiling for both
/// mutations, and what it starts stays in Plan at the narrowest runtime mode
/// (GEN-300, second outside review item 5).
#[tokio::test]
async fn a_caller_in_plan_has_the_narrowest_ceiling_whatever_its_runtime_mode() {
    let (fixture, _store) = checked_fixture().await;
    let plan = WorkModes {
        runtime_mode: "full".into(),
        interaction_mode: InteractionMode::Plan,
    };
    let (_, planner) = fixture.session_with(plan, "hold:planner").await;
    let (target, _) = fixture.session_in("edits", "hold:target").await;
    assert_eq!(
        code(fixture.stop(&planner, &target, None).await),
        AgentErrorCode::PermissionEscalationDenied
    );
    assert_eq!(fixture.latest_status(&target), TurnStatus::Working);
    let started = fixture
        .start_session(&planner, start_call("planned"))
        .await
        .unwrap();
    assert_eq!(started.runtime_mode.as_deref(), Some("safe"));
    assert_eq!(started.interaction_mode, Some(InteractionMode::Plan));
    assert_eq!(
        code(
            fixture
                .start_session(
                    &planner,
                    StartSessionCall {
                        permission_level: Some("edits".into()),
                        ..start_call("planned wider")
                    },
                )
                .await
        ),
        AgentErrorCode::PermissionEscalationDenied
    );
    fixture.script.release("hold:planner");
    fixture.script.release("hold:target");
}

/// `capabilities` describes the calling Turn, which the mutations enforce,
/// not the settings the user chose meanwhile for the Session's next Turn
/// (GEN-300, second outside review item 8).
#[tokio::test]
async fn capabilities_reports_the_calling_turns_settings() {
    let fixture = fixture();
    let (caller, token) = fixture.session_in("edits", "hold:caller").await;
    fixture.configure(&caller, modes("full"));
    match fixture
        .call(&token, AgentCall::Capabilities(Default::default()))
        .await
    {
        Ok(Some(AgentReply::Capabilities(capabilities))) => {
            assert_eq!(capabilities.caller.runtime_mode.as_deref(), Some("edits"));
        }
        other => panic!("unexpected answer {other:?}"),
    }
    fixture.script.release("hold:caller");
}

#[tokio::test]
async fn capabilities_pages_one_catalog_and_only_offers_valid_efforts() {
    use bytebite_code_contracts::agent_calls::CapabilitiesCall;
    let (fixture, _store) = checked_fixture().await;
    let (_, token) = fixture.session("hold:caller").await;
    {
        let mut state = fixture.engine.0.lock_state().unwrap();
        let models = &mut state
            .provider_checks
            .get_mut("default")
            .unwrap()
            .availability
            .as_mut()
            .unwrap()
            .models;
        let mut model = models[0].clone();
        model.is_default = false;
        models[1].default_effort = "stale".into();
        for n in 0..9 {
            model.id = format!("extra-{n}");
            models.insert(0, model.clone());
        }
    }
    let summary = fixture.capabilities(&token).await;
    let first = summary
        .providers
        .iter()
        .find(|p| p.provider_instance == "default")
        .unwrap();
    assert_eq!(first.models[0].id, "model-a");
    assert_eq!(first.omitted_models, 3);
    assert!(first.models[0].efforts.is_empty());
    let mut offset = None;
    let mut ids = vec![];
    for _ in 0..2 {
        let call = AgentCall::Capabilities(CapabilitiesCall {
            provider_instance: Some("default".into()),
            model_offset: offset,
        });
        let Some(AgentReply::Capabilities(page)) = fixture.call(&token, call).await.unwrap() else {
            panic!("expected capabilities")
        };
        assert!(result_bytes(&page) <= AGENT_RESULT_BYTES);
        assert_eq!(page.providers.len(), 1);
        let provider = &page.providers[0];
        for model in &provider.models {
            if model.id == "model-b" {
                assert!(model.efforts.is_empty() && model.default_effort.is_none());
            } else {
                assert_eq!(model.efforts, ["low", "high"]);
                assert_eq!(model.default_effort.as_deref(), Some("low"));
            }
            ids.push(model.id.clone());
        }
        offset = provider.next_model_offset;
    }
    assert_eq!(offset, None);
    ids.sort();
    ids.dedup();
    assert_eq!(ids.len(), 11);
    fixture.script.release("hold:caller");
}

/// A working Turn changes with every Item it starts and ends; only its
/// settling can end a wait, so only that is read again (GEN-300, second
/// outside review item 4).
#[tokio::test]
async fn a_wait_reads_again_only_when_its_turn_settles() {
    let fixture = fixture();
    let (target, _) = fixture.session("hold:target").await;
    let turn = fixture
        .engine
        .read_session_control(&target)
        .unwrap()
        .latest_turn
        .unwrap()
        .id;
    let mut events = fixture.engine.0.updates.subscribe();
    let mut waited = fixture.engine.0.waited.subscribe();
    for completed in [false, true] {
        fixture.engine.ingest(
            &target,
            &turn,
            ProviderEvent::ItemUpdated {
                completed,
                reference: "command".into(),
                item_kind: ItemKind::CommandExecution,
                text: String::new(),
                work: None,
            },
        );
    }
    fixture.script.release("hold:target");
    fixture.settled(&target, 0).await;
    let mut changes = vec![];
    while let Ok(event) = events.try_recv() {
        if let EngineUpdate::TurnChanged {
            session_id,
            turn: changed,
        } = &event.update
            && session_id == &target
        {
            let concerns = agent_calls::concerns(&event.update, &target, &turn);
            changes.push((changed.status, concerns));
        }
    }
    assert!(
        changes.iter().any(|(status, _)| status.is_active()),
        "{changes:?}"
    );
    assert!(changes.iter().any(|(_, concerns)| *concerns), "{changes:?}");
    for (status, concerns) in changes {
        assert_eq!(concerns, !status.is_active(), "{status:?}");
    }
    // The Items themselves, like streamed text, do not even wake a wait.
    let mut settled = false;
    while let Ok(event) = waited.try_recv() {
        settled |= agent_calls::concerns(&event.update, &target, &turn);
        assert!(!matches!(event.update, EngineUpdate::ItemChanged { .. }));
    }
    assert!(settled);
}

/// An explicit title is kept, and no title generation is ever scheduled for
/// it, not even one cancelled at once (GEN-300, second outside review
/// item 6).
#[tokio::test]
async fn an_explicit_title_starts_no_title_generation() {
    let (fixture, _store) = checked_fixture().await;
    let receipt = fixture.engine.dispatch(Command::SaveSetting {
        command_id: id(),
        setting: Setting {
            key: TITLE_MODEL_SETTING_KEY.into(),
            value: serde_json::json!({
                "providerInstance": "default", "model": "model-a", "effort": "low"
            }),
        },
    });
    assert!(receipt.accepted, "{receipt:?}");
    let titles = || fixture.script.titles.lock().unwrap().clone();
    let (_, token) = fixture.session("hold:caller").await;
    // The user's own first message has its title generated.
    until(|| titles().iter().any(|title| title == "hold:caller")).await;
    let cancelled = || {
        fixture
            .engine
            .0
            .lock_state()
            .unwrap()
            .finishing_title_jobs
            .len()
    };
    let before = cancelled();
    let titled = fixture
        .start_session(
            &token,
            StartSessionCall {
                title: Some("Given".into()),
                ..start_call("titled")
            },
        )
        .await
        .unwrap();
    let untitled = fixture
        .start_session(&token, start_call("untitled"))
        .await
        .unwrap();
    until(|| titles().iter().any(|title| title == "untitled")).await;
    assert!(!titles().iter().any(|title| title == "titled"));
    assert_eq!(cancelled(), before);
    {
        let state = fixture.engine.0.lock_state().unwrap();
        assert!(
            state
                .live(&titled.session_id)
                .is_none_or(|live| live.title_job.is_none())
        );
        assert!(
            state
                .live(&untitled.session_id)
                .is_some_and(|live| live.title_job.is_some())
        );
    }
    assert_eq!(
        fixture
            .engine
            .read_session_control(&titled.session_id)
            .unwrap()
            .summary
            .title,
        "Given"
    );
    fixture.script.release("hold:caller");
}

/// An instance offering only Full access and no Plan, as OpenCode does
/// (D-76): the first instance's peer with every narrower mode and Plan gone.
#[derive(Clone)]
struct FullOnly(Peer);

#[async_trait]
impl Provider for FullOnly {
    fn for_turn(&self) -> Arc<dyn Provider> {
        Arc::new(self.clone())
    }

    fn runtime_reuse_key(&self, launch: &RuntimeLaunch) -> Option<RuntimeReuseKey> {
        self.0.runtime_reuse_key(launch)
    }

    fn work_mode_catalog(&self) -> Option<WorkModeCatalog> {
        let mut catalog = self.0.work_mode_catalog()?;
        catalog
            .runtime_modes
            .retain(|mode| mode.level == PermissionLevel::FullAccess);
        catalog.default_modes = modes("full");
        catalog.supports_plan = false;
        Some(catalog)
    }

    fn descriptor(&self) -> bytebite_code_provider::ProviderDescriptor {
        self.0.descriptor()
    }

    async fn inspect(
        &self,
        workspace: PathBuf,
        registry: Option<Arc<dyn RuntimeRegistry>>,
    ) -> Result<ProviderAvailability, String> {
        self.0.inspect(workspace, registry).await
    }

    async fn prepare_version_owned(
        self: Arc<Self>,
        workspace: PathBuf,
        registry: Option<Arc<dyn RuntimeRegistry>>,
    ) -> Result<Option<ProviderVersion>, String> {
        Arc::new(self.0.clone())
            .prepare_version_owned(workspace, registry)
            .await
    }

    async fn open_runtime(
        &self,
        launch: RuntimeLaunch,
        events: &mpsc::UnboundedSender<ProviderEvent>,
    ) -> Result<Box<dyn ProviderRuntime + '_>, String> {
        self.0.open_runtime(launch, events).await
    }
}

/// GEN-302: an OpenCode Session offers only Full access, so it is a target
/// only for a Full access caller. A narrower caller, inheriting or naming a
/// level, and a caller in Plan, whatever its runtime mode, are refused as
/// widening, by `start_session` and `delegate` alike, and nothing is
/// created; a Full access caller starts it in Full access.
#[tokio::test]
async fn a_target_offering_only_full_access_takes_only_a_full_access_caller() {
    let store = tempfile::tempdir().unwrap();
    let workspace = tempfile::tempdir().unwrap();
    let script = Arc::new(Script {
        checked: true,
        ..Script::default()
    });
    let mut providers =
        ProviderRegistry::new("default", Arc::new(Peer(script.clone(), false))).unwrap();
    providers
        .register("second", Arc::new(Peer(script.clone(), true)))
        .unwrap();
    providers
        .register("opencode", Arc::new(FullOnly(Peer(script.clone(), false))))
        .unwrap();
    let engine = Engine::open_with_registry(
        workspace.path().to_path_buf(),
        providers,
        store.path().to_path_buf(),
    );
    engine.set_agent_endpoint(ENDPOINT.url.clone());
    let fixture = Fixture {
        engine,
        script,
        endpoint: &ENDPOINT,
        _workspace: None,
    }
    .keeping(workspace);
    fixture.checked().await;
    until(|| {
        let state = fixture.engine.0.lock_state().unwrap();
        state
            .provider_checks
            .get("opencode")
            .is_some_and(|check| check.availability.is_some() && !check.checking)
    })
    .await;
    let to_opencode = |message: &str, level: Option<&str>| StartSessionCall {
        provider_instance: Some("opencode".into()),
        permission_level: level.map(str::to_owned),
        ..start_call(message)
    };
    let (_, edits) = fixture.session_in("edits", "hold:edits").await;
    let plan = WorkModes {
        runtime_mode: "full".into(),
        interaction_mode: InteractionMode::Plan,
    };
    let (_, planner) = fixture.session_with(plan, "hold:planner").await;
    let before = fixture.session_count();
    for (caller, start) in [
        (&edits, to_opencode("inherited", None)),
        (&edits, to_opencode("named", Some("full"))),
        (&planner, to_opencode("planned", None)),
    ] {
        assert_eq!(
            code(fixture.start_session(caller, start).await),
            AgentErrorCode::PermissionEscalationDenied
        );
    }
    for caller in [&edits, &planner] {
        let delegated = agent_delegate_tests::delegate_call("delegated");
        let delegated = bytebite_code_contracts::agent_calls::DelegateCall {
            provider_instance: Some("opencode".into()),
            ..delegated
        };
        assert_eq!(
            code(fixture.delegate(caller, delegated).await),
            AgentErrorCode::PermissionEscalationDenied
        );
    }
    assert_eq!(fixture.session_count(), before, "nothing was created");

    let (_, full) = fixture.session_in("full", "hold:full").await;
    let started = fixture
        .start_session(&full, to_opencode("allowed", None))
        .await
        .unwrap();
    assert_eq!(started.provider_instance, "opencode");
    assert_eq!(started.runtime_mode.as_deref(), Some("full"));
    assert_eq!(started.interaction_mode, Some(InteractionMode::Default));
    for hold in ["hold:edits", "hold:planner", "hold:full"] {
        fixture.script.release(hold);
    }
}

#[path = "agent_messages_tests.rs"]
mod agent_messages_tests;

#[path = "agent_delegate_tests.rs"]
mod agent_delegate_tests;

#[path = "delegated_tasks_tests.rs"]
mod delegated_tasks_tests;

#[path = "agent_tasks_tests.rs"]
mod agent_tasks_tests;
#[path = "extension_proposals_tests.rs"]
mod extension_proposals_tests;

#[path = "delegated_children_tests.rs"]
mod delegated_children_tests;

#[path = "agent_task_requests_tests.rs"]
mod agent_task_requests_tests;

#[path = "child_request_notices_tests.rs"]
mod child_request_notices_tests;

#[path = "agent_task_wait_tests.rs"]
mod agent_task_wait_tests;

#[path = "delivery_push_tests.rs"]
mod delivery_push_tests;

#[tokio::test]
async fn a_delivery_turn_advertises_other_results_without_advertising_its_own() {
    use crate::delegated_tasks::DeliveryState;
    use bytebite_code_contracts::agent_calls::{DelegateCall, TaskWaitCall};

    let (fixture, _store) = checked_fixture().await;
    let (parent, token) = fixture.session("hold:parent").await;
    let first = fixture
        .delegate(
            &token,
            DelegateCall {
                title: Some("First".into()),
                ..agent_delegate_tests::delegate_call("hold:first")
            },
        )
        .await
        .unwrap();
    let second = fixture
        .delegate(&token, agent_delegate_tests::delegate_call("hold:second"))
        .await
        .unwrap();
    fixture.received_all(&["hold:first", "hold:second"]).await;
    let delivered_as = |task_id: &str, delivery| {
        fixture
            .tasks(&parent)
            .iter()
            .any(|task| task.id == task_id && task.delivery == delivery)
    };
    fixture.script.release("hold:first");
    until(|| delivered_as(&first.task_id, DeliveryState::Queued)).await;
    fixture
        .script
        .hold_delivery_after_write
        .store(true, std::sync::atomic::Ordering::SeqCst);
    fixture.script.release("hold:parent");
    let prompt = format!(
        "[ByteBite Code] Delegated task {} (First) [completed]:\nreply to hold:first",
        first.task_id
    );
    fixture.received_all(&[&prompt]).await;
    let turn = fixture.working_turn(&parent);
    fixture.script.release("hold:second");
    until(|| delivered_as(&second.task_id, DeliveryState::Queued)).await;

    // The provider has received the first result, and can use its credential,
    // while the engine is still waiting for the first evidence of work.
    let token = fixture.script.token(&prompt);
    assert!(matches!(
        fixture
            .call(&token, AgentCall::Capabilities(Default::default()))
            .await,
        Ok(Some(AgentReply::Capabilities(_)))
    ));
    let credential = fixture
        .engine
        .accept_agent_credential(&token, fixture.endpoint.connect())
        .await
        .unwrap();
    let pending = fixture
        .engine
        .agent_pending(&credential)
        .await
        .expect("the other result still waits");
    assert_eq!(
        pending.ended_task_ids,
        std::slice::from_ref(&second.task_id)
    );

    let wait_for = |task_ids| {
        fixture.call(
            &token,
            AgentCall::TaskWait(TaskWaitCall {
                acknowledge: None,
                task_ids,
                timeout_seconds: Some(1),
                all: false,
            }),
        )
    };
    let Ok(Some(AgentReply::TaskWait(default))) = wait_for(None).await else {
        panic!("expected the default wait to return the sibling result");
    };
    assert_eq!(
        default
            .tasks
            .iter()
            .map(|task| task.task_id.as_str())
            .collect::<Vec<_>>(),
        [second.task_id.as_str()],
    );
    let Ok(Some(AgentReply::TaskWait(named))) = wait_for(Some(vec![first.task_id.clone()])).await
    else {
        panic!("expected the named wait to return the requested result");
    };
    assert_eq!(named.tasks.len(), 1);
    assert_eq!(named.tasks[0].task_id, first.task_id);

    let control = fixture.engine.read_session_control(&parent).unwrap();
    assert_eq!(
        control.summary.queue.entries[0].delivery_turn_id.as_deref(),
        Some(turn.as_str())
    );
    assert!(
        delivered_as(&first.task_id, DeliveryState::Queued),
        "a hint does not confirm delivery"
    );
    fixture.script.release(&prompt);
    fixture.settled(&parent, 2).await;
    assert!(delivered_as(&first.task_id, DeliveryState::Delivered));
    assert!(delivered_as(&second.task_id, DeliveryState::Delivered));
}

/// Force contention on the single Tokio worker. The controller can issue
/// Stop and timers can still advance while the engine lock is unavailable.
#[tokio::test]
async fn eight_streaming_children_do_not_block_the_scheduler_behind_storage() {
    let (fixture, _store) = checked_fixture().await;
    let (parent, token) = fixture.session("hold:parent").await;
    let mut children = vec![];
    for n in 0..8 {
        let brief = format!("hold:stream-{n}");
        let task = fixture
            .delegate(&token, agent_delegate_tests::delegate_call(&brief))
            .await
            .unwrap();
        children.push((brief, task.session_id));
    }
    let prompts: Vec<_> = children.iter().map(|(brief, _)| brief.as_str()).collect();
    fixture.received_all(&prompts).await;
    let stop = Command::Interrupt {
        command_id: id(),
        session_id: parent.clone(),
        turn_id: fixture.working_turn(&parent),
    };
    #[cfg(feature = "measure")]
    crate::measurement::take();
    let owner = fixture.engine.clone();
    let (ready, held) = tokio::sync::oneshot::channel();
    let (release, wait) = std::sync::mpsc::channel();
    let holder = tokio::task::spawn_blocking(move || {
        let _guard = owner.0.lock_state().unwrap();
        ready.send(()).unwrap();
        wait.recv_timeout(Duration::from_millis(500)).is_ok()
    });
    held.await.unwrap();
    let started = std::time::Instant::now();
    for brief in &prompts {
        fixture.script.release(&format!("{brief}#stream"));
    }
    let engine = fixture.engine.clone();
    let stopped = tokio::task::spawn_blocking(move || engine.dispatch(stop));
    for brief in &prompts {
        fixture
            .script
            .release_of(&format!("{brief}#sent"))
            .notified()
            .await;
    }
    tokio::time::sleep(Duration::from_millis(10)).await;
    let elapsed = started.elapsed();
    let _ = release.send(());
    let responsive = holder.await.unwrap();
    assert!(stopped.await.unwrap().accepted);
    fixture.settled(&parent, 0).await;
    for (_, child) in children {
        fixture.settled(&child, 0).await;
    }
    #[cfg(feature = "measure")]
    {
        let m = crate::measurement::take();
        eprintln!(
            "scheduler probe {elapsed:?}, lock {:?}, commit {:?}",
            m.lock_all, m.commit
        );
    }
    assert!(
        responsive,
        "timer waited for the lock watchdog: {elapsed:?}"
    );
}

#[path = "remote_agent_tests.rs"]
mod remote_agent_tests;

/// D-106: an agent can neither see nor start a Session with a model the user
/// hid, named or inherited, and never chooses or passes on Persistent.
#[tokio::test]
async fn an_agent_starts_no_session_with_a_hidden_model_or_the_persistent_effort() {
    let (fixture, _store) = checked_fixture().await;
    let (_, token) = fixture.session_in("edits", "hold:caller").await;
    let hide = |models: &[&str]| {
        let hidden = bytebite_code_contracts::HiddenModels {
            models: models.iter().map(|id| id.to_string()).collect(),
            ..Default::default()
        };
        let saved = fixture.engine.dispatch(Command::SaveSetting {
            command_id: id(),
            setting: hidden.setting("default"),
        });
        assert!(saved.accepted, "{saved:?}");
    };
    hide(&["model-a"]);
    let before = fixture.session_count();
    for start in [
        start_call("inherited"),
        StartSessionCall {
            model: Some("model-a".into()),
            ..start_call("named")
        },
    ] {
        assert_eq!(
            code(fixture.start_session(&token, start).await),
            AgentErrorCode::ModelUnavailable
        );
    }
    assert_eq!(fixture.session_count(), before);
    let listed = fixture.capabilities(&token).await;
    let shown = |instance: &str| -> Vec<String> {
        let provider = listed
            .providers
            .iter()
            .find(|provider| provider.provider_instance == instance)
            .unwrap();
        provider.models.iter().map(|m| m.id.clone()).collect()
    };
    assert_eq!(shown("default"), ["model-b"]);
    assert_eq!(shown("second"), ["model-a", "model-b"]);

    hide(&[]);
    {
        let mut state = fixture.engine.0.lock_state().unwrap();
        let check = state.provider_checks.get_mut("default").unwrap();
        let model = &mut check.availability.as_mut().unwrap().models[0];
        model.efforts.push("persistent".into());
        for session in state.sessions.values_mut() {
            for turn in &mut session.detail.turns {
                turn.model_selection.effort = Some("persistent".into());
            }
        }
    }
    let asked = StartSessionCall {
        effort: Some("persistent".into()),
        ..start_call("asked")
    };
    assert_eq!(
        code(fixture.start_session(&token, asked).await),
        AgentErrorCode::ModelUnavailable
    );
    let started = fixture
        .start_session(&token, start_call("inherited effort"))
        .await
        .unwrap();
    assert_eq!(started.effort.as_deref(), Some("low"));
    fixture.script.release("hold:caller");
}
