//! Workspace selection and configuration must preserve order. Interrupt and
//! human responses cannot wait behind a filesystem read in another session.
use crate::connection::{self, CommandOutcome, Operation};
use async_channel::{Receiver, Sender, bounded};
use bytebite_code_contracts::Command;
use bytebite_code_engine::{Engine, LocalTarget};
use std::{
    future::Future,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
};
use tokio::sync::{OwnedSemaphorePermit, Semaphore};

// A generic command must never consume a new journal entry's idempotency key.
// Older entries keep their exact ids and can only be looked up as saved.
const DELIVERY_PREFIX: &str = "desktop-delivery-";

pub(crate) fn delivery_id() -> String {
    format!("{DELIVERY_PREFIX}{}", uuid::Uuid::new_v4())
}

mod status;
pub use status::{StatusAction, StatusReceipt, StatusRequests};

/// The caller owns routing. The token still identifies the exact pending action.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Purpose {
    Message,
    Branch,
    SideChat,
    Stop,
    StopTask,
    StopAllTasks,
    Selection,
    InitialProvider,
    WorkSettings,
    SidebarSetting { preferences: bool },
    Status,
    Preferences,
    ArchiveTrayRestore,
    TranscriptRestore,
    UndoArchive,
    SessionAction,
    Queue,
    Answer,
    Restart,
    Other,
}

pub type ResultMessage = (String, Purpose, Result<CommandOutcome, String>);

// Keep a single FIFO, but ordinary results cannot consume the space
// reserved for one full control inbox. Return the slot at dequeue.
const ORDINARY_RESULTS: usize = 64;
const LANE_CAPACITY: usize = 32;
type QueuedResult = (ResultMessage, Option<OwnedSemaphorePermit>);

pub struct Receipts {
    inbox: Receiver<QueuedResult>,
    ordinary: Arc<Semaphore>,
}

impl Drop for Receipts {
    fn drop(&mut self) {
        // Buffered results can still own every slot when the window closes.
        self.ordinary.close();
    }
}

impl Receipts {
    pub async fn recv(&self) -> Result<ResultMessage, async_channel::RecvError> {
        self.inbox.recv().await.map(|(result, _slot)| result)
    }
}

type CheckResult = Result<Option<CommandOutcome>, String>;

pub(crate) enum Evidence {
    Missing,
    Received(CommandOutcome),
    UnclaimedFiles(String),
}

type PendingResult = Result<Evidence, String>;

pub(crate) struct DeliveryCheck(tokio::sync::oneshot::Receiver<PendingResult>);

// Return one actionable proof per user request. A newer missing receipt
// must not hide a committed sibling. Missing plain receipts prove nothing.
fn check_pending(commands: Vec<Command>, read: impl Fn(&Command) -> CheckResult) -> PendingResult {
    let mut failure = None;
    for command in commands {
        match read(&command) {
            Ok(Some(outcome)) if outcome.receipt.command_id == command.id() => {
                return Ok(Evidence::Received(outcome));
            }
            Ok(None) if has_files(&command) => {
                return Ok(Evidence::UnclaimedFiles(command.id().to_owned()));
            }
            Ok(Some(_)) if failure.is_none() => {
                failure = Some("The delivery receipt did not match the request.".into());
            }
            Err(error) if failure.is_none() => failure = Some(error),
            _ => {}
        }
    }
    failure.map_or(Ok(Evidence::Missing), Err)
}

fn has_files(command: &Command) -> bool {
    matches!(command, Command::SubmitAttachedMessage { attachment_ids, .. } if !attachment_ids.is_empty())
}

impl DeliveryCheck {
    pub(crate) async fn wait(self, limit: std::time::Duration) -> PendingResult {
        match tokio::time::timeout(limit, self.0).await {
            Ok(Ok(result)) => result,
            Ok(Err(_)) => Err("Could not check delivery. Check again.".into()),
            Err(_) => Err("The check timed out. Delivery is still unconfirmed.".into()),
        }
    }
}

// A driver can own exactly one real accepted result. The worker stays free
// to process later messages. Dropping this value simulates lost delivery.
#[cfg(feature = "driver")]
pub struct HeldReceipt {
    purpose: Purpose,
    token: String,
    outcome: CommandOutcome,
    results: Sender<QueuedResult>,
    slot: Option<OwnedSemaphorePermit>,
}

