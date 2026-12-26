//! Compaction on a real store (GEN-73, idle-compaction spec CP1 to CP5): the compaction Turn and its notice, the queue, steer, Stop, limit
//! and failure rules, While you're away, When you return and silence in the shell. The peer
//! reports its context; a stale Session is one whose latest Turn settled long
//! enough ago, moved back in live state instead of waiting.
use super::*;
use async_trait::async_trait;
use base64::{Engine as _, engine::general_purpose::STANDARD};
use bytebite_code_contracts::{
    AttachedMessageTarget, Compaction, CompactionState, CompactionTrigger,
    IDLE_COMPACTION_SETTING_KEY, ProviderCommandKind, ProviderCommandSource, SkillSelection,
    TurnContextUsage,
};
use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use tokio::{
    sync::Notify,
    time::{Duration, sleep, timeout},
};

const CONTEXT: u32 = 245_031;
const AFTER: u32 = 41_207;
const STALE: f64 = 71.0 * 60_000.0;

/// What the provider does with a compaction.
#[derive(Clone, Copy, PartialEq)]
enum Step {
    Complete,
    /// Waits for `release`, then completes; Stop interrupts it.
    Hold,
    Fail,
    Limit,
    /// Ends the Turn as completed without confirming the compaction.
    Unconfirmed,
    /// Confirms it without a context after, having reported the compaction
    /// request's own usage meanwhile, as Codex does.
    CompleteWithoutAfter,
}

#[derive(Default)]
struct Script {
    /// The context each ordinary Turn reports.
    context: AtomicU32,
    /// The prompt cache lifetime each ordinary Turn reports; zero reports none.
    cache_minutes: AtomicU32,
    /// Whether the folder's command list offers the scripted review Skill.
    skill_catalog: AtomicBool,
    steps: Mutex<VecDeque<Step>>,
    release: Notify,
    texts: Mutex<Vec<String>>,
    /// Each request's text, attachment count and Skill count.
    requests: Mutex<Vec<(String, usize, usize)>>,
}

#[derive(Clone, Default)]
struct Peer(Arc<Script>);

impl Peer {
    fn texts(&self) -> Vec<String> {
        self.0.texts.lock().unwrap().clone()
    }
    fn requests(&self) -> Vec<(String, usize, usize)> {
        self.0.requests.lock().unwrap().clone()
    }
    fn next(&self, step: Step) {
        self.0.steps.lock().unwrap().push_back(step);
    }
}

