//! Project the local lifecycle commands and receipts for one authorized Session.
use bytebite_code_contracts::{
    ArchiveBlocker, Command, CommandReceipt, RemoteAgentReply as Reply, RemoteSessionAction,
    RunningDelegatedTask,
};

const TITLE_LIMIT: usize = 512;
const ERROR_LIMIT: usize = 1024;
const BLOCKER_TASKS: usize = 64;
const TASK_TITLE_LIMIT: usize = 256;
const PROVIDER_LIMIT: usize = 64;

fn validate(action: &RemoteSessionAction) -> Result<(), String> {
    if let RemoteSessionAction::Rename { title } = action
        && title.chars().count() > TITLE_LIMIT
    {
        return Err(format!(
            "Session titles are limited to {TITLE_LIMIT} characters."
        ));
    }
    Ok(())
}

fn truncate(value: &str, limit: usize) -> String {
    value.chars().take(limit).collect()
}

pub(super) fn refusal(session_id: &str, intent: &str, error: &str) -> Reply {
    Reply::SessionAction {
        receipt: Box::new(CommandReceipt {
            provider_profile_id: None,
            project_id: None,
            command_id: intent.into(),
            accepted: false,
            session_id: Some(session_id.into()),
            turn_id: None,
            error: Some(error.into()),
            archive_blocker: None,
            refusal: None,
        }),
    }
}

/// The reply is a narrow receipt: no host profile or project identity, the
/// client's intent as the command identity, and bounded text and blocker rows.
pub(super) fn sanitize(
    mut receipt: CommandReceipt,
    session_id: &str,
    intent: &str,
) -> CommandReceipt {
    receipt.command_id = intent.into();
    if receipt.session_id.is_none() {
        receipt.session_id = Some(session_id.into());
    }
    receipt.provider_profile_id = None;
    receipt.project_id = None;
    receipt.turn_id = None;
    // The Remote contract carries only the sentence.
    receipt.refusal = None;
    if let Some(error) = receipt.error.take() {
        receipt.error = Some(truncate(&error, ERROR_LIMIT));
    }
    match receipt.archive_blocker.take() {
        Some(ArchiveBlocker::DelegatedTasks { tasks }) => {
            receipt.archive_blocker = Some(ArchiveBlocker::DelegatedTasks {
                tasks: tasks
                    .into_iter()
                    .take(BLOCKER_TASKS)
                    .map(|task| RunningDelegatedTask {
                        task_id: super::projection::task_token(&task.task_id),
                        title: truncate(&task.title, TASK_TITLE_LIMIT),
                        provider: truncate(&task.provider, PROVIDER_LIMIT),
                        started_at_ms: if task.started_at_ms.is_finite() {
                            task.started_at_ms
                        } else {
                            0.0
                        },
                    })
                    .collect(),
            });
        }
        None => {}
    }
    receipt
}

pub(super) fn canonical(
    state: &crate::State,
    session: &crate::SessionState,
    command_id: String,
    action: RemoteSessionAction,
) -> Result<Command, String> {
    validate(&action)?;
    let session_id = session.summary.id.clone();
    Ok(match action {
        RemoteSessionAction::Fork { revision, turn_id } => {
            // Recheck the reviewed provider, permissions and latest Turn
            // under the same lock as canonical dispatch.
            if session.summary.delegated_by.is_some()
                || !state.fork_available(&session.summary)
                || super::send::revision(state, session)? != revision
            {
                return Err(super::STALE.into());
            }
            let latest = super::store(state)?
                .latest_turn(&session_id)
                .map_err(|_| super::STALE)?;
            if crate::Engine::remote_template_allowed(state, &session.summary, &latest).is_none() {
                return Err(super::STALE.into());
            }
            Command::CreateFork {
                command_id,
                session_id,
                turn_id,
            }
        }
        RemoteSessionAction::Rename { title } => Command::RenameSession {
            command_id,
            session_id,
            title,
        },
        RemoteSessionAction::Pin { pinned } => Command::PinSession {
            command_id,
            session_id,
            pinned,
        },
        RemoteSessionAction::MarkUnread { unread } => Command::MarkSession {
            command_id,
            session_id,
            unread,
        },
        RemoteSessionAction::Archive => Command::ArchiveSession {
            command_id,
            session_id,
        },
        RemoteSessionAction::ArchiveWithDelegatedTasks { tasks } => {
            Command::ArchiveWithDelegatedTasks {
                command_id,
                session_id,
                tasks,
            }
        }
        RemoteSessionAction::CancelArchiveWait => Command::CancelArchiveWait {
            command_id,
            session_id,
        },
        RemoteSessionAction::Restore => Command::RestoreSession {
            command_id,
            session_id,
        },
    })
}