#[cfg(feature = "driver")]
impl HeldReceipt {
    pub fn receipt(&self) -> &bytebite_code_contracts::CommandReceipt {
        &self.outcome.receipt
    }

    pub fn release(self) -> bool {
        self.results
            .try_send(((self.token, self.purpose, Ok(self.outcome)), self.slot))
            .is_ok()
    }
}

enum Submission {
    #[cfg(feature = "driver")]
    LoseFollowup(Sender<serde_json::Value>),
    #[cfg(feature = "driver")]
    LoseAnswer(Sender<serde_json::Value>),
    #[cfg(feature = "driver")]
    HoldReceipt(
        fn(&Command) -> bool,
        tokio::sync::oneshot::Sender<HeldReceipt>,
    ),
    #[cfg(feature = "driver")]
    Hold(tokio::sync::oneshot::Receiver<()>),
    Deliver(Command, Operation, Purpose),
    CheckPending(Vec<Command>, tokio::sync::oneshot::Sender<PendingResult>),
}

#[derive(Clone)]
pub struct Dispatch {
    closing: Arc<AtomicBool>,
    ordinary: Sender<Submission>,
    control: Sender<Submission>,
}

impl Dispatch {
    pub(crate) fn start(engine: Engine) -> (Self, Receipts) {
        let reader = engine.clone();
        Self::with(
            move |command, target| connection::dispatch(engine.clone(), command, target),
            move |command| {
                let receipt = if has_files(command) {
                    reader.check_attachment_delivery(command)?
                } else {
                    reader.check_local_message(command)?
                };
                receipt
                    .map(|receipt| {
                        CommandOutcome::resolve(
                            &reader,
                            receipt,
                            0,
                            CommandOutcome::origin(command),
                        )
                    })
                    .transpose()
            },
        )
    }