#[async_trait]
impl Provider for Peer {
    fn for_turn(&self) -> Arc<dyn Provider> {
        Arc::new(self.clone())
    }
    fn descriptor(&self) -> bytebite_code_provider::ProviderDescriptor {
        bytebite_code_provider::ProviderDescriptor {
            name: "Provider".into(),
            requires_setup: false,
            runtime_mode: "Provider-defined".into(),
            capabilities: bytebite_code_contracts::ProviderCapabilities {
                attachments: true,
                ..Default::default()
            },
        }
    }
    fn lists_commands(&self) -> bool {
        true
    }
    async fn read_command_catalog(
        &self,
        _: std::path::PathBuf,
        _: Option<Arc<dyn bytebite_code_provider::RuntimeRegistry>>,
        _: bytebite_code_provider::catalog_cancel::CatalogCancel,
    ) -> Result<Vec<bytebite_code_contracts::ProviderCommand>, String> {
        if !self.0.skill_catalog.load(Ordering::SeqCst) {
            return Err("Provider does not list commands".into());
        }
        Ok(vec![
            bytebite_code_contracts::ProviderCommand {
                kind: ProviderCommandKind::Command,
                name: "compact".into(),
                description: Some("Compact the conversation".into()),
                argument_hint: None,
                source: ProviderCommandSource::BuiltIn,
                plugin: None,
                skill_path: None,
                user_invocation_only: false,
            },
            bytebite_code_contracts::ProviderCommand {
                kind: ProviderCommandKind::Skill,
                name: "review".into(),
                description: None,
                argument_hint: None,
                source: ProviderCommandSource::Project,
                plugin: None,
                skill_path: Some("/skills/review/SKILL.md".into()),
                user_invocation_only: false,
            },
        ])
    }
    fn is_compaction(&self, text: &str, only_text: bool) -> bool {
        only_text && text.trim().starts_with("/compact")
    }
    async fn open_runtime(
        &self,
        launch: bytebite_code_provider::RuntimeLaunch,
        _: &tokio::sync::mpsc::UnboundedSender<ProviderEvent>,
    ) -> Result<Box<dyn bytebite_code_provider::ProviderRuntime + '_>, String> {
        let script = self.0.clone();
        Ok(
            bytebite_code_provider_test_support::execution::scripted_runtime(
                launch,
                move |request, mut controls, events| async move {
                    script.texts.lock().unwrap().push(request.text.clone());
                    script.requests.lock().unwrap().push((
                        request.text.clone(),
                        request.attachments.len(),
                        request.skills.len(),
                    ));
                    if request.conversation_reference.is_none() {
                        let _ = events.send(ProviderEvent::ConversationConfirmed {
                            reference: "conversation".into(),
                        });
                    }
                    let compacted = || {
                        let _ = events.send(ProviderEvent::Compacted {
                            tokens_before: None,
                            tokens_after: Some(AFTER),
                        });
                        Outcome::Completed
                    };
                    let outcome = if request.text.starts_with("/compact") {
                        let step = script.steps.lock().unwrap().pop_front();
                        match step.unwrap_or(Step::Complete) {
                            Step::Complete => compacted(),
                            Step::Hold => tokio::select! {
                                _ = script.release.notified() => compacted(),
                                _ = controls.recv() => Outcome::Interrupted,
                            },
                            Step::Fail => Outcome::Failed {
                                message: "Not enough messages to compact.".into(),
                                detail: Some("compact_result: failed".into()),
                                limit: None,
                            },
                            Step::Limit => Outcome::Failed {
                                message: "You've hit your usage limit.".into(),
                                detail: None,
                                limit: Some(TurnLimit {
                                    resets_at_ms: Some(now() + 3_600_000.0),
                                }),
                            },
                            Step::Unconfirmed => Outcome::Completed,
                            Step::CompleteWithoutAfter => {
                                let _ = events.send(ProviderEvent::UsageUpdated {
                                    usage: None,
                                    context: Some(TurnContextUsage {
                                        used_tokens: 22_619,
                                        max_tokens: Some(1_000_000),
                                        prompt_cache_minutes: None,
                                    }),
                                });
                                let _ = events.send(ProviderEvent::Compacted {
                                    tokens_before: None,
                                    tokens_after: None,
                                });
                                Outcome::Completed
                            }
                        }
                    } else {
                        let _ = events.send(ProviderEvent::UsageUpdated {
                            usage: None,
                            context: Some(TurnContextUsage {
                                used_tokens: script.context.load(Ordering::SeqCst),
                                max_tokens: Some(1_000_000),
                                prompt_cache_minutes: match script
                                    .cache_minutes
                                    .load(Ordering::SeqCst)
                                {
                                    0 => None,
                                    minutes => Some(minutes),
                                },
                            }),
                        });
                        let _ = events.send(ProviderEvent::TextCompleted {
                            text: format!("Noted: {}", request.text),
                        });
                        Outcome::Completed
                    };
                    let _ = events.send(ProviderEvent::Terminal { outcome });
                    Ok(())
                },
            ),
        )
    }
}

struct Fixture {
    _dir: tempfile::TempDir,
    _workspace: tempfile::TempDir,
    peer: Peer,
    engine: Engine,
    session: String,
}

impl Fixture {
    /// A Session whose first Turn reported `context` tokens.
    async fn new(context: u32) -> Self {
        Self::with_cache(context, 0).await
    }

    /// As `new`, whose Turns also report this prompt cache lifetime.
    async fn with_cache(context: u32, cache_minutes: u32) -> Self {
        let dir = tempfile::tempdir().unwrap();
        let workspace = tempfile::tempdir().unwrap();
        let peer = Peer::default();
        peer.0.context.store(context, Ordering::SeqCst);
        peer.0.cache_minutes.store(cache_minutes, Ordering::SeqCst);
        let engine = Engine::open(
            workspace.path().into(),
            Arc::new(peer.clone()),
            dir.path().into(),
        );
        engine.start_provider_checks();
        wait_for(|| engine.0.state.lock().unwrap().restart_ready).await;
        let started = engine.dispatch(Command::StartSession {
            command_id: "start".into(),
            text: "Remember the word ALPHA.".into(),
            expected_draft_revision: None,
        });
        assert!(started.accepted, "{started:?}");
        let fixture = Self {
            _dir: dir,
            _workspace: workspace,
            peer,
            engine,
            session: started.session_id.unwrap(),
        };
        fixture.settled().await;
        fixture
    }

    /// The Session as if its latest Turn settled `ms` ago.
    fn idle_for(&self, ms: f64) {
        let mut state = self.engine.0.state.lock().unwrap();
        let session = state.sessions.get_mut(&self.session).unwrap();
        let turn = session.detail.turns.last_mut().unwrap();
        turn.settled_at_ms = turn.settled_at_ms.map(|settled| settled - ms);
    }

