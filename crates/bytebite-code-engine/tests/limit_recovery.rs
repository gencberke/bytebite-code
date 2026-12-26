//! Resume after a provider usage limit (GEN-72) on a real store: arming, the
//! one continuation per limited Turn, its queue rules, restart and the
//! conditions that clear an arm. The peer is scripted; timing uses the wall
//! clock, as the engine's wake does.
use async_trait::async_trait;
use bytebite_code_contracts::{
    BackgroundTaskState, Command, CommandReceipt, ProviderCapabilities, SessionLimit, Setting,
    SubagentState, Turn, TurnLimit, TurnStatus,
};
use bytebite_code_engine::{Engine, ProviderRegistry};
use bytebite_code_provider::{
    AttachmentStatus, Provider, ProviderControl, ProviderDescriptor, ProviderRuntime,
    ProviderVersion, RuntimeLaunch, RuntimeRegistry, TurnEnd, TurnRequest,
    protocol::{Outcome, ProviderEvent, SubagentEvent},
};
use std::{
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};
use tempfile::TempDir;
use tokio::sync::{Notify, mpsc};

const PROMPT: &str = "Continue where you left off.";
const REFERENCE: &str = "limited provider conversation";

fn now_ms() -> f64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_millis() as f64
}

#[derive(Default)]
struct Controls {
    /// Every Turn's conversation reference and text, in order.
    inputs: Mutex<Vec<(Option<String>, String)>>,
    /// The outcome of the next Turn whose text is not a script.
    next: Mutex<Vec<Outcome>>,
    refuse_prepare: AtomicBool,
    retry_without_work: AtomicBool,
    retry_subagents: Mutex<Vec<SubagentEvent>>,
    release: Notify,
    /// Holds the next version check until `proceed`, after signalling `checking`.
    hold_prepare: AtomicBool,
    checking: Notify,
    proceed: Notify,
    /// Opt-in runtime reuse identity; `reuse_second` changes it to force a new runtime.
    reuse_key: AtomicBool,
    reuse_second: AtomicBool,
    closed: AtomicBool,
}

#[derive(Clone, Default)]
struct Peer(Arc<Controls>);

impl Peer {
    fn prompts(&self) -> usize {
        self.inputs()
            .iter()
            .filter(|(_, text)| text == PROMPT)
            .count()
    }

    fn inputs(&self) -> Vec<(Option<String>, String)> {
        self.0.inputs.lock().unwrap().clone()
    }
}

/// `limit:<offset ms>` fails limited with a reset that far from now; `limit:none`
/// fails limited without one. A `wait-` prefix holds the Turn until released.
fn scripted(text: &str) -> Option<(bool, Outcome)> {
    let text = text.strip_prefix("unconfirmed-").unwrap_or(text);
    let (wait, text) = text
        .strip_prefix("wait-")
        .map_or((false, text), |rest| (true, rest));
    let reset = text.strip_prefix("limit:")?;
    let resets_at_ms = match reset {
        "none" => None,
        offset => Some(now_ms() + offset.parse::<f64>().unwrap()),
    };
    Some((
        wait,
        Outcome::Failed {
            message: "You've hit your usage limit.".into(),
            detail: None,
            limit: Some(TurnLimit { resets_at_ms }),
        },
    ))
}

struct Runtime {
    peer: Peer,
    reference: Option<String>,
}

#[async_trait]
impl ProviderRuntime for Runtime {
    async fn attach(
        &mut self,
        _: &mut mpsc::UnboundedReceiver<ProviderControl>,
        _: &mpsc::UnboundedSender<ProviderEvent>,
    ) -> Result<AttachmentStatus, String> {
        Ok(AttachmentStatus::Ready)
    }

