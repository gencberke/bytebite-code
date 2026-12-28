//! Scripted provider, real engine and durable history. No external credentials.
use super::*;
use bytebite_code_contracts::{
    RemoteAgentCall as Call, RemoteAgentReply as Reply, RemoteRequest, RemoteSendStatus as Status,
    RemoteSession,
};

const PHONE: &str = "account/host/phone";
const PEER: &str = "account/host/laptop";

async fn control(
    engine: &Engine,
    account: &str,
    session: &str,
) -> (RemoteSession, String, Vec<RemoteRequest>) {
    let result = engine
        .remote_call(
            PEER,
            account,
            Call::Control {
                session_id: session.into(),
            },
        )
        .await
        .unwrap();
    let wire = serde_json::to_string(&result).unwrap();
    assert!(
        !wire.contains("providerInstance")
            && !wire.contains("providerReference")
            && !wire.contains("workspace\":")
    );
    let Reply::Control {
        session,
        revision,
        requests,
        ..
    } = result
    else {
        panic!("missing control")
    };
    (session, revision, requests)
}

async fn send(engine: &Engine, session: &str, text: &str, queue: bool, intent: &str) -> Call {
    let (_, revision, _) = control(engine, "account", session).await;
    Call::Send {
        files: None,
        session_id: session.into(),
        revision,
        intent_id: intent.into(),
        text: text.into(),
        queue,
    }
}

async fn status(engine: &Engine, who: &str, call: Call) -> Status {
    let Reply::Receipt { status, .. } = engine.remote_call(who, "account", call).await.unwrap()
    else {
        panic!("missing receipt")
    };
    status
}

#[tokio::test]
async fn closing_an_unseen_intent_fences_late_delivery_and_never_replaces_a_receipt() {
    let workspace = tempfile::tempdir().unwrap();
    let store = tempfile::tempdir().unwrap();
    let f = fixture_in(workspace.path(), Some(store.path()));
    f.checked().await;
    let s = f.start("first");
    f.settled(&s, 0).await;
    let late = send(&f.engine, &s, "not admitted", false, "offline").await;
    let close = |id: &str| Call::CloseUnseen {
        intent_id: id.into(),
    };
    let receipt = |id: &str| Call::Receipt {
        intent_id: id.into(),
    };
    assert!(matches!(
        status(&f.engine, PHONE, receipt("offline")).await,
        Status::Uncertain
    ));
    assert!(matches!(
        status(&f.engine, PHONE, close("offline")).await,
        Status::ClosedUnseen
    ));
    assert!(matches!(
        status(&f.engine, PHONE, late).await,
        Status::ClosedUnseen
    ));
    assert!(matches!(
        status(&f.engine, PHONE, receipt("offline")).await,
        Status::ClosedUnseen
    ));
    // A reservation without a receipt might have committed before a crash
    // or a deletion. No later request is allowed to overwrite that decision.
    f.engine.0.lock_state().unwrap().store.as_ref().unwrap().connection.execute(
        "INSERT INTO remote_intents(principal,intent,digest,command,queued,created,refused) VALUES (?1,'reserved','abc','lost',0,?2,0)",
        rusqlite::params![PHONE, crate::now()],
    ).unwrap();
    assert!(matches!(
        status(&f.engine, PHONE, close("reserved")).await,
        Status::Uncertain
    ));
    assert!(matches!(
        status(&f.engine, PHONE, receipt("reserved")).await,
        Status::Uncertain
    ));
    let actual = send(&f.engine, &s, "hold:actual", false, "fresh").await;
    assert!(matches!(
        status(&f.engine, PHONE, actual).await,
        Status::Admitted
    ));
    assert!(matches!(
        status(&f.engine, PHONE, close("fresh")).await,
        Status::Admitted
    ));
    assert!(matches!(
        status(&f.engine, PEER, receipt("offline")).await,
        Status::Uncertain
    ));
    assert!(
        !f.script
            .prompts
            .lock()
            .unwrap()
            .iter()
            .any(|(_, text)| text == "not admitted")
    );
}

#[tokio::test]
async fn remote_receipts_survive_restart_and_fence_content_caller_and_expiry() {
    let workspace = tempfile::tempdir().unwrap();
    let store = tempfile::tempdir().unwrap();
    let f = fixture_in(workspace.path(), Some(store.path()));
    f.checked().await;
    let s = f.start("first");
    f.settled(&s, 0).await;
    let call = send(&f.engine, &s, "hold:remote", false, "once").await;
    let (a, b) = tokio::join!(
        status(&f.engine, PHONE, call.clone()),
        status(&f.engine, PHONE, call.clone())
    );
    assert!(matches!(a, Status::Admitted) || matches!(b, Status::Admitted));
    until(|| {
        f.script
            .prompts
            .lock()
            .unwrap()
            .iter()
            .any(|(_, p)| p == "hold:remote")
    })
    .await;
    let lookup = Call::Receipt {
        intent_id: "once".into(),
    };
    assert!(matches!(
        status(&f.engine, PEER, lookup.clone()).await,
        Status::Uncertain
    ));
    let mut changed = call.clone();
    if let Call::Send { text, .. } = &mut changed {
        *text = "other".into()
    }
    assert!(matches!(
        status(&f.engine, PHONE, changed).await,
        Status::Conflict
    ));
    let queued = send(&f.engine, &s, "queued", true, "queue").await;
    assert!(matches!(
        status(&f.engine, PHONE, queued.clone()).await,
        Status::Queued
    ));
    assert_eq!(
        f.script
            .prompts
            .lock()
            .unwrap()
            .iter()
            .filter(|(_, p)| p == "hold:remote")
            .count(),
        1
    );
    f.engine.shutdown().await;
    drop(f);

    let f = fixture_on(workspace.path(), Some(store.path()), &RELAUNCHED);
    assert!(matches!(
        status(&f.engine, PHONE, lookup).await,
        Status::Admitted
    ));
    assert!(matches!(
        status(&f.engine, PHONE, call.clone()).await,
        Status::Admitted
    ));
    assert!(matches!(
        status(&f.engine, PHONE, queued).await,
        Status::Queued
    ));
    assert_eq!(
        f.engine
            .read_session_control(&s)
            .unwrap()
            .summary
            .queue
            .entries
            .len(),
        1
    );
    f.engine
        .0
        .lock_state()
        .unwrap()
        .store
        .as_ref()
        .unwrap()
        .connection
        .execute("UPDATE remote_intents SET created=0", [])
        .unwrap();
    assert!(matches!(
        status(&f.engine, PHONE, call).await,
        Status::Expired
    ));
    assert!(f.script.prompts.lock().unwrap().is_empty());
}