    fn with<F, T, R>(dispatch: F, read: R) -> (Self, Receipts)
    where
        F: Fn(Command, Operation) -> T + Clone + Send + 'static,
        R: Fn(&Command) -> CheckResult + Clone + Send + 'static,
        T: Future<Output = Result<CommandOutcome, String>> + Send + 'static,
    {
        let (receipts, results) = bounded(ORDINARY_RESULTS + LANE_CAPACITY);
        let lane = |slots: Option<Arc<Semaphore>>| {
            let (sender, inbox) = bounded::<Submission>(LANE_CAPACITY);
            let results = receipts.clone();
            let dispatch = dispatch.clone();
            let read = read.clone();
            tokio::spawn(async move {
                #[cfg(feature = "driver")]
                let mut hold = None;
                #[cfg(feature = "driver")]
                let mut followup: Option<(Sender<serde_json::Value>, bool)> = None;
                #[cfg(feature = "driver")]
                let mut answer: Option<(
                    Sender<serde_json::Value>,
                    Option<Command>,
                )> = None;
                while let Ok(submission) = inbox.recv().await {
                    match submission {
                        #[cfg(feature = "driver")]
                        Submission::LoseFollowup(events) => followup = Some((events, true)),
                        #[cfg(feature = "driver")]
                        Submission::LoseAnswer(events) => answer = Some((events, None)),
                        #[cfg(feature = "driver")]
                        Submission::HoldReceipt(matches, reply) => hold = Some((matches, reply)),
                        #[cfg(feature = "driver")]
                        Submission::Hold(release) => {
                            let _ =
                                tokio::time::timeout(std::time::Duration::from_secs(30), release)
                                    .await;
                        }
                        Submission::Deliver(command, target, purpose) => {
                            let token = command.id().to_owned();
                            #[cfg(feature = "driver")]
                            let held = hold.as_ref().is_some_and(|(matches, _)| matches(&command));
                            #[cfg(feature = "driver")]
                            let request = followup.as_ref().and_then(|_| {
                                let kind = match &command {
                                    Command::StartSideChat { .. } => "side",
                                    Command::SendMessage { .. } => "send",
                                    Command::SteerTurn { .. } => "steer",
                                    Command::QueueMessage { .. } => "queue",
                                    _ if command.message_scope().is_some() => "other",
                                    _ => return None,
                                };
                                Some((
                                    kind,
                                    matches!(
                                        target,
                                        Operation::CheckMessage | Operation::CheckBranch
                                    ),
                                ))
                            });
                            // Fail before admission: an accepted response would retire
                            // this actionable prompt. Never fabricate a receipt or log text.
                            #[cfg(feature = "driver")]
                            if let Command::AnswerQuestion {
                                session_id,
                                request_id,
                                ..
                            } = &command
                                && matches!(target, Operation::Admit(None))
                                && let Some((events, original)) = answer.take()
                            {
                                let _ = events.try_send(serde_json::json!({
                                    "token": token, "session": session_id, "request": request_id,
                                    "blocked": original.is_none(),
                                    "same_command": original.as_ref().map(|first| first == &command),
                                }));
                                if original.is_none() {
                                    answer = Some((events, Some(command)));
                                    let error =
                                        Err("Answer delivery could not be confirmed.".to_owned());
                                    if results.send(((token, purpose, error), None)).await.is_err()
                                    {
                                        break;
                                    }
                                    continue;
                                }
                            }
                            let result = dispatch(command, target).await;
                            // Lose only a genuine, matching accepted follow-up result,
                            // after the real dispatch. Keep the original worker and
                            // result channel for the error and subsequent receipt read.
                            #[cfg(feature = "driver")]
                            let result = if let (Some((events, armed)), Some((kind, check))) =
                                (followup.as_mut(), request)
                            {
                                let receipt = result.as_ref().ok().map(|v| v.receipt());
                                let lost = *armed
                                    && matches!(kind, "send" | "side")
                                    && !check
                                    && receipt.is_some_and(|r| {
                                        r.accepted
                                            && r.command_id == token
                                            && r.session_id.is_some()
                                            && r.turn_id.is_some()
                                    });
                                let _ = events.try_send(serde_json::json!({
                                    "token": token, "kind": kind, "check": check, "lost": lost,
                                    "accepted": receipt.map(|r| r.accepted),
                                    "receipt": receipt.map(|r| &r.command_id),
                                    "session": receipt.and_then(|r| r.session_id.as_ref()),
                                    "turn": receipt.and_then(|r| r.turn_id.as_ref()),
                                }));
                                if lost {
                                    *armed = false;
                                    Err("Delivery could not be confirmed. Check the session before retrying.".into())
                                } else {
                                    result
                                }
                            } else {
                                result
                            };
                            let slot = if let Some(slots) = &slots {
                                let Ok(permit) = slots.clone().acquire_owned().await else {
                                    break;
                                };
                                Some(permit)
                            } else {
                                None
                            };
                            #[cfg(feature = "driver")]
                            let result = match result {
                                Ok(outcome)
                                    if held
                                        && outcome.receipt.accepted
                                        && outcome.receipt.command_id == token =>
                                {
                                    if let Some((_, reply)) = hold.take() {
                                        let _ = reply.send(HeldReceipt {
                                            purpose,
                                            token,
                                            outcome,
                                            results: results.clone(),
                                            slot,
                                        });
                                        continue;
                                    }
                                    Ok(outcome)
                                }
                                other => other,
                            };
                            if results
                                .send(((token, purpose, result), slot))
                                .await
                                .is_err()
                            {
                                break;
                            }
                        }
                        Submission::CheckPending(commands, reply) => {
                            if reply.is_closed() {
                                continue;
                            }
                            let check = read.clone();
                            if let Ok(result) =
                                tokio::task::spawn_blocking(move || check_pending(commands, check))
                                    .await
                            {
                                let _ = reply.send(result);
                            }
                        }
                    }
                }
            });
            sender
        };
        let ordinary = Arc::new(Semaphore::new(ORDINARY_RESULTS));
        (
            Self {
                closing: Arc::default(),
                ordinary: lane(Some(ordinary.clone())),
                control: lane(None),
            },
            Receipts {
                inbox: results,
                ordinary,
            },
        )
    }

    fn lane(&self, command: &Command) -> &Sender<Submission> {
        match command {
            Command::Interrupt { .. }
            | Command::StopBackgroundTask { .. }
            | Command::StopAllBackgroundTasks { .. }
            | Command::AnswerRequest { .. }
            | Command::AnswerQuestion { .. }
            | Command::CancelProviderInstall { .. }
            | Command::CancelProviderSignIn { .. } => &self.control,
            _ => &self.ordinary,
        }
    }