    /// The user has been away this many minutes: the Session's compaction
    /// wake follows the moved settle time, as it would have waited for it.
    fn away_for(&self, minutes: f64) {
        self.idle_for(minutes * 60_000.0);
        self.engine.sync_compaction_wakes(
            &mut self.engine.0.state.lock().unwrap(),
            [self.session.as_str()],
        );
    }

    fn compaction_armed(&self) -> bool {
        let state = self.engine.0.state.lock().unwrap();
        state
            .live(&self.session)
            .is_some_and(|live| live.compaction_wake.is_some())
    }

    fn send(&self, id: &str, text: &str) -> CommandReceipt {
        self.engine.dispatch(Command::SendMessage {
            command_id: id.into(),
            session_id: self.session.clone(),
            text: text.into(),
        })
    }

    fn queue(&self, id: &str, text: &str) -> CommandReceipt {
        let selection = self.summary().latest_model_selection;
        self.engine.dispatch(Command::QueueMessage {
            stopping_turn_id: None,
            command_id: id.into(),
            session_id: self.session.clone(),
            text: text.into(),
            model_selection: selection,
        })
    }

    fn summary(&self) -> SessionSummary {
        self.engine.0.state.lock().unwrap().sessions[&self.session]
            .summary
            .clone()
    }

    /// The Session as the sidebar lists it.
    fn listed(&self) -> SessionSummary {
        self.engine
            .subscribe()
            .snapshot
            .sessions
            .into_iter()
            .find(|session| session.id == self.session)
            .unwrap()
    }

    fn latest(&self) -> Turn {
        let state = self.engine.0.state.lock().unwrap();
        state.sessions[&self.session]
            .detail
            .turns
            .last()
            .unwrap()
            .clone()
    }

    /// The compaction notice of the Turn, from saved history.
    fn notice(&self, turn: &str) -> Compaction {
        let detail = self.engine.detail(&self.session).unwrap();
        detail
            .session
            .items
            .iter()
            .find(|item| item.turn_id == turn && item.compaction.is_some())
            .and_then(|item| item.compaction.clone())
            .unwrap_or_else(|| panic!("no compaction notice in {turn}"))
    }

    async fn settled(&self) {
        wait_for(|| {
            let state = self.engine.0.state.lock().unwrap();
            !state.has_runtime(&self.session)
                && !state.sessions[&self.session]
                    .detail
                    .turns
                    .last()
                    .unwrap()
                    .status
                    .is_active()
        })
        .await;
    }

    /// Wait for the Session's Turn at this position to settle.
    async fn turn_settled(&self, position: u32) -> Turn {
        wait_for(|| {
            let turn = self.latest();
            turn.position >= position && !turn.status.is_active()
        })
        .await;
        self.settled().await;
        let detail = self.engine.detail(&self.session).unwrap();
        detail.session.turns[position as usize].clone()
    }

    fn save_setting(&self, value: &str) {
        let receipt = self.engine.dispatch(Command::SaveSetting {
            command_id: format!("setting-{value}"),
            setting: Setting {
                key: IDLE_COMPACTION_SETTING_KEY.into(),
                value: serde_json::json!(value),
            },
        });
        assert!(receipt.accepted, "{receipt:?}");
    }
}

async fn wait_for(mut condition: impl FnMut() -> bool) {
    timeout(Duration::from_secs(5), async {
        while !condition() {
            sleep(Duration::from_millis(5)).await;
        }
    })
    .await
    .expect("condition within the deadline");
}

// CP1: the user's `/compact` is a manual compaction Turn whose notice the
// provider's confirmation settles with the context before and after.
#[tokio::test]
async fn compact_is_a_turn_whose_notice_reports_the_context_before_and_after() {
    let f = Fixture::new(30_000).await;
    let receipt = f.send("compact", "/compact");
    assert!(receipt.accepted, "{receipt:?}");
    let turn = f.turn_settled(1).await;
    assert_eq!(turn.compaction, Some(CompactionTrigger::Manual));
    assert_eq!(turn.status, TurnStatus::Completed);
    let notice = f.notice(&turn.id);
    assert_eq!(notice.state, CompactionState::Completed);
    assert_eq!(
        (notice.tokens_before, notice.tokens_after),
        (Some(30_000), Some(AFTER))
    );
    let detail = f.engine.detail(&f.session).unwrap();
    assert!(detail.session.items.iter().any(|item| {
        item.turn_id == turn.id && item.kind == ItemKind::UserMessage && item.text == "/compact"
    }));
    assert_eq!(f.peer.texts().last().map(String::as_str), Some("/compact"));
}