#[tokio::test]
async fn owner_devices_share_host_reads_without_moving_selection_or_clearing_a_newer_turn() {
    let f = fixture();
    let (s, _) = f.session("hold:owner").await;
    let other = f.start("elsewhere");
    f.settled(&other, 0).await;
    f.script.release("hold:owner");
    f.settled(&s, 0).await;
    let local = || f.engine.read_session_control(&s).unwrap().summary.unread;
    let phone = crate::RemoteOwner::new(PHONE.into());
    let laptop = crate::RemoteOwner::new(PEER.into());
    let owner = |who| {
        f.engine.remote_owner_call_if(
            who,
            Call::Control {
                session_id: s.clone(),
            },
            |_| true,
        )
    };
    let Reply::Control { session, .. } = owner(&phone).await.unwrap() else {
        panic!()
    };
    assert!(local() && session.unread);
    let seen = Call::MarkRead {
        session_id: s.clone(),
        activity: session.activity,
    };
    f.engine
        .remote_owner_call_if(&phone, seen.clone(), |_| true)
        .await
        .unwrap();
    let Reply::Control { session, .. } = owner(&laptop).await.unwrap() else {
        panic!()
    };
    assert!(!session.unread && !local());
    assert_eq!(
        f.engine.0.lock_state().unwrap().selected_session.as_ref(),
        Some(&other)
    );
    assert!(control(&f.engine, "independent", &s).await.0.unread);

    let manual = Call::SessionAction {
        session_id: s.clone(),
        intent_id: id(),
        action: bytebite_code_contracts::RemoteSessionAction::MarkUnread { unread: true },
    };
    f.engine
        .remote_owner_call_if(&laptop, manual.clone(), |_| true)
        .await
        .unwrap();
    assert!(
        f.engine
            .remote_owner_call_if(&phone, seen.clone(), |_| true)
            .await
            .is_err(),
        "an earlier automatic read cannot undo a deliberate unread mark"
    );
    assert!(local());
    let receipt = f.engine.dispatch(Command::MarkSession {
        command_id: id(),
        session_id: s.clone(),
        unread: false,
    });
    assert!(receipt.accepted);
    f.engine
        .remote_owner_call_if(&laptop, manual, |_| true)
        .await
        .unwrap();
    let Reply::Control { session, .. } = owner(&phone).await.unwrap() else {
        panic!()
    };
    assert!(
        !session.unread && !local(),
        "replayed action must not undo the host read"
    );

    f.follow(&s, "next owner");
    f.settled(&s, 1).await;
    assert!(
        f.engine
            .remote_owner_call_if(&phone, seen, |_| true)
            .await
            .is_err()
    );
    assert!(local());
}

#[tokio::test]
async fn remote_progress_is_shared_without_stealing_selection_and_old_stop_cannot_follow_work() {
    let f = fixture();
    let (s, _) = f.session("hold:first").await;
    let turn_id = f
        .engine
        .read_session_control(&s)
        .unwrap()
        .latest_turn
        .unwrap()
        .id;
    let other = f.start("other");
    f.settled(&other, 0).await;
    let before = f.engine.0.lock_state().unwrap().selected_session.clone();
    let draft = f.engine.subscribe().snapshot.draft;
    let (session, _, _) = control(&f.engine, "account", &s).await;
    let seen = Call::MarkRead {
        session_id: s.clone(),
        activity: session.activity,
    };
    f.engine
        .remote_call(PHONE, "account", seen.clone())
        .await
        .unwrap();
    assert!(!control(&f.engine, "account", &s).await.0.unread);
    assert!(control(&f.engine, "other", &s).await.0.unread);
    assert_eq!(f.engine.0.lock_state().unwrap().selected_session, before);
    assert_eq!(f.engine.subscribe().snapshot.draft, draft);
    f.script.release("hold:first");
    f.settled(&s, 0).await;
    f.follow(&s, "hold:later");
    assert!(f.engine.remote_call(PHONE, "account", seen).await.is_err());
    assert!(control(&f.engine, "account", &s).await.0.unread);
    assert!(
        f.engine
            .remote_call(
                PHONE,
                "account",
                Call::Stop {
                    session_id: s.clone(),
                    turn_id
                }
            )
            .await
            .is_err()
    );
    let latest = f
        .engine
        .read_session_control(&s)
        .unwrap()
        .latest_turn
        .unwrap();
    assert_eq!(latest.status, TurnStatus::Working);
    f.engine
        .remote_call(
            PHONE,
            "account",
            Call::Stop {
                session_id: s.clone(),
                turn_id: latest.id,
            },
        )
        .await
        .unwrap();
    f.settled(&s, 1).await;
    assert_eq!(
        control(&f.engine, "account", &s).await.0.status,
        TurnStatus::Interrupted
    );
}

#[tokio::test]
async fn remote_answer_races_desktop_and_cannot_grant_a_persistent_rule() {
    let f = fixture();
    let (s, _) = f.session("hold:asking remote").await;
    until(|| {
        !f.engine
            .read_session_control(&s)
            .unwrap()
            .pending_requests
            .is_empty()
    })
    .await;
    let r = control(&f.engine, "account", &s).await.2.remove(0);
    assert_eq!(r.options.len(), 2);
    let choose = |option: &str| Call::Approve {
        session_id: s.clone(),
        turn_id: r.turn_id.clone(),
        request_id: r.id.clone(),
        option_id: option.into(),
    };
    assert!(
        f.engine
            .remote_call(PHONE, "account", choose("always"))
            .await
            .is_err()
    );
    let desktop = Command::AnswerRequest {
        command_id: id(),
        session_id: s.clone(),
        request_id: r.id.clone(),
        option_id: "allow".into(),
    };
    let engine = f.engine.clone();
    let desktop = tokio::task::spawn_blocking(move || engine.dispatch(desktop));
    let phone = f.engine.remote_call(PHONE, "account", choose("deny")).await;
    assert_ne!(desktop.await.unwrap().accepted, phone.is_ok());
    until(|| f.script.answers.lock().unwrap().len() == 1).await;
    assert!(
        f.engine
            .remote_call(PHONE, "account", choose("deny"))
            .await
            .is_err()
    );
    f.script.release("hold:asking remote");
    f.settled(&s, 0).await;
    assert_eq!(f.script.answers.lock().unwrap().len(), 1);
}

#[tokio::test]
async fn remote_question_retains_options_and_validates_the_answer_before_delivery() {
    let f = fixture();
    let (s, _) = f.session("question: remote").await;
    until(|| {
        !f.engine
            .read_session_control(&s)
            .unwrap()
            .pending_requests
            .is_empty()
    })
    .await;
    let r = control(&f.engine, "account", &s).await.2.remove(0);
    let q = &r.questions.unwrap()[0];
    assert_eq!(q.options[0].id, "engine");
    assert!(q.allow_free_text && !q.multi_select && !q.optional);
    let choose = |text: &str| Call::Answer {
        session_id: s.clone(),
        turn_id: r.turn_id.clone(),
        request_id: r.id.clone(),
        answers: vec![QuestionAnswer {
            question_id: q.id.clone(),
            option_ids: vec!["engine".into()],
            text: text.into(),
        }],
    };
    assert!(
        f.engine
            .remote_call(PHONE, "account", choose("extra"))
            .await
            .is_err()
    );
    f.engine
        .remote_call(PHONE, "account", choose(""))
        .await
        .unwrap();
    f.settled(&s, 0).await;
    assert_eq!(f.script.answers.lock().unwrap().as_slice(), ["engine"]);
}

#[tokio::test]
async fn dropped_remote_send_never_starts_after_the_provider_probe_returns() {
    let (f, _store) = checked_fixture().await;
    let s = f.start("first");
    f.settled(&s, 0).await;
    let call = send(&f.engine, &s, "late", false, "cancel").await;
    f.script
        .hold_probe
        .store(true, std::sync::atomic::Ordering::SeqCst);
    let engine = f.engine.clone();
    let task = tokio::spawn(async move { engine.remote_call(PHONE, "account", call).await });
    tokio::time::timeout(Duration::from_secs(5), f.script.probe_entered.notified())
        .await
        .unwrap();
    task.abort();
    assert!(task.await.unwrap_err().is_cancelled());
    f.script.probe_release.notify_one();
    until(|| f.engine.0.lock_state().unwrap().admissions.is_empty()).await;
    assert_eq!(
        f.engine
            .read_session_control(&s)
            .unwrap()
            .latest_turn
            .unwrap()
            .position,
        0
    );
}

