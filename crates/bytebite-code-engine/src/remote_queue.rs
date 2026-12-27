//! Remote queue management is a narrow adapter over the canonical queue
//! commands. Only one complete, plain queued message is addressed at a time;
//! attachments, Skills, agent work and background deliveries stay on the host.
//! The host supplies principal, grant and Session authority; the wire only
//! supplies a session id, its current revision, a deduplication id and action.
use super::*;
use bytebite_code_contracts::RemoteQueueAction;

const MAX_TEXT: usize = 65_536;
/// The remote queue projection shows at most this many characters.
const MAX_EXPECTED_CHARS: usize = 4096;
const EMPTY_TEXT: &str = "Enter a message.";
const LONG_TEXT: &str = "The message is too long to change remotely.";
const NO_LONGER_QUEUED: &str = "This queued message is no longer queued. Refresh the queue.";
const NOT_PLAIN: &str = "This queued message has extra content or host work and can only be changed on the host computer.";
const STALE_ENTRY: &str =
    "This queued message changed or is too long to manage remotely. Refresh the queue.";
const REFUSED: &str = "The host refused this queue action. Refresh the queue before trying again.";
pub(super) fn refusal(error: Option<&str>) -> String {
    match error {
        Some("Wait for Stop to settle before resuming the queue") => {
            "Wait for Stop to settle before resuming the queue.".into()
        }
        Some("Wait for the steering request for this message to settle")
        | Some("Wait for the current steering request to settle") => {
            "Wait for steering to settle before changing this message.".into()
        }
        Some("This delivery is already starting") => "This delivery is already starting.".into(),
        Some("The original provider instance is unavailable") => {
            "The original provider instance is unavailable.".into()
        }
        Some("This session is being deleted") => "This session is being deleted.".into(),
        Some("This session is archived. Restore it first.")
        | Some("This session is archived. Restore it before sending.") => {
            "This session is archived. Restore it before changing its queue.".into()
        }
        Some("Wait until the fork has started to queue a message.") => {
            "Wait until the fork has started.".into()
        }
        Some("This turn no longer accepts steering") => {
            "This turn no longer accepts steering.".into()
        }
        Some("History position limit reached") => "History position limit reached.".into(),
        Some("Enter a message") => EMPTY_TEXT.into(),
        Some("Queued message is no longer queued")
        | Some("Queued message not found or already dispatched") => NO_LONGER_QUEUED.into(),
        Some(_) | None => REFUSED.into(),
    }
}

fn validate_entry(entry_id: &str, expected_text: &str) -> Result<(), String> {
    if entry_id.is_empty() || entry_id.len() > 256 || expected_text.len() > MAX_EXPECTED_CHARS * 4 {
        return Err(STALE_ENTRY.into());
    }
    Ok(())
}

fn validate(action: &RemoteQueueAction) -> Result<(), String> {
    match action {
        RemoteQueueAction::Edit {
            entry_id,
            expected_text,
            text,
        } => {
            validate_entry(entry_id, expected_text)?;
            if text.trim().is_empty() {
                return Err(EMPTY_TEXT.into());
            }
            if text.len() > MAX_TEXT {
                return Err(LONG_TEXT.into());
            }
        }
        RemoteQueueAction::Remove {
            entry_id,
            expected_text,
        }
        | RemoteQueueAction::Steer {
            entry_id,
            expected_text,
        } => validate_entry(entry_id, expected_text)?,
        RemoteQueueAction::Resume => {}
    }
    Ok(())
}

/// Ordinary user text with no hidden content or host-side work. Editing must
/// never silently drop metadata the remote projection does not show, and a
/// background or cross-Session demand is not an ordinary queued message.
fn plain_entry(entry: &QueuedMessage) -> bool {
    entry.attachments.as_ref().is_none_or(Vec::is_empty)
        && entry.skills.as_ref().is_none_or(Vec::is_empty)
        && entry.background_task_id.is_none()
        && entry.sender_session_id.is_none()
        && entry.delegated_task_ids.is_none()
        && entry.child_request_id.is_none()
        && entry.child_request.is_none()
        && entry.delivery_turn_id.is_none()
        && entry.possible_repeat.is_none()
}

