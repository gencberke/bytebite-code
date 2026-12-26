use async_trait::async_trait;
use bytebite_code_contracts::{Command, ProviderCapabilities, TurnStatus};
use bytebite_code_contracts::{
    InteractionMode, PermissionLevel, WorkModeCatalog, WorkModeInfo, WorkModes,
};
use bytebite_code_engine::Engine;
use bytebite_code_provider::{
    Provider, ProviderControl, ProviderDescriptor, ProviderRuntime, RuntimeLaunch,
    protocol::{Outcome, ProviderEvent},
};
use bytebite_code_provider_test_support::execution::{StartRequest, scripted_runtime};
use std::{sync::Arc, time::Duration};
use tokio::sync::mpsc::{self, UnboundedSender};

#[derive(Clone)]
struct Peer(UnboundedSender<StartRequest>);
#[async_trait]
impl Provider for Peer {
    fn for_turn(&self) -> Arc<dyn Provider> {
        Arc::new(self.clone())
    }
    fn work_mode_catalog(&self) -> Option<WorkModeCatalog> {
        Some(WorkModeCatalog {
            plan_runtime_label: None,
            supports_plan: true,
            default_modes: WorkModes {
                runtime_mode: "manual".into(),
                interaction_mode: InteractionMode::Default,
            },
            runtime_modes: [
                ("manual", PermissionLevel::ApprovalRequired),
                ("full-access", PermissionLevel::FullAccess),
            ]
            .into_iter()
            .map(|(mode, level)| WorkModeInfo {
                label: mode.into(),
                id: mode.into(),
                description: String::new(),
                warning: false,
                level,
            })
            .collect(),
        })
    }
    fn descriptor(&self) -> ProviderDescriptor {
        ProviderDescriptor {
            name: "OpenCode".into(),
            requires_setup: false,
            runtime_mode: "test".into(),
            capabilities: ProviderCapabilities {
                continuation: true,
                interrupt: true,
                ..Default::default()
            },
        }
    }
    async fn open_runtime(
        &self,
        launch: RuntimeLaunch,
        _: &UnboundedSender<ProviderEvent>,
    ) -> Result<Box<dyn ProviderRuntime + '_>, String> {
        assert!(launch.fork.is_none());
        Ok(scripted_runtime(
            launch,
            move |request, mut controls, events| async move {
                let main = request.text == "main question";
                let held = main || request.text.ends_with("side question");
                let unconfirmed = request.text.ends_with("before confirmation");
                let account = request.text.ends_with("retry side question.");
                self.0.send(request).unwrap();
                if unconfirmed {
                    if let Some(ProviderControl::Interrupt) = controls.recv().await {
                        events
                            .send(ProviderEvent::Terminal {
                                outcome: Outcome::Interrupted,
                            })
                            .unwrap();
                    }
                    return Ok(());
                }
                if account {
                    use bytebite_code_contracts::{
                        TokenCounts, TurnUsage, TurnUsageCoverage, TurnUsageScope, TurnUsageSource,
                    };
                    events
                        .send(ProviderEvent::UsageFinalized {
                            usage: TurnUsage {
                                counts: TokenCounts {
                                    input_tokens: Some(40),
                                    output_tokens: Some(2),
                                    ..Default::default()
                                },
                                source: TurnUsageSource::OpenCodePromptResult,
                                coverage: TurnUsageCoverage::Complete,
                                scope: TurnUsageScope::MainAgent,
                            },
                        })
                        .unwrap();
                }
                events
                    .send(ProviderEvent::ConversationConfirmed {
                        reference: if main { "main" } else { "side" }.into(),
                    })
                    .unwrap();
                events
                    .send(ProviderEvent::Text {
                        text: if main {
                            "partial answer"
                        } else {
                            "side answer"
                        }
                        .into(),
                    })
                    .unwrap();
                let outcome = if held {
                    match controls.recv().await {
                        Some(ProviderControl::Interrupt) => Outcome::Interrupted,
                        _ => return Ok(()),
                    }
                } else {
                    Outcome::Completed
                };
                events.send(ProviderEvent::Terminal { outcome }).unwrap();
                Ok(())
            },
        ))
    }
}
async fn wait_for(mut ready: impl FnMut() -> bool) {
    tokio::time::timeout(Duration::from_secs(6), async {
        while !ready() {
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .unwrap()
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn side_work_is_independent_and_disposable() {
    let dir = tempfile::tempdir().unwrap();
    let (tx, mut rx) = mpsc::unbounded_channel();
    let engine = Engine::new(dir.path().into(), Arc::new(Peer(tx)));
    let start = engine.dispatch(Command::StartSession {
        command_id: "main".into(),
        text: "main question".into(),
        expected_draft_revision: None,
    });
    let parent = start.session_id.unwrap();
    let main = rx.recv().await.unwrap();
    wait_for(|| {
        engine
            .read_session_control(&parent)
            .unwrap()
            .summary
            .provider_conversation_reference
            .is_some()
    })
    .await;
    assert!(
        engine
            .dispatch(Command::QueueMessage {
                command_id: "q".into(),
                session_id: parent.clone(),
                text: "private queued text".into(),
                model_selection: main.model_selection.clone(),
                stopping_turn_id: None
            })
            .accepted
    );
    let change = engine.dispatch(Command::ConfigureWorkModes {
        command_id: "future".into(),
        session_id: Some(parent.clone()),
        expected_draft_revision: None,
        expected_provider_instance: engine
            .read_session_control(&parent)
            .unwrap()
            .summary
            .provider_instance,
        modes: WorkModes {
            runtime_mode: "full-access".into(),
            interaction_mode: InteractionMode::Default,
        },
    });
    assert!(change.accepted, "{change:?}");
    assert_eq!(main.work_modes.as_ref().unwrap().runtime_mode, "manual");
    let open = Command::StartSideChat {
        command_id: "open".into(),
        session_id: parent.clone(),
        text: "side question".into(),
    };
    let sent = engine.dispatch(open.clone());
    assert!(sent.accepted, "{sent:?}");
    assert_eq!(engine.dispatch(open.clone()).turn_id, sent.turn_id);
    let side = sent.session_id.unwrap();
    let request = rx.recv().await.unwrap();
    assert_only_parent_is_remote(&engine, &parent, &side).await;
    assert_eq!(main.model_selection, request.model_selection);
    assert_eq!(main.work_modes, request.work_modes);
    assert_eq!(main.workspace, request.workspace);
    assert!(request.conversation_reference.is_none());
    assert!(request.text.contains("temporary side chat"));
    assert!(request.text.contains("main question"), "{}", request.text);
    assert!(
        request.text.contains("Assistant (partial): partial answer"),
        "{}",
        request.text
    );
    assert!(!request.text.contains("private queued text"));
    let close = |id: &str, closed| {
        engine.dispatch(Command::SetSideChatClosed {
            command_id: id.into(),
            session_id: side.clone(),
            closed,
        })
    };
    assert!(!close("busy", true).accepted);
    wait_for(|| {
        engine
            .read_session_control(&side)
            .unwrap()
            .summary
            .provider_conversation_reference
            .is_some()
    })
    .await;
    assert!(
        engine
            .dispatch(Command::Interrupt {
                command_id: "stop".into(),
                session_id: side.clone(),
                turn_id: sent.turn_id.unwrap()
            })
            .accepted
    );
    wait_for(|| {
        engine
            .read_session_control(&side)
            .unwrap()
            .summary
            .latest_turn_status
            == TurnStatus::Interrupted
    })
    .await;
    let send = engine.dispatch(Command::SendMessage {
        command_id: "next".into(),
        session_id: side.clone(),
        text: "next question".into(),
    });
    assert!(send.accepted, "{send:?}");
    let next = rx.recv().await.unwrap();
    assert_eq!(next.conversation_reference.as_deref(), Some("side"));
    assert_eq!(next.text, "next question");
    wait_for(|| {
        engine
            .read_session_control(&side)
            .unwrap()
            .summary
            .latest_turn_status
            == TurnStatus::Completed
    })
    .await;
    assert!(close("discard", true).accepted);
    assert!(close("undo", false).accepted);
    assert!(close("discard2", true).accepted);
    wait_for_expiry(&engine, &side).await;
    assert_eq!(
        engine.dispatch(open).session_id.as_deref(),
        Some(side.as_str())
    );
    assert!(engine.read_session_control(&side).is_err());
    assert!(rx.try_recv().is_err());
    let control = engine.read_session_control(&parent).unwrap();
    assert_eq!(control.summary.latest_turn_status, TurnStatus::Working);
    assert_eq!(control.summary.queue.entries.len(), 1);
    assert_eq!(
        control.summary.provider_conversation_reference.as_deref(),
        Some("main")
    );
    engine.shutdown().await;
}
async fn wait_for_expiry(engine: &Engine, side: &str) {
    tokio::time::sleep(Duration::from_secs(10)).await;
    wait_for(|| engine.read_session_control(side).is_err()).await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn restart_keeps_unconfirmed_context_and_expires_without_losing_usage() {
    use bytebite_code_contracts::{UsageHistoryQuery, UsagePeriod};
    let dir = tempfile::tempdir().unwrap();
    let (tx, mut rx) = mpsc::unbounded_channel();
    let peer = Arc::new(Peer(tx));
    let reopen = || Engine::open(dir.path().into(), peer.clone(), dir.path().join("store"));
    let engine = reopen();
    let parent = engine
        .dispatch(Command::StartSession {
            command_id: "main".into(),
            text: "initial context".into(),
            expected_draft_revision: None,
        })
        .session_id
        .unwrap();
    rx.recv().await.unwrap();
    let status = |engine: &Engine, id: &str| {
        engine
            .read_session_control(id)
            .unwrap()
            .summary
            .latest_turn_status
    };
    wait_for(|| status(&engine, &parent) == TurnStatus::Completed).await;
    let first = engine.dispatch(Command::StartSideChat {
        command_id: "first".into(),
        session_id: parent.clone(),
        text: "before confirmation".into(),
    });
    assert!(first.accepted, "{first:?}");
    let side = first.session_id.unwrap();
    let opening = rx.recv().await.unwrap().text;
    assert!(opening.contains("initial context"));
    assert!(
        engine
            .dispatch(Command::Interrupt {
                command_id: "stop".into(),
                session_id: side.clone(),
                turn_id: first.turn_id.unwrap()
            })
            .accepted
    );
    wait_for(|| status(&engine, &side) == TurnStatus::Interrupted).await;
    engine.shutdown().await;
    drop(engine);
    let engine = reopen();
    assert!(rx.try_recv().is_err());
    let retry = engine.dispatch(Command::SendMessage {
        command_id: "retry".into(),
        session_id: side.clone(),
        text: "retry side question.".into(),
    });
    assert!(retry.accepted, "{retry:?}");
    assert_eq!(
        rx.recv().await.unwrap().text,
        opening.replace("before confirmation", "retry side question.")
    );
    wait_for(|| status(&engine, &side) == TurnStatus::Completed).await;
    let tokens = |engine: &Engine| {
        engine
            .read_usage_history(UsageHistoryQuery {
                period: UsagePeriod::Past7Days,
            })
            .unwrap()
            .totals
            .tokens
            .total_tokens
    };
    assert_eq!(tokens(&engine), 42.);
    assert!(
        engine
            .dispatch(Command::SetSideChatClosed {
                command_id: "close".into(),
                session_id: side.clone(),
                closed: true
            })
            .accepted
    );
    engine.shutdown().await;
    drop(engine);
    let engine = reopen();
    engine.start_provider_checks();
    wait_for_expiry(&engine, &side).await;
    assert_eq!(tokens(&engine), 42.);
    assert!(rx.try_recv().is_err());
    assert!(engine.read_session_control(&parent).is_ok());
    engine.shutdown().await;
}

async fn assert_only_parent_is_remote(engine: &Engine, parent: &str, side: &str) {
    use bytebite_code_contracts::{RemoteAgentCall as Call, RemoteAgentReply as Reply};
    let remote = |call| engine.remote_call("account/host/phone", "account", call);
    let Reply::Overview { sessions, .. } = remote(Call::Overview {
        archived: false,
        offset: 0,
    })
    .await
    .unwrap() else {
        panic!()
    };
    assert_eq!(sessions.len(), 1);
    assert_eq!(sessions[0].id, parent);
    let Reply::SessionRows { sessions, .. } = remote(Call::SessionRows {
        session_ids: vec![side.into(), parent.into()],
    })
    .await
    .unwrap() else {
        panic!()
    };
    assert_eq!(sessions.len(), 1);
    assert_eq!(sessions[0].id, parent);
    let Reply::Browse { sessions, .. } = remote(Call::Browse {
        query: String::new(),
        archived: false,
        project_id: None,
        offset: 0,
    })
    .await
    .unwrap() else {
        panic!()
    };
    assert_eq!(sessions.len(), 1);
    assert_eq!(sessions[0].id, parent);
    assert!(
        remote(Call::SessionView {
            session_id: side.into()
        })
        .await
        .is_err()
    );
    assert!(engine.remote_workspace(side).is_err());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn side_snapshot_serialized_block_stays_within_limit() {
    let dir = tempfile::tempdir().unwrap();
    let (tx, mut rx) = mpsc::unbounded_channel();
    let engine = Engine::new(dir.path().into(), Arc::new(Peer(tx)));
    let escaped = format!("{} ending", "\"\\\n".repeat(2000));
    let parent = engine
        .dispatch(Command::StartSession {
            command_id: "main".into(),
            text: escaped,
            expected_draft_revision: None,
        })
        .session_id
        .unwrap();
    rx.recv().await.unwrap();
    wait_for(|| {
        engine
            .read_session_control(&parent)
            .unwrap()
            .summary
            .latest_turn_status
            == TurnStatus::Completed
    })
    .await;
    let sent = engine.dispatch(Command::StartSideChat {
        command_id: "side".into(),
        session_id: parent,
        text: "side question".into(),
    });
    assert!(sent.accepted, "{sent:?}");
    let request = rx.recv().await.unwrap();
    let marker = "Recent main messages (quoted JSON):\n";
    let start = request.text.find(marker).expect("snapshot marker") + marker.len();
    let end = request.text[start..]
        .find("\n\nSide request:\n")
        .map(|offset| start + offset)
        .expect("side request marker");
    let block = &request.text[start..end];
    assert!(
        block.chars().count() <= 8000,
        "serialized snapshot is {} characters",
        block.chars().count()
    );
    let snapshot: String = serde_json::from_str(block).expect("quoted JSON snapshot");
    assert!(
        snapshot.contains("[Earlier text omitted]"),
        "the oversized older prompt must be marked omitted"
    );
    assert!(
        snapshot.ends_with(": side answer\n") && snapshot.contains(" ending\nAssistant"),
        "newest text stays in chronological order"
    );
    let side = sent.session_id.unwrap();
    assert!(
        engine
            .dispatch(Command::Interrupt {
                command_id: "stop".into(),
                session_id: side.clone(),
                turn_id: sent.turn_id.unwrap(),
            })
            .accepted
    );
    wait_for(|| {
        engine
            .read_session_control(&side)
            .unwrap()
            .summary
            .latest_turn_status
            == TurnStatus::Interrupted
    })
    .await;
    engine.shutdown().await;
}