// CP1: a provider that confirms a compaction without the context after it
// (Codex) shows no counts: the compaction Turn's own usage is the request's,
// not the context left (the lead's choice, GEN-73, after CPL1).
#[tokio::test]
async fn a_compaction_without_a_reported_after_shows_no_turn_usage_as_after() {
    let f = Fixture::new(30_000).await;
    f.peer.next(Step::CompleteWithoutAfter);
    assert!(f.send("compact", "/compact").accepted);
    let turn = f.turn_settled(1).await;
    assert_eq!(turn.status, TurnStatus::Completed);
    let notice = f.notice(&turn.id);
    assert_eq!(notice.state, CompactionState::Completed);
    assert_eq!(notice.tokens_after, None);
}

// CP2: nothing the queue offers stops a compaction: Steer on a queued message
// is refused, and the messages start in order once it completes (the owner's
// decision of 2026-12-08).
#[tokio::test]
async fn a_queued_message_never_stops_the_compaction_and_starts_after_it() {
    let f = Fixture::new(30_000).await;
    f.peer.next(Step::Hold);
    assert!(f.send("compact", "/compact").accepted);
    wait_for(|| f.latest().compaction.is_some()).await;
    let compaction = f.latest();
    let steer = f.engine.dispatch(Command::SteerTurn {
        command_id: "steer".into(),
        session_id: f.session.clone(),
        expected_turn_id: compaction.id.clone(),
        expected_provider_instance: f.summary().provider_instance,
        text: "Also check the tests.".into(),
        skills: None,
    });
    assert_eq!(
        steer.error.as_deref(),
        Some(compaction::STEER_REFUSAL),
        "{steer:?}"
    );
    assert!(f.queue("first", "First queued.").accepted);
    assert!(f.queue("second", "Second queued.").accepted);
    let second = f.summary().queue.entries[1].id.clone();
    let receipt = f.engine.dispatch(Command::SteerQueuedMessage {
        command_id: "now".into(),
        session_id: f.session.clone(),
        expected_turn_id: compaction.id.clone(),
        expected_provider_instance: f.summary().provider_instance,
        message_id: second,
    });
    assert_eq!(
        receipt.error.as_deref(),
        Some(compaction::STEER_REFUSAL),
        "{receipt:?}"
    );
    assert_eq!(f.latest().status, TurnStatus::Working);
    assert_eq!(f.summary().queue.entries.len(), 2);
    f.peer.0.release.notify_one();
    assert_eq!(f.turn_settled(3).await.compaction, None);
    assert_eq!(f.notice(&compaction.id).state, CompactionState::Completed);
    assert_eq!(
        f.peer.texts()[1..],
        [
            "/compact".to_string(),
            "First queued.".to_string(),
            "Second queued.".to_string()
        ]
    );
    assert!(!f.summary().queue.paused);
}

// CP2: Stop holds the waiting messages; a failure holds them with its reason.
#[tokio::test]
async fn stop_and_failure_hold_the_queue_with_their_reasons() {
    let f = Fixture::new(30_000).await;
    f.peer.next(Step::Hold);
    assert!(f.send("compact", "/compact").accepted);
    wait_for(|| f.latest().compaction.is_some()).await;
    let stopped = f.latest();
    assert!(f.queue("queued", "After the compaction.").accepted);
    let stop = f.engine.dispatch(Command::Interrupt {
        command_id: "stop".into(),
        session_id: f.session.clone(),
        turn_id: stopped.id.clone(),
    });
    assert!(stop.accepted, "{stop:?}");
    f.turn_settled(1).await;
    assert_eq!(f.notice(&stopped.id).state, CompactionState::Stopped);
    let queue = f.summary().queue;
    assert!(queue.paused);
    assert_eq!(queue.pause_reason.as_deref(), Some("Stopped by the user"));

    let f = Fixture::new(30_000).await;
    f.peer.next(Step::Fail);
    assert!(f.send("compact", "/compact").accepted);
    let failed = f.turn_settled(1).await;
    assert_eq!(failed.status, TurnStatus::Failed);
    let notice = f.notice(&failed.id);
    assert_eq!(notice.state, CompactionState::Failed);
    assert_eq!(
        notice.failure.as_deref(),
        Some("Not enough messages to compact.")
    );
    assert_eq!(
        notice.failure_detail.as_deref(),
        Some("compact_result: failed")
    );
    assert_eq!(f.texts_after_compaction(), 0);
}

impl Fixture {
    fn texts_after_compaction(&self) -> usize {
        let texts = self.peer.texts();
        let compaction = texts.iter().position(|text| text == "/compact").unwrap();
        texts.len() - compaction - 1
    }
}