#[tokio::test]
async fn remote_live_text_uses_the_session_and_authoritative_event_frontier() {
    let (_dir, engine, s, turn_id) = crate::history_paging_tests::live_engine_fixture();
    let mut subscription = engine.subscribe();
    let body = "İstanbul 🙂".repeat(1200);
    engine.ingest(&s, &turn_id, ProviderEvent::Text { text: body.clone() });
    let mut sequence = subscription.snapshot.sequence;
    while let Ok(event) = subscription.events.try_recv() {
        sequence = event.sequence;
    }
    let Reply::Items { page } = engine
        .remote_call(
            PHONE,
            "account",
            Call::Items {
                session_id: s.clone(),
                turn_id,
                window: HistoryWindow::Latest,
            },
        )
        .await
        .unwrap()
    else {
        panic!("expected live items")
    };
    assert_eq!(page.sequence, sequence);
    let text = page
        .entries
        .into_iter()
        .find(|i| i.kind == ItemKind::AssistantMessage)
        .unwrap()
        .text;
    assert!(!text.complete);
    let read = |session_id| Call::Text {
        session_id,
        text_ref: text.text_ref.clone(),
        window: HistoryTextWindow::Head,
    };
    assert!(
        engine
            .remote_call(PHONE, "account", read("unknown".into()))
            .await
            .is_err()
    );
    let Reply::Text { chunk } = engine.remote_call(PHONE, "account", read(s)).await.unwrap() else {
        panic!("expected text")
    };
    assert_eq!(chunk.text, body);
}

#[tokio::test]
async fn remote_patch_rejects_equal_sized_replacement_after_listing() {
    let dir = tempfile::tempdir().unwrap();
    let workspace = bytebite_code_contracts::path_spelling::canonical(dir.path()).unwrap();
    assert!(
        std::process::Command::new("git")
            .current_dir(&workspace)
            .args(["init", "-q"])
            .status()
            .unwrap()
            .success()
    );
    let f = fixture_in(&workspace, None);
    let s = f.start("first");
    f.settled(&s, 0).await;
    let path = workspace.join("example.txt");
    std::fs::write(&path, "first\n").unwrap();
    let Reply::Workspace {
        revision,
        data: WorkspaceChangesData::Ready { files, .. },
    } = f
        .engine
        .remote_call(
            PHONE,
            "account",
            Call::Workspace {
                session_id: s.clone(),
            },
        )
        .await
        .unwrap()
    else {
        panic!("expected workspace changes")
    };
    assert!(files.iter().all(|file| file.patch.is_none()));
    let patch = Call::Patch {
        session_id: s,
        revision,
        path: "example.txt".into(),
        layer: WorkspaceChangeLayer::Untracked,
    };
    let Reply::Patch { file } = f
        .engine
        .remote_call(PHONE, "account", patch.clone())
        .await
        .unwrap()
    else {
        panic!("expected patch")
    };
    assert!(file.patch.unwrap().contains("+first"));
    std::fs::write(path, "later\n").unwrap();
    assert!(f.engine.remote_call(PHONE, "account", patch).await.is_err());
}

async fn fresh(engine: &Engine, source: &str, intent: &str) -> Call {
    let Reply::Control {
        template: Some(template),
        revision,
        ..
    } = engine
        .remote_call(
            PHONE,
            "account",
            Call::Control {
                session_id: source.into(),
            },
        )
        .await
        .unwrap()
    else {
        panic!("template unavailable")
    };
    assert!(!template.folder.contains(['/', '\\']));
    assert_eq!(template.provider, "Peer");
    assert!(!template.mode.is_empty() && !template.model.is_empty());
    Call::Start {
        harness_revision: None,
        files: None,
        session_id: source.into(),
        revision,
        intent_id: intent.into(),
        text: "hold:from phone".into(),
        selection: None,
    }
}

#[tokio::test]
async fn remote_start_is_independent_and_its_receipt_reopens_only_that_session() {
    let workspace = tempfile::tempdir().unwrap();
    let directory = tempfile::tempdir().unwrap();
    let f = fixture_in(workspace.path(), Some(directory.path()));
    f.checked().await;
    let (source, _) = f.session_in("edits", "hold:template").await;
    let other = f.start("local selection");
    f.settled(&other, 0).await;
    let before = f.engine.read_session_control(&source).unwrap();
    let local = || {
        let state = f.engine.0.lock_state().unwrap();
        (state.selected_session.clone(), state.draft.clone())
    };
    let desktop = local();
    let call = fresh(&f.engine, &source, "start-once").await;
    // Lose the connection after the first message is durably published, before
    // the caller can see its receipt. Retrying must reopen the same Session.
    let events = Mutex::new(f.engine.subscribe().events);
    let lost = f.engine.remote_call_if(PHONE, "account", call.clone(), move |_| {
        let mut events = events.lock().unwrap();
        while let Ok(event) = events.try_recv() {
            if matches!(event.update, EngineUpdate::ItemChanged { item, .. } if item.text.preview == "hold:from phone") {
                return false;
            }
        }
        true
    }).await;
    assert!(lost.is_err());
    let Reply::Receipt {
        status: Status::Admitted,
        session_id: Some(created),
        turn_id: Some(turn),
        ..
    } = f
        .engine
        .remote_call(PHONE, "account", call.clone())
        .await
        .unwrap()
    else {
        panic!("new Session refused")
    };
    assert_ne!(created, source);
    until(|| {
        f.script
            .prompts
            .lock()
            .unwrap()
            .iter()
            .any(|(_, p)| p == "hold:from phone")
    })
    .await;
    assert_eq!(local(), desktop);
    let child = f.engine.read_session_control(&created).unwrap();
    assert_eq!(child.summary.workspace, before.summary.workspace);
    assert_eq!(child.summary.project_id, before.summary.project_id);
    assert_eq!(
        child.summary.latest_model_selection,
        before.summary.latest_model_selection
    );
    assert_eq!(child.summary.next_work_modes, Some(modes("edits")));
    assert!(child.summary.created_by_session_id.is_none() && child.summary.delegated_by.is_none());
    assert_eq!(child.latest_turn.unwrap().position, 0);
    assert_eq!(
        f.engine
            .read_session_control(&source)
            .unwrap()
            .latest_turn
            .unwrap()
            .id,
        before.latest_turn.unwrap().id
    );
    let mut changed = call.clone();
    if let Call::Start { text, .. } = &mut changed {
        *text = "changed".into()
    }
    assert!(matches!(
        status(&f.engine, PHONE, changed).await,
        Status::Conflict
    ));
    let receipt = Call::Receipt {
        intent_id: "start-once".into(),
    };
    assert!(matches!(
        status(&f.engine, PEER, receipt.clone()).await,
        Status::Uncertain
    ));
    assert_eq!(f.session_count(), 3);
    assert_eq!(
        f.script
            .prompts
            .lock()
            .unwrap()
            .iter()
            .filter(|(_, text)| text == "hold:from phone")
            .count(),
        1
    );
    f.engine.shutdown().await;
    drop(f);
    let f = fixture_on(workspace.path(), Some(directory.path()), &RELAUNCHED);
    for replay in [receipt, call] {
        let Reply::Receipt {
            status: Status::Admitted,
            session_id,
            turn_id,
            ..
        } = f
            .engine
            .remote_call(PHONE, "account", replay)
            .await
            .unwrap()
        else {
            panic!("missing Start")
        };
        assert_eq!(session_id.as_ref(), Some(&created));
        assert_eq!(turn_id.as_ref(), Some(&turn));
    }
    assert_eq!(f.session_count(), 3);
    assert!(f.script.prompts.lock().unwrap().is_empty());
}