    async fn send_turn(
        &mut self,
        request: TurnRequest,
        controls: &mut mpsc::UnboundedReceiver<ProviderControl>,
        events: &mpsc::UnboundedSender<ProviderEvent>,
    ) -> Result<Option<TurnEnd>, String> {
        self.peer
            .0
            .inputs
            .lock()
            .unwrap()
            .push((self.reference.clone(), request.text.clone()));
        // `unconfirmed-` ends before the provider confirms a conversation.
        if self.reference.is_none() && !request.text.starts_with("unconfirmed-") {
            events
                .send(ProviderEvent::ConversationConfirmed {
                    reference: REFERENCE.into(),
                })
                .unwrap();
        }
        if request.text == PROMPT && !self.peer.0.retry_without_work.load(Ordering::SeqCst) {
            // Codex can send the full reply with no earlier delta.
            events
                .send(ProviderEvent::ItemUpdated {
                    completed: true,
                    reference: "message".into(),
                    item_kind: bytebite_code_contracts::ItemKind::AssistantMessage,
                    text: "provider resumed work".into(),
                    work: None,
                })
                .unwrap();
        } else if request.text != PROMPT {
            events
                .send(ProviderEvent::Text {
                    text: "provider started work".into(),
                })
                .unwrap();
        }
        if request.text == PROMPT {
            let subagents = std::mem::take(&mut *self.peer.0.retry_subagents.lock().unwrap());
            for event in subagents {
                events.send(ProviderEvent::Subagent { event }).unwrap();
            }
        }
        if let Some(offset) = request.text.strip_prefix("limit-bg:") {
            use bytebite_code_provider::background_task::{BackgroundEvent, DescribedTask};
            let resets_at_ms =
                (offset != "none").then(|| now_ms() + offset.parse::<f64>().unwrap());
            events
                .send(ProviderEvent::BackgroundTask {
                    event: BackgroundEvent::Observed(DescribedTask {
                        id: "job".into(),
                        item_reference: None,
                        kind: bytebite_code_contracts::BackgroundTaskKind::Command,
                        label: "job".into(),
                        output_while_running: false,
                    }),
                })
                .unwrap();
            return Ok(Some(TurnEnd {
                cessation_confirmed: true,
                outcome: Outcome::Failed {
                    message: "You've hit your usage limit.".into(),
                    detail: None,
                    limit: Some(TurnLimit { resets_at_ms }),
                },
                usage: None,
                retain_runtime: true,
            }));
        }
        let (wait, outcome) = scripted(&request.text).unwrap_or_else(|| {
            let mut next = self.peer.0.next.lock().unwrap();
            (
                false,
                if next.is_empty() {
                    Outcome::Completed
                } else {
                    next.remove(0)
                },
            )
        });
        if wait {
            // A Stop is recorded, and the provider still reports its limit.
            tokio::select! {
                () = self.peer.0.release.notified() => {}
                Some(ProviderControl::Interrupt) = controls.recv() => {}
            }
        }
        // A closing end gives the next Turn a fresh runtime that resumes the reference.
        Ok(Some(TurnEnd::closing(outcome)))
    }

    async fn close(self: Box<Self>) -> Result<(), String> {
        self.peer.0.closed.store(true, Ordering::SeqCst);
        Ok(())
    }
}

#[async_trait]
impl Provider for Peer {
    fn for_turn(&self) -> Arc<dyn Provider> {
        Arc::new(self.clone())
    }

    fn runtime_reuse_key(
        &self,
        _: &RuntimeLaunch,
    ) -> Option<bytebite_code_provider::execution::RuntimeReuseKey> {
        self.0.reuse_key.load(Ordering::SeqCst).then(|| {
            bytebite_code_provider::execution::RuntimeReuseKey {
                tool_restrictions: Some(if self.0.reuse_second.load(Ordering::SeqCst) {
                    "second"
                } else {
                    "first"
                }),
                ..Default::default()
            }
        })
    }

    fn descriptor(&self) -> ProviderDescriptor {
        ProviderDescriptor {
            name: "Claude".into(),
            runtime_mode: "test".into(),
            requires_setup: false,
            capabilities: ProviderCapabilities {
                continuation: true,
                interrupt: true,
                ..Default::default()
            },
        }
    }

    async fn prepare_version_owned(
        self: Arc<Self>,
        _: std::path::PathBuf,
        _: Option<Arc<dyn RuntimeRegistry>>,
    ) -> Result<Option<ProviderVersion>, String> {
        if self.0.refuse_prepare.load(Ordering::SeqCst) {
            return Err("scripted admission refusal".into());
        }
        if self.0.hold_prepare.swap(false, Ordering::SeqCst) {
            self.0.checking.notify_one();
            self.0.proceed.notified().await;
        }
        Ok(None)
    }

    async fn open_runtime(
        &self,
        launch: RuntimeLaunch,
        _: &mpsc::UnboundedSender<ProviderEvent>,
    ) -> Result<Box<dyn ProviderRuntime + '_>, String> {
        Ok(Box::new(Runtime {
            peer: self.clone(),
            reference: launch.conversation_reference,
        }))
    }
}

struct Fixture {
    root: TempDir,
    peer: Peer,
}

impl Fixture {
    fn new() -> Self {
        Self {
            root: TempDir::new().unwrap(),
            peer: Peer::default(),
        }
    }

