//! Pins how Stop meets a steer or a question answer that is already accepted.
//! Stop revokes the steer permit and the answer permit; whatever the provider
//! had not yet written is never written, and what it had started writing ends
//! with an uncertain result that late confirmations do not change.

use async_trait::async_trait;
use bytebite_code_contracts::{
    ApprovalRequest, Command, CommandReceipt, ProviderCapabilities, Question, QuestionAnswer,
    QuestionOption, RequestStatus, SteerReceipt, SteerStatus, TurnStatus,
};
use bytebite_code_engine::{Engine, LocalTarget};
use bytebite_code_provider::{
    Provider, ProviderControl, ProviderDescriptor, RuntimeRegistry,
    protocol::{Outcome, ProviderEvent, SteerResult},
};
use std::{
    path::PathBuf,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering::SeqCst},
    },
};
use tempfile::TempDir;
use tokio::{
    sync::{Notify, Semaphore},
    time::{Duration, sleep, timeout},
};

struct Controls {
    /// The provider reads one control per permit, so a test decides what the
    /// provider has seen when Stop lands.
    reads: Semaphore,
    /// Whether each steer control could still be submitted.
    steers: Mutex<Vec<bool>>,
    /// Whether each answer control could still claim its write.
    answers: Mutex<Vec<bool>>,
    /// A live answer stays mid-write until the test lets it finish.
    finish_write: Notify,
    /// Pause an answer after its last permit read and before its write.
    pause_before_write: AtomicBool,
    read_permit: Notify,
    resume_write: Notify,
}

impl Default for Controls {
    fn default() -> Self {
        Self {
            reads: Semaphore::new(0),
            steers: Mutex::default(),
            answers: Mutex::default(),
            finish_write: Notify::new(),
            pause_before_write: AtomicBool::new(false),
            read_permit: Notify::new(),
            resume_write: Notify::new(),
        }
    }
}

#[derive(Clone, Default)]
struct Peer(Arc<Controls>);

fn question() -> Question {
    Question {
        id: "color".into(),
        header: None,
        prompt: "Choose".into(),
        options: vec![QuestionOption {
            id: "red".into(),
            label: "Red".into(),
            description: None,
        }],
        multi_select: false,
        allow_free_text: false,
        optional: false,
    }
}

fn answers() -> Vec<QuestionAnswer> {
    vec![QuestionAnswer {
        question_id: "color".into(),
        option_ids: vec!["red".into()],
        text: String::new(),
    }]
}

#[async_trait]
impl Provider for Peer {
    fn is_compaction(&self, text: &str, only_text: bool) -> bool {
        only_text && text == "/compact"
    }

    fn for_turn(&self) -> Arc<dyn Provider> {
        Arc::new(self.clone())
    }

    fn descriptor(&self) -> ProviderDescriptor {
        ProviderDescriptor {
            name: "Permit peer".into(),
            requires_setup: false,
            runtime_mode: "test".into(),
            capabilities: ProviderCapabilities {
                continuation: true,
                interrupt: true,
                questions: true,
                steering: true,
                attachments: true,
                image_steering: Some(true),
                ..Default::default()
            },
        }
    }

