use async_trait::async_trait;
use bytebite_code_contracts::{
    Command, CommandReceipt, HistoryWindow, ProviderCapabilities, TurnStatus,
};
use bytebite_code_engine::{Engine, LocalForkProgress, ProviderRegistry};
use bytebite_code_provider::{
    Provider, ProviderDescriptor, ProviderRuntime, RuntimeLaunch,
    protocol::{Outcome, ProviderEvent},
};
use bytebite_code_provider_test_support::execution::scripted_runtime;
use std::sync::{Arc, Mutex};
use tempfile::TempDir;
use tokio::sync::mpsc::UnboundedSender;

#[derive(Clone, Default)]
struct Peer {
    prompts: Arc<Mutex<Vec<(String, String)>>>,
    finish: Arc<tokio::sync::Notify>,
    hold_open: bool,
    reject_fork: bool,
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
                attachments: true,
                fork: true,
                ..Default::default()
            },
        }
    }
    async fn open_runtime(
        &self,
        mut launch: RuntimeLaunch,
        _: &UnboundedSender<ProviderEvent>,
    ) -> Result<Box<dyn ProviderRuntime + '_>, String> {
        if let Some(fork) = launch.fork.take() {
            assert_eq!(fork.source, "original");
            assert_eq!(fork.boundary.as_deref(), Some("point-A"));
            if self.reject_fork {
                return Err(format!(
                    "Fork refused:\nprovider\tbusy\r{}",
                    "界".repeat(300)
                ));
            }
            if self.hold_open {
                std::future::pending::<()>().await;
            }
            (fork.bind)("independent")?;
            launch.conversation_reference = Some("independent".into());
        }
        Ok(scripted_runtime(
            launch,
            move |request, _, events| async move {
                let reference = request
                    .conversation_reference
                    .unwrap_or_else(|| "original".into());
                self.prompts
                    .lock()
                    .unwrap()
                    .push((reference.clone(), request.text.clone()));
                events
                    .send(ProviderEvent::ConversationConfirmed { reference })
                    .unwrap();
                if request.text == "held" {
                    self.finish.notified().await;
                }
                if request.text != "legacy" {
                    events
                        .send(ProviderEvent::NativeBoundary {
                            reference: format!("point-{}", request.text),
                        })
                        .unwrap();
                }
                events
                    .send(ProviderEvent::Text {
                        text: "answer".into(),
                    })
                    .unwrap();
                events
                    .send(ProviderEvent::Terminal {
                        outcome: Outcome::Completed,
                    })
                    .unwrap();
                Ok(())
            },
        ))
    }
}
fn open(dir: &TempDir, peer: &Peer) -> Engine {
    Engine::open_with_registry(
        dir.path().into(),
        ProviderRegistry::new("instance", Arc::new(peer.clone())).unwrap(),
        dir.path().join("store"),
    )
}
fn send(engine: &Engine, source: &str, text: &str) -> CommandReceipt {
    engine.dispatch(Command::SendMessage {
        command_id: text.into(),
        session_id: source.into(),
        text: text.into(),
    })
}
async fn settle(engine: &Engine, receipt: CommandReceipt) -> String {
    assert!(receipt.accepted, "{receipt:?}");
    let id = receipt.session_id.unwrap();
    wait_completed(engine, &id).await;
    id
}
async fn wait_completed(engine: &Engine, id: &str) {
    let turn = settled_turn(engine, id).await;
    assert_eq!(turn.status, TurnStatus::Completed, "{turn:?}");
}
async fn settled_turn(engine: &Engine, id: &str) -> bytebite_code_contracts::TurnOverview {
    tokio::time::timeout(std::time::Duration::from_secs(5), async {
        loop {
            let view = engine.read_session_control(id).unwrap();
            if !view.summary.latest_turn_status.is_active() && !view.runtime_present {
                break view.latest_turn.unwrap();
            }
            tokio::task::yield_now().await;
        }
    })
    .await
    .unwrap()
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn fork_is_lazy_idempotent_and_independent_across_restarts() {
    let dir = tempfile::tempdir().unwrap();
    let peer = Peer::default();
    let engine = open(&dir, &peer);
    let first = engine.dispatch(Command::StartSession {
        command_id: "first".into(),
        text: "A".into(),
        expected_draft_revision: None,
    });
    let point = first.turn_id.clone();
    let source = settle(&engine, first).await;
    settle(&engine, send(&engine, &source, "B")).await;
    let create = Command::CreateFork {
        command_id: "fork".into(),
        session_id: source.clone(),
        turn_id: point,
    };
    let receipt = engine.dispatch(create.clone());
    assert!(receipt.accepted, "{receipt:?}");
    assert_eq!(
        engine.dispatch(create.clone()).session_id,
        receipt.session_id
    );
    let fork = receipt.session_id.unwrap();
    assert!(
        engine
            .read_session_control(&fork)
            .unwrap()
            .latest_turn
            .is_none()
    );
    engine.shutdown().await;
    drop(engine);
    let engine = open(&dir, &peer);
    assert!(
        engine
            .read_session_history(&fork, HistoryWindow::Latest)
            .unwrap()
            .entries
            .is_empty()
    );
    assert_eq!(peer.prompts.lock().unwrap().len(), 2);
    let bound = send(&engine, &fork, "C");
    settle(&engine, bound.clone()).await;
    assert!(engine.pending_local_fork(&bound).unwrap().is_none());
    engine.shutdown().await;
    drop(engine);
    // Older stores retain the reference but have no binding Turn. The latest
    // send is still safe to settle. A later send must not fabricate provenance.
    rusqlite::Connection::open(dir.path().join("store/history.sqlite3"))
        .unwrap()
        .execute_batch("DROP TABLE fork_bindings")
        .unwrap();
    let engine = open(&dir, &peer);
    assert!(engine.pending_local_fork(&bound).unwrap().is_none());
    settle(&engine, send(&engine, &fork, "D")).await;
    assert!(engine.pending_local_fork(&bound).is_err());
    assert_eq!(
        engine
            .read_session_history(&source, HistoryWindow::Latest)
            .unwrap()
            .entries
            .len(),
        2
    );
    assert_eq!(
        peer.prompts.lock().unwrap().as_slice(),
        [
            ("original".into(), "A".into()),
            ("original".into(), "B".into()),
            ("independent".into(), "C".into()),
            ("independent".into(), "D".into())
        ]
    );
    settle(&engine, send(&engine, &source, "legacy")).await;
    let latest = engine
        .dispatch(Command::CreateFork {
            command_id: "head".into(),
            session_id: source.clone(),
            turn_id: None,
        })
        .session_id
        .unwrap();
    settle(&engine, send(&engine, &source, "E")).await;
    let moved = send(&engine, &latest, "must not run");
    assert!(!moved.accepted && moved.error.unwrap().contains("moved on"));
    assert_eq!(peer.prompts.lock().unwrap().len(), 6);
    let deleted = engine.dispatch(Command::DeleteSession {
        command_id: "delete-fork".into(),
        session_id: fork.clone(),
        remove_worktree: false,
    });
    assert!(deleted.accepted, "{deleted:?}");
    assert_eq!(engine.dispatch(create).session_id, Some(fork.clone()));
    assert!(engine.read_session_control(&fork).is_err());
    engine.shutdown().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn busy_deleted_and_cancelled_forks_never_submit_a_prompt() {
    let dir = tempfile::tempdir().unwrap();
    let peer = Peer {
        hold_open: true,
        ..Peer::default()
    };
    let engine = open(&dir, &peer);
    let start = engine.dispatch(Command::StartSession {
        command_id: "start".into(),
        text: "A".into(),
        expected_draft_revision: None,
    });
    let point = start.turn_id.clone();
    let source = settle(&engine, start).await;
    let working = send(&engine, &source, "held");
    let fork = engine
        .dispatch(Command::CreateFork {
            command_id: "earlier".into(),
            session_id: source.clone(),
            turn_id: point,
        })
        .session_id
        .unwrap();
    let blocked = send(&engine, &fork, "busy");
    assert!(!blocked.accepted && blocked.error.unwrap().contains("finish"));
    peer.finish.notify_one();
    settle(&engine, working).await;
    let opening = send(&engine, &fork, "cancel");
    assert!(opening.accepted, "{opening:?}");
    let queued = engine.dispatch(Command::QueueMessage {
        stopping_turn_id: None,
        command_id: "queue".into(),
        session_id: fork.clone(),
        text: "queued".into(),
        model_selection: engine
            .read_session_control(&fork)
            .unwrap()
            .summary
            .latest_model_selection,
    });
    assert!(!queued.accepted && queued.error.unwrap().contains("fork"));
    let stop = engine.dispatch(Command::Interrupt {
        command_id: "stop".into(),
        session_id: fork.clone(),
        turn_id: opening.turn_id.unwrap(),
    });
    assert!(stop.accepted, "{stop:?}");
    tokio::time::timeout(std::time::Duration::from_secs(5), async {
        loop {
            let view = engine.read_session_control(&fork).unwrap();
            if !view.runtime_present && !view.summary.latest_turn_status.is_active() {
                assert!(view.summary.provider_conversation_reference.is_none());
                assert_eq!(view.summary.latest_turn_status, TurnStatus::Interrupted);
                break;
            }
            tokio::task::yield_now().await;
        }
    })
    .await
    .unwrap();
    let deleted = engine.dispatch(Command::DeleteSession {
        command_id: "delete".into(),
        session_id: source,
        remove_worktree: false,
    });
    assert!(deleted.accepted, "{deleted:?}");
    let blocked = send(&engine, &fork, "missing");
    assert!(!blocked.accepted && blocked.error.unwrap().contains("deleted"));
    assert_eq!(peer.prompts.lock().unwrap().len(), 2);
    engine.shutdown().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn multiline_fork_refusal_leaves_history_readable_and_writable() {
    let dir = tempfile::tempdir().unwrap();
    let peer = Peer {
        reject_fork: true,
        ..Peer::default()
    };
    let engine = open(&dir, &peer);
    let first = engine.dispatch(Command::StartSession {
        command_id: "first".into(),
        text: "A".into(),
        expected_draft_revision: None,
    });
    let source = settle(&engine, first).await;
    let fork = engine
        .dispatch(Command::CreateFork {
            command_id: "fork".into(),
            session_id: source.clone(),
            turn_id: None,
        })
        .session_id
        .unwrap();
    assert!(send(&engine, &fork, "branch").accepted);
    let turn = settled_turn(&engine, &fork).await;
    assert_eq!(turn.status, TurnStatus::Failed);
    let detail = turn.failure_detail.unwrap();
    assert!(detail.contains("Fork refused: provider busy"), "{detail}");
    assert!(detail.len() <= 512 && !detail.chars().any(char::is_control));
    settle(&engine, send(&engine, &source, "still writable")).await;
    engine.shutdown().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn remote_fork_and_first_send_recover_across_host_restarts() {
    use bytebite_code_contracts::{
        RemoteAgentCall as Call, RemoteAgentReply as Reply, RemoteSendStatus, RemoteSessionAction,
        SessionControl,
    };
    use bytebite_code_engine::RemoteOwner;

    async fn call(engine: &Engine, request: Call) -> Reply {
        let link = RemoteOwner::new("owner/host/phone".into());
        engine
            .remote_owner_call_if(&link, request, |_| true)
            .await
            .unwrap()
    }
    async fn view(engine: &Engine, session: &str) -> (Box<SessionControl>, String) {
        let Reply::SessionView {
            control, revision, ..
        } = call(
            engine,
            Call::SessionChanges {
                session_id: session.into(),
                epoch: "reconnect".into(),
                after: None,
            },
        )
        .await
        else {
            panic!("missing session view")
        };
        (control, revision)
    }
    async fn fork(engine: &Engine, request: Call) -> String {
        let Reply::SessionAction { receipt } = call(engine, request).await else {
            panic!("missing fork receipt")
        };
        assert!(receipt.accepted, "{receipt:?}");
        receipt.session_id.unwrap()
    }

    let dir = tempfile::tempdir().unwrap();
    let peer = Peer::default();
    let engine = open(&dir, &peer);
    let root = settle(
        &engine,
        engine.dispatch(Command::StartSession {
            command_id: "first".into(),
            text: "A".into(),
            expected_draft_revision: None,
        }),
    )
    .await;
    let (parent, revision) = view(&engine, &root).await;
    let create = Call::SessionAction {
        session_id: root.clone(),
        intent_id: "create".into(),
        action: RemoteSessionAction::Fork {
            revision,
            turn_id: Some(parent.latest_turn.unwrap().id),
        },
    };
    let branch = fork(&engine, create.clone()).await;
    engine.shutdown().await;
    drop(engine);

    // The phone has only the request from the previous host epoch.
    let engine = open(
        &dir,
        &Peer {
            reject_fork: true,
            ..peer.clone()
        },
    );
    assert_eq!(fork(&engine, create).await, branch);
    let (draft, _) = view(&engine, &branch).await;
    assert!(!draft.summary.remote_fork.unwrap().bound);
    assert!(draft.latest_turn.is_none());

    // The host loses the receipt for a local opening that failed before
    // binding. The phone can still send independently after reconnecting.
    let file = engine
        .prepare_message_attachment(Some(&branch), "note.txt", b"unsent".to_vec())
        .unwrap();
    let missed = engine.dispatch(Command::SubmitAttachedMessage {
        command_id: "local opening".into(),
        target: bytebite_code_contracts::AttachedMessageTarget::Session {
            session_id: branch.clone(),
        },
        text: "local opening".into(),
        attachment_ids: vec![file.id.clone()],
        skills: None,
    });
    assert!(missed.accepted);
    let failed = settled_turn(&engine, &branch).await;
    assert_eq!(failed.status, TurnStatus::Failed);
    let original = failed.user_message.unwrap().id;
    engine.shutdown().await;
    drop(engine);

    let engine = open(&dir, &peer);
    let held = engine.pending_local_fork(&missed).unwrap().unwrap();
    let (_, revision) = view(&engine, &branch).await;
    let first = Call::Send {
        session_id: branch.clone(),
        intent_id: "first-message".into(),
        revision,
        queue: false,
        text: "B".into(),
        files: None,
    };
    let Reply::Receipt {
        status: RemoteSendStatus::Admitted,
        turn_id: Some(turn),
        ..
    } = call(&engine, first.clone()).await
    else {
        panic!("first message refused")
    };
    wait_completed(&engine, &branch).await;
    let still_failed = |progress| {
        assert!(
            matches!(
                progress, LocalForkProgress::Failed { item } if item == original
            ),
            "the phone's binding consumed the failed local opening"
        )
    };
    still_failed(engine.local_fork_progress(&held).unwrap());
    engine.shutdown().await;
    drop(engine);

    let engine = open(&dir, &peer);
    let checked = engine.pending_local_fork(&missed).unwrap().unwrap();
    still_failed(engine.local_fork_progress(&checked).unwrap());
    let copy = engine
        .prepare_saved_attachment(&branch, &original, &file.id)
        .unwrap();
    assert_ne!(file.id, copy.id);
    assert_eq!((file.name, file.size_bytes), (copy.name, copy.size_bytes));
    for request in [
        Call::Receipt {
            intent_id: "first-message".into(),
        },
        first,
    ] {
        let Reply::Receipt {
            status: RemoteSendStatus::Admitted,
            turn_id,
            session_id,
            ..
        } = call(&engine, request).await
        else {
            panic!("lost first message receipt")
        };
        assert_eq!(turn_id.as_ref(), Some(&turn));
        assert_eq!(session_id.as_ref(), Some(&branch));
    }
    let (bound, revision) = view(&engine, &branch).await;
    assert!(bound.summary.remote_fork.unwrap().bound);
    let nested = fork(
        &engine,
        Call::SessionAction {
            session_id: branch.clone(),
            intent_id: "nested".into(),
            action: RemoteSessionAction::Fork {
                revision,
                turn_id: Some(turn),
            },
        },
    )
    .await;
    assert_eq!(
        view(&engine, &nested)
            .await
            .0
            .summary
            .fork
            .unwrap()
            .source_id,
        branch
    );
    assert_eq!(bound.summary.fork.unwrap().source_id, root);
    assert_eq!(
        peer.prompts.lock().unwrap().as_slice(),
        [
            ("original".into(), "A".into()),
            ("independent".into(), "B".into())
        ]
    );
    engine.shutdown().await;
}
