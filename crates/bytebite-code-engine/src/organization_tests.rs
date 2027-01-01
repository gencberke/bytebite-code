use super::*;
use async_trait::async_trait;
use std::sync::Barrier;
use tokio::time::{Duration, sleep, timeout};

#[derive(Clone)]
struct Peer {
    finish: bool,
}
#[async_trait]
impl Provider for Peer {
    fn for_turn(&self) -> Arc<dyn Provider> {
        Arc::new(self.clone())
    }
    async fn open_runtime(
        &self,
        launch: bytebite_code_provider::RuntimeLaunch,
        _: &tokio::sync::mpsc::UnboundedSender<bytebite_code_provider::protocol::ProviderEvent>,
    ) -> Result<Box<dyn bytebite_code_provider::ProviderRuntime + '_>, String> {
        Ok(
            bytebite_code_provider_test_support::execution::scripted_runtime(
                launch,
                move |_request, mut controls, events| async move {
                    if self.finish {
                        let _ = events.send(ProviderEvent::ConversationConfirmed {
                            reference: "native-ref".into(),
                        });
                        let _ = events.send(ProviderEvent::Terminal {
                            outcome: Outcome::Completed,
                        });
                    } else {
                        let _ = controls.recv().await;
                    }
                    Ok(())
                },
            ),
        )
    }
}
fn repeated(engine: &Engine, command: Command) -> CommandReceipt {
    let first = engine.dispatch(command.clone());
    assert!(first.accepted, "{first:?}");
    assert_eq!(engine.dispatch(command), first);
    first
}
async fn wait_settled(engine: &Engine, id: &str) {
    timeout(Duration::from_secs(5), async {
        loop {
            let settled = {
                let state = engine.0.state.lock().unwrap();
                !state.has_runtime(id)
            };
            if settled {
                break;
            }
            sleep(Duration::from_millis(5)).await;
        }
    })
    .await
    .unwrap();
}
fn add(engine: &Engine, command_id: &str, folder: &std::path::Path) -> String {
    repeated(
        engine,
        Command::AddProject {
            command_id: command_id.into(),
            folder: folder.to_string_lossy().into(),
        },
    )
    .project_id
    .unwrap()
}