    /// Opens the store as the host does; startup readiness rebuilds saved arms.
    fn open(&self) -> Engine {
        let engine = Engine::open_with_registry(
            self.root.path().into(),
            ProviderRegistry::new("limited", Arc::new(self.peer.clone())).unwrap(),
            self.root.path().join("store"),
        );
        engine.start_provider_checks();
        engine
    }

    /// A Session whose first Turn ran `text`; returns once that Turn settled.
    async fn session(&self, engine: &Engine, text: &str) -> (String, String) {
        let receipt = engine.dispatch(Command::StartSession {
            command_id: format!("start {text} {}", now_ms()),
            text: text.into(),
            expected_draft_revision: None,
        });
        assert!(receipt.accepted, "{receipt:?}");
        let session = receipt.session_id.unwrap();
        let turn = receipt.turn_id.unwrap();
        if !text.starts_with("wait-") {
            wait(|| !latest(engine, &session).status.is_active()).await;
        }
        (session, turn)
    }
}

fn set_auto_resume(engine: &Engine, enabled: bool) {
    let receipt = engine.dispatch(Command::SaveSetting {
        command_id: format!("auto resume {enabled}"),
        setting: Setting {
            key: "general.autoResumeLimited".into(),
            value: enabled.into(),
        },
    });
    assert!(receipt.accepted, "{receipt:?}");
}