    async fn open_runtime(
        &self,
        launch: bytebite_code_provider::RuntimeLaunch,
        _: &tokio::sync::mpsc::UnboundedSender<bytebite_code_provider::protocol::ProviderEvent>,
    ) -> Result<Box<dyn bytebite_code_provider::ProviderRuntime + '_>, String> {
        Ok(
            bytebite_code_provider_test_support::execution::scripted_runtime(
                launch,
                move |request, mut controls, events| async move {
                    let _ = events.send(ProviderEvent::ConversationConfirmed {
                        reference: "permit-conversation".into(),
                    });
                    let _ = events.send(ProviderEvent::SteeringReady);
                    if request.text == "question" {
                        let _ = events.send(ProviderEvent::Question {
                            reference: "native-question".into(),
                            title: "Question".into(),
                            questions: vec![question()],
                        });
                    }
                    if request.text.starts_with("queued ") {
                        events
                            .send(ProviderEvent::Terminal {
                                outcome: Outcome::Completed,
                            })
                            .unwrap();
                        return Ok(());
                    }
                    loop {
                        self.0.reads.acquire().await.unwrap().forget();
                        match controls.recv().await {
                            Some(ProviderControl::Steer {
                                command_id, permit, ..
                            }) => {
                                let submitted = permit.try_submit();
                                self.0.steers.lock().unwrap().push(submitted);
                                if submitted && request.text == "late" {
                                    events
                                        .send(ProviderEvent::SteerResult {
                                            command_id,
                                            result: SteerResult::StartedNextTurn {
                                                previous_usage: None,
                                            },
                                        })
                                        .unwrap();
                                }
                            }
                            Some(ProviderControl::AnswerQuestion {
                                reference, permit, ..
                            }) => {
                                // Like the adapters: a last read of the permit, then a
                                // claim exactly where the write begins.
                                let live = permit.is_live();
                                if live && self.0.pause_before_write.load(SeqCst) {
                                    self.0.read_permit.notify_one();
                                    self.0.resume_write.notified().await;
                                }
                                let claimed = live && permit.try_submit();
                                self.0.answers.lock().unwrap().push(claimed);
                                if claimed {
                                    self.0.finish_write.notified().await;
                                    let _ = events.send(ProviderEvent::ResponseSubmitted {
                                        reference: reference.clone(),
                                    });
                                    let _ =
                                        events.send(ProviderEvent::RequestResolved { reference });
                                }
                            }
                            Some(ProviderControl::Interrupt) => {
                                let _ = events.send(ProviderEvent::Terminal {
                                    outcome: Outcome::Interrupted,
                                });
                                return Ok(());
                            }
                            Some(ProviderControl::Shutdown) | None => return Ok(()),
                            Some(ProviderControl::Answer { .. }) => {}
                        }
                    }
                },
            ),
        )
    }

    async fn inspect(
        &self,
        _: PathBuf,
        _: Option<Arc<dyn RuntimeRegistry>>,
    ) -> Result<bytebite_code_contracts::ProviderAvailability, String> {
        Err("Provider does not require setup".into())
    }
}

async fn wait(mut condition: impl FnMut() -> bool) {
    timeout(Duration::from_secs(5), async {
        while !condition() {
            sleep(Duration::from_millis(5)).await;
        }
    })
    .await
    .expect("fixture deadline");
}

struct Fixture {
    _root: TempDir,
    peer: Peer,
    engine: Engine,
    session: String,
    turn: String,
}

impl Fixture {
    /// A working Turn that accepts steering, and a question when asked for.
    async fn working(text: &str) -> Self {
        let root = TempDir::new().unwrap();
        let peer = Peer::default();
        let engine = Engine::open(
            bytebite_code_contracts::path_spelling::canonical(root.path()).unwrap(),
            Arc::new(peer.clone()),
            root.path().join("store"),
        );
        let start = engine.dispatch(Command::StartSession {
            command_id: "start".into(),
            text: text.into(),
            expected_draft_revision: None,
        });
        assert!(start.accepted, "{start:?}");
        let session = start.session_id.unwrap();
        let turn = start.turn_id.unwrap();
        wait(|| {
            let summary = engine.read_session_control(&session).unwrap().summary;
            summary.steerable_turn_id.as_deref() == Some(turn.as_str())
                && (text != "question" || summary.pending_questions == 1)
        })
        .await;
        Self {
            _root: root,
            peer,
            engine,
            session,
            turn,
        }
    }

    fn steer(&self, id: &str) -> Command {
        Command::SteerTurn {
            skills: None,
            command_id: id.into(),
            session_id: self.session.clone(),
            expected_turn_id: self.turn.clone(),
            expected_provider_instance: "default".into(),
            text: "guidance".into(),
        }
    }

    fn answer(&self, id: &str) -> Command {
        Command::AnswerQuestion {
            command_id: id.into(),
            session_id: self.session.clone(),
            request_id: self.request().id,
            answers: answers(),
        }
    }