#[tokio::test]
async fn remote_start_rechecks_the_original_grant_after_provider_io() {
    let (f, _store) = checked_fixture().await;
    let source = f.start("template");
    f.settled(&source, 0).await;
    let call = fresh(&f.engine, &source, "revoked").await;
    let granted = Arc::new(std::sync::atomic::AtomicBool::new(true));
    f.script
        .hold_probe
        .store(true, std::sync::atomic::Ordering::SeqCst);
    let engine = f.engine.clone();
    let permission = granted.clone();
    let worker = tokio::spawn(async move {
        engine
            .remote_call_if(PHONE, "account", call, move |_| {
                permission.load(std::sync::atomic::Ordering::SeqCst)
            })
            .await
    });
    tokio::time::timeout(Duration::from_secs(5), f.script.probe_entered.notified())
        .await
        .unwrap();
    granted.store(false, std::sync::atomic::Ordering::SeqCst);
    f.script.probe_release.notify_one();
    assert!(worker.await.unwrap().is_err());
    assert_eq!(f.session_count(), 1);
    assert!(matches!(
        status(
            &f.engine,
            PHONE,
            Call::Receipt {
                intent_id: "revoked".into()
            }
        )
        .await,
        Status::Refused
    ));
}

#[tokio::test]
async fn remote_start_does_not_upgrade_permissions_or_reuse_a_removed_folder() {
    let dir = tempfile::tempdir().unwrap();
    let workspace = dir.path().join("project");
    std::fs::create_dir(&workspace).unwrap();
    let store = tempfile::tempdir().unwrap();
    let f = fixture_in(&workspace, Some(store.path()));
    f.checked().await;
    let source = f.start("template");
    f.settled(&source, 0).await;
    let stale = fresh(&f.engine, &source, "stale").await;
    f.configure(&source, modes("full"));
    assert!(matches!(
        status(&f.engine, PHONE, stale).await,
        Status::Refused
    ));
    let Reply::Control {
        revision, template, ..
    } = f
        .engine
        .remote_call(
            PHONE,
            "account",
            Call::Control {
                session_id: source.clone(),
            },
        )
        .await
        .unwrap()
    else {
        panic!("missing control")
    };
    assert!(template.is_none());
    let wider = Call::Start {
        harness_revision: None,
        files: None,
        session_id: source.clone(),
        revision,
        intent_id: "wider".into(),
        text: "forged".into(),
        selection: None,
    };
    assert!(matches!(
        status(&f.engine, PHONE, wider).await,
        Status::Refused
    ));
    f.configure(&source, modes("safe"));
    let gone = fresh(&f.engine, &source, "gone").await;
    std::fs::rename(workspace, dir.path().join("moved")).unwrap();
    assert!(matches!(
        status(&f.engine, PHONE, gone).await,
        Status::Refused
    ));
    assert_eq!(f.session_count(), 1);
}

#[tokio::test]
async fn remote_overview_pages_projects_orders_sessions_and_shares_only_account_reads() {
    let f = fixture();
    let older = f.start("first");
    f.settled(&older, 0).await;
    let newer = f.start("second");
    f.settled(&newer, 0).await;
    {
        let mut state = f.engine.0.lock_state().unwrap();
        for i in (0..40).rev() {
            state.projects.insert(
                format!("p{i}"),
                Project {
                    id: format!("p{i}"),
                    name: format!("Project {i}"),
                    root: format!(r"C:\private-host\folder{i}"),
                    pinned: false,
                    position: i,
                },
            );
        }
        let old = &mut state.sessions.get_mut(&older).unwrap().summary;
        old.last_activity_at_ms = 1.0;
        old.workspace = "/private-host/workspace/".into();
        old.provider_config_home = Some("/private-host/config".into());
        old.provider_instance = "private-host-instance".into();
        old.provider_conversation_reference = Some("private-host-reference".into());
    }
    let Reply::SessionView {
        control: view,
        activity,
        ..
    } = f
        .engine
        .remote_call(
            PHONE,
            "account",
            Call::SessionView {
                session_id: older.clone(),
            },
        )
        .await
        .unwrap()
    else {
        panic!()
    };
    assert_eq!(view.summary.workspace, "workspace");
    assert!(
        !serde_json::to_string(&view)
            .unwrap()
            .contains("private-host")
    );
    assert!(view.summary.unread);
    f.engine
        .remote_call(
            PHONE,
            "account",
            Call::MarkRead {
                session_id: older.clone(),
                activity,
            },
        )
        .await
        .unwrap();
    for (account, unread) in [("account", false), ("other", true)] {
        let mut offset = 0;
        let mut roots = vec![];
        let mut rows = vec![];
        loop {
            let reply = f
                .engine
                .remote_call(
                    PEER,
                    account,
                    Call::Overview {
                        offset,
                        archived: false,
                    },
                )
                .await
                .unwrap();
            assert!(
                !serde_json::to_string(&reply)
                    .unwrap()
                    .contains("private-host")
            );
            let Reply::Overview {
                projects,
                sessions,
                next_offset,
                ..
            } = reply
            else {
                panic!()
            };
            roots.extend(projects.into_iter().map(|p| p.root));
            rows.extend(sessions.into_iter().map(|s| (s.id, s.unread)));
            let Some(next) = next_offset else { break };
            assert!(next > offset);
            offset = next;
        }
        assert_eq!(
            roots,
            (0..40).map(|i| format!("folder{i}")).collect::<Vec<_>>()
        );
        assert_eq!(rows, vec![(newer.clone(), true), (older.clone(), unread)]);
        let partial = f
            .engine
            .remote_call(
                PEER,
                account,
                Call::SessionRows {
                    session_ids: vec![older.clone(), "gone".into()],
                },
            )
            .await
            .unwrap();
        assert!(
            !serde_json::to_string(&partial)
                .unwrap()
                .contains("private-host")
        );
        let Reply::SessionRows { sessions, .. } = partial else {
            panic!()
        };
        assert_eq!(sessions.len(), 1);
        assert_eq!(sessions[0].id, older);
        assert_eq!(sessions[0].unread, unread);
        assert!(
            f.engine
                .remote_call(
                    PEER,
                    account,
                    Call::SessionRows {
                        session_ids: vec![older.clone(); 33],
                    }
                )
                .await
                .is_err()
        );
    }
}

#[tokio::test]
async fn remote_session_view_matches_timeline_and_projects_only_safe_live_choices() {
    let f = fixture();
    let s = f.start("first");
    f.settled(&s, 0).await;
    f.follow(&s, "hold:asking remote history");
    until(|| {
        !f.engine
            .read_session_control(&s)
            .unwrap()
            .pending_requests
            .is_empty()
    })
    .await;
    let (session, expected, requests) = control(&f.engine, "account", &s).await;
    let Reply::SessionView {
        control: view,
        activity,
        revision,
        ..
    } = f
        .engine
        .remote_call(
            PHONE,
            "account",
            Call::SessionView {
                session_id: s.clone(),
            },
        )
        .await
        .unwrap()
    else {
        panic!()
    };
    assert_eq!(revision, expected);
    assert_eq!(activity, session.activity);
    assert_eq!(view.pending_requests.len(), 1);
    let r = &view.pending_requests[0];
    assert!(r.provider_reference.is_empty());
    assert_eq!(r.id, requests[0].id);
    assert_eq!(r.turn_id, requests[0].turn_id);
    assert_eq!(r.options.len(), 2);
    assert!(
        r.options
            .iter()
            .all(|o| matches!(o.id.as_str(), "allow" | "deny"))
    );
    let Reply::Timeline { page } = f
        .engine
        .remote_call(
            PHONE,
            "account",
            Call::Timeline {
                session_id: s.clone(),
                window: HistoryWindow::Latest,
            },
        )
        .await
        .unwrap()
    else {
        panic!()
    };
    assert_eq!(page.entries.len(), 2);
    assert_eq!(
        page.entries[0].user_message.as_ref().unwrap().text.preview,
        "first"
    );
    assert_eq!(page.entries.last(), view.latest_turn.as_ref());
    let Reply::Activity { page } = f
        .engine
        .remote_call(
            PHONE,
            "account",
            Call::Activity {
                session_id: s.clone(),
                turn_id: r.turn_id.clone(),
                collection: HistoryItemCollection::All,
                window: HistoryWindow::Latest,
            },
        )
        .await
        .unwrap()
    else {
        panic!()
    };
    assert!(
        page.entries
            .iter()
            .filter_map(|i| i.work.as_ref())
            .any(|w| w.title.preview == "Read src/lib.rs")
    );
    f.script.release("hold:asking remote history");
    f.settled(&s, 1).await;
}