#[tokio::test]
async fn all_organization_commands_are_idempotent_and_delete_receipt_survives_restart() {
    let dir = tempfile::tempdir().unwrap();
    let workspace = dir.path().join("workspace");
    let other = dir.path().join("other");
    std::fs::create_dir(&workspace).unwrap();
    std::fs::create_dir(&other).unwrap();
    let store = dir.path().join("store");
    let provider = Arc::new(Peer { finish: true });
    let engine = Engine::open(workspace.clone(), provider.clone(), store.clone());
    let project = add(&engine, "add", &workspace);
    let other_id = add(&engine, "add-other", &other);
    assert_eq!(add(&engine, "add-duplicate-root", &workspace), project);
    repeated(
        &engine,
        Command::RenameProject {
            command_id: "rename-project".into(),
            project_id: project.clone(),
            name: "Renamed".into(),
        },
    );
    repeated(
        &engine,
        Command::PinProject {
            command_id: "pin-project".into(),
            project_id: project.clone(),
            pinned: true,
        },
    );
    repeated(
        &engine,
        Command::MoveProject {
            command_id: "move-project".into(),
            project_id: project.clone(),
            position: 1,
        },
    );
    let started = engine.dispatch(Command::StartSession {
        command_id: "start".into(),
        text: "hello".into(),
        expected_draft_revision: None,
    });
    let session = started.session_id.unwrap();
    wait_settled(&engine, &session).await;
    repeated(
        &engine,
        Command::PromoteFolder {
            command_id: "promote".into(),
            folder: workspace.to_string_lossy().into(),
        },
    );
    assert_eq!(
        engine
            .detail(&session)
            .unwrap()
            .session
            .project_id
            .as_deref(),
        Some(project.as_str())
    );
    repeated(
        &engine,
        Command::RenameSession {
            command_id: "rename-session".into(),
            session_id: session.clone(),
            title: "Named".into(),
        },
    );
    repeated(
        &engine,
        Command::PinSession {
            command_id: "pin-session".into(),
            session_id: session.clone(),
            pinned: true,
        },
    );
    repeated(
        &engine,
        Command::MarkSession {
            command_id: "mark-session".into(),
            session_id: session.clone(),
            unread: true,
        },
    );
    let select = Command::SelectSession {
        command_id: "select".into(),
        session_id: Some(session.clone()),
    };
    repeated(&engine, select.clone());
    repeated(
        &engine,
        Command::SelectSession {
            command_id: "select-none".into(),
            session_id: None,
        },
    );
    engine.dispatch(select);
    {
        // Clearing the unread mark is saved. A selection that changes nothing
        // saved writes nothing, not even a receipt no Session removes.
        let state = engine.0.state.lock().unwrap();
        assert_eq!(state.selected_session, None);
        let receipt = |id| state.store.as_ref().unwrap().receipt(id).unwrap();
        assert!(receipt("select").is_some());
        assert!(receipt("select-none").is_none());
    }
    // A repeat of a selection that saved nothing cannot clear a newer mark.
    let again = Command::SelectSession {
        command_id: "select-read".into(),
        session_id: Some(session.clone()),
    };
    assert!(engine.dispatch(again.clone()).accepted);
    repeated(
        &engine,
        Command::MarkSession {
            command_id: "mark-again".into(),
            session_id: session.clone(),
            unread: true,
        },
    );
    assert!(engine.dispatch(again).accepted);
    assert!(
        engine.0.state.lock().unwrap().sessions[&session]
            .summary
            .unread
    );
    repeated(
        &engine,
        Command::RemoveProject {
            command_id: "remove-project".into(),
            project_id: project,
        },
    );
    assert!(
        engine
            .detail(&session)
            .unwrap()
            .session
            .project_id
            .is_none()
    );
    assert_eq!(engine.subscribe().snapshot.projects[0].id, other_id);
    let delete = Command::DeleteSession {
        command_id: "delete".into(),
        session_id: session.clone(),
        remove_worktree: false,
    };
    {
        let mut state = engine.0.state.lock().unwrap();
        state.runtime_recovery_error = Some("Cleanup failed".into());
    }
    assert!(
        !engine
            .dispatch(Command::DeleteSession {
                command_id: "delete-during-recovery".into(),
                session_id: session.clone(),
                remove_worktree: false,
            })
            .accepted
    );
    assert!(engine.detail(&session).is_ok());
    engine.0.state.lock().unwrap().runtime_recovery_error = None;
    let deleted = repeated(&engine, delete.clone());
    assert!(engine.detail(&session).is_err());
    let db = rusqlite::Connection::open(store.join("history.sqlite3")).unwrap();
    let remaining: Vec<String> = db.prepare("SELECT command_id FROM receipts WHERE json_extract(payload,'$.sessionId')=?1 ORDER BY command_id").unwrap()
        .query_map([&session], |row| row.get(0)).unwrap().map(Result::unwrap).collect();
    assert_eq!(remaining, vec!["delete"]);
    drop(db);
    engine.shutdown().await;
    drop(engine);
    let restored = Engine::open(workspace, provider, store);
    assert_eq!(restored.dispatch(delete), deleted);
    assert!(restored.detail(&session).is_err());
    restored.shutdown().await;
}