    fn stop(&self) -> CommandReceipt {
        let command = Command::Interrupt {
            command_id: "stop".into(),
            session_id: self.session.clone(),
            turn_id: self.turn.clone(),
        };
        let receipt = self.engine.dispatch(command.clone());
        assert_eq!(
            receipt,
            CommandReceipt {
                provider_profile_id: None,
                project_id: None,
                command_id: "stop".into(),
                accepted: true,
                session_id: Some(self.session.clone()),
                turn_id: Some(self.turn.clone()),
                error: None,
                archive_blocker: None,
                refusal: None,
            }
        );
        assert_eq!(self.engine.dispatch(command), receipt);
        receipt
    }

    fn accepted(&self, command: Command) -> CommandReceipt {
        let receipt = self.engine.dispatch(command);
        assert!(receipt.accepted, "{receipt:?}");
        assert_eq!(receipt.session_id.as_deref(), Some(self.session.as_str()));
        assert_eq!(receipt.turn_id.as_deref(), Some(self.turn.as_str()));
        receipt
    }

    fn assert_refused(&self, command: Command, message: &str) {
        let receipt = self.engine.dispatch(command.clone());
        assert!(!receipt.accepted, "{receipt:?}");
        assert_eq!(receipt.error.as_deref(), Some(message));
        assert_eq!(self.engine.dispatch(command), receipt);
    }

    fn steer_receipt(&self) -> SteerReceipt {
        *self
            .engine
            .read_session_control(&self.session)
            .unwrap()
            .summary
            .latest_steer
            .unwrap()
    }

    fn request(&self) -> ApprovalRequest {
        self.engine.detail(&self.session).unwrap().session.requests[0].clone()
    }

    fn turn_status(&self) -> TurnStatus {
        self.engine.detail(&self.session).unwrap().session.turns[0].status
    }