#[derive(Clone)]
struct ImportPeer(PathBuf, Peer);

#[async_trait]
impl Provider for ImportPeer {
    fn descriptor(&self) -> bytebite_code_provider::ProviderDescriptor {
        self.1.descriptor()
    }

    fn work_mode_catalog(&self) -> Option<WorkModeCatalog> {
        self.1.work_mode_catalog()
    }

    fn for_turn(&self) -> Arc<dyn Provider> {
        Arc::new(self.clone())
    }

    fn configuration_directory(&self, _: &std::path::Path) -> Option<PathBuf> {
        Some(self.0.clone())
    }

    fn external_history_reader(
        &self,
    ) -> Option<bytebite_code_provider::external_history::HistoryReader> {
        use bytebite_code_provider::external_history::*;
        Some(HistoryReader {
            layout: TranscriptLayout::Codex,
            header: |bytes, _| {
                Ok(HistoryHeader {
                    workspace: Some(String::from_utf8_lossy(bytes).trim().into()),
                    conversation_id: Some("private-provider-id".into()),
                })
            },
            decode: |source| {
                let mut path = String::new();
                source.input.read_to_string(&mut path).unwrap();
                Ok(ExternalHistory {
                    workspace: path.trim().into(),
                    conversation_id: "private-provider-id".into(),
                    settled: false,
                    title: Some("External example".into()),
                    model: None,
                    messages: vec![HistoryMessage {
                        author: Author::User,
                        text: "Imported content".into(),
                        timestamp_ms: source.modified_ms,
                    }],
                    omitted: 0,
                })
            },
        })
    }

    async fn open_runtime(
        &self,
        _: RuntimeLaunch,
        _: &mpsc::UnboundedSender<ProviderEvent>,
    ) -> Result<Box<dyn ProviderRuntime + '_>, String> {
        panic!("Import must never start a provider")
    }
}

#[tokio::test]
async fn remote_import_is_bound_to_the_reviewed_project_and_revocable_until_commit() {
    use std::sync::atomic::{AtomicBool, Ordering};
    let f = fixture();
    let session_id = f.start("source");
    f.settled(&session_id, 0).await;
    let home_dir = tempfile::tempdir().unwrap();
    let home = path_spelling::canonical(home_dir.path()).unwrap();
    let folder = home.join("sessions/2026/01/01");
    std::fs::create_dir_all(&folder).unwrap();
    let workspace = f
        .engine
        .read_session_control(&session_id)
        .unwrap()
        .summary
        .workspace;
    let promote = f.engine.dispatch(Command::PromoteFolder {
        command_id: id(),
        folder: workspace.clone(),
    });
    assert!(promote.accepted, "{promote:?}");
    {
        let mut state = f.engine.0.lock_state().unwrap();
        state
            .providers
            .register(
                "import",
                Arc::new(ImportPeer(home.clone(), Peer(f.script.clone(), false))),
            )
            .unwrap();
        let source = &mut state.sessions.get_mut(&session_id).unwrap().summary;
        source.provider_instance = "import".into();
        source.provider_config_home = Some(home.clone());
    }
    let transcript = folder.join("rollout-test.jsonl");
    std::fs::write(&transcript, &workspace).unwrap();
    let (_, revision, _) = control(&f.engine, "account", &session_id).await;
    let preview = Call::ImportPreview {
        session_id: session_id.clone(),
        revision: revision.clone(),
    };
    assert_eq!(preview.scope(), RemoteScope::Import);
    let reply = f
        .engine
        .remote_call(PHONE, "account", preview.clone())
        .await
        .unwrap();
    let wire = serde_json::to_string(&reply).unwrap();
    assert!(!wire.contains("private-provider-id"));
    assert!(!wire.contains(home.file_name().unwrap().to_str().unwrap()));
    let Reply::ImportPreview { sessions } = reply else {
        panic!()
    };
    assert_eq!(sessions.entries.len(), 1);
    let entry = &sessions.entries[0];
    assert_eq!(entry.conversation_id, entry.revision);
    let import = Call::ImportSession {
        session_id: session_id.clone(),
        revision,
        source_revision: entry.revision.clone(),
    };
    assert_eq!(import.scope(), RemoteScope::Import);
    let revoked = Arc::new(AtomicBool::new(false));
    let flag = revoked.clone();
    crate::directory_identity::stall_folder(
        &home,
        Arc::new(move || flag.store(true, Ordering::Release)),
    );
    let denied = f
        .engine
        .remote_call_if(PHONE, "account", import.clone(), move |_| {
            !revoked.load(Ordering::Acquire)
        })
        .await;
    crate::directory_identity::release_folder(&home);
    assert!(denied.is_err());
    assert_eq!(f.session_count(), 1);
    std::fs::write(&transcript, format!("{workspace}\n")).unwrap();
    assert!(
        f.engine
            .remote_call(PHONE, "account", import)
            .await
            .is_err()
    );
    assert_eq!(f.session_count(), 1);
    let Reply::ImportPreview { sessions } = f
        .engine
        .remote_call(PHONE, "account", preview.clone())
        .await
        .unwrap()
    else {
        panic!()
    };
    let (_, revision, _) = control(&f.engine, "account", &session_id).await;
    let import = Call::ImportSession {
        session_id,
        revision,
        source_revision: sessions.entries[0].revision.clone(),
    };
    let mut ids = vec![];
    for _ in 0..2 {
        let Reply::Imported { session_id } = f
            .engine
            .remote_call(PHONE, "account", import.clone())
            .await
            .unwrap()
        else {
            panic!()
        };
        ids.push(session_id);
    }
    assert_eq!(ids[0], ids[1]);
    assert_eq!(f.session_count(), 2);
    let imported = f.engine.read_session_control(&ids[0]).unwrap();
    assert_eq!(
        imported
            .latest_turn
            .unwrap()
            .user_message
            .unwrap()
            .text
            .preview,
        "Imported content"
    );
    assert!(!imported.runtime_present);
    let deleted = f.engine.dispatch_delete(id(), ids[0].clone(), false).await;
    assert!(deleted.accepted, "{deleted:?}");
    assert!(
        f.engine
            .remote_call(PHONE, "account", import.clone())
            .await
            .is_err()
    );
    assert_eq!(f.session_count(), 1);
    let Reply::ImportPreview { sessions } = f
        .engine
        .remote_call(PHONE, "account", preview)
        .await
        .unwrap()
    else {
        panic!()
    };
    let mut reviewed = import;
    if let Call::ImportSession {
        source_revision, ..
    } = &mut reviewed
    {
        *source_revision = sessions.entries[0].revision.clone();
    }
    let Reply::Imported { session_id } = f
        .engine
        .remote_call(PHONE, "account", reviewed.clone())
        .await
        .unwrap()
    else {
        panic!()
    };
    assert_ne!(session_id, ids[0]);

    // Retention deletes without a command receipt. An earlier host review
    // must not authorize rebuilding the conversation after expiry.
    let archive = f.engine.dispatch(Command::ArchiveSession {
        command_id: id(),
        session_id: session_id.clone(),
    });
    assert!(archive.accepted, "{archive:?}");
    {
        let mut state = f.engine.0.lock_state().unwrap();
        state.archive_clock_offset_ms = 8.0 * 86_400_000.0;
        state.restart_ready = true;
    }
    let retention = f.engine.dispatch(Command::SaveSetting {
        command_id: id(),
        setting: Setting {
            key: ARCHIVE_RETENTION_SETTING_KEY.into(),
            value: 7.into(),
        },
    });
    assert!(retention.accepted, "{retention:?}");
    assert_eq!(f.session_count(), 1);
    let replay = f.engine.remote_call(PHONE, "account", reviewed).await;
    assert!(replay.is_err(), "expired import was recreated: {replay:?}");
    assert_eq!(f.session_count(), 1);
}