// CP2: a failure holds a waiting message as "Compaction failed"; a limit
// fails the compaction, sets no Session limit and holds as a limit does; a
// completion never confirmed fails.
#[tokio::test]
async fn a_failed_limited_or_unconfirmed_compaction_holds_the_queue() {
    let f = Fixture::new(CONTEXT).await;
    f.idle_for(STALE);
    f.peer.next(Step::Fail);
    assert!(f.send("return", "Where were we?").accepted);
    let failed = f.turn_settled(1).await;
    assert_eq!(f.notice(&failed.id).state, CompactionState::Failed);
    let queue = f.summary().queue;
    assert_eq!(queue.pause_reason.as_deref(), Some("Compaction failed"));
    assert_eq!(queue.entries[0].text, "Where were we?");

    let f = Fixture::new(30_000).await;
    f.peer.next(Step::Limit);
    assert!(f.send("compact", "/compact").accepted);
    let limited = f.turn_settled(1).await;
    assert_eq!(limited.status, TurnStatus::Failed);
    assert_eq!(limited.limit, None);
    assert!(
        f.summary().limit.is_none(),
        "a compaction sets no Session limit"
    );
    assert_eq!(f.notice(&limited.id).state, CompactionState::Failed);

    let f = Fixture::new(30_000).await;
    f.peer.next(Step::Unconfirmed);
    assert!(f.send("compact", "/compact").accepted);
    let unconfirmed = f.turn_settled(1).await;
    assert_eq!(unconfirmed.status, TurnStatus::Failed);
    assert_eq!(f.notice(&unconfirmed.id).state, CompactionState::Failed);
}

// CP2: a limit holds a message waiting behind the compaction as a limit does.
#[tokio::test]
async fn a_limited_compaction_holds_its_waiting_message_as_a_limit() {
    let f = Fixture::new(CONTEXT).await;
    f.idle_for(STALE);
    f.peer.next(Step::Limit);
    assert!(f.send("return", "Where were we?").accepted);
    f.turn_settled(1).await;
    let queue = f.summary().queue;
    assert!(queue.paused);
    assert_eq!(queue.pause_reason.as_deref(), Some("Usage limit reached"));
}

// CP3: a stale Session over the floor compacts before the message, which
// waits as the first queued entry, placed in the same transition.
#[tokio::test]
async fn a_stale_session_over_the_floor_compacts_before_the_message() {
    let f = Fixture::new(CONTEXT).await;
    f.idle_for(STALE);
    f.peer.next(Step::Hold);
    let receipt = f.send("return", "Where were we?");
    assert!(receipt.accepted, "{receipt:?}");
    let compaction = f.latest();
    assert_eq!(receipt.turn_id.as_deref(), Some(compaction.id.as_str()));
    assert_eq!(compaction.compaction, Some(CompactionTrigger::OnReturn));
    assert_eq!(compaction.origin, TurnOrigin::Provider);
    let queue = f.summary().queue;
    assert_eq!(queue.entries.len(), 1);
    assert_eq!(queue.entries[0].text, "Where were we?");
    assert!(!queue.paused);
    f.peer.0.release.notify_one();
    let next = f.turn_settled(2).await;
    assert_eq!(next.compaction, None);
    let notice = f.notice(&compaction.id);
    assert_eq!(notice.trigger, CompactionTrigger::OnReturn);
    assert_eq!(
        (notice.state, notice.tokens_before, notice.tokens_after),
        (CompactionState::Completed, Some(CONTEXT), Some(AFTER))
    );
    assert_eq!(
        f.peer.texts(),
        ["Remember the word ALPHA.", "/compact", "Where were we?"]
    );
}

// CP3: an automatic compaction carries none of the waiting message's
// attachments or Skills; that message keeps them for its own Turn.
#[tokio::test]
async fn a_stale_session_compaction_carries_no_attachments_or_skills() {
    let f = Fixture::new(CONTEXT).await;
    f.peer.0.skill_catalog.store(true, Ordering::SeqCst);
    let summary = f.summary();
    f.engine
        .0
        .state
        .lock()
        .unwrap()
        .provider_checks
        .get_mut(&summary.provider_instance)
        .unwrap()
        .availability = Some(bytebite_code_contracts::ProviderAvailability {
        executable: "peer".into(),
        version: "1.0.0".into(),
        compatibility: Default::default(),
        title_unavailable_reason: None,
        models: vec![],
    });
    f.engine
        .read_command_catalog(
            summary.provider_instance.clone(),
            summary.workspace.clone(),
            true,
        )
        .unwrap();
    wait_for(|| {
        f.engine
            .0
            .state
            .lock()
            .unwrap()
            .command_catalogs
            .get(&summary.provider_instance, &summary.workspace)
            .is_some_and(|catalog| {
                matches!(
                    catalog.state,
                    bytebite_code_contracts::CommandCatalogState::Ready
                )
            })
    })
    .await;
    let attachment = f
        .engine
        .prepare_message_attachment_bytes(
            Some(f.session.as_str()),
            "notes.txt",
            &STANDARD.encode(b"notes for the waiting message"),
        )
        .unwrap();
    f.idle_for(STALE);
    let receipt = f.engine.dispatch(Command::SubmitAttachedMessage {
        command_id: "return with input".into(),
        target: AttachedMessageTarget::Session {
            session_id: f.session.clone(),
        },
        text: "Where were we?".into(),
        attachment_ids: vec![attachment.id.clone()],
        skills: Some(vec![SkillSelection {
            provider_instance: summary.provider_instance.clone(),
            workspace: summary.workspace.clone(),
            name: "review".into(),
            path: Some("/skills/review/SKILL.md".into()),
            source: ProviderCommandSource::Project,
            user_invocation_only: false,
        }]),
    });
    assert!(receipt.accepted, "{receipt:?}");
    let user_turn = f.turn_settled(2).await;
    assert_eq!(user_turn.compaction, None);
    let detail = f.engine.detail(&f.session).unwrap();
    assert_eq!(
        detail.session.turns[1].compaction,
        Some(CompactionTrigger::OnReturn)
    );
    let requests = f.peer.requests();
    assert_eq!(requests.len(), 3);
    assert_eq!(
        requests[1],
        ("/compact".to_string(), 0, 0),
        "the automatic compaction carries no user attachment or Skill"
    );
    assert_eq!(
        requests[2],
        ("Where were we?".to_string(), 1, 1),
        "the queued message keeps its attachment and Skill once"
    );
}