    async fn interrupted(&self) {
        wait(|| self.turn_status() == TurnStatus::Interrupted).await;
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn stop_refuses_an_accepted_steer_the_provider_has_not_sent() {
    let fx = Fixture::working("work").await;
    fx.accepted(fx.steer("steer"));
    assert_eq!(fx.steer_receipt().status, SteerStatus::Submitting);
    fx.stop();
    let steer = fx.steer_receipt();
    assert_eq!(steer.command_id, "steer");
    assert_eq!(steer.status, SteerStatus::Rejected);
    assert_eq!(
        steer.reason.as_deref(),
        Some("Stop reached the turn before the steer was sent")
    );
    assert_eq!(fx.turn_status(), TurnStatus::Stopping);
    fx.assert_refused(
        fx.steer("late-steer"),
        "This turn no longer accepts steering",
    );

    fx.peer.0.reads.add_permits(2);
    fx.interrupted().await;
    assert_eq!(*fx.peer.0.steers.lock().unwrap(), [false]);
    assert_eq!(fx.steer_receipt().status, SteerStatus::Rejected);
    fx.engine.shutdown().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn stop_leaves_a_sent_steer_uncertain() {
    let fx = Fixture::working("work").await;
    fx.accepted(fx.steer("steer"));
    fx.peer.0.reads.add_permits(1);
    wait(|| fx.peer.0.steers.lock().unwrap().len() == 1).await;
    assert_eq!(*fx.peer.0.steers.lock().unwrap(), [true]);
    fx.stop();
    // Stop cannot take back a steer the provider is already sending.
    assert_eq!(fx.steer_receipt().status, SteerStatus::Submitting);

    fx.peer.0.reads.add_permits(1);
    fx.interrupted().await;
    let steer = fx.steer_receipt();
    assert_eq!(steer.status, SteerStatus::Uncertain);
    assert_eq!(
        steer.reason.as_deref(),
        Some("The turn ended before the provider acknowledged the steer")
    );
    fx.engine.shutdown().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn stop_from_the_previous_view_reaches_the_already_started_steer() {
    let fx = Fixture::working("late").await;
    let png = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mNk+A8AAQUBAScY42YAAAAASUVORK5CYII=";
    let image = fx
        .engine
        .prepare_message_attachment_bytes(Some(&fx.session), "steer.png", png)
        .unwrap();
    let command = Command::SubmitAttachedMessage {
        command_id: "steer".into(),
        target: bytebite_code_contracts::AttachedMessageTarget::Steer {
            session_id: fx.session.clone(),
            expected_turn_id: fx.turn.clone(),
            expected_provider_instance: "default".into(),
        },
        text: "guidance".into(),
        attachment_ids: vec![image.id.clone()],
        skills: None,
    };
    fx.accepted(command.clone());
    let receipt = fx.steer_receipt().item_id;
    assert!(
        fx.engine
            .read_message_attachment(&fx.session, &receipt, &image.id)
            .is_ok()
    );
    fx.peer.0.reads.add_permits(1);
    wait(|| fx.steer_receipt().status == SteerStatus::Applied).await;
    let session = fx.engine.detail(&fx.session).unwrap().session;
    assert_eq!(session.turns.len(), 2);
    assert_eq!(session.turns[0].status, TurnStatus::Completed);
    let next = &session.turns[1];
    assert_eq!(next.status, TurnStatus::Working);
    let message = session
        .items
        .iter()
        .find(|item| {
            item.turn_id == next.id && item.kind == bytebite_code_contracts::ItemKind::UserMessage
        })
        .unwrap();
    assert_eq!(
        message.attachments.as_deref(),
        Some(std::slice::from_ref(&image))
    );
    assert_eq!(
        fx.engine
            .read_message_attachment(&fx.session, &message.id, &image.id)
            .unwrap()
            .data_base64,
        png
    );
    assert!(
        fx.engine
            .read_message_attachment(&fx.session, &receipt, &image.id)
            .is_err()
    );
    fx.accepted(command); // replay of the original command
    let stop = fx.engine.dispatch(Command::Interrupt {
        command_id: "stop".into(),
        session_id: fx.session.clone(),
        turn_id: fx.turn.clone(),
    });
    assert!(stop.accepted);
    assert_eq!(stop.turn_id.as_ref(), Some(&next.id));
    fx.peer.0.reads.add_permits(1);
    wait(|| {
        fx.engine.detail(&fx.session).unwrap().session.turns[1].status == TurnStatus::Interrupted
    })
    .await;
    assert_eq!(*fx.peer.0.steers.lock().unwrap(), [true]);
    fx.engine.shutdown().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn stop_revokes_an_accepted_answer_the_provider_has_not_written() {
    let fx = Fixture::working("question").await;
    fx.accepted(fx.answer("answer"));
    fx.stop();
    let request = fx.request();
    assert_eq!(request.status, RequestStatus::Cancelled);
    assert!(request.uncertain);
    assert!(!request.response_submitted);
    assert_eq!(request.question.unwrap().answers, Some(answers()));
    // The cancelled Request has left the live index, so a late answer is
    // refused as unknown rather than as already settled.
    fx.assert_refused(fx.answer("late-answer"), "Request not found");

    fx.peer.0.reads.add_permits(2);
    fx.interrupted().await;
    // The provider saw a revoked permit and wrote nothing.
    assert_eq!(*fx.peer.0.answers.lock().unwrap(), [false]);
    let request = fx.request();
    assert_eq!(request.status, RequestStatus::Cancelled);
    assert!(request.uncertain && !request.response_submitted);
    fx.engine.shutdown().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn an_answer_mid_write_when_stop_lands_keeps_an_uncertain_cancellation() {
    let fx = Fixture::working("question").await;
    fx.accepted(fx.answer("answer"));
    fx.peer.0.reads.add_permits(1);
    wait(|| fx.peer.0.answers.lock().unwrap().len() == 1).await;
    assert_eq!(*fx.peer.0.answers.lock().unwrap(), [true]);
    fx.stop();
    let cancelled = fx.request();
    assert_eq!(cancelled.status, RequestStatus::Cancelled);
    assert!(cancelled.uncertain && !cancelled.response_submitted);

    // The write finishes after Stop; its late confirmations change nothing.
    fx.peer.0.finish_write.notify_one();
    fx.peer.0.reads.add_permits(1);
    fx.interrupted().await;
    assert_eq!(fx.request(), cancelled);
    fx.engine.shutdown().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn stop_between_the_last_permit_read_and_the_write_prevents_the_write() {
    let fx = Fixture::working("question").await;
    fx.peer.0.pause_before_write.store(true, SeqCst);
    fx.accepted(fx.answer("answer"));
    fx.peer.0.reads.add_permits(1);
    // The provider has read a live permit and is about to write.
    timeout(Duration::from_secs(5), fx.peer.0.read_permit.notified())
        .await
        .expect("provider read the permit");
    fx.stop();
    fx.peer.0.resume_write.notify_one();
    // Lets a write that wrongly began finish, so the assertion below reports it.
    fx.peer.0.finish_write.notify_one();
    fx.peer.0.reads.add_permits(1);
    fx.interrupted().await;
    // The claim at the write point lost to the accepted Stop: nothing written.
    assert_eq!(*fx.peer.0.answers.lock().unwrap(), [false]);
    let request = fx.request();
    assert_eq!(request.status, RequestStatus::Cancelled);
    assert!(request.uncertain && !request.response_submitted);
    fx.engine.shutdown().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn local_queue_actions_cannot_use_a_message_changed_by_another_client() {
    let fx = Fixture::working("work").await;
    let session = &fx.session;
    let snapshot = || fx.engine.read_session_control(session).unwrap();
    let queued = fx.engine.dispatch(Command::QueueMessage {
        command_id: "waiting".into(),
        stopping_turn_id: None,
        session_id: session.clone(),
        text: "shown".into(),
        model_selection: snapshot().summary.latest_model_selection,
    });
    assert!(queued.accepted, "{queued:?}");
    let observed = snapshot();
    let target = LocalTarget::queue(&observed.epoch, &observed.summary).unwrap();
    fx.peer.0.reads.add_permits(2);
    let entry = &observed.summary.queue.entries[0];
    let edit = |id: &str, text: &str| Command::EditQueuedMessage {
        command_id: id.into(),
        session_id: session.clone(),
        message_id: entry.id.clone(),
        text: text.into(),
        attachment_ids: vec![],
        skills: None,
    };
    // Another client saves while the local command is waiting for admission.
    let changed = fx.engine.dispatch(edit("remote", "replacement"));
    assert!(changed.accepted, "{changed:?}");
    let remove = Command::RemoveQueuedMessage {
        command_id: "remove".into(),
        session_id: session.clone(),
        message_id: entry.id.clone(),
    };
    for command in [
        Command::SteerQueuedMessage {
            command_id: "steer".into(),
            session_id: session.clone(),
            expected_turn_id: fx.turn.clone(),
            expected_provider_instance: observed.summary.provider_instance.clone(),
            message_id: entry.id.clone(),
        },
        edit("overwrite", "stale"),
        remove.clone(),
    ] {
        let receipt = fx.engine.dispatch_current(command, &target);
        assert!(!receipt.accepted, "{receipt:?}");
        assert_eq!(snapshot().summary.queue.entries[0].text, "replacement");
    }
    assert!(snapshot().summary.latest_steer.is_none());
    assert!(fx.peer.0.steers.lock().unwrap().is_empty());
    // A fresh review admits the same action. The receipt still wins after removal.
    let refreshed = snapshot();
    let fresh_target = LocalTarget::queue(&refreshed.epoch, &refreshed.summary).unwrap();
    let accepted = fx.engine.dispatch_current(remove.clone(), &fresh_target);
    assert!(accepted.accepted, "{accepted:?}");
    assert!(snapshot().summary.queue.entries.is_empty());
    assert_eq!(fx.engine.dispatch_current(remove, &fresh_target), accepted);
    fx.engine.shutdown().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn quit_preserves_a_revoked_queued_steer_before_cleanup() {
    let fx = Fixture::working("work").await;
    let selection = fx.engine.detail(&fx.session).unwrap().session.turns[0]
        .model_selection
        .clone();
    for text in ["queued first", "queued steer"] {
        assert!(
            fx.engine
                .dispatch(Command::QueueMessage {
                    stopping_turn_id: None,
                    command_id: text.into(),
                    session_id: fx.session.clone(),
                    text: text.into(),
                    model_selection: selection.clone()
                })
                .accepted
        );
    }
    let entries = fx.engine.detail(&fx.session).unwrap().session.queue.entries;
    fx.accepted(Command::SteerQueuedMessage {
        command_id: "steer".into(),
        session_id: fx.session.clone(),
        expected_turn_id: fx.turn.clone(),
        expected_provider_instance: "default".into(),
        message_id: entries[1].id.clone(),
    });
    assert!(!fx.engine.shutdown_within(Duration::from_millis(100)).await);
    fx.peer.0.reads.add_permits(2);
    wait(|| !fx.peer.0.steers.lock().unwrap().is_empty()).await;
    drop(fx.engine);
    let reopened = Engine::open(
        bytebite_code_contracts::path_spelling::canonical(fx._root.path()).unwrap(),
        Arc::new(fx.peer),
        fx._root.path().join("store"),
    );
    let detail = reopened.read_session_control(&fx.session).unwrap().summary;
    assert_eq!(detail.latest_steer.unwrap().status, SteerStatus::Rejected);
    assert!(detail.queue.paused);
    assert_eq!(detail.queue.entries, entries);
    assert!(
        reopened
            .dispatch(Command::ResumeQueue {
                command_id: "resume".into(),
                session_id: fx.session.clone()
            })
            .accepted
    );
    wait(|| {
        let detail = reopened.detail(&fx.session).unwrap().session;
        detail.turns.len() == 3 && detail.turns[2].status == TurnStatus::Completed
    })
    .await;
    let texts: Vec<_> = reopened
        .detail(&fx.session)
        .unwrap()
        .session
        .items
        .into_iter()
        .filter(|item| item.kind == bytebite_code_contracts::ItemKind::UserMessage)
        .map(|item| item.text)
        .collect();
    assert_eq!(texts, ["work", "queued first", "queued steer"]);
    reopened.shutdown().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn local_target_stop_follows_only_the_same_runtime_and_replays_after_settlement() {
    let fx = Fixture::working("late").await;
    let control = fx.engine.read_session_control(&fx.session).unwrap();
    let target = LocalTarget::stop(&control.epoch);
    let message = LocalTarget::message(
        &control.epoch,
        &control.summary,
        control.latest_turn.as_ref(),
    )
    .unwrap();
    let mut stale = fx.steer("stale-compact");
    if let Command::SteerTurn {
        expected_turn_id,
        text,
        ..
    } = &mut stale
    {
        *expected_turn_id = "different-turn".into();
        *text = "/compact".into();
    }
    assert!(!fx.engine.dispatch_current(stale, &message).accepted);
    assert!(
        fx.engine
            .detail(&fx.session)
            .unwrap()
            .session
            .queue
            .entries
            .is_empty()
    );
    let steer = fx.steer("steer");
    assert!(
        !fx.engine
            .dispatch_current(steer.clone(), &LocalTarget::receipt_only())
            .accepted
    );
    let sent = fx.engine.dispatch_current(steer.clone(), &message);
    assert!(sent.accepted, "{sent:?}");
    fx.peer.0.reads.add_permits(1);
    wait(|| fx.steer_receipt().status == SteerStatus::Applied).await;
    let next = fx
        .engine
        .read_session_control(&fx.session)
        .unwrap()
        .latest_turn
        .unwrap();
    assert_ne!(next.id, fx.turn);
    assert_eq!(fx.engine.dispatch_current(steer.clone(), &message), sent);
    assert_eq!(
        fx.engine
            .dispatch_current(steer, &LocalTarget::receipt_only()),
        sent
    );

    let stop = |id: &str, turn: &str| Command::Interrupt {
        command_id: id.into(),
        session_id: fx.session.clone(),
        turn_id: turn.into(),
    };
    assert!(
        !fx.engine
            .dispatch_current(stop("old", "another-turn"), &target)
            .accepted
    );
    let command = stop("current", &fx.turn);
    assert!(
        !fx.engine
            .dispatch_current(command.clone(), &LocalTarget::stop("other"))
            .accepted
    );
    assert_eq!(
        fx.engine
            .read_session_control(&fx.session)
            .unwrap()
            .latest_turn
            .unwrap()
            .status,
        TurnStatus::Working
    );
    let stopped = fx.engine.dispatch_current(command.clone(), &target);
    assert!(stopped.accepted, "{stopped:?}");
    assert_eq!(stopped.turn_id.as_ref(), Some(&next.id));
    fx.peer.0.reads.add_permits(1);
    wait(|| {
        fx.engine.detail(&fx.session).unwrap().session.turns[1].status == TurnStatus::Interrupted
    })
    .await;
    assert_eq!(fx.engine.dispatch_current(command, &target), stopped);
    assert!(
        !fx.engine
            .dispatch_current(stop("settled", &next.id), &target)
            .accepted
    );
    fx.engine.shutdown().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn local_target_only_stop_follows_consecutive_late_steers_until_an_independent_send() {
    let fx = Fixture::working("late").await;
    let control = || fx.engine.read_session_control(&fx.session).unwrap();
    let first = control();
    let target = LocalTarget::stop(&first.epoch);
    let message =
        LocalTarget::message(&first.epoch, &first.summary, first.latest_turn.as_ref()).unwrap();
    let old_stop = |id: &str| Command::Interrupt {
        command_id: id.into(),
        session_id: fx.session.clone(),
        turn_id: fx.turn.clone(),
    };

    for id in ["first-steer", "second-steer"] {
        let turn = control().latest_turn.unwrap();
        let receipt = fx.engine.dispatch(Command::SteerTurn {
            command_id: id.into(),
            session_id: fx.session.clone(),
            expected_turn_id: turn.id.clone(),
            expected_provider_instance: first.summary.provider_instance.clone(),
            text: id.into(),
            skills: None,
        });
        assert!(receipt.accepted, "{receipt:?}");
        fx.peer.0.reads.add_permits(1);
        wait(|| control().latest_turn.unwrap().id != turn.id).await;
    }
    let third = control().latest_turn.unwrap();
    assert_eq!(third.position, 2);
    assert!(
        !fx.engine
            .dispatch_current(fx.steer("stale-steer"), &message)
            .accepted
    );
    let queue = Command::QueueMessage {
        command_id: "stale-queue".into(),
        session_id: fx.session.clone(),
        stopping_turn_id: None,
        text: "do not enqueue".into(),
        model_selection: first.summary.latest_model_selection,
    };
    assert!(!fx.engine.dispatch_current(queue, &message).accepted);
    assert!(control().summary.queue.entries.is_empty());

    let stopped = fx.engine.dispatch_current(old_stop("stop-chain"), &target);
    assert!(stopped.accepted, "{stopped:?}");
    assert_eq!(stopped.turn_id.as_ref(), Some(&third.id));
    fx.peer.0.reads.add_permits(1);
    wait(|| {
        let view = control();
        !view.runtime_present && view.summary.latest_turn_status == TurnStatus::Interrupted
    })
    .await;

    let independent = fx.engine.dispatch(Command::SendMessage {
        command_id: "independent".into(),
        session_id: fx.session.clone(),
        text: "independent".into(),
    });
    assert!(independent.accepted, "{independent:?}");
    let current = independent.turn_id.unwrap();
    wait(|| control().summary.steerable_turn_id.as_deref() == Some(current.as_str())).await;
    assert!(
        !fx.engine
            .dispatch_current(old_stop("stale-stop"), &target)
            .accepted
    );
    assert_eq!(control().summary.latest_turn_status, TurnStatus::Working);
    assert_eq!(
        fx.engine.dispatch_current(old_stop("stop-chain"), &target),
        stopped
    );
    let cleanup = fx.engine.dispatch_current(
        Command::Interrupt {
            command_id: "stop-independent".into(),
            session_id: fx.session.clone(),
            turn_id: current,
        },
        &target,
    );
    assert!(cleanup.accepted, "{cleanup:?}");
    fx.peer.0.reads.add_permits(1);
    wait(|| control().summary.latest_turn_status == TurnStatus::Interrupted).await;
    fx.engine.shutdown().await;
}