#[tokio::test]
async fn remote_history_keeps_the_created_filename_without_host_directories() {
    let f = fixture();
    let session_id = f.start("create a file");
    f.settled(&session_id, 0).await;
    let turn_id = f
        .engine
        .read_session_control(&session_id)
        .unwrap()
        .latest_turn
        .unwrap()
        .id;
    for path in [
        "/private-host/source/hello.rs",
        r"C:\private-host\source\hello.rs",
    ] {
        {
            let mut state = f.engine.0.lock_state().unwrap();
            let mut turn =
                crate::history_canonical::turn(&state.store.as_ref().unwrap().connection, &turn_id)
                    .unwrap();
            turn.changes = Some(TurnChanges::Measured {
                file_count: 1,
                additions: 2,
                deletions: 0,
                kind: Some(TurnChangesKind::Added),
                single_path: Some(path.into()),
                files: vec![bytebite_code_contracts::TurnFile {
                    path: "private-host/source/chart.pdf".into(),
                    size: 42,
                }],
            });
            assert!(f.engine.transition(
                &mut state,
                vec![EntityUpdate::TurnChanged {
                    session_id: session_id.clone(),
                    turn
                }],
                None,
                true
            ));
        }
        let reply = f
            .engine
            .remote_call(
                PHONE,
                "account",
                Call::Timeline {
                    session_id: session_id.clone(),
                    window: HistoryWindow::Latest,
                },
            )
            .await
            .unwrap();
        assert!(
            !serde_json::to_string(&reply)
                .unwrap()
                .contains("private-host")
        );
        let Reply::Timeline { page } = reply else {
            panic!()
        };
        assert!(
            matches!(&page.entries[0].changes, Some(TurnChanges::Measured {
            kind: Some(TurnChangesKind::Added), single_path: Some(name), ..
        }) if name == "hello.rs")
        );
        let Reply::Timeline { page } = f
            .engine
            .remote_call_if(
                PHONE,
                "account",
                Call::Timeline {
                    session_id: session_id.clone(),
                    window: HistoryWindow::Latest,
                },
                |scope| {
                    matches!(
                        scope,
                        bytebite_code_contracts::RemoteScope::Read
                            | bytebite_code_contracts::RemoteScope::FileRead
                    )
                },
            )
            .await
            .unwrap()
        else {
            panic!()
        };
        assert!(
            matches!(&page.entries[0].changes, Some(TurnChanges::Measured { files, .. })
            if files.len() == 1 && files[0].path == "private-host/source/chart.pdf")
        );
        let local = f
            .engine
            .read_session_history(&session_id, HistoryWindow::Latest)
            .unwrap();
        assert!(
            matches!(&local.entries[0].changes, Some(TurnChanges::Measured {
            single_path: Some(name), ..
        }) if name == path)
        );
    }
}