#[tokio::test]
async fn failed_promotion_rolls_back_project_all_sessions_and_receipt() {
    let root = tempfile::tempdir().unwrap();
    let workspace = root.path().join("workspace");
    std::fs::create_dir(&workspace).unwrap();
    let store = root.path().join("store");
    let provider = Arc::new(Peer { finish: true });
    let engine = Engine::open(workspace.clone(), provider.clone(), store.clone());
    let mut sessions = vec![];
    for n in 0..2 {
        let receipt = engine.dispatch(Command::StartSession {
            command_id: format!("start-{n}"),
            text: "work".into(),
            expected_draft_revision: None,
        });
        let id = receipt.session_id.unwrap();
        wait_settled(&engine, &id).await;
        sessions.push(id);
    }
    let db = rusqlite::Connection::open(store.join("history.sqlite3")).unwrap();
    db.execute_batch(&format!("CREATE TRIGGER reject_promotion BEFORE UPDATE ON sessions WHEN NEW.id='{}' BEGIN SELECT RAISE(ABORT,'injected failure'); END;", sessions[0])).unwrap();
    let promote = Command::PromoteFolder {
        command_id: "promote-retry".into(),
        folder: workspace.to_string_lossy().into(),
    };
    assert!(!engine.dispatch(promote.clone()).accepted);
    assert!(engine.subscribe().snapshot.projects.is_empty());
    assert!(
        sessions
            .iter()
            .all(|id| engine.detail(id).unwrap().session.project_id.is_none())
    );
    engine.shutdown().await;
    drop(engine);
    db.execute_batch("DROP TRIGGER reject_promotion").unwrap();
    drop(db);
    let restored = Engine::open(workspace, provider, store);
    assert!(restored.subscribe().snapshot.projects.is_empty());
    assert!(
        sessions
            .iter()
            .all(|id| restored.detail(id).unwrap().session.project_id.is_none())
    );
    let receipt = restored.dispatch(promote);
    assert!(receipt.accepted);
    assert!(
        sessions
            .iter()
            .all(|id| restored.detail(id).unwrap().session.project_id == receipt.project_id)
    );
    restored.shutdown().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn concurrent_pin_move_and_selection_settlement_remain_consistent() {
    let root = tempfile::tempdir().unwrap();
    let workspace = root.path().join("workspace");
    std::fs::create_dir(&workspace).unwrap();
    let engine = Engine::new(workspace.clone(), Arc::new(Peer { finish: false }));
    let mut ids = vec![];
    for n in 0..4 {
        let path = root.path().join(format!("p{n}"));
        std::fs::create_dir(&path).unwrap();
        ids.push(add(&engine, &format!("add-{n}"), &path));
    }
    let barrier = Arc::new(Barrier::new(2));
    std::thread::scope(|scope| {
        let a = engine.clone();
        let b = engine.clone();
        let x = barrier.clone();
        let y = barrier.clone();
        let id_a = ids[0].clone();
        let id_b = ids[3].clone();
        scope.spawn(move || {
            x.wait();
            assert!(
                a.dispatch(Command::PinProject {
                    command_id: "pin-race".into(),
                    project_id: id_a,
                    pinned: true
                })
                .accepted
            );
        });
        scope.spawn(move || {
            y.wait();
            assert!(
                b.dispatch(Command::MoveProject {
                    command_id: "move-race".into(),
                    project_id: id_b,
                    position: 0
                })
                .accepted
            );
        });
    });
    let projects = engine.subscribe().snapshot.projects;
    assert_eq!(projects[0].id, ids[0]);
    let mut positions: Vec<_> = projects.iter().map(|p| p.position).collect();
    positions.sort();
    assert_eq!(positions, vec![0, 1, 2, 3]);

    let start = engine.dispatch(Command::StartSession {
        command_id: "start".into(),
        text: "work".into(),
        expected_draft_revision: None,
    });
    let session = start.session_id.unwrap();
    let turn = start.turn_id.unwrap();
    repeated(
        &engine,
        Command::SelectSession {
            command_id: "draft".into(),
            session_id: None,
        },
    );
    engine.ingest(
        &session,
        &turn,
        ProviderEvent::Approval {
            reference: "approval".into(),
            item_reference: "item".into(),
            title: "Approval".into(),
            subject: "command".into(),
            is_command: true,
            reason: "reason".into(),
            scope: "once".into(),
            details: String::new(),
            options: vec![],
        },
    );
    assert!(engine.detail(&session).unwrap().session.unread);
    repeated(
        &engine,
        Command::SelectSession {
            command_id: "read".into(),
            session_id: Some(session.clone()),
        },
    );
    assert!(!engine.detail(&session).unwrap().session.unread);
    repeated(
        &engine,
        Command::SelectSession {
            command_id: "draft-again".into(),
            session_id: None,
        },
    );
    let barrier = Arc::new(Barrier::new(2));
    std::thread::scope(|scope| {
        let a = engine.clone();
        let b = engine.clone();
        let x = barrier.clone();
        let y = barrier.clone();
        let first = session.clone();
        let second = session.clone();
        scope.spawn(move || {
            x.wait();
            assert!(
                a.dispatch(Command::SelectSession {
                    command_id: "select-race".into(),
                    session_id: Some(first)
                })
                .accepted
            );
        });
        scope.spawn(move || {
            y.wait();
            b.ingest(
                &second,
                &turn,
                ProviderEvent::Terminal {
                    outcome: Outcome::Completed,
                },
            );
        });
    });
    assert!(!engine.detail(&session).unwrap().session.unread);
    engine.shutdown().await;
    assert!(!engine.detail(&session).unwrap().session.unread);

    // An active Session selected at Quit remains read when recovery interrupts it.
    let selected = Engine::new(workspace, Arc::new(Peer { finish: false }));
    let receipt = selected.dispatch(Command::StartSession {
        command_id: "quit-start".into(),
        text: "working".into(),
        expected_draft_revision: None,
    });
    let selected_id = receipt.session_id.unwrap();
    selected.shutdown().await;
    let saved = selected.detail(&selected_id).unwrap().session;
    assert_eq!(saved.turns[0].status, TurnStatus::Interrupted);
    assert!(!saved.unread);
}