// CP3: below the floor, before the stale time, with Never chosen, for a
// `/compact` of the user's own and behind a held queue nothing compacts first.
#[tokio::test]
async fn nothing_compacts_first_below_the_floor_when_fresh_off_or_held() {
    let f = Fixture::new(150_000).await;
    f.idle_for(STALE);
    assert!(f.send("below", "Below the floor.").accepted);
    assert_eq!(f.turn_settled(1).await.compaction, None);

    let f = Fixture::new(CONTEXT).await;
    f.idle_for(60.0 * 60_000.0);
    assert!(f.send("fresh", "Not stale yet.").accepted);
    assert_eq!(f.turn_settled(1).await.compaction, None);

    let f = Fixture::new(CONTEXT).await;
    f.save_setting("off");
    f.idle_for(STALE);
    assert!(f.send("off", "Never compact.").accepted);
    assert_eq!(f.turn_settled(1).await.compaction, None);

    let f = Fixture::new(CONTEXT).await;
    f.idle_for(STALE);
    assert!(f.send("own", "/compact").accepted);
    let own = f.turn_settled(1).await;
    assert_eq!(own.compaction, Some(CompactionTrigger::Manual));
    assert_eq!(f.peer.texts().len(), 2, "one compaction, not two");

    let f = Fixture::new(CONTEXT).await;
    assert!(
        f.engine
            .dispatch(Command::PauseQueue {
                command_id: "hold".into(),
                session_id: f.session.clone(),
            })
            .accepted
    );
    assert!(f.queue("held", "Held.").accepted);
    f.idle_for(STALE);
    let refused = f.send("behind", "Behind the held queue.");
    assert!(!refused.accepted);
    assert_eq!(f.latest().position, 0, "no compaction Turn started");
}

#[tokio::test]
async fn a_confirmed_empty_command_list_skips_automatic_compaction() {
    let f = Fixture::new(CONTEXT).await;
    let summary = f.summary();
    f.engine.apply_provider_commands(
        &mut f.engine.0.state.lock().unwrap(),
        &summary.provider_instance,
        &summary.workspace,
        Some(vec![]),
    );
    f.engine
        .0
        .state
        .lock()
        .unwrap()
        .provider_checks
        .get_mut(&summary.provider_instance)
        .unwrap()
        .availability = Some(bytebite_code_contracts::ProviderAvailability {
        executable: "peer".into(),
        version: "1.0.0".into(),
        compatibility: Default::default(),
        title_unavailable_reason: None,
        models: vec![],
    });
    // A later failed refresh must not turn a known empty list back into support.
    f.engine
        .read_command_catalog(
            summary.provider_instance.clone(),
            summary.workspace.clone(),
            true,
        )
        .unwrap();
    wait_for(|| {
        f.engine
            .0
            .state
            .lock()
            .unwrap()
            .command_catalogs
            .get(&summary.provider_instance, &summary.workspace)
            .is_some_and(|catalog| {
                matches!(
                    catalog.state,
                    bytebite_code_contracts::CommandCatalogState::Failed { .. }
                )
            })
    })
    .await;
    f.idle_for(STALE);
    assert!(f.send("return", "Continue.").accepted);
    f.turn_settled(1).await;
    assert_eq!(f.peer.texts(), ["Remember the word ALPHA.", "Continue."]);
}