/// GEN-380. From the repository root:
/// cargo test -p bytebite-code-engine --features diagnostics --lib -- --ignored --nocapture --exact agent_calls_tests::remote_agent_tests::remote_pages_a_hundred_thousand_items_without_expanding_the_session
#[tokio::test]
#[ignore = "manual qualification with 100,000 durable history items"]
async fn remote_pages_a_hundred_thousand_items_without_expanding_the_session() {
    const TOTAL: u32 = 100_000;
    const BATCH: u32 = 500;
    let (_dir, engine, session, turn) = crate::history_paging_tests::live_engine_fixture();
    // The fixture already has older Turns and one prompt in the working Turn.
    // Commit completed activity in bounded batches instead of dispatching a provider event per row.
    let first = {
        let mut state = engine.0.lock_state().unwrap();
        let first = u32::try_from(state.sessions[&session].next_item).unwrap();
        for start in (first..TOTAL).step_by(BATCH as usize) {
            let changes = (start..(start + BATCH).min(TOTAL))
                .map(|position| EntityUpdate::ItemChanged {
                    session_id: session.clone(),
                    item: crate::history_paging_tests::item(
                        &session,
                        &turn,
                        position,
                        ItemKind::Tool,
                        format!("step {position}"),
                    ),
                })
                .collect();
            assert!(engine.transition(&mut state, changes, None, true));
        }
        let count: u32 = state
            .store
            .as_ref()
            .unwrap()
            .connection
            .query_row(
                "SELECT count(*) FROM paging_items WHERE session_id=?1",
                [&session],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(count, TOTAL);
        first
    };

    async fn bounded(engine: &Engine, call: Call, limit: usize) -> Reply {
        let reply = engine.remote_call(PHONE, "account", call).await.unwrap();
        let size = serde_json::to_vec(&reply).unwrap().len();
        let label = match &reply {
            Reply::Overview { .. } => "overview",
            Reply::SessionView { .. } => "session view",
            Reply::Timeline { .. } => "timeline",
            Reply::Activity { page } if page.has_newer => "older activity",
            Reply::Activity { .. } => "latest activity",
            _ => panic!("unexpected history response"),
        };
        eprintln!("100,000 items: {label} {size} bytes");
        assert!(
            size <= limit,
            "remote response was {size} bytes, limit {limit}"
        );
        reply
    }

    let Reply::Overview {
        sessions,
        next_offset,
        ..
    } = bounded(
        &engine,
        Call::Overview {
            offset: 0,
            archived: false,
        },
        16 * 1024,
    )
    .await
    else {
        panic!("missing overview")
    };
    assert_eq!(sessions.len(), 1);
    assert_eq!(sessions[0].id, session);
    assert!(next_offset.is_none());
    let Reply::SessionView { control, .. } = bounded(
        &engine,
        Call::SessionView {
            session_id: session.clone(),
        },
        16 * 1024,
    )
    .await
    else {
        panic!("missing session view")
    };
    let latest = control.latest_turn.as_ref().unwrap();
    assert_eq!(latest.id, turn);
    assert_eq!(latest.item_count, TOTAL - first + 1);

    let Reply::Timeline { page } = bounded(
        &engine,
        Call::Timeline {
            session_id: session.clone(),
            window: HistoryWindow::Latest,
        },
        64 * 1024,
    )
    .await
    else {
        panic!("missing timeline")
    };
    assert_eq!(page.entries.len(), 3);
    assert_eq!(page.entries.last(), Some(latest));
    assert!(page.has_older && !page.has_newer);

    let mut window = HistoryWindow::Latest;
    for end in [TOTAL, TOTAL - 100] {
        let Reply::Activity { page } = bounded(
            &engine,
            Call::Activity {
                session_id: session.clone(),
                turn_id: turn.clone(),
                collection: HistoryItemCollection::All,
                window,
            },
            128 * 1024,
        )
        .await
        else {
            panic!("missing activity")
        };
        assert_eq!(page.sequence, control.sequence);
        assert_eq!(page.entries.len(), 100);
        assert!(page.has_older);
        assert_eq!(page.has_newer, end < TOTAL);
        for (entry, position) in page.entries.iter().zip(end - 100..end) {
            assert_eq!(entry.position, position);
            assert_eq!(entry.turn_id, turn);
            assert_eq!(entry.text.preview, format!("step {position}"));
        }
        window = HistoryWindow::Before {
            cursor: page.before_cursor.unwrap(),
        };
    }
}

#[tokio::test]
async fn remote_retries_require_the_entire_original_input_to_be_plain_text() {
    let workspace = tempfile::tempdir().unwrap();
    let store = tempfile::tempdir().unwrap();
    let f = fixture_in(workspace.path(), Some(store.path()));
    f.checked().await;
    let session = f.start("plain");
    f.settled(&session, 0).await;
    let original = f
        .engine
        .read_session_control(&session)
        .unwrap()
        .latest_turn
        .unwrap();
    let message = original.user_message.unwrap();
    let saved = f
        .engine
        .prepare_message_attachment_bytes(Some(&session), "private.txt", "aGk=")
        .unwrap();
    for (attachment, skill) in [(false, false), (false, true), (true, false)] {
        {
            let mut state = f.engine.0.lock_state().unwrap();
            let db = &state.store.as_ref().unwrap().connection;
            let mut turn = crate::history_canonical::turn(db, &original.id).unwrap();
            let mut item = crate::history_canonical::item(db, &message.id).unwrap();
            turn.status = TurnStatus::Failed;
            item.attachments = attachment.then(|| vec![saved.clone()]);
            item.skills = skill.then(|| {
                vec![bytebite_code_contracts::SkillSelection {
                    provider_instance: "codex".into(),
                    workspace: "private-workspace".into(),
                    name: "private-skill".into(),
                    path: None,
                    user_invocation_only: false,
                    source: bytebite_code_contracts::ProviderCommandSource::Project,
                }]
            });
            assert!(f.engine.transition(
                &mut state,
                vec![
                    EntityUpdate::TurnChanged {
                        session_id: session.clone(),
                        turn
                    },
                    EntityUpdate::ItemChanged {
                        session_id: session.clone(),
                        item
                    }
                ],
                None,
                true
            ));
        }
        let Reply::Timeline { page } = f
            .engine
            .remote_call(
                PHONE,
                "account",
                Call::Timeline {
                    session_id: session.clone(),
                    window: HistoryWindow::Latest,
                },
            )
            .await
            .unwrap()
        else {
            panic!()
        };
        let projected = serde_json::to_value(&page.entries[0]).unwrap();
        assert_eq!(
            projected
                .get("textOnlyRetry")
                .and_then(|flag| flag.as_bool()),
            (!attachment && !skill).then_some(true)
        );
        assert!(!projected.to_string().contains("private"));
    }
}

#[tokio::test]
async fn remote_delegated_child_projection_keeps_correlated_grouping_results_and_sender_links() {
    use super::agent_delegate_tests::delegate_call;
    use bytebite_code_contracts::agent_calls::DelegateCall;
    use bytebite_code_contracts::{SubagentOrigin, SubagentState};

    let (f, _store) = checked_fixture().await;
    let (parent, token) = f.session("hold:parent").await;
    let task = f
        .delegate(
            &token,
            DelegateCall {
                title: Some("Child work".into()),
                ..delegate_call("hold:child")
            },
        )
        .await
        .unwrap();
    let child = task.session_id.clone();
    let raw_task = task.task_id.clone();
    f.received_all(&["hold:child"]).await;

    let reply = f
        .engine
        .remote_call(
            PHONE,
            "account",
            Call::Children {
                session_id: parent.clone(),
                window: HistoryWindow::Latest,
                list: true,
            },
        )
        .await
        .unwrap();
    let wire = serde_json::to_string(&reply).unwrap();
    assert!(!wire.contains(&raw_task), "{wire}");
    assert!(!wire.contains("\"providerReference\""), "{wire}");
    assert!(!wire.contains("\"providerInstance\":\"default\""), "{wire}");
    let Reply::Activity { page: children } = reply else {
        panic!("missing children")
    };
    let entry = children
        .entries
        .iter()
        .find(|item| {
            item.subagent
                .as_ref()
                .is_some_and(|child| child.origin == Some(SubagentOrigin::Delegated))
        })
        .expect("missing child entry");
    let entry_id = entry.id.clone();
    let subagent = entry.subagent.as_ref().unwrap();
    let projected = subagent.task_id.clone().expect("task correlation");
    assert_ne!(projected, raw_task);
    assert_eq!(subagent.child_session_id.as_deref(), Some(child.as_str()));
    assert_eq!(subagent.provider.as_deref(), Some("Peer"));
    assert_eq!(subagent.provider_instance.as_deref(), Some("Peer"));
    assert_eq!(subagent.origin, Some(SubagentOrigin::Delegated));

    let parent_turn = f.working_turn(&parent);
    let injected_call = {
        let mut state = f.engine.0.lock_state().unwrap();
        let position = u32::try_from(state.sessions[&parent].next_item).unwrap();
        let mut item = crate::history_paging_tests::item(
            &parent,
            &parent_turn,
            position,
            ItemKind::McpToolCall,
            String::new(),
        );
        item.provider_reference = Some("private-provider-binding".into());
        item.work = Some(WorkItem {
            title: "bytebite-code.delegate".into(),
            status: WorkStatus::Succeeded,
            output: format!("{{\"task_id\":\"{raw_task}\",\"result\":\"kept\"}}"),
            output_dropped_bytes: 0,
            changes: vec![],
            action: None,
        });
        let item_id = item.id.clone();
        assert!(f.engine.transition(
            &mut state,
            vec![EntityUpdate::ItemChanged {
                session_id: parent.clone(),
                item,
            }],
            None,
            true,
        ));
        item_id
    };
    let activity = f
        .engine
        .remote_call(
            PHONE,
            "account",
            Call::Activity {
                session_id: parent.clone(),
                turn_id: parent_turn,
                collection: HistoryItemCollection::All,
                window: HistoryWindow::Latest,
            },
        )
        .await
        .unwrap();
    let wire = serde_json::to_string(&activity).unwrap();
    assert!(!wire.contains(&raw_task), "{wire}");
    assert!(!wire.contains("private-provider-binding"), "{wire}");
    let Reply::Activity { page: activity } = activity else {
        panic!("missing activity")
    };
    let same = activity
        .entries
        .iter()
        .find(|item| item.id == entry_id)
        .expect("same child entry");
    assert_eq!(
        same.subagent.as_ref().unwrap().task_id.as_deref(),
        Some(projected.as_str())
    );
    assert_eq!(
        same.subagent.as_ref().unwrap().provider.as_deref(),
        Some("Peer")
    );
    let call = activity
        .entries
        .iter()
        .find(|item| item.id == injected_call)
        .expect("missing injected delegate call");
    let work = call.work.as_ref().expect("missing delegate work");
    assert_eq!(work.status, WorkStatus::Succeeded);
    assert_eq!(work.delegated_task_id.as_deref(), Some(projected.as_str()));
    assert!(!work.output.preview.contains(&raw_task));
    assert!(work.output.preview.contains(&projected));
    assert!(work.output.preview.contains("kept"));
    assert!(work.output.complete && work.output.text_ref.id.is_empty());

    let rows = f
        .engine
        .remote_call(
            PHONE,
            "account",
            Call::SessionRows {
                session_ids: vec![parent.clone(), child.clone()],
            },
        )
        .await
        .unwrap();
    let wire = serde_json::to_string(&rows).unwrap();
    assert!(!wire.contains(&raw_task), "{wire}");
    let Reply::SessionRows { sessions, .. } = rows else {
        panic!("missing session rows")
    };
    let parent_row = sessions.iter().find(|row| row.id == parent).unwrap();
    let child_row = sessions.iter().find(|row| row.id == child).unwrap();
    assert_eq!(child_row.provider, "Peer");
    assert_eq!(child_row.provider_instance, "Peer");
    assert_eq!(
        child_row.delegated_by.as_ref().unwrap().parent_session_id,
        parent_row.id
    );
    assert_eq!(child_row.delegated_by.as_ref().unwrap().task_id, projected);

    f.script.release("hold:child");
    until(|| {
        f.engine
            .read_session_control(&parent)
            .ok()
            .is_some_and(|control| {
                control
                    .summary
                    .queue
                    .entries
                    .iter()
                    .any(|entry| entry.delegated_task_ids.is_some())
            })
    })
    .await;
    let view = f
        .engine
        .remote_call(
            PHONE,
            "account",
            Call::SessionView {
                session_id: parent.clone(),
            },
        )
        .await
        .unwrap();
    let wire = serde_json::to_string(&view).unwrap();
    assert!(!wire.contains(&raw_task), "{wire}");
    let Reply::SessionView {
        control: view_control,
        ..
    } = view
    else {
        panic!("missing session view")
    };
    let queued = view_control
        .summary
        .queue
        .entries
        .iter()
        .find(|entry| entry.delegated_task_ids.is_some())
        .expect("missing queued result");
    assert_eq!(
        queued.delegated_task_ids.as_deref(),
        Some(std::slice::from_ref(&projected))
    );
    assert_eq!(queued.text, "Delegated task ended: Child work");

    f.script.release("hold:parent");
    f.settled(&parent, 1).await;
    let timeline = f
        .engine
        .remote_call(
            PHONE,
            "account",
            Call::Timeline {
                session_id: parent.clone(),
                window: HistoryWindow::Latest,
            },
        )
        .await
        .unwrap();
    let wire = serde_json::to_string(&timeline).unwrap();
    assert!(!wire.contains(&raw_task), "{wire}");
    let Reply::Timeline { page: timeline } = timeline else {
        panic!("missing timeline")
    };
    let delivery = timeline
        .entries
        .iter()
        .find(|turn| turn.delegated_task_ids.is_some())
        .expect("missing delivery turn");
    assert_eq!(
        delivery.delegated_task_ids.as_deref(),
        Some(std::slice::from_ref(&projected))
    );

    let settled = f
        .engine
        .remote_call(
            PHONE,
            "account",
            Call::Children {
                session_id: parent.clone(),
                window: HistoryWindow::Latest,
                list: false,
            },
        )
        .await
        .unwrap();
    let wire = serde_json::to_string(&settled).unwrap();
    assert!(!wire.contains(&raw_task), "{wire}");
    let Reply::Activity { page: children } = settled else {
        panic!("missing settled children")
    };
    let settled_entry = children
        .entries
        .iter()
        .find(|item| item.id == entry_id)
        .expect("missing settled child");
    let settled_subagent = settled_entry.subagent.as_ref().unwrap();
    assert_eq!(settled_subagent.state, SubagentState::Completed);
    assert_eq!(
        settled_subagent.result.as_deref(),
        Some("reply to hold:child")
    );
    assert_eq!(
        settled_subagent.task_id.as_deref(),
        Some(projected.as_str())
    );
    assert_eq!(settled_subagent.provider.as_deref(), Some("Peer"));
}

#[tokio::test]
async fn remote_child_request_queue_preserves_sender_notice_and_correlated_ids() {
    use super::agent_delegate_tests::delegate_call;
    use bytebite_code_contracts::agent_calls::DelegateCall;
    use bytebite_code_contracts::{ChildRequestKind, SubagentOrigin};

    let (f, _store) = checked_fixture().await;
    let (parent, token) = f.session("hold:parent").await;
    let task = f
        .delegate(
            &token,
            DelegateCall {
                title: Some("Asking child".into()),
                ..delegate_call("question: which crate")
            },
        )
        .await
        .unwrap();
    let child = task.session_id.clone();
    let raw_task = task.task_id.clone();
    until(|| {
        f.engine
            .read_session_control(&parent)
            .ok()
            .is_some_and(|control| {
                control
                    .summary
                    .queue
                    .entries
                    .iter()
                    .any(|entry| entry.child_request.is_some())
            })
    })
    .await;

    let reply = f
        .engine
        .remote_call(
            PHONE,
            "account",
            Call::SessionView {
                session_id: parent.clone(),
            },
        )
        .await
        .unwrap();
    let wire = serde_json::to_string(&reply).unwrap();
    assert!(!wire.contains(&raw_task), "{wire}");
    let Reply::SessionView { control: view, .. } = reply else {
        panic!("missing session view")
    };
    let queued = view
        .summary
        .queue
        .entries
        .iter()
        .find(|entry| entry.child_request.is_some())
        .expect("missing child request notice");
    assert_eq!(queued.sender_session_id.as_deref(), Some(child.as_str()));
    assert!(queued.child_request_id.is_some());
    assert_eq!(queued.text, "Asking child asked a question");
    let notice = queued.child_request.as_ref().unwrap();
    assert_eq!(notice.task_title, "Asking child");
    assert!(matches!(notice.kind, ChildRequestKind::Question));

    let children = f
        .engine
        .remote_call(
            PHONE,
            "account",
            Call::Children {
                session_id: parent.clone(),
                window: HistoryWindow::Latest,
                list: true,
            },
        )
        .await
        .unwrap();
    let wire = serde_json::to_string(&children).unwrap();
    assert!(!wire.contains(&raw_task), "{wire}");
    let Reply::Activity { page: children } = children else {
        panic!("missing children")
    };
    let entry = children
        .entries
        .iter()
        .find(|item| {
            item.subagent
                .as_ref()
                .is_some_and(|child| child.origin == Some(SubagentOrigin::Delegated))
        })
        .expect("missing child entry");
    let subagent = entry.subagent.as_ref().unwrap();
    let projected = subagent.task_id.clone().expect("task correlation");
    assert_ne!(projected, raw_task);
    assert_eq!(
        queued.sender_session_id.as_deref(),
        subagent.child_session_id.as_deref()
    );
    assert_eq!(subagent.provider.as_deref(), Some("Peer"));
}

#[path = "remote_update_tests.rs"]
mod remote_update_tests;

#[tokio::test]
async fn remote_start_selects_another_host_instance() {
    let workspace = tempfile::tempdir().unwrap();
    let store = tempfile::tempdir().unwrap();
    let f = fixture_in(workspace.path(), Some(store.path()));
    f.checked().await;
    let source = f.start("source");
    f.settled(&source, 0).await;
    let read = Call::LaunchProviders {
        session_id: source.clone(),
    };
    assert!(read.requires_session_controls());
    let Reply::LaunchProviders {
        revision,
        providers,
    } = f.engine.remote_call(PHONE, "account", read).await.unwrap()
    else {
        panic!()
    };
    let other = providers
        .iter()
        .find(|p| !p.current)
        .unwrap()
        .catalog
        .as_ref()
        .unwrap();
    let start = |token: String, intent: &str| Call::Start {
        session_id: source.clone(),
        revision: revision.clone(),
        harness_revision: Some(token),
        intent_id: intent.into(),
        selection: Some(other.selection.clone()),
        text: "independent".into(),
        files: None,
    };
    assert!(matches!(
        status(&f.engine, PHONE, start("stale".into(), "stale-provider")).await,
        Status::Refused
    ));
    let call = start(other.revision.clone(), "choose-provider");
    assert!(call.requires_session_controls());
    let Reply::Receipt {
        session_id: Some(created),
        status: Status::Admitted,
        ..
    } = f.engine.remote_call(PHONE, "account", call).await.unwrap()
    else {
        panic!("launch refused")
    };
    f.settled(&created, 0).await;
    let summary = f.engine.read_session_control(&created).unwrap().summary;
    assert_eq!(summary.provider_instance, "second");
    assert_eq!(summary.latest_model_selection, other.selection);
    assert_eq!(summary.next_work_modes.unwrap().runtime_mode, "ask");
    assert_eq!(
        f.engine
            .read_session_control(&source)
            .unwrap()
            .summary
            .provider_instance,
        "default"
    );
}