async fn wait(mut ready: impl FnMut() -> bool) {
    let deadline = Instant::now() + Duration::from_secs(10);
    while !ready() {
        assert!(Instant::now() < deadline, "condition did not become true");
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
}

fn limit(engine: &Engine, session: &str) -> Option<SessionLimit> {
    engine
        .read_session_control(session)
        .unwrap()
        .summary
        .limit
        .map(|limit| *limit)
}

fn turns(engine: &Engine, session: &str) -> Vec<Turn> {
    engine.detail(session).unwrap().session.turns
}

fn latest(engine: &Engine, session: &str) -> Turn {
    turns(engine, session).pop().unwrap()
}

fn resume(engine: &Engine, id: &str, session: &str, turn: &str) -> CommandReceipt {
    engine.dispatch(Command::ResumeLimitedTurn {
        command_id: id.into(),
        session_id: session.into(),
        turn_id: turn.into(),
    })
}

fn arm(engine: &Engine, id: &str, session: &str, turn: &str, enabled: bool) -> CommandReceipt {
    engine.dispatch(Command::SetLimitAutoResume {
        command_id: id.into(),
        session_id: session.into(),
        turn_id: turn.into(),
        enabled,
    })
}

fn queue(engine: &Engine, session: &str, text: &str) {
    let selection = latest(engine, session).model_selection;
    let receipt = engine.dispatch(Command::QueueMessage {
        stopping_turn_id: None,
        command_id: format!("queue {text}"),
        session_id: session.into(),
        text: text.into(),
        model_selection: selection,
    });
    assert!(receipt.accepted, "{receipt:?}");
}

/// No public signal marks a wake that declined to start, so a wrong start gets
/// this long to appear before the test checks that nothing started.
async fn settle_window() {
    tokio::time::sleep(Duration::from_millis(400)).await;
}

#[tokio::test]
async fn manual_resume_continues_once_on_the_same_conversation_and_releases_the_queue() {
    let f = Fixture::new();
    let engine = f.open();
    let (session, turn) = f.session(&engine, "wait-limit:none").await;
    wait(|| latest(&engine, &session).status == TurnStatus::Working).await;
    queue(&engine, &session, "queued after the limit");
    f.peer.0.release.notify_one();
    wait(|| latest(&engine, &session).status == TurnStatus::Failed).await;

    let limited = latest(&engine, &session);
    assert_eq!(limited.limit, Some(TurnLimit { resets_at_ms: None }));
    let control = engine.read_session_control(&session).unwrap();
    assert_eq!(
        control.summary.limit.map(|limit| *limit),
        Some(SessionLimit {
            turn_id: turn.clone(),
            resets_at_ms: None,
            auto_resume_at_ms: None,
            obstacle: None,
        })
    );
    assert!(control.summary.queue.paused);
    assert_eq!(
        control.summary.queue.pause_reason.as_deref(),
        Some("Usage limit reached")
    );
    let refused = arm(&engine, "arm without reset", &session, &turn, true);
    assert!(!refused.accepted);
    assert_eq!(
        refused.error.as_deref(),
        Some("The provider did not report when this limit resets.")
    );

    let first = resume(&engine, "resume", &session, &turn);
    assert!(first.accepted, "{first:?}");
    assert_eq!(resume(&engine, "resume", &session, &turn), first);
    let second = resume(&engine, "resume again", &session, &turn);
    assert!(!second.accepted);
    assert_eq!(limit(&engine, &session), None);

    // The continuation resumes the conversation, then the released queue runs.
    wait(|| f.peer.inputs().len() == 3).await;
    let inputs = f.peer.inputs();
    assert_eq!(inputs[1], (Some(REFERENCE.into()), PROMPT.into()));
    assert_eq!(
        inputs[2],
        (Some(REFERENCE.into()), "queued after the limit".into())
    );
    let all = turns(&engine, &session);
    assert_eq!(
        all[1]
            .limit_continuation
            .as_ref()
            .map(|c| (c.turn_id.as_str(), c.automatic)),
        Some((turn.as_str(), false))
    );
    assert_eq!(f.peer.prompts(), 1);
}

#[tokio::test]
async fn automatic_resume_runs_once_at_the_reset_and_leaves_the_queue_held() {
    let f = Fixture::new();
    let engine = f.open();
    set_auto_resume(&engine, true);
    let (session, turn) = f.session(&engine, "wait-limit:600").await;
    wait(|| latest(&engine, &session).status == TurnStatus::Working).await;
    queue(&engine, &session, "held message");
    f.peer.0.release.notify_one();
    wait(|| latest(&engine, &session).status == TurnStatus::Failed).await;
    let armed = limit(&engine, &session).unwrap();
    assert_eq!(armed.auto_resume_at_ms, armed.resets_at_ms);
    assert!(armed.auto_resume_at_ms.unwrap() > now_ms());
    assert_eq!(f.peer.prompts(), 0, "nothing starts before the reset");

    wait(|| f.peer.prompts() == 1).await;
    wait(|| latest(&engine, &session).status == TurnStatus::Completed).await;
    settle_window().await;
    assert_eq!(f.peer.prompts(), 1);
    assert_eq!(f.peer.inputs().len(), 2, "the held message did not run");
    let continuation = latest(&engine, &session);
    assert_eq!(
        continuation
            .limit_continuation
            .map(|c| (c.turn_id, c.automatic)),
        Some((turn, true))
    );
    let control = engine.read_session_control(&session).unwrap();
    assert_eq!(control.summary.limit, None);
    assert!(control.summary.queue.paused);
    assert_eq!(control.summary.queue.entries.len(), 1);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_wake_and_a_click_at_the_reset_start_one_continuation() {
    let f = Fixture::new();
    let engine = f.open();
    set_auto_resume(&engine, true);
    let (session, turn) = f.session(&engine, "limit:300").await;
    f.peer.0.hold_prepare.store(true, Ordering::SeqCst);
    // The wake's version check is off the lock while the click is admitted.
    f.peer.0.checking.notified().await;
    let manual = resume(&engine, "click at the reset", &session, &turn);
    assert!(manual.accepted, "{manual:?}");
    f.peer.0.proceed.notify_one();
    wait(|| f.peer.prompts() >= 1).await;
    wait(|| !latest(&engine, &session).status.is_active()).await;
    settle_window().await;
    assert_eq!(f.peer.prompts(), 1);
    let all = turns(&engine, &session);
    assert_eq!(all.len(), 2);
    assert!(!all[1].limit_continuation.as_ref().unwrap().automatic);
}

#[tokio::test]
async fn a_saved_arm_survives_restart_and_claims_once() {
    let f = Fixture::new();
    let engine = f.open();
    set_auto_resume(&engine, true);
    let (session, turn) = f.session(&engine, "limit:1500").await;
    assert!(
        limit(&engine, &session)
            .unwrap()
            .auto_resume_at_ms
            .is_some()
    );
    drop(engine);

    let engine = f.open();
    let restored = limit(&engine, &session).unwrap();
    assert_eq!(restored.turn_id, turn);
    assert!(restored.auto_resume_at_ms.is_some());
    wait(|| f.peer.prompts() == 1).await;
    wait(|| !latest(&engine, &session).status.is_active()).await;
    settle_window().await;
    assert_eq!(f.peer.prompts(), 1);
    assert_eq!(f.peer.inputs()[1].0.as_deref(), Some(REFERENCE));
}

#[tokio::test]
async fn cancel_and_a_newer_turn_clear_the_arm() {
    let f = Fixture::new();
    let engine = f.open();
    let (session, turn) = f.session(&engine, "limit:300").await;
    assert_eq!(limit(&engine, &session).unwrap().auto_resume_at_ms, None);
    // Resume at reset works with the setting off; Cancel clears it.
    assert!(arm(&engine, "arm", &session, &turn, true).accepted);
    assert!(
        limit(&engine, &session)
            .unwrap()
            .auto_resume_at_ms
            .is_some()
    );
    assert!(arm(&engine, "cancel", &session, &turn, false).accepted);
    assert_eq!(limit(&engine, &session).unwrap().auto_resume_at_ms, None);
    settle_window().await;
    assert_eq!(f.peer.prompts(), 0);
    // A reset that has passed since still arms, and claims at once.
    assert!(arm(&engine, "arm late", &session, &turn, true).accepted);
    wait(|| f.peer.prompts() == 1).await;

    let (session, turn) = f.session(&engine, "limit:300").await;
    assert!(arm(&engine, "arm newer", &session, &turn, true).accepted);
    let send = engine.dispatch(Command::SendMessage {
        command_id: "newer".into(),
        session_id: session.clone(),
        text: "a newer message".into(),
    });
    assert!(send.accepted, "{send:?}");
    assert_eq!(limit(&engine, &session), None);
    wait(|| !latest(&engine, &session).status.is_active()).await;
    settle_window().await;
    assert_eq!(f.peer.prompts(), 1, "only the first Session continued");
    assert!(!resume(&engine, "too late", &session, &turn).accepted);
}

#[tokio::test]
async fn stop_and_a_stale_reset_never_arm() {
    let f = Fixture::new();
    let engine = f.open();
    set_auto_resume(&engine, true);
    let (session, turn) = f.session(&engine, "wait-limit:300").await;
    wait(|| latest(&engine, &session).status == TurnStatus::Working).await;
    let stop = engine.dispatch(Command::Interrupt {
        command_id: "stop".into(),
        session_id: session.clone(),
        turn_id: turn.clone(),
    });
    assert!(stop.accepted, "{stop:?}");
    wait(|| latest(&engine, &session).status == TurnStatus::Failed).await;
    let stopped = limit(&engine, &session).unwrap();
    assert!(stopped.resets_at_ms.is_some());
    assert_eq!(stopped.auto_resume_at_ms, None, "the user's Stop wins");
    // The user may still choose Resume at reset.
    assert!(arm(&engine, "arm after stop", &session, &turn, true).accepted);

    let (session, turn) = f.session(&engine, "limit:-1000").await;
    let stale = limit(&engine, &session).unwrap();
    assert!(stale.resets_at_ms.is_some());
    assert_eq!(stale.auto_resume_at_ms, None);
    let refused = arm(&engine, "arm stale", &session, &turn, true);
    assert_eq!(
        refused.error.as_deref(),
        Some("The reported reset time cannot be used to resume automatically.")
    );
}

#[tokio::test]
async fn stop_holds_queued_input_across_restart_and_a_repeated_limit_reset() {
    let f = Fixture::new();
    let engine = f.open();
    set_auto_resume(&engine, true);
    let (session, turn) = f.session(&engine, "wait-limit:1600").await;
    wait(|| latest(&engine, &session).status == TurnStatus::Working).await;
    queue(&engine, &session, "keep exactly once");
    let stop = Command::Interrupt {
        command_id: "stop".into(),
        session_id: session.clone(),
        turn_id: turn.clone(),
    };
    let receipt = engine.dispatch(stop.clone());
    assert!(receipt.accepted);
    wait(|| limit(&engine, &session).is_some()).await;
    let stopped = limit(&engine, &session).unwrap();
    assert_eq!(stopped.auto_resume_at_ms, None);
    let reset = stopped.resets_at_ms.unwrap();
    assert!(arm(&engine, "explicit reset", &session, &turn, true).accepted);
    f.peer.0.retry_without_work.store(true, Ordering::SeqCst);
    f.peer.0.next.lock().unwrap().push(Outcome::Failed {
        message: "Still limited".into(),
        detail: None,
        limit: Some(TurnLimit {
            resets_at_ms: Some(reset),
        }),
    });
    engine.shutdown().await;
    drop(engine);

    let engine = f.open();
    assert_eq!(engine.dispatch(stop), receipt);
    wait(|| turns(&engine, &session).len() == 2 && limit(&engine, &session).is_some()).await;
    let repeated = limit(&engine, &session).unwrap();
    assert_eq!(repeated.auto_resume_at_ms, None);
    assert_eq!(repeated.resets_at_ms, Some(reset));
    engine.shutdown().await;
    drop(engine);

    let engine = f.open();
    settle_window().await;
    assert_eq!(f.peer.inputs().len(), 2);
    assert_eq!(f.peer.prompts(), 1);
    let held = engine.read_session_control(&session).unwrap().summary.queue;
    assert!(held.paused);
    assert_eq!(held.entries.len(), 1);
    let resume_once = || resume(&engine, "manual", &session, &repeated.turn_id);
    let resumed = resume_once();
    assert!(resumed.accepted);
    assert_eq!(resume_once(), resumed);
    wait(|| f.peer.inputs().len() >= 4 && !latest(&engine, &session).status.is_active()).await;
    settle_window().await;
    assert_eq!(
        f.peer.inputs(),
        vec![
            (None, "wait-limit:1600".into()),
            (Some(REFERENCE.into()), PROMPT.into()),
            (Some(REFERENCE.into()), PROMPT.into()),
            (Some(REFERENCE.into()), "keep exactly once".into()),
        ]
    );
    assert!(
        engine
            .read_session_control(&session)
            .unwrap()
            .summary
            .queue
            .entries
            .is_empty()
    );
    engine.shutdown().await;
}

#[tokio::test]
async fn a_refused_automatic_claim_clears_the_arm_and_shows_why() {
    let f = Fixture::new();
    let engine = f.open();
    set_auto_resume(&engine, true);
    let (session, turn) = f.session(&engine, "limit:300").await;
    f.peer.0.refuse_prepare.store(true, Ordering::SeqCst);
    wait(|| limit(&engine, &session).is_some_and(|limit| limit.auto_resume_at_ms.is_none())).await;
    let refused = limit(&engine, &session).unwrap();
    assert_eq!(
        refused.obstacle.as_deref(),
        Some("Provider version check failed: scripted admission refusal")
    );
    assert_eq!(f.peer.prompts(), 0);
    assert_eq!(turns(&engine, &session).len(), 1);

    f.peer.0.refuse_prepare.store(false, Ordering::SeqCst);
    assert!(resume(&engine, "manual after refusal", &session, &turn).accepted);
    wait(|| f.peer.prompts() == 1).await;
}

/// An archived Session never wakes, so archive refuses an armed one rather
/// than drop the resume (GEN-309); the resume still runs at the reset.
#[tokio::test]
async fn an_armed_session_refuses_archive_and_still_resumes() {
    let f = Fixture::new();
    let engine = f.open();
    set_auto_resume(&engine, true);
    let (session, _) = f.session(&engine, "limit:300").await;
    let archived = engine.dispatch(Command::ArchiveSession {
        command_id: "archive".into(),
        session_id: session.clone(),
    });
    assert!(!archived.accepted);
    assert_eq!(
        archived.error.as_deref(),
        Some(
            "This session will resume when its usage limit resets. Cancel the resume, then archive."
        )
    );
    wait(|| f.peer.prompts() == 1).await;
}

// Review fix: quitting while a due arm is admitted keeps the arm for the next run.
#[tokio::test(flavor = "multi_thread")]
async fn quitting_while_an_arm_is_admitted_keeps_it_for_the_next_run() {
    let f = Fixture::new();
    let engine = f.open();
    set_auto_resume(&engine, true);
    let (session, _) = f.session(&engine, "limit:300").await;
    // Hold the wake's version check, not the first message's.
    f.peer.0.hold_prepare.store(true, Ordering::SeqCst);
    f.peer.0.checking.notified().await;
    // The wake's version check is off the lock; the host starts quitting now.
    let quitting = engine.shutdown_within(Duration::from_secs(5));
    f.peer.0.proceed.notify_one();
    settle_window().await;
    let kept = limit(&engine, &session).unwrap();
    assert_eq!(kept.obstacle, None);
    assert!(kept.auto_resume_at_ms.is_some());
    // The quit finishes; the next run starts from the saved store.
    assert!(quitting.await);
    drop(engine);

    let engine = f.open();
    wait(|| f.peer.prompts() == 1).await;
    wait(|| !latest(&engine, &session).status.is_active()).await;
    assert!(
        turns(&engine, &session)[1]
            .limit_continuation
            .as_ref()
            .unwrap()
            .automatic
    );
}

// Review fix: a Session whose conversation was never confirmed cannot continue,
// so its limit offers neither Resume nor an arm.
#[tokio::test]
async fn a_limit_before_the_conversation_is_confirmed_offers_no_resume() {
    let f = Fixture::new();
    let engine = f.open();
    set_auto_resume(&engine, true);
    let (session, _) = f.session(&engine, "unconfirmed-limit:300").await;
    assert!(latest(&engine, &session).limit.is_some());
    assert_eq!(limit(&engine, &session), None);
}

/// Each failure is distinct. Bound the peer so even a broken Cancel can only
/// send one extra prompt, and wait past the last reset before counting.
#[tokio::test]
async fn consecutive_future_limits_can_be_cancelled_without_replaying_a_reset() {
    let f = Fixture::new();
    let engine = f.open();
    set_auto_resume(&engine, true);
    let base = now_ms();
    for offset in [900., 1700.] {
        f.peer.0.next.lock().unwrap().push(Outcome::Failed {
            message: "You've hit your usage limit.".into(),
            detail: None,
            limit: Some(TurnLimit {
                resets_at_ms: Some(base + offset),
            }),
        });
    }
    let (session, original) = f.session(&engine, "limit:350").await;
    wait(|| turns(&engine, &session).len() >= 2 && limit(&engine, &session).is_some()).await;
    assert_eq!(
        limit(&engine, &session).unwrap().auto_resume_at_ms,
        Some(base + 900.)
    );
    wait(|| turns(&engine, &session).len() >= 3 && limit(&engine, &session).is_some()).await;
    let last = limit(&engine, &session).unwrap();
    assert_ne!(last.turn_id, original);
    assert_eq!(last.auto_resume_at_ms, Some(base + 1700.));
    assert!(arm(&engine, "cancel third", &session, &last.turn_id, false).accepted);
    wait(|| now_ms() > base + 1850.).await;
    assert_eq!(f.peer.prompts(), 2);
    assert_eq!(f.peer.inputs().len(), 3);
    assert_eq!(limit(&engine, &session).unwrap().auto_resume_at_ms, None);
}

/// Admission and a different future reset alone do not prove any work.
#[tokio::test]
async fn a_new_reset_without_work_requires_an_explicit_choice_even_after_relaunch() {
    let f = Fixture::new();
    let engine = f.open();
    set_auto_resume(&engine, true);
    f.peer.0.retry_without_work.store(true, Ordering::SeqCst);
    let reset = now_ms() + 1200.;
    f.peer.0.next.lock().unwrap().push(Outcome::Failed {
        message: "Allowance still exhausted.".into(),
        detail: None,
        limit: Some(TurnLimit {
            resets_at_ms: Some(reset),
        }),
    });
    let (session, _) = f.session(&engine, "limit:300").await;
    wait(|| turns(&engine, &session).len() == 2 && limit(&engine, &session).is_some()).await;
    let last = limit(&engine, &session).unwrap();
    assert_eq!(last.resets_at_ms, Some(reset));
    assert_eq!(last.auto_resume_at_ms, None);
    assert!(last.obstacle.is_some());
    engine.shutdown().await;
    drop(engine);
    let reopened = f.open();
    wait(|| now_ms() > reset + 200.).await;
    assert_eq!(f.peer.prompts(), 1);
    assert!(resume(&reopened, "explicit resume", &session, &last.turn_id).accepted);
    wait(|| f.peer.prompts() == 2).await;
    reopened.shutdown().await;
}

/// Only the normalized launch of new root work is enough to rearm a limited
/// automatic continuation. Late child reports can arrive without a prompt.
#[tokio::test]
async fn native_subagent_launch_rearms_a_limit_but_cleanup_and_replay_do_not() {
    let launch = SubagentEvent {
        reference: "native-child".into(),
        state: Some(SubagentState::Running),
        ..SubagentEvent::default()
    };
    let cleanup = SubagentEvent {
        state: Some(SubagentState::Unknown),
        ..launch.clone()
    };
    let replay = SubagentEvent {
        reopen: true,
        ..launch.clone()
    };
    for (events, productive) in [
        (vec![launch], true),
        (vec![cleanup.clone()], false),
        (vec![cleanup, replay], false),
    ] {
        let f = Fixture::new();
        let engine = Engine::open_with_managed_workspaces(
            f.root.path().into(),
            ProviderRegistry::new("limited", Arc::new(f.peer.clone())).unwrap(),
            f.root.path().join("store"),
        );
        engine.start_provider_checks();
        set_auto_resume(&engine, true);
        f.peer.0.retry_without_work.store(true, Ordering::SeqCst);
        *f.peer.0.retry_subagents.lock().unwrap() = events;
        let reset = now_ms() + 1800.;
        f.peer.0.next.lock().unwrap().push(Outcome::Failed {
            message: "Allowance still exhausted.".into(),
            detail: None,
            limit: Some(TurnLimit {
                resets_at_ms: Some(reset),
            }),
        });
        let (session, original) = f.session(&engine, "limit:300").await;
        wait(|| limit(&engine, &session).is_some_and(|limit| limit.turn_id != original)).await;
        let last = limit(&engine, &session).unwrap();
        assert_eq!(f.peer.prompts(), 1);
        assert_eq!(last.auto_resume_at_ms, productive.then_some(reset));
        assert_eq!(last.obstacle.is_none(), productive);
        if productive {
            assert!(arm(&engine, "cancel test retry", &session, &last.turn_id, false).accepted);
        }
        engine.shutdown().await;
        let raw = std::fs::read_to_string(
            engine
                .provider_log_directory()
                .unwrap()
                .join("events.jsonl"),
        )
        .unwrap();
        let events: Vec<serde_json::Value> = raw
            .lines()
            .map(|line| serde_json::from_str(line).unwrap())
            .collect();
        let count = |op: &str, phase: &str| {
            events
                .iter()
                .filter(|entry| {
                    let activity = &entry["event"]["activity"];
                    activity["operation"] == op && activity["phase"] == phase
                })
                .count()
        };
        assert_eq!(count("limitResume", "admitted"), 1);
        assert_eq!(count("nativeChild", "observed"), 1);
        assert!(!raw.contains("native-child") && !raw.contains("Allowance still exhausted"));
    }
}

// A runtime pinned by live background work is never closed to make
// room for a limit continuation whose runtime identity changed.
#[tokio::test]
async fn a_manual_resume_refuses_to_replace_a_runtime_pinned_by_background_work() {
    let f = Fixture::new();
    f.peer.0.reuse_key.store(true, Ordering::SeqCst);
    let engine = f.open();
    let (session, turn) = f.session(&engine, "limit-bg:none").await;
    let tasks = engine.read_background_tasks(&session).unwrap().tasks;
    assert_eq!(tasks.len(), 1);
    assert!(matches!(&tasks[0].state, BackgroundTaskState::Running));

    f.peer.0.reuse_second.store(true, Ordering::SeqCst);
    let receipt = resume(&engine, "resume with pinned background", &session, &turn);
    assert!(!receipt.accepted, "{receipt:?}");
    assert_eq!(
        receipt.error.as_deref(),
        Some("Wait for background work or stop it before resuming.")
    );
    assert_eq!(f.peer.inputs().len(), 1, "no continuation prompt was sent");
    assert_eq!(f.peer.prompts(), 0);
    let tasks = engine.read_background_tasks(&session).unwrap().tasks;
    assert!(
        matches!(&tasks[0].state, BackgroundTaskState::Running),
        "the pinned background task was not lost: {:?}",
        tasks[0].state
    );
    let kept = limit(&engine, &session).unwrap();
    assert_eq!(kept.turn_id, turn);
    assert_eq!(kept.auto_resume_at_ms, None);
    assert!(
        !f.peer.0.closed.load(Ordering::SeqCst),
        "the original runtime is still attached"
    );
    // Returning to the same launch can still use the original process.
    f.peer.0.reuse_second.store(false, Ordering::SeqCst);
    assert!(resume(&engine, "resume with same runtime", &session, &turn).accepted);
    wait(|| f.peer.prompts() == 1).await;
    engine.shutdown().await;
}

#[tokio::test]
async fn an_automatic_resume_pinned_by_background_work_clears_its_arm_without_replacing_the_runtime()
 {
    let f = Fixture::new();
    f.peer.0.reuse_key.store(true, Ordering::SeqCst);
    let engine = f.open();
    set_auto_resume(&engine, true);
    let (session, turn) = f.session(&engine, "limit-bg:1000").await;
    wait(|| limit(&engine, &session).is_some_and(|limit| limit.auto_resume_at_ms.is_some())).await;
    f.peer.0.reuse_second.store(true, Ordering::SeqCst);
    wait(|| limit(&engine, &session).is_some_and(|limit| limit.obstacle.is_some())).await;
    let refused = limit(&engine, &session).unwrap();
    assert_eq!(refused.turn_id, turn);
    assert_eq!(refused.auto_resume_at_ms, None);
    assert_eq!(
        refused.obstacle.as_deref(),
        Some("Wait for background work or stop it before resuming.")
    );
    settle_window().await;
    assert_eq!(f.peer.inputs().len(), 1, "no continuation prompt was sent");
    assert_eq!(f.peer.prompts(), 0);
    assert_eq!(latest(&engine, &session).status, TurnStatus::Failed);
    let tasks = engine.read_background_tasks(&session).unwrap().tasks;
    assert!(
        matches!(&tasks[0].state, BackgroundTaskState::Running),
        "the pinned background task was not lost: {:?}",
        tasks[0].state
    );
    assert!(
        !f.peer.0.closed.load(Ordering::SeqCst),
        "the original runtime is still attached"
    );
    engine.shutdown().await;
}