pub(super) fn editable_ids(session: &SessionState, shown: &MessageQueue) -> Vec<String> {
    session
        .summary
        .queue
        .entries
        .iter()
        .zip(&shown.entries)
        .filter(|(entry, row)| plain_entry(entry) && entry.id == row.id && entry.text == row.text)
        .map(|(entry, _)| entry.id.clone())
        .collect()
}

fn queued<'a>(
    session: &'a SessionState,
    entry_id: &str,
    expected_text: &str,
) -> Result<&'a QueuedMessage, String> {
    let entry = session
        .summary
        .queue
        .entries
        .iter()
        .find(|entry| entry.id == entry_id)
        .ok_or_else(|| NO_LONGER_QUEUED.to_string())?;
    if !plain_entry(entry) {
        return Err(NOT_PLAIN.into());
    }
    if entry.text.chars().count() > MAX_EXPECTED_CHARS || entry.text != expected_text {
        return Err(STALE_ENTRY.into());
    }
    Ok(entry)
}

pub(super) fn plan_action(
    state: &State,
    session_id: &str,
    revision: &str,
    action: &RemoteQueueAction,
    command_id: String,
) -> Result<Command, String> {
    let session = state.sessions.get(session_id).ok_or(MISSING)?;
    validate(action)?;
    if super::send::revision(state, session)? != revision {
        return Err(STALE.into());
    }
    if state.is_side_chat(session_id) {
        return Err(MISSING.into());
    }
    if session.summary.archive.is_some() {
        return Err("This session is archived. Restore it before changing its queue.".into());
    }
    if state.deleting_sessions.contains(session_id) {
        return Err("This session is being deleted.".into());
    }
    match action {
        RemoteQueueAction::Edit {
            entry_id,
            expected_text,
            text,
        } => {
            let entry = queued(session, entry_id, expected_text)?;
            Ok(Command::EditQueuedMessage {
                command_id,
                session_id: session_id.to_owned(),
                message_id: entry.id.clone(),
                text: text.clone(),
                attachment_ids: Vec::new(),
                skills: None,
            })
        }
        RemoteQueueAction::Remove {
            entry_id,
            expected_text,
        } => {
            let entry = queued(session, entry_id, expected_text)?;
            Ok(Command::RemoveQueuedMessage {
                command_id,
                session_id: session_id.to_owned(),
                message_id: entry.id.clone(),
            })
        }
        RemoteQueueAction::Resume => {
            // Resume can start the entire queue. Never run an omitted entry,
            // hidden attachment or truncated prompt on a remote user's behalf.
            let entries = &session.summary.queue.entries;
            let shown = projection::queue_entries(state, entries)?;
            if shown.len() != entries.len()
                || entries
                    .iter()
                    .zip(shown)
                    .any(|(entry, row)| !plain_entry(entry) || entry.text != row.text)
            {
                return Err("Review and resume this queue on the host computer.".into());
            }
            Ok(Command::ResumeQueue {
                command_id,
                session_id: session_id.to_owned(),
            })
        }
        RemoteQueueAction::Steer {
            entry_id,
            expected_text,
        } => {
            let entry = queued(session, entry_id, expected_text)?;
            let turn_id = session
                .summary
                .steerable_turn_id
                .as_deref()
                .filter(|_| session.summary.latest_turn_status == TurnStatus::Working)
                .ok_or_else(|| "Steering is unavailable for this turn.".to_string())?;
            Ok(Command::SteerQueuedMessage {
                command_id,
                session_id: session_id.to_owned(),
                expected_turn_id: turn_id.to_owned(),
                expected_provider_instance: session.summary.provider_instance.clone(),
                message_id: entry.id.clone(),
            })
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ProviderRegistry;
    use async_trait::async_trait;
    use bytebite_code_contracts::{
        Command, CommandReceipt, MessageAttachment, MessageAttachmentKind, ProviderCapabilities,
        ProviderCommandSource, QueuedMessage, RemoteQueueAction, SkillSelection, TurnStatus,
    };
    use bytebite_code_provider::protocol::{Outcome, ProviderEvent, SteerResult};
    use bytebite_code_provider::{
        Provider, ProviderControl, ProviderDescriptor, ProviderRuntime, RuntimeLaunch, TurnEnd,
        TurnRequest,
    };
    use std::sync::Mutex;
    use tokio::{sync::mpsc, time::Duration};

    const PHONE: &str = "account/host/phone";
    const HOLD: &str = "hold:";
    const STEERABLE: &str = "hold:steerable";

    #[derive(Clone)]
    struct Peer {
        prompts: Arc<Mutex<Vec<String>>>,
        steers: Arc<Mutex<Vec<String>>>,
    }

    struct PeerRuntime {
        prompts: Arc<Mutex<Vec<String>>>,
        steers: Arc<Mutex<Vec<String>>>,
    }

    #[async_trait]
    impl Provider for Peer {
        fn for_turn(&self) -> Arc<dyn Provider> {
            Arc::new(self.clone())
        }

        fn descriptor(&self) -> ProviderDescriptor {
            ProviderDescriptor {
                name: "Peer".into(),
                requires_setup: false,
                runtime_mode: "test".into(),
                capabilities: ProviderCapabilities {
                    continuation: true,
                    interrupt: true,
                    steering: true,
                    ..Default::default()
                },
            }
        }

        async fn open_runtime(
            &self,
            launch: RuntimeLaunch,
            events: &mpsc::UnboundedSender<ProviderEvent>,
        ) -> Result<Box<dyn ProviderRuntime + '_>, String> {
            if launch.conversation_reference.is_none() {
                let _ = events.send(ProviderEvent::ConversationConfirmed {
                    reference: "conversation".into(),
                });
            }
            Ok(Box::new(PeerRuntime {
                prompts: self.prompts.clone(),
                steers: self.steers.clone(),
            }))
        }
    }

    #[async_trait]
    impl ProviderRuntime for PeerRuntime {
        async fn send_turn(
            &mut self,
            request: TurnRequest,
            controls: &mut mpsc::UnboundedReceiver<ProviderControl>,
            events: &mpsc::UnboundedSender<ProviderEvent>,
        ) -> Result<Option<TurnEnd>, String> {
            self.prompts.lock().unwrap().push(request.text.clone());
            if request.text.starts_with(HOLD) {
                if request.text.starts_with(STEERABLE) {
                    let _ = events.send(ProviderEvent::SteeringReady);
                }
                loop {
                    match controls.recv().await {
                        Some(ProviderControl::Interrupt)
                        | Some(ProviderControl::Shutdown)
                        | None => return Ok(Some(Outcome::Interrupted.into())),
                        Some(ProviderControl::Steer {
                            command_id,
                            text,
                            permit,
                            ..
                        }) if permit.try_submit() => {
                            self.steers.lock().unwrap().push(text);
                            let _ = events.send(ProviderEvent::SteerResult {
                                command_id,
                                result: SteerResult::Applied,
                            });
                        }
                        Some(_) => {}
                    }
                }
            }
            let _ = events.send(ProviderEvent::TextCompleted {
                text: format!("reply {}", request.text),
            });
            Ok(Some(Outcome::Completed.into()))
        }

        async fn close(self: Box<Self>) -> Result<(), String> {
            Ok(())
        }
    }

    struct Host {
        engine: Engine,
        prompts: Arc<Mutex<Vec<String>>>,
        steers: Arc<Mutex<Vec<String>>>,
        _store: tempfile::TempDir,
        _workspace: tempfile::TempDir,
    }

    impl Host {
        fn new() -> Self {
            let workspace = tempfile::tempdir().unwrap();
            let store = tempfile::tempdir().unwrap();
            let prompts = Arc::new(Mutex::new(Vec::new()));
            let steers = Arc::new(Mutex::new(Vec::new()));
            let provider = Arc::new(Peer {
                prompts: prompts.clone(),
                steers: steers.clone(),
            });
            let providers = ProviderRegistry::new("default", provider).unwrap();
            let engine = Engine::open_with_registry(
                workspace.path().to_path_buf(),
                providers,
                store.path().to_path_buf(),
            );
            Self {
                engine,
                prompts,
                steers,
                _store: store,
                _workspace: workspace,
            }
        }

        fn start(&self, text: &str) -> String {
            let receipt = self.engine.dispatch(Command::StartSession {
                command_id: crate::id(),
                text: text.into(),
                expected_draft_revision: None,
            });
            assert!(receipt.accepted, "{receipt:?}");
            receipt.session_id.unwrap()
        }

        fn queue(&self, session: &str, id: &str, text: &str) -> CommandReceipt {
            let selection = self
                .engine
                .detail(session)
                .unwrap()
                .session
                .turns
                .first()
                .unwrap()
                .model_selection
                .clone();
            self.engine.dispatch(Command::QueueMessage {
                stopping_turn_id: None,
                command_id: id.into(),
                session_id: session.into(),
                text: text.into(),
                model_selection: selection,
            })
        }

        fn pause(&self, session: &str) {
            let receipt = self.engine.dispatch(Command::PauseQueue {
                command_id: crate::id(),
                session_id: session.into(),
            });
            assert!(receipt.accepted, "{receipt:?}");
        }

        fn queue_text(&self, session: &str, entry: &str) -> Option<String> {
            let state = self.engine.0.lock_state().unwrap();
            state.sessions.get(session).and_then(|session| {
                session
                    .summary
                    .queue
                    .entries
                    .iter()
                    .find(|row| row.id == entry)
                    .map(|entry| entry.text.clone())
            })
        }

        fn mutate(&self, session: &str, entry_id: &str, change: impl FnOnce(&mut QueuedMessage)) {
            let mut state = self.engine.0.lock_state().unwrap();
            // Inject hidden metadata only into the host projection under test.
            // Dummy attachment and delivery IDs have no backing store records.
            let queue = &mut state.sessions.get_mut(session).unwrap().summary.queue;
            change(
                queue
                    .entries
                    .iter_mut()
                    .find(|row| row.id == entry_id)
                    .unwrap(),
            );
        }
    }

    async fn until(mut done: impl FnMut() -> bool) {
        let deadline = std::time::Instant::now() + Duration::from_secs(5);
        while !done() {
            assert!(
                std::time::Instant::now() < deadline,
                "engine did not reach the expected state"
            );
            tokio::time::sleep(Duration::from_millis(2)).await;
        }
    }

    async fn working(host: &Host, session: &str, prompt: &str) {
        until(|| {
            host.prompts
                .lock()
                .unwrap()
                .iter()
                .any(|text| text == prompt)
                && host.engine.detail(session).is_ok_and(|detail| {
                    detail
                        .session
                        .turns
                        .first()
                        .is_some_and(|turn| turn.status == TurnStatus::Working)
                })
        })
        .await;
    }

    async fn view(host: &Host, session: &str) -> (String, Vec<QueuedMessage>) {
        let Reply::SessionView {
            control, revision, ..
        } = host
            .engine
            .remote_call(
                PHONE,
                "account",
                Call::SessionView {
                    session_id: session.into(),
                },
            )
            .await
            .unwrap()
        else {
            panic!("missing session view");
        };
        (revision, control.summary.queue.entries)
    }

    fn act(
        host: &Host,
        session: &str,
        revision: &str,
        intent: &str,
        action: RemoteQueueAction,
    ) -> Result<Reply, String> {
        host.engine.remote_action(
            PHONE,
            Some("account"),
            Call::QueueAction {
                session_id: session.into(),
                revision: revision.into(),
                intent_id: intent.into(),
                action,
            },
            &|| false,
        )
    }

    #[tokio::test]
    async fn edits_removes_and_resumes_plain_entries_with_stale_and_receipt_fences() {
        let host = Host::new();
        let session = host.start("hold:first");
        working(&host, &session, "hold:first").await;
        assert!(host.queue(&session, "q1", "first queued").accepted);
        assert!(host.queue(&session, "q2", "second queued").accepted);
        let (revision, entries) = view(&host, &session).await;
        assert_eq!(
            entries
                .iter()
                .map(|entry| entry.text.as_str())
                .collect::<Vec<_>>(),
            ["first queued", "second queued"]
        );
        let first = entries[0].id.clone();
        let second = entries[1].id.clone();

        // A different expected text cannot overwrite a concurrent desktop edit.
        assert!(
            act(
                &host,
                &session,
                &revision,
                "wrong-text",
                RemoteQueueAction::Edit {
                    entry_id: first.clone(),
                    expected_text: "stale text".into(),
                    text: "overwritten".into(),
                },
            )
            .is_err()
        );
        assert_eq!(
            host.queue_text(&session, &first).as_deref(),
            Some("first queued")
        );

        let edit = RemoteQueueAction::Edit {
            entry_id: first.clone(),
            expected_text: "first queued".into(),
            text: "edited queued".into(),
        };
        assert!(matches!(
            act(&host, &session, &revision, "edit-1", edit.clone()),
            Ok(Reply::Accepted)
        ));
        assert_eq!(
            host.queue_text(&session, &first).as_deref(),
            Some("edited queued")
        );
        // Replaying the same reservation returns Accepted without another edit.
        assert!(matches!(
            act(&host, &session, &revision, "edit-1", edit.clone()),
            Ok(Reply::Accepted)
        ));
        // The same ID with another request is a conflict, not a second edit.
        assert!(
            act(
                &host,
                &session,
                &revision,
                "edit-1",
                RemoteQueueAction::Edit {
                    entry_id: first.clone(),
                    expected_text: "edited queued".into(),
                    text: "different".into(),
                },
            )
            .is_err()
        );
        assert_eq!(
            host.queue_text(&session, &first).as_deref(),
            Some("edited queued")
        );

        // Cancellation before dispatch changes nothing and reserves no intent.
        assert!(
            host.engine
                .remote_action(
                    PHONE,
                    Some("account"),
                    Call::QueueAction {
                        session_id: session.clone(),
                        revision: revision.clone(),
                        intent_id: "cancelled".into(),
                        action: RemoteQueueAction::Remove {
                            entry_id: second.clone(),
                            expected_text: "second queued".into()
                        }
                    },
                    &|| true
                )
                .is_err()
        );
        assert_eq!(
            host.queue_text(&session, &second).as_deref(),
            Some("second queued")
        );

        let (updated, _) = view(&host, &session).await;
        assert_ne!(
            updated, revision,
            "editing text must invalidate previously displayed revisions"
        );
        let remove = RemoteQueueAction::Remove {
            entry_id: second.clone(),
            expected_text: "second queued".into(),
        };
        assert!(act(&host, &session, &revision, "stale-remove", remove.clone()).is_err());
        let revision = updated;
        assert!(matches!(
            act(&host, &session, &revision, "remove-1", remove.clone()),
            Ok(Reply::Accepted)
        ));
        assert_eq!(host.queue_text(&session, &second), None);
        assert!(matches!(
            act(&host, &session, &revision, "remove-1", remove),
            Ok(Reply::Accepted)
        ));

        // A revision from before the queue changed is refused and stays refused
        // for that intent even after the client refreshes.
        host.pause(&session);
        let (paused_revision, entries) = view(&host, &session).await;
        assert_eq!(entries.len(), 1);
        assert!(matches!(
            act(
                &host,
                &session,
                &revision,
                "stale-resume",
                RemoteQueueAction::Resume,
            ),
            Err(_)
        ));
        assert!(matches!(
            act(
                &host,
                &session,
                &paused_revision,
                "stale-resume",
                RemoteQueueAction::Resume,
            ),
            Err(_)
        ));
        assert!(host.engine.detail(&session).unwrap().session.queue.paused);
        assert!(matches!(
            act(
                &host,
                &session,
                &paused_revision,
                "resume-1",
                RemoteQueueAction::Resume,
            ),
            Ok(Reply::Accepted)
        ));
        assert!(!host.engine.detail(&session).unwrap().session.queue.paused);
        assert!(matches!(
            act(
                &host,
                &session,
                &paused_revision,
                "resume-1",
                RemoteQueueAction::Resume,
            ),
            Ok(Reply::Accepted)
        ));
        host.engine.shutdown().await;
    }

    #[tokio::test]
    async fn refuses_hidden_metadata_truncated_text_and_incomplete_entries() {
        let host = Host::new();
        let session = host.start(STEERABLE);
        working(&host, &session, STEERABLE).await;
        until(|| {
            host.engine
                .detail(&session)
                .is_ok_and(|detail| detail.session.turns[0].status == TurnStatus::Working)
                && host
                    .engine
                    .read_session_control(&session)
                    .is_ok_and(|control| control.summary.steerable_turn_id.is_some())
        })
        .await;

        let long = "x".repeat(5000);
        assert!(host.queue(&session, "long", &long).accepted);
        let names = [
            "attachments",
            "skills",
            "background",
            "delegated",
            "child-request",
            "sender",
            "delivery",
        ];
        for name in names {
            assert!(
                host.queue(&session, name, &format!("plain {name}"))
                    .accepted
            );
        }
        let (_, entries) = view(&host, &session).await;
        let id = |text: &str| {
            entries
                .iter()
                .find(|entry| entry.text == text)
                .unwrap_or_else(|| panic!("missing projected {text}"))
                .id
                .clone()
        };
        let by_name: Vec<_> = names
            .iter()
            .map(|name| id(&format!("plain {name}")))
            .collect();
        let truncated = "x".repeat(4096);
        let long_id = id(&truncated);
        host.mutate(&session, &by_name[0], |entry| {
            entry.attachments = Some(vec![MessageAttachment {
                id: "attachment".into(),
                name: "note.txt".into(),
                mime_type: "text/plain".into(),
                kind: MessageAttachmentKind::Text,
                size_bytes: 2,
            }]);
        });
        host.mutate(&session, &by_name[1], |entry| {
            entry.skills = Some(vec![SkillSelection {
                provider_instance: "default".into(),
                workspace: "workspace".into(),
                name: "skill".into(),
                path: None,
                source: ProviderCommandSource::Project,
                user_invocation_only: false,
            }]);
        });
        host.mutate(&session, &by_name[2], |entry| {
            entry.background_task_id = Some("job".into());
        });
        host.mutate(&session, &by_name[3], |entry| {
            entry.delegated_task_ids = Some(vec!["task".into()]);
        });
        host.mutate(&session, &by_name[4], |entry| {
            entry.child_request_id = Some("request".into());
        });
        host.mutate(&session, &by_name[5], |entry| {
            entry.sender_session_id = Some("parent".into());
        });
        host.mutate(&session, &by_name[6], |entry| {
            entry.delivery_turn_id = Some("turn".into());
        });

        let (revision, _) = view(&host, &session).await;
        assert!(
            act(
                &host,
                &session,
                &revision,
                "unsafe-resume",
                RemoteQueueAction::Resume
            )
            .unwrap_err()
            .contains("host computer")
        );
        for (index, name) in names.iter().enumerate() {
            let entry_id = &by_name[index];
            let expected = format!("plain {name}");
            assert!(
                act(
                    &host,
                    &session,
                    &revision,
                    &format!("edit-{name}"),
                    RemoteQueueAction::Edit {
                        entry_id: entry_id.clone(),
                        expected_text: expected.clone(),
                        text: "should not save".into(),
                    },
                )
                .is_err(),
                "edit {name}"
            );
            assert!(
                act(
                    &host,
                    &session,
                    &revision,
                    &format!("remove-{name}"),
                    RemoteQueueAction::Remove {
                        entry_id: entry_id.clone(),
                        expected_text: expected.clone(),
                    },
                )
                .is_err(),
                "remove {name}"
            );
            assert!(
                act(
                    &host,
                    &session,
                    &revision,
                    &format!("steer-{name}"),
                    RemoteQueueAction::Steer {
                        entry_id: entry_id.clone(),
                        expected_text: expected.clone(),
                    },
                )
                .is_err(),
                "steer {name}"
            );
            assert_eq!(
                host.queue_text(&session, entry_id).as_deref(),
                Some(expected.as_str())
            );
        }
        for (intent, action) in [
            (
                "long-edit",
                RemoteQueueAction::Edit {
                    entry_id: long_id.clone(),
                    expected_text: "x".repeat(4096),
                    text: "short".into(),
                },
            ),
            (
                "long-remove",
                RemoteQueueAction::Remove {
                    entry_id: long_id.clone(),
                    expected_text: "x".repeat(4096),
                },
            ),
            (
                "long-steer",
                RemoteQueueAction::Steer {
                    entry_id: long_id,
                    expected_text: "x".repeat(4096),
                },
            ),
        ] {
            assert!(act(&host, &session, &revision, intent, action).is_err());
        }
        assert_eq!(
            host.queue_text(&session, &by_name[0])
                .as_deref()
                .map(str::len),
            Some("plain attachments".len())
        );
        assert!(host.steers.lock().unwrap().is_empty());
        host.engine.shutdown().await;
    }

    #[tokio::test]
    async fn steers_a_complete_plain_entry_and_refuses_without_a_steerable_turn() {
        let host = Host::new();
        let session = host.start(STEERABLE);
        working(&host, &session, STEERABLE).await;
        until(|| {
            host.engine
                .read_session_control(&session)
                .is_ok_and(|control| control.summary.steerable_turn_id.is_some())
        })
        .await;
        assert!(host.queue(&session, "q", "steer this").accepted);
        let (revision, entries) = view(&host, &session).await;
        let entry_id = entries[0].id.clone();
        assert!(
            act(
                &host,
                &session,
                &revision,
                "steer-stale",
                RemoteQueueAction::Steer {
                    entry_id: entry_id.clone(),
                    expected_text: "wrong".into(),
                },
            )
            .is_err()
        );
        assert_eq!(
            host.queue_text(&session, &entry_id).as_deref(),
            Some("steer this")
        );
        let steer = RemoteQueueAction::Steer {
            entry_id: entry_id.clone(),
            expected_text: "steer this".into(),
        };
        assert!(matches!(
            act(&host, &session, &revision, "steer-1", steer.clone()),
            Ok(Reply::Accepted)
        ));
        until(|| {
            host.engine
                .detail(&session)
                .is_ok_and(|detail| detail.session.queue.entries.is_empty())
                && host
                    .steers
                    .lock()
                    .unwrap()
                    .iter()
                    .any(|text| text == "steer this")
        })
        .await;
        assert_eq!(host.steers.lock().unwrap().as_slice(), ["steer this"]);
        // Replaying the accepted intent reports the committed outcome once.
        assert!(matches!(
            act(&host, &session, &revision, "steer-1", steer),
            Ok(Reply::Accepted)
        ));
        assert_eq!(host.steers.lock().unwrap().len(), 1);

        // A Turn that is not steerable refuses the same action without work.
        let plain = host.start("hold:plain");
        working(&host, &plain, "hold:plain").await;
        assert!(host.queue(&plain, "q2", "cannot steer").accepted);
        let (plain_revision, entries) = view(&host, &plain).await;
        assert!(
            act(
                &host,
                &plain,
                &plain_revision,
                "steer-plain",
                RemoteQueueAction::Steer {
                    entry_id: entries[0].id.clone(),
                    expected_text: "cannot steer".into(),
                },
            )
            .is_err()
        );
        assert!(host.queue_text(&plain, &entries[0].id).is_some());
        assert_eq!(host.steers.lock().unwrap().len(), 1);
        host.engine.shutdown().await;
    }
}