#[tokio::test]
async fn automatic_compaction_cannot_strand_a_direct_send_in_an_empty_paused_queue() {
    let f = Fixture::new(CONTEXT).await;
    assert!(
        f.engine
            .dispatch(Command::PauseQueue {
                command_id: "hold".into(),
                session_id: f.session.clone(),
            })
            .accepted
    );
    f.idle_for(STALE);
    assert!(f.send("return", "Continue.").accepted);
    f.turn_settled(1).await;
    assert_eq!(f.peer.texts(), ["Remember the word ALPHA.", "Continue."]);
    assert!(f.summary().queue.entries.is_empty());
}

// CP3: a delegated task's child is never compacted automatically.
#[tokio::test]
async fn a_delegated_child_is_not_compacted_automatically() {
    let f = Fixture::new(CONTEXT).await;
    f.engine
        .0
        .state
        .lock()
        .unwrap()
        .sessions
        .get_mut(&f.session)
        .unwrap()
        .summary
        .delegated_by = Some(bytebite_code_contracts::DelegatedBy {
        parent_session_id: "parent".into(),
        task_id: "task".into(),
    });
    f.idle_for(STALE);
    assert!(f.send("child", "Continue.").accepted);
    assert_eq!(f.turn_settled(1).await.compaction, None);
}

// CP5: an automatic compaction that completes changes no unread mark, last
// activity or preview; a failed one marks the Session unread.
#[tokio::test]
async fn an_automatic_compaction_is_silent_unless_it_fails() {
    let f = Fixture::new(CONTEXT).await;
    f.idle_for(STALE);
    f.peer.next(Step::Hold);
    assert!(f.send("return", "Where were we?").accepted);
    assert!(
        f.engine
            .dispatch(Command::SelectSession {
                command_id: "away".into(),
                session_id: None,
            })
            .accepted
    );
    let before = f.listed();
    assert_eq!(
        before.latest_turn_compaction,
        Some(CompactionTrigger::OnReturn)
    );
    assert_eq!(
        before.latest_turn_preview.as_deref(),
        Some("Noted: Remember the word ALPHA.")
    );
    // The provider completes the compaction; the message waits until checked.
    assert!(
        f.engine
            .dispatch(Command::PauseQueue {
                command_id: "wait".into(),
                session_id: f.session.clone(),
            })
            .accepted
    );
    f.peer.0.release.notify_one();
    let compaction = f.turn_settled(1).await;
    assert_eq!(compaction.status, TurnStatus::Completed);
    let after = f.listed();
    assert!(!after.unread);
    assert_eq!(after.last_activity_at_ms, before.last_activity_at_ms);
    assert_eq!(after.latest_turn_preview, before.latest_turn_preview);

    let f = Fixture::new(CONTEXT).await;
    f.idle_for(STALE);
    f.peer.next(Step::Fail);
    assert!(
        f.engine
            .dispatch(Command::SelectSession {
                command_id: "away".into(),
                session_id: None,
            })
            .accepted
    );
    assert!(f.send("return", "Where were we?").accepted);
    f.turn_settled(1).await;
    assert!(
        f.summary().unread,
        "a failed compaction shows like any failed Turn"
    );
}

// CP4: a Session left idle compacts by itself before its prompt cache expires,
// silently, so the message sent on return starts at once.
#[tokio::test]
async fn an_idle_session_compacts_while_the_user_is_away() {
    let f = Fixture::new(CONTEXT).await;
    assert!(f.compaction_armed(), "a completed Turn arms the wake");
    let before = f.listed();
    f.away_for(19.0);
    sleep(Duration::from_millis(100)).await;
    assert_eq!(f.latest().position, 0, "not due yet");
    f.away_for(2.0);
    let compaction = f.turn_settled(1).await;
    assert_eq!(
        compaction.compaction,
        Some(CompactionTrigger::BeforeCacheExpires)
    );
    assert_eq!(compaction.status, TurnStatus::Completed);
    let notice = f.notice(&compaction.id);
    assert_eq!(
        (notice.state, notice.tokens_before, notice.tokens_after),
        (CompactionState::Completed, Some(CONTEXT), Some(AFTER))
    );
    let after = f.listed();
    assert_eq!(after.last_activity_at_ms, before.last_activity_at_ms);
    assert_eq!(after.latest_turn_preview, before.latest_turn_preview);
    assert!(!f.compaction_armed(), "one idle spell compacts once");

    f.idle_for(STALE);
    assert!(f.send("return", "Where were we?").accepted);
    assert_eq!(f.turn_settled(2).await.compaction, None);
    assert_eq!(
        f.peer.texts(),
        ["Remember the word ALPHA.", "/compact", "Where were we?"]
    );
}