#[cfg(test)]
mod tests {
    use super::super::{Call, MISSING};
    use super::*;
    use crate::{Engine, id};
    use async_trait::async_trait;
    use bytebite_code_contracts::{
        ArchiveDelegatedTasks, ArchiveReason, ProviderCapabilities, SessionSummary,
    };
    use bytebite_code_provider::protocol::{Outcome, ProviderEvent};
    use bytebite_code_provider::{Provider, ProviderDescriptor, ProviderRuntime, RuntimeLaunch};
    use std::sync::Arc;
    use std::time::Duration;
    use tokio::sync::mpsc;
    use tokio::time::{sleep, timeout};

    const PHONE: &str = "account/host/phone";
    const LAPTOP: &str = "account/host/laptop";

    #[derive(Clone)]
    struct Peer;

    #[async_trait]
    impl Provider for Peer {
        fn for_turn(&self) -> Arc<dyn Provider> {
            Arc::new(self.clone())
        }
        fn descriptor(&self) -> ProviderDescriptor {
            ProviderDescriptor {
                name: "Lifecycle test provider".into(),
                requires_setup: false,
                runtime_mode: "scripted".into(),
                capabilities: ProviderCapabilities {
                    attachments: true,
                    fork: true,
                    ..Default::default()
                },
            }
        }
        async fn open_runtime(
            &self,
            launch: RuntimeLaunch,
            _: &mpsc::UnboundedSender<ProviderEvent>,
        ) -> Result<Box<dyn ProviderRuntime + '_>, String> {
            Ok(
                bytebite_code_provider_test_support::execution::scripted_runtime(
                    launch,
                    move |request, mut controls, events| async move {
                        if request.text.starts_with("hold:") {
                            let _ = controls.recv().await;
                        } else {
                            let _ = events.send(ProviderEvent::ConversationConfirmed {
                                reference: format!("conversation-{}", request.text),
                            });
                            let _ = events.send(ProviderEvent::Terminal {
                                outcome: Outcome::Completed,
                            });
                        }
                        Ok(())
                    },
                ),
            )
        }
    }

    struct Fixture {
        _dir: tempfile::TempDir,
        engine: Engine,
    }

    impl Fixture {
        fn new() -> Self {
            let dir = tempfile::tempdir().unwrap();
            let workspace = dir.path().join("workspace");
            std::fs::create_dir(&workspace).unwrap();
            let workspace = workspace.canonicalize().unwrap();
            let store = dir.path().join("store");
            let engine = Engine::open(workspace, Arc::new(Peer), store);
            Self { _dir: dir, engine }
        }

        async fn start(&self, text: &str) -> String {
            let receipt = self.engine.dispatch(Command::StartSession {
                command_id: id(),
                text: text.into(),
                expected_draft_revision: None,
            });
            assert!(receipt.accepted, "{receipt:?}");
            let session = receipt.session_id.unwrap();
            if !text.starts_with("hold:") {
                timeout(Duration::from_secs(5), async {
                    while self
                        .engine
                        .0
                        .lock_state()
                        .unwrap()
                        .sessions
                        .get(&session)
                        .is_some_and(|session| session.summary.latest_turn_status.is_active())
                    {
                        sleep(Duration::from_millis(5)).await;
                    }
                })
                .await
                .expect("turn settles");
            }
            session
        }
    }

    fn stored(engine: &Engine, session_id: &str) -> SessionSummary {
        engine
            .0
            .lock_state()
            .unwrap()
            .sessions
            .get(session_id)
            .unwrap()
            .summary
            .clone()
    }

    async fn act(
        engine: &Engine,
        who: &str,
        session_id: &str,
        intent: &str,
        action: RemoteSessionAction,
    ) -> CommandReceipt {
        match engine
            .remote_call(
                who,
                "account",
                Call::SessionAction {
                    session_id: session_id.into(),
                    intent_id: intent.into(),
                    action,
                },
            )
            .await
            .unwrap()
        {
            Reply::SessionAction { receipt } => *receipt,
            other => panic!("unexpected reply: {other:?}"),
        }
    }

    async fn fork_view(
        engine: &Engine,
        session: &str,
    ) -> (Box<bytebite_code_contracts::SessionControl>, String) {
        let Reply::SessionView {
            control, revision, ..
        } = engine
            .remote_call(
                PHONE,
                "account",
                Call::SessionChanges {
                    session_id: session.to_owned(),
                    epoch: "first".into(),
                    after: None,
                },
            )
            .await
            .unwrap()
        else {
            panic!("expected session view")
        };
        (control, revision)
    }

    #[tokio::test]
    async fn remote_fork_keeps_the_host_selection_and_provider_binding_private() {
        let fixture = Fixture::new();
        let engine = &fixture.engine;
        let source = fixture.start("origin").await;
        let selected = fixture.start("still selected").await;
        let (view, revision) = fork_view(engine, &source).await;
        let json = serde_json::to_value(&view.summary).unwrap();
        assert_eq!(json["remoteFork"]["available"], true);
        assert_eq!(json["remoteFork"]["bound"], true);
        assert!(view.summary.provider_conversation_reference.is_none());
        let turn_id = view.latest_turn.unwrap().id;
        let action = RemoteSessionAction::Fork {
            revision,
            turn_id: Some(turn_id.clone()),
        };
        let result = act(engine, PHONE, &source, "fork-1", action.clone()).await;
        assert!(result.accepted, "{result:?}");
        let child = result.session_id.clone().unwrap();
        assert_ne!(child, source);
        assert_eq!(act(engine, PHONE, &source, "fork-1", action).await, result);
        let (fork, _) = fork_view(engine, &child).await;
        let json = serde_json::to_value(&fork).unwrap();
        assert_eq!(json["summary"]["remoteFork"]["bound"], false);
        assert!(!json.to_string().contains("conversation-origin"));
        let lineage = fork.summary.fork.unwrap();
        assert_eq!(lineage.source_id, source);
        assert_eq!(lineage.turn_id, turn_id);
        assert_eq!(lineage.source_reference, "");
        assert!(lineage.boundary.is_none());
        let stored = stored(engine, &child);
        assert_eq!(stored.fork.unwrap().source_reference, "conversation-origin");
        assert!(fork.latest_turn.is_none());
        let (origin, _) = fork_view(engine, &source).await;
        assert_eq!(origin.summary.fork_markers.unwrap()[0].fork_id, child);
        // Nested branches read an active ancestor from the list and an
        // archived ancestor from its control. Both must retain the same link.
        let Reply::SessionRows { sessions, .. } = engine
            .remote_call(
                PHONE,
                "account",
                Call::SessionRows {
                    session_ids: vec![child.clone()],
                },
            )
            .await
            .unwrap()
        else {
            panic!("expected rows")
        };
        assert_eq!(sessions[0].fork.as_deref(), Some(lineage.as_ref()));
        let stale = RemoteSessionAction::Fork {
            revision: "expired".into(),
            turn_id: None,
        };
        let refused = act(engine, PHONE, &source, "stale", stale.clone()).await;
        assert!(!refused.accepted);
        assert_eq!(act(engine, PHONE, &source, "stale", stale).await, refused);
        let state = engine.0.lock_state().unwrap();
        assert_eq!(state.selected_session.as_deref(), Some(selected.as_str()));
        assert_eq!(state.sessions.len(), 3);
    }

    #[tokio::test]
    async fn lifecycle_intents_are_principal_scoped_bound_and_idempotent() {
        let fixture = Fixture::new();
        let first = fixture.start("first").await;
        let second = fixture.start("second").await;
        let rename = || RemoteSessionAction::Rename {
            title: "Renamed on the host".into(),
        };
        let receipt = act(&fixture.engine, PHONE, &first, "rename-1", rename()).await;
        assert!(receipt.accepted, "{receipt:?}");
        assert_eq!(receipt.command_id, "rename-1");
        assert_eq!(receipt.session_id.as_deref(), Some(first.as_str()));
        assert_eq!(stored(&fixture.engine, &first).title, "Renamed on the host");
        let repeated = act(&fixture.engine, PHONE, &first, "rename-1", rename()).await;
        assert!(repeated.accepted);
        assert_eq!(repeated.command_id, "rename-1");

        // The same intent cannot change action or Session.
        let conflict = act(
            &fixture.engine,
            PHONE,
            &first,
            "rename-1",
            RemoteSessionAction::Pin { pinned: true },
        )
        .await;
        assert!(!conflict.accepted);
        assert!(conflict.error.unwrap().contains("different action"));
        assert!(!stored(&fixture.engine, &first).pinned);
        let other = act(&fixture.engine, PHONE, &second, "rename-1", rename()).await;
        assert!(!other.accepted);
        assert_ne!(
            stored(&fixture.engine, &second).title,
            "Renamed on the host"
        );

        // Another principal owns its own intent namespace.
        let peer = act(
            &fixture.engine,
            LAPTOP,
            &first,
            "rename-1",
            RemoteSessionAction::Rename {
                title: "Renamed elsewhere".into(),
            },
        )
        .await;
        assert!(peer.accepted, "{peer:?}");
        assert_eq!(stored(&fixture.engine, &first).title, "Renamed elsewhere");

        // Pin is shared. Read progress is specific to the Remote account.
        assert!(
            act(
                &fixture.engine,
                PHONE,
                &first,
                "pin-1",
                RemoteSessionAction::Pin { pinned: true },
            )
            .await
            .accepted
        );
        assert!(stored(&fixture.engine, &first).pinned);
        let local_unread = stored(&fixture.engine, &first).unread;
        for unread in [false, true] {
            let mark = act(
                &fixture.engine,
                PHONE,
                &first,
                if unread { "mark" } else { "clear" },
                RemoteSessionAction::MarkUnread { unread },
            )
            .await;
            assert!(mark.accepted);
            let Reply::Control { session, .. } = fixture
                .engine
                .remote_call(
                    LAPTOP,
                    "account",
                    Call::Control {
                        session_id: first.clone(),
                    },
                )
                .await
                .unwrap()
            else {
                panic!("missing control")
            };
            assert_eq!(session.unread, unread);
            assert_eq!(stored(&fixture.engine, &first).unread, local_unread);
        }
        let change = |session: &str, intent: &str| Call::SessionAction {
            session_id: session.into(),
            intent_id: intent.into(),
            action: RemoteSessionAction::Pin { pinned: false },
        };
        let invalid = fixture
            .engine
            .remote_call(PHONE, "account", change(&first, "bad/intent"))
            .await;
        assert!(invalid.is_err());
        let missing = fixture
            .engine
            .remote_call(PHONE, "account", change("missing", "missing-1"))
            .await;
        assert_eq!(missing.unwrap_err(), MISSING);
        let cancelled = fixture
            .engine
            .remote_call_if(PHONE, "account", change(&first, "retry-1"), |_| false)
            .await;
        assert!(cancelled.is_err());
        assert!(
            act(
                &fixture.engine,
                PHONE,
                &first,
                "retry-1",
                RemoteSessionAction::Pin { pinned: false },
            )
            .await
            .accepted
        );
        assert!(!stored(&fixture.engine, &first).pinned);
        fixture.engine.shutdown().await;
    }

    #[tokio::test]
    async fn archive_and_restore_use_canonical_guards_and_host_selection() {
        let fixture = Fixture::new();
        let session = fixture.start("archive me").await;
        assert!(
            act(
                &fixture.engine,
                PHONE,
                &session,
                "pin",
                RemoteSessionAction::Pin { pinned: true },
            )
            .await
            .accepted
        );
        let select = Command::SelectSession {
            command_id: id(),
            session_id: Some(session.clone()),
        };
        assert!(fixture.engine.dispatch(select).accepted);
        assert_eq!(
            fixture
                .engine
                .0
                .lock_state()
                .unwrap()
                .selected_session
                .as_deref(),
            Some(session.as_str())
        );

        let archived = act(
            &fixture.engine,
            PHONE,
            &session,
            "archive",
            RemoteSessionAction::Archive,
        )
        .await;
        assert!(archived.accepted, "{archived:?}");
        let summary = stored(&fixture.engine, &session);
        assert_eq!(
            summary.archive.map(|archive| archive.reason),
            Some(ArchiveReason::Manual)
        );
        assert!(summary.pinned);
        // Archiving the selected Session keeps the host consistent.
        assert_eq!(
            fixture.engine.0.lock_state().unwrap().selected_session,
            None
        );
        assert!(
            !fixture
                .engine
                .subscribe()
                .snapshot
                .sessions
                .iter()
                .any(|row| row.id == session)
        );
        // Existing archived restrictions still refuse other edits.
        let refused = act(
            &fixture.engine,
            PHONE,
            &session,
            "rename-archived",
            RemoteSessionAction::Rename {
                title: "Hidden".into(),
            },
        )
        .await;
        assert!(!refused.accepted);
        assert_eq!(
            refused.error.as_deref(),
            Some("This session is archived. Restore it first.")
        );
        assert_ne!(stored(&fixture.engine, &session).title, "Hidden");

        let restored = act(
            &fixture.engine,
            PHONE,
            &session,
            "restore",
            RemoteSessionAction::Restore,
        )
        .await;
        assert!(restored.accepted, "{restored:?}");
        let summary = stored(&fixture.engine, &session);
        assert!(summary.archive.is_none());
        assert!(summary.restored_at_ms.is_some());
        assert!(summary.pinned);
        // Restore never takes the host's selection.
        assert_eq!(
            fixture.engine.0.lock_state().unwrap().selected_session,
            None
        );

        // Both operations are idempotent when repeated on the other state.
        assert!(
            act(
                &fixture.engine,
                PHONE,
                &session,
                "restore-again",
                RemoteSessionAction::Restore,
            )
            .await
            .accepted
        );
        assert!(
            act(
                &fixture.engine,
                PHONE,
                &session,
                "cancel-wait",
                RemoteSessionAction::CancelArchiveWait,
            )
            .await
            .accepted
        );
        assert!(
            act(
                &fixture.engine,
                PHONE,
                &session,
                "archive-wait",
                RemoteSessionAction::ArchiveWithDelegatedTasks {
                    tasks: ArchiveDelegatedTasks::AfterTheyEnd,
                },
            )
            .await
            .accepted
        );
        assert_eq!(
            stored(&fixture.engine, &session)
                .archive
                .map(|archive| archive.reason),
            Some(ArchiveReason::Manual)
        );
        fixture.engine.shutdown().await;
    }

    #[tokio::test]
    async fn archive_never_interrupts_active_work() {
        let fixture = Fixture::new();
        let session = fixture.start("hold:working").await;
        let refused = act(
            &fixture.engine,
            PHONE,
            &session,
            "archive-working",
            RemoteSessionAction::Archive,
        )
        .await;
        assert!(!refused.accepted);
        assert!(refused.error.unwrap().contains("working turn"));
        assert!(stored(&fixture.engine, &session).archive.is_none());
        let control = fixture.engine.read_session_control(&session).unwrap();
        let turn = control.latest_turn.unwrap();
        assert_eq!(turn.status, bytebite_code_contracts::TurnStatus::Working);

        // Even the explicit delegated-task archive cannot pass a working Turn.
        let explicit = act(
            &fixture.engine,
            PHONE,
            &session,
            "archive-stop",
            RemoteSessionAction::ArchiveWithDelegatedTasks {
                tasks: ArchiveDelegatedTasks::StopThem,
            },
        )
        .await;
        assert!(!explicit.accepted);
        assert!(stored(&fixture.engine, &session).archive.is_none());
        assert_eq!(
            fixture
                .engine
                .read_session_control(&session)
                .unwrap()
                .latest_turn
                .unwrap()
                .status,
            bytebite_code_contracts::TurnStatus::Working
        );
        // Local cleanup after the assertions; the remote calls sent no Stop.
        let stopped = fixture.engine.dispatch(Command::Interrupt {
            command_id: id(),
            session_id: session.clone(),
            turn_id: turn.id,
        });
        assert!(stopped.accepted);
        timeout(Duration::from_secs(5), async {
            while stored(&fixture.engine, &session)
                .latest_turn_status
                .is_active()
            {
                sleep(Duration::from_millis(5)).await;
            }
        })
        .await
        .expect("interrupted turn settles");
        fixture.engine.shutdown().await;
    }
}