    #[cfg(feature = "driver")]
    pub fn hold_receipt(
        &self,
        matches: fn(&Command) -> bool,
    ) -> Option<tokio::sync::oneshot::Receiver<HeldReceipt>> {
        let (reply, wait) = tokio::sync::oneshot::channel();
        self.ordinary
            .try_send(Submission::HoldReceipt(matches, reply))
            .ok()?;
        Some(wait)
    }

    #[cfg(feature = "driver")]
    pub fn lose_answer(&self) -> Option<Receiver<serde_json::Value>> {
        let (events, receive) = bounded(2);
        self.control.try_send(Submission::LoseAnswer(events)).ok()?;
        Some(receive)
    }

    /// Arm only the ordinary lane. Four events suffice to expose a third
    /// attempt in this two-operation diagnostic without blocking the worker.
    #[cfg(feature = "driver")]
    pub fn lose_followup(&self) -> Option<Receiver<serde_json::Value>> {
        let (events, receive) = bounded(4);
        self.ordinary
            .try_send(Submission::LoseFollowup(events))
            .ok()?;
        Some(receive)
    }

    /// Delay a real action without synthesizing its receipt. Dropping the
    /// sender also releases the lane when the acceptance run fails.
    #[cfg(feature = "driver")]
    pub fn hold_lane(&self, control: bool) -> Option<tokio::sync::oneshot::Sender<()>> {
        let (release, wait) = tokio::sync::oneshot::channel();
        let lane = if control {
            &self.control
        } else {
            &self.ordinary
        };
        lane.try_send(Submission::Hold(wait)).ok()?;
        Some(release)
    }

    /// Fill a held lane with already-released barriers. They exercise real
    /// backpressure without issuing commands or manufacturing receipts.
    #[cfg(feature = "driver")]
    pub fn fill_ordinary(&self) -> bool {
        for _ in 0..self.ordinary.capacity().unwrap_or_default() {
            if self.hold_lane(false).is_none() {
                break;
            }
        }
        self.ordinary.is_full()
    }

    #[cfg(feature = "driver")]
    pub fn ordinary_full(&self) -> bool {
        self.ordinary.is_full()
    }

    pub fn send(&self, purpose: Purpose, command: Command) -> bool {
        self.submit(purpose, command, None)
    }

    pub fn submit(&self, purpose: Purpose, command: Command, target: Option<LocalTarget>) -> bool {
        if (target.is_some() && matches!(command, Command::DeleteSession { .. }))
            || target.as_ref() == Some(&LocalTarget::receipt_only())
            || command.id().starts_with(DELIVERY_PREFIX)
            || command.message_scope().is_some()
            || matches!(
                command,
                Command::CreateFork { .. } | Command::StartSideChat { .. }
            )
        {
            return false;
        }
        self.enqueue(purpose, command, target)
    }

    pub(crate) fn submit_message(&self, command: Command, target: Option<LocalTarget>) -> bool {
        command.message_scope().is_some() && self.enqueue(Purpose::Message, command, target)
    }

    pub(crate) fn check_message(&self, command: Command) -> bool {
        command.message_scope().is_some()
            && self
                .ordinary
                .try_send(Submission::Deliver(
                    command,
                    Operation::CheckMessage,
                    Purpose::Message,
                ))
                .is_ok()
    }

    pub(crate) fn submit_branch(&self, command: Command) -> bool {
        matches!(
            command,
            Command::CreateFork { .. } | Command::StartSideChat { .. }
        ) && self.enqueue(Purpose::Branch, command, None)
    }

    pub(crate) fn check_branch(&self, command: Command) -> bool {
        self.ordinary
            .try_send(Submission::Deliver(
                command,
                Operation::CheckBranch,
                Purpose::Branch,
            ))
            .is_ok()
    }

    /// The status, composer and branch clients share admission with the window.
    /// A cancelled close reopens the same lanes without dropping queued receipts.
    pub fn set_closing(&self, closing: bool) {
        self.closing.store(closing, Ordering::Relaxed);
    }

    pub fn closing(&self) -> bool {
        self.closing.load(Ordering::Relaxed)
    }

    fn enqueue(&self, purpose: Purpose, command: Command, target: Option<LocalTarget>) -> bool {
        !self.closing()
            && self
                .lane(&command)
                .try_send(Submission::Deliver(
                    command,
                    Operation::Admit(target),
                    purpose,
                ))
                .is_ok()
    }