// CP4: a reported lifetime decides the moment; a five-minute one leaves no
// time to tell away from reading.
#[tokio::test]
async fn a_reported_cache_lifetime_sets_when_the_session_compacts() {
    let f = Fixture::with_cache(CONTEXT, 60).await;
    f.away_for(49.0);
    sleep(Duration::from_millis(100)).await;
    assert_eq!(f.latest().position, 0, "the hour is not nearly over");
    f.away_for(2.0);
    assert_eq!(
        f.turn_settled(1).await.compaction,
        Some(CompactionTrigger::BeforeCacheExpires)
    );

    let f = Fixture::with_cache(CONTEXT, 5).await;
    assert!(!f.compaction_armed());
}

// CP4: nothing compacts after the cache expired (the computer slept), below
// the floor or with another mode, and a mode chosen later arms or drops it.
#[tokio::test]
async fn the_wake_follows_the_cache_the_floor_and_the_setting() {
    let f = Fixture::new(CONTEXT).await;
    f.away_for(31.0);
    assert!(!f.compaction_armed(), "the cache already expired");

    let f = Fixture::new(150_000).await;
    assert!(!f.compaction_armed(), "below the floor");

    let f = Fixture::new(CONTEXT).await;
    for (mode, armed) in [
        ("onReturn", false),
        ("beforeCacheExpires", true),
        ("off", false),
    ] {
        f.save_setting(mode);
        assert_eq!(f.compaction_armed(), armed, "{mode}");
    }
}

// CP4: a held queue keeps a due compaction from starting, a message drops the
// wake it raced, and only the wake's own ticket starts one.
#[tokio::test]
async fn a_due_compaction_yields_to_a_held_queue_a_message_and_other_commands() {
    let f = Fixture::new(CONTEXT).await;
    assert!(
        f.engine
            .dispatch(Command::PauseQueue {
                command_id: "hold".into(),
                session_id: f.session.clone(),
            })
            .accepted
    );
    assert!(f.queue("held", "Held.").accepted);
    f.away_for(26.0);
    sleep(Duration::from_millis(100)).await;
    assert_eq!(f.latest().position, 0, "the held message keeps its place");

    let f = Fixture::new(CONTEXT).await;
    let first = f.latest();
    let ticket = {
        let state = f.engine.0.state.lock().unwrap();
        let wake = state.live(&f.session).unwrap().compaction_wake.as_ref();
        wake.unwrap().ticket.clone()
    };
    f.idle_for(26.0 * 60_000.0);
    let compact = |id: &str, ticket: Option<String>| {
        f.engine.dispatch_prepared(
            Command::CompactIdleSession {
                command_id: id.into(),
                session_id: f.session.clone(),
                turn_id: first.id.clone(),
            },
            None,
            None,
            ticket,
        )
    };
    assert!(!compact("client", None).accepted, "no ticket");
    assert!(f.send("raced", "I am back.").accepted);
    assert!(!compact("late", Some(ticket)).accepted, "the message won");
    assert_eq!(f.turn_settled(1).await.compaction, None);
    assert_eq!(f.peer.texts(), ["Remember the word ALPHA.", "I am back."]);
}

// CP4: an unsent fork without a native boundary needs its source's latest
// Turn, so the source waits; a message still being admitted goes first.
#[tokio::test]
async fn a_due_compaction_yields_to_an_unsent_fork_and_a_message_in_admission() {
    let f = Fixture::new(CONTEXT).await;
    {
        let mut state = f.engine.0.state.lock().unwrap();
        let source = &state.sessions[&f.session].summary;
        let mut fork = source.clone();
        fork.id = "fork".into();
        fork.provider_conversation_reference = None;
        fork.fork = Some(Box::new(bytebite_code_contracts::SessionFork {
            source_id: source.id.clone(),
            source_reference: "conversation".into(),
            turn_id: "turn".into(),
            position: 0,
            boundary: None,
        }));
        f.engine.transition(
            &mut state,
            vec![EntityUpdate::SessionChanged { session: fork }],
            None,
            true,
        );
    }
    f.away_for(26.0);
    sleep(Duration::from_millis(100)).await;
    assert_eq!(f.latest().position, 0, "the fork can still start");

    let f = Fixture::new(CONTEXT).await;
    let (cancel, _) = watch::channel(false);
    let (_, finished) = watch::channel(false);
    f.engine.0.state.lock().unwrap().admissions.insert(
        "send".into(),
        Admission {
            session_id: Some(f.session.clone()),
            cancel,
            finished,
            queued: None,
        },
    );
    f.away_for(26.0);
    sleep(Duration::from_millis(100)).await;
    assert_eq!(f.latest().position, 0, "the message goes first");
    f.engine.0.state.lock().unwrap().admissions.clear();
}