    /// The engine can release its lock while inspecting a workspace. Waiting
    /// in the same lane proves that prior deliveries finished admission.
    pub(crate) fn check_pending(&self, commands: Vec<Command>) -> Result<DeliveryCheck, String> {
        let (reply, receive) = tokio::sync::oneshot::channel();
        self.ordinary
            .try_send(Submission::CheckPending(commands, reply))
            .map_err(|_| "The engine is busy. Check delivery again.".to_owned())?;
        Ok(DeliveryCheck(receive))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;
    #[tokio::test]
    async fn closing_refuses_both_lanes_and_preserves_in_flight_results() {
        let (dispatch, results) =
            Dispatch::with(|_, _| async { Err("recorded".into()) }, |_| Ok(None));
        let other = dispatch.clone();
        let select = |id: &str| Command::SelectSession {
            command_id: id.into(),
            session_id: None,
        };
        assert!(other.send(Purpose::Selection, select("before")));
        dispatch.set_closing(true);
        assert!(!other.send(Purpose::Selection, select("closed")));
        assert!(!other.send(
            Purpose::Stop,
            Command::Interrupt {
                command_id: "stop".into(),
                session_id: "session".into(),
                turn_id: "turn".into()
            }
        ));
        assert_eq!(results.recv().await.unwrap().0, "before");
        dispatch.set_closing(false);
        assert!(other.send(Purpose::Selection, select("after")));
        assert_eq!(results.recv().await.unwrap().0, "after");
    }

    #[tokio::test]
    async fn both_lanes_return_the_submitted_purpose_in_publication_order() {
        let (dispatch, replies) = Dispatch::with(
            |command, _| async move {
                if command.id() == "lost" {
                    return Err("lost receipt".into());
                }
                Ok(CommandOutcome {
                    receipt: serde_json::from_value(serde_json::json!({
                        "commandId": command.id(), "accepted": command.id() == "accepted"
                    }))
                    .unwrap(),
                    through: 0,
                    destination_unavailable: false,
                    message_key: None,
                    branch: None,
                    fork: None,
                })
            },
            |_| Ok(None),
        );
        // The lanes race. Establish publication order without draining the FIFO.
        let select = |id: &str| Command::SelectSession {
            command_id: id.into(),
            session_id: None,
        };
        let published = async |count| {
            tokio::time::timeout(Duration::from_secs(2), async {
                while replies.inbox.len() < count {
                    tokio::task::yield_now().await;
                }
            })
            .await
            .unwrap();
        };
        assert!(dispatch.send(Purpose::Selection, select("refused")));
        published(1).await;
        assert!(dispatch.send(
            Purpose::Stop,
            Command::Interrupt {
                command_id: "accepted".into(),
                session_id: "one".into(),
                turn_id: "turn".into(),
            }
        ));
        published(2).await;
        assert!(dispatch.send(Purpose::Other, select("lost")));
        drop(dispatch);
        let (token, purpose, result) = replies.recv().await.unwrap();
        assert_eq!((token.as_str(), purpose), ("refused", Purpose::Selection));
        assert!(!result.unwrap().receipt().accepted);
        let (token, purpose, result) = replies.recv().await.unwrap();
        assert_eq!((token.as_str(), purpose), ("accepted", Purpose::Stop));
        assert!(result.unwrap().receipt().accepted);
        let (token, purpose, result) = replies.recv().await.unwrap();
        assert_eq!((token.as_str(), purpose), ("lost", Purpose::Other));
        assert_eq!(result.err().as_deref(), Some("lost receipt"));
        assert!(replies.recv().await.is_err());
    }

    #[tokio::test]
    async fn a_target_cannot_reroute_session_deletion_through_ordinary_dispatch() {
        let (dispatch, _replies) = Dispatch::with(
            |_, _| async { Err("unexpected dispatch".into()) },
            |_| Ok(None),
        );
        let delete = || Command::DeleteSession {
            command_id: "delete".into(),
            session_id: "one".into(),
            remove_worktree: false,
        };
        assert!(!dispatch.submit(Purpose::Other, delete(), Some(LocalTarget::stop("epoch"))));
        assert!(dispatch.send(Purpose::Other, delete()));
    }

    #[tokio::test]
    async fn two_account_buttons_share_one_installer_request_until_its_receipt() {
        let (record, seen) = bounded(4);
        let (dispatch, replies) = Dispatch::with(
            move |command, _| {
                if let Command::UpdateProviders {
                    provider_instance, ..
                } = command
                {
                    record.try_send(provider_instance).unwrap();
                }
                async { Err("installer declined".into()) }
            },
            |_| Ok(None),
        );
        let mut requests = StatusRequests::new(dispatch.clone());
        let updates = serde_json::from_value(serde_json::json!({
            "checksEnabled":true, "entries":[
                {"providerInstance":"work","state":"failed","latestVersion":"2"},
                {"providerInstance":"personal","state":"failed","latestVersion":"2"}
            ]
        }))
        .unwrap();
        let click = |instance| StatusAction::update("epoch", &updates, instance, "Codex").unwrap();
        assert!(requests.submit(click("work")));
        requests.submit(click("personal"));
        requests.submit(StatusAction::RefreshUpdates);
        // A FIFO barrier proves how many requests reached the engine.
        assert!(dispatch.send(
            Purpose::Other,
            Command::RefreshProviderUpdates {
                command_id: "end".into()
            }
        ));
        let (first, _, result) = replies.recv().await.unwrap();
        assert_eq!(replies.recv().await.unwrap().0, "end");
        assert_eq!(seen.try_recv(), Ok(Some("work".into())));
        assert!(
            seen.try_recv().is_err(),
            "two installer requests from one provider kind"
        );
        assert_eq!(
            requests.receipt(&first, &result.map(|r| r.receipt().clone()), None),
            StatusReceipt::Handled
        );
        assert!(requests.submit(click("personal")));
        assert_eq!(seen.recv().await.unwrap(), Some("personal".into()));
    }

    #[tokio::test]
    async fn clearing_a_success_does_not_replace_a_user_error_and_can_retry() {
        let (dispatch, replies) = Dispatch::with(
            |command, _| async move {
                Err(
                    if matches!(command, Command::RefreshProviderUpdates { .. }) {
                        "refresh declined".into()
                    } else {
                        "stale success".into()
                    },
                )
            },
            |_| Ok(None),
        );
        let mut requests = StatusRequests::new(dispatch);
        let updates = serde_json::from_value(serde_json::json!({
            "checksEnabled":true, "entries":[
                {"providerInstance":"work","state":"updated","latestVersion":"2"}
            ]
        }))
        .unwrap();
        assert!(requests.submit(StatusAction::RefreshUpdates));
        let (first, _, result) = replies.recv().await.unwrap();
        requests.receipt(&first, &result.map(|r| r.receipt().clone()), None);
        let before = requests.update_error().unwrap().to_owned();
        let dismiss =
            |requests: &mut StatusRequests| requests.dismiss_success("epoch", &updates, "work");
        assert!(dismiss(&mut requests));
        assert!(!dismiss(&mut requests));
        assert_eq!(requests.update_error(), Some(before.as_str()));
        let (second, _, result) = replies.recv().await.unwrap();
        assert_eq!(
            requests.receipt(&second, &result.map(|r| r.receipt().clone()), None),
            StatusReceipt::RetryNotice
        );
        assert_eq!(requests.update_error(), Some(before.as_str()));
        assert!(dismiss(&mut requests));
    }

    async fn stalled_consumer() -> (Dispatch, Receipts, Receiver<(String, Operation)>) {
        let (record, seen) = bounded(1);
        let (dispatch, replies) = Dispatch::with(
            move |command, target| {
                let record = record.clone();
                async move {
                    record
                        .send((command.id().to_owned(), target))
                        .await
                        .unwrap();
                    Err("recorded".into())
                }
            },
            |_| Ok(None),
        );

        // Start an ordinary operation beyond the original 64-result budget.
        // Seeing its admission proves all previous receipts were published.
        for n in 0..=64 {
            let token = format!("ordinary-{n}");
            assert!(dispatch.send(
                Purpose::Other,
                Command::SelectSession {
                    command_id: token.clone(),
                    session_id: None,
                }
            ));
            let observed = tokio::time::timeout(Duration::from_secs(2), seen.recv())
                .await
                .expect("ordinary admission stopped before its result budget filled")
                .unwrap();
            assert_eq!(observed, (token, Operation::Admit(None)));
        }

        (dispatch, replies, seen)
    }

    #[tokio::test]
    async fn dropping_a_stalled_window_releases_both_workers() {
        let (dispatch, replies, seen) = stalled_consumer().await;
        drop(dispatch);
        drop(replies);
        // Dropping the last dispatch closure closes its recording channel.
        assert!(
            tokio::time::timeout(Duration::from_secs(2), seen.recv())
                .await
                .expect("the window left a result sender blocked")
                .is_err()
        );
    }

    #[tokio::test]
    async fn two_stops_dispatch_before_ordinary_receipts_are_drained() {
        let (dispatch, replies, seen) = stalled_consumer().await;
        // Neither worker has a consumer yet. A first control can dispatch
        // even on a full stream, but must publish before starting the next.
        for session in ["a", "b"] {
            let token = format!("stop-{session}");
            assert!(dispatch.submit(
                Purpose::Other,
                Command::Interrupt {
                    command_id: token.clone(),
                    session_id: session.into(),
                    turn_id: format!("turn-{session}"),
                },
                Some(LocalTarget::stop("epoch")),
            ));
            let observed = tokio::time::timeout(Duration::from_secs(2), seen.recv())
                .await
                .expect("a previous receipt blocked control admission")
                .unwrap();
            assert_eq!(
                observed,
                (token, Operation::Admit(Some(LocalTarget::stop("epoch"))))
            );
        }

        drop(dispatch);
        let mut receipts = Vec::new();
        while let Ok((token, _, result)) = replies.recv().await {
            assert_eq!(result.err().as_deref(), Some("recorded"));
            receipts.push(token);
        }
        let mut expected: Vec<_> = (0..64).map(|n| format!("ordinary-{n}")).collect();
        expected.push("stop-a".into());
        assert!(receipts.starts_with(&expected));
        // Both remaining results must arrive. The two workers may publish
        // them in either order once the consumer starts freeing capacity.
        let rest = &mut receipts[expected.len()..];
        rest.sort_unstable();
        assert_eq!(rest.len(), 2);
        assert_eq!(rest[0], "ordinary-64");
        assert_eq!(rest[1], "stop-b");
    }

    #[tokio::test]
    async fn a_blocked_folder_read_does_not_delay_another_sessions_stop() {
        let (gate, release) = bounded(1);
        let (began, started) = bounded(1);
        let (reads, mut checked) = tokio::sync::mpsc::unbounded_channel();
        let (dispatch, replies) = Dispatch::with(
            move |command, target| {
                let release = release.clone();
                let began = began.clone();
                async move {
                    if matches!(command, Command::Interrupt { .. }) {
                        assert_eq!(target, Operation::Admit(Some(LocalTarget::stop("engine"))));
                    }
                    if matches!(command, Command::AddProject { .. }) {
                        began.send(()).await.unwrap();
                        release.recv().await.unwrap();
                    }
                    Err("test dispatch complete".into())
                }
            },
            move |command| {
                reads.send(command.id().to_owned()).unwrap();
                Ok(None)
            },
        );
        assert!(dispatch.send(
            Purpose::Other,
            Command::AddProject {
                command_id: "folder".into(),
                folder: "/blocked".into()
            }
        ));
        started.recv().await.unwrap();
        let request = |id: &str| {
            dispatch
                .check_pending(vec![Command::SubmitAttachedMessage {
                    command_id: id.into(),
                    target: bytebite_code_contracts::AttachedMessageTarget::Draft {
                        expected_draft_revision: None,
                    },
                    text: "earlier".into(),
                    attachment_ids: vec!["file".into()],
                    skills: None,
                }])
                .unwrap()
        };
        assert!(
            request("expired")
                .wait(Duration::from_millis(10))
                .await
                .is_err()
        );
        let check = request("earlier");
        assert!(dispatch.submit(
            Purpose::Other,
            Command::Interrupt {
                command_id: "stop".into(),
                session_id: "b".into(),
                turn_id: "active".into()
            },
            Some(LocalTarget::stop("engine"))
        ));
        let (first, _, _) = tokio::time::timeout(Duration::from_secs(1), replies.recv())
            .await
            .unwrap()
            .unwrap();
        assert_eq!(first, "stop");
        assert!(checked.try_recv().is_err());
        gate.send(()).await.unwrap();
        assert_eq!(replies.recv().await.unwrap().0, "folder");
        assert!(matches!(check.wait(Duration::from_secs(2)).await.unwrap(),
            Evidence::UnclaimedFiles(id) if id == "earlier"));
        assert_eq!(checked.try_recv().unwrap(), "earlier");
        drop(dispatch);
        assert!(replies.recv().await.is_err());
    }
}
