//! The window may disappear after admission and before settlement. Exercise
//! the real two stores and ordinary dispatch lane, with no GUI or live CLI.
use super::{Command, CommandOutcome, Composers, Draft, DraftStore, Engine, Mode, Model, Receipts};
use crate::connection::Connection;
use async_channel::Sender;
use async_trait::async_trait;
use bytebite_code_provider::{
    Provider, ProviderRuntime, ProviderVersion, RuntimeLaunch,
    protocol::{Outcome, ProviderEvent},
};
use bytebite_code_provider_test_support::execution::scripted_runtime;
use std::{
    path::Path,
    sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    },
    time::Duration,
};
use tokio::{sync::mpsc::UnboundedSender, time::timeout};

mod branches;

const LIMIT: Duration = Duration::from_secs(10);
const FIRST: &str = "first message";
const EDIT: &str = "first message\nlater edit";

#[derive(Clone)]
struct Peer {
    probes: Arc<AtomicUsize>,
    starts: Sender<String>,
    outcome: Outcome,
}

#[async_trait]
impl Provider for Peer {
    fn for_turn(&self) -> Arc<dyn Provider> {
        Arc::new(self.clone())
    }

    fn descriptor(&self) -> bytebite_code_provider::ProviderDescriptor {
        bytebite_code_provider::ProviderDescriptor {
            name: "Local peer".into(),
            requires_setup: false,
            runtime_mode: "manual".into(),
            capabilities: bytebite_code_contracts::ProviderCapabilities {
                continuation: true,
                interrupt: true,
                fork: true,
                ..Default::default()
            },
        }
    }

    fn work_mode_catalog(&self) -> Option<bytebite_code_contracts::WorkModeCatalog> {
        use bytebite_code_contracts::{
            InteractionMode, PermissionLevel, WorkModeCatalog, WorkModeInfo, WorkModes,
        };
        Some(WorkModeCatalog {
            plan_runtime_label: None,
            supports_plan: false,
            default_modes: WorkModes {
                runtime_mode: "manual".into(),
                interaction_mode: InteractionMode::Default,
            },
            runtime_modes: vec![WorkModeInfo {
                id: "manual".into(),
                label: "Manual".into(),
                description: String::new(),
                warning: false,
                level: PermissionLevel::ApprovalRequired,
            }],
        })
    }

    fn prepare_version(&self) -> Result<Option<ProviderVersion>, String> {
        self.probes.fetch_add(1, Ordering::SeqCst);
        Ok(None)
    }

    async fn open_runtime(
        &self,
        launch: RuntimeLaunch,
        _: &UnboundedSender<ProviderEvent>,
    ) -> Result<Box<dyn ProviderRuntime + '_>, String> {
        Ok(scripted_runtime(
            launch,
            move |request, _, events| async move {
                events
                    .send(ProviderEvent::ConversationConfirmed {
                        reference: "saved-thread".into(),
                    })
                    .unwrap();
                self.starts.try_send(request.text).unwrap();
                events
                    .send(ProviderEvent::Terminal {
                        outcome: self.outcome.clone(),
                    })
                    .unwrap();
                Ok(())
            },
        ))
    }
}

fn draft(text: &str) -> Draft {
    Draft {
        text: text.into(),
        ..Default::default()
    }
}

fn first(text: &str) -> Command {
    Command::StartSession {
        command_id: "presentation".into(),
        text: text.into(),
        // The scripted peer requires no setup and has no provider draft.
        expected_draft_revision: None,
    }
}

fn open(path: &Path, peer: &Peer) -> (Engine, Model, Composers, Receipts) {
    let profile = path.join("profile");
    let mut store = DraftStore::open(&profile).unwrap();
    let engine = Engine::open(path.into(), Arc::new(peer.clone()), profile);
    store.recover_local_drafts(&engine).unwrap();
    let (_, model, _) = Connection::start(engine.clone()).unwrap();
    assert!(model.snapshot.storage.as_ref().unwrap().error.is_none());
    let (client, results) = Composers::new(engine.clone(), store);
    (engine, model, client, results)
}

async fn result(results: &Receipts, expected: &str) -> Result<CommandOutcome, String> {
    let (token, _, outcome) = timeout(LIMIT, results.recv()).await.unwrap().unwrap();
    assert_eq!(token, expected);
    outcome
}

// Dropping the whole runtime also joins the old dispatch and subscription
// workers before another engine takes the exclusive profile lock.
fn launch<F: std::future::Future>(work: F) -> F::Output {
    tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_all()
        .build()
        .unwrap()
        .block_on(work)
}

#[test]
fn reopened_first_message_only_moves_the_later_edit() {
    recover(false, EDIT);
}

#[test]
fn paged_checks_reach_older_receipts_without_blocking_new_edits() {
    recover(false, "unrelated draft");
}

#[test]
fn a_missing_first_receipt_never_recreates_the_deleted_session() {
    recover(true, EDIT);
}

async fn pending(client: &Composers, editor: &mut super::Editor) -> Result<CommandOutcome, String> {
    let proof = client.check_pending(editor)?.wait(LIMIT).await?;
    match client.finish_check(editor, proof)? {
        super::CheckStatus::Received(receipt) => Ok(receipt),
        super::CheckStatus::Unclaimed { .. } => panic!("a plain message cannot release files"),
    }
}

fn recover(delete: bool, edit: &str) {
    let replaced = edit != EDIT;
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path();
    let (starts, requests) = async_channel::unbounded();
    let peer = Peer {
        probes: Arc::default(),
        starts,
        outcome: Outcome::Completed,
    };
    // Requests committed to the journal before dispatch, on both
    // sides of the single real admission.
    let reserve = |client: &Composers, editor: &super::Editor, range: std::ops::Range<usize>| {
        for n in range {
            let text = format!("correction-{n:02}");
            client.edit(editor, &draft(&text)).unwrap();
            let op = Command::StartSession {
                command_id: format!("lost-{n}"),
                text,
                expected_draft_revision: None,
            };
            client
                .store
                .prepare(super::LOCAL, editor.key(), op)
                .unwrap();
        }
    };
    let (token, original) = launch(async {
        let (engine, model, client, results) = open(path, &peer);
        let opened = client.open_editor(None, &model).unwrap();
        assert!(opened.editor.session().is_none() && !opened.uncertain);
        client.edit(&opened.editor, &draft(FIRST)).unwrap();
        assert!(
            client
                .send(
                    &opened.editor,
                    &draft("newer visible text"),
                    first(FIRST),
                    false,
                    None,
                    None
                )
                .is_err()
        );
        assert!(!client.has_pending(&opened.editor));
        if replaced {
            reserve(&client, &opened.editor, 0..16);
            client.edit(&opened.editor, &draft(FIRST)).unwrap();
        }
        let token = client
            .send(
                &opened.editor,
                &draft(FIRST),
                first(FIRST),
                false,
                None,
                None,
            )
            .unwrap();
        assert!(!token.checking);
        let token = token.token;
        assert_ne!(token, "presentation");
        assert!(
            !client.actions().send(
                crate::dispatch::Purpose::Other,
                Command::SelectSession {
                    command_id: token.clone(),
                    session_id: None,
                }
            ),
            "other actions cannot claim a message receipt"
        );
        // The peer cannot run before commit. Leave the genuine result in the
        // client channel while saving the newer edit, then lose it on close.
        assert_eq!(
            timeout(LIMIT, requests.recv()).await.unwrap().unwrap(),
            FIRST
        );
        client.edit(&opened.editor, &draft(edit)).unwrap();
        let lost = result(&results, &token).await.unwrap();
        let receipt = lost.receipt().clone();
        assert!(receipt.accepted, "{receipt:?}");
        assert_eq!(receipt.command_id, token);
        assert!(client.has_pending(&opened.editor));
        timeout(LIMIT, engine.shutdown()).await.unwrap();
        (token, receipt)
    });
    let session = original.session_id.as_deref().unwrap();
    launch(async {
        let (engine, model, client, results) = open(path, &peer);
        assert!(model.session(session).is_some());
        let mut reopened = client.open_editor(None, &model).unwrap();
        assert!(reopened.uncertain);
        assert_eq!(reopened.draft, draft(edit));
        let earlier = client
            .earlier_message(&reopened.editor, Mode::Send, None)
            .unwrap();
        assert_eq!(
            earlier.as_ref().map(Command::id),
            (!replaced).then_some(token.as_str())
        );
        if delete {
            assert!(client.actions().send(
                crate::dispatch::Purpose::Other,
                Command::DeleteSession {
                    command_id: "delete".into(),
                    session_id: session.into(),
                    remove_worktree: false,
                }
            ));
            let deleted = result(&results, "delete").await.unwrap();
            assert!(deleted.receipt().accepted, "{:?}", deleted.receipt());
        }
        // Simulate crashes after committing distinct corrections but before
        // dispatch. Two full pages of misses must not strand the first Send.
        let lookup = async |editor: &mut super::Editor| {
            if replaced {
                for _ in 0..2 {
                    assert!(pending(&client, editor).await.is_err());
                    assert!(editor.has_earlier_checks());
                }
                // A closing surface might never deliver the worker's hit.
                // The next check must still reach that receipt immediately.
                let abandoned = client.check_pending(editor).unwrap();
                drop(abandoned.wait(LIMIT).await.unwrap());
            }
            let result = pending(&client, editor).await;
            if replaced {
                assert!(
                    result.is_ok(),
                    "an abandoned check skipped the only receipt"
                );
            }
            assert!(!editor.has_earlier_checks());
            result
        };
        let check = if replaced {
            reserve(&client, &reopened.editor, 16..32);
            assert!(pending(&client, &mut reopened.editor).await.is_err());
            // Newly lost requests must be checked before older pages.
            reserve(&client, &reopened.editor, 32..48);
            client.edit(&reopened.editor, &draft(edit)).unwrap();
            lookup(&mut reopened.editor).await
        } else {
            let checking = client
                .check_earlier(&reopened.editor, Mode::Send, None, &token)
                .unwrap();
            assert_eq!(checking.token, token);
            assert!(checking.checking);
            result(&results, &token).await
        };
        if delete {
            assert!(check.is_err(), "absence is not a refusal");
            assert!(pending(&client, &mut reopened.editor).await.is_err());
            // Ordinary Send on the continuing edit must choose the same
            // pending identity and perform only another receipt lookup.
            let repeated = client
                .send(
                    &reopened.editor,
                    &reopened.draft,
                    first(edit),
                    false,
                    None,
                    None,
                )
                .unwrap();
            assert!(repeated.checking);
            assert_eq!(repeated.token, token);
            assert!(result(&results, &token).await.is_err());
            assert!(client.has_pending(&reopened.editor));
        } else {
            // Another consumer may already have asked for the same receipt.
            // Obtain a second real proof while the original is still pending.
            let duplicate = lookup(&mut reopened.editor).await.unwrap();
            assert_eq!(duplicate.receipt(), &original);
            let delivered = client.received(&reopened.editor, check.unwrap()).unwrap();
            assert_eq!(delivered.receipt, original);
            assert_eq!(
                delivered.next.editor.session(),
                (!replaced).then_some(session)
            );
            assert_eq!(
                delivered.next.draft,
                draft(if replaced { edit } else { "later edit" })
            );
            assert_eq!(delivered.next.uncertain, replaced);
            assert_eq!(delivered.keep_editor, replaced);
            let current = client.open_editor(None, &model).unwrap();
            assert_eq!(current.uncertain, replaced);
            assert!(
                client.received(&current.editor, duplicate).is_err(),
                "a duplicate must not reopen the previous Session over the current draft"
            );
        }
        timeout(LIMIT, engine.shutdown()).await.unwrap();
    });
    launch(async {
        let (engine, model, client, _) = open(path, &peer);
        let first_editor = client.open_editor(None, &model).unwrap();
        assert_eq!(first_editor.uncertain, delete || replaced);
        if delete {
            assert!(model.snapshot.sessions.is_empty());
            assert_eq!(first_editor.draft, draft(edit));
            assert!(matches!(
                client.earlier_message(&first_editor.editor, Mode::Send, None).unwrap(),
                Some(Command::StartSession { command_id, text, .. }) if command_id == token && text == FIRST
            ));
        } else {
            assert_eq!(model.snapshot.sessions.len(), 1);
            assert_eq!(
                first_editor.draft,
                if replaced {
                    draft(edit)
                } else {
                    Draft::default()
                }
            );
            let next = client.open_editor(Some(session), &model).unwrap();
            assert_eq!(
                next.draft,
                if replaced {
                    Draft::default()
                } else {
                    draft("later edit")
                }
            );
            assert!(!next.uncertain);
        }
        timeout(LIMIT, engine.shutdown()).await.unwrap();
    });
    assert_eq!(peer.probes.load(Ordering::SeqCst), 1);
    assert!(requests.is_empty(), "duplicate provider dispatch");
}

#[test]
fn retry_reads_a_saved_message_past_the_clipboard_limit_without_replacing_the_draft() {
    use crate::workspace_access::{
        LocalWorkspace,
        retry::{Resolution, Target},
    };
    use bytebite_code_contracts::TurnStatus;

    let directory = tempfile::tempdir().unwrap();
    let (starts, requests) = async_channel::bounded(2);
    let peer = Peer {
        probes: Arc::default(),
        starts,
        outcome: Outcome::Failed {
            message: "Local test failure".into(),
            detail: None,
            limit: None,
        },
    };
    launch(async {
        let (engine, model, client, results) = open(directory.path(), &peer);
        let mut events = engine.subscribe().events;
        let body = format!("{}🦈é", "a".repeat(16 * 1024 * 1024 - 1));
        // A provider can reject an already admitted Turn. Use an in-process
        // peer to observe all bytes before any adapter-specific frame limit.
        let receipt = engine.dispatch(first(&body));
        assert!(receipt.accepted, "{:?}", receipt.error);
        let session = receipt.session_id.unwrap();
        assert!(timeout(LIMIT, requests.recv()).await.unwrap().unwrap() == body);
        let target = timeout(LIMIT, async {
            loop {
                let control = engine.read_session_control(&session).unwrap();
                if !control.runtime_present
                    && control.summary.latest_turn_status == TurnStatus::Failed
                {
                    break Target::from_control(&control).expect("eligible failed user Turn");
                }
                events.recv().await.unwrap();
            }
        })
        .await
        .unwrap();
        let opened = client.open_editor(Some(&session), &model).unwrap();
        let note = draft("different local edit");
        client.edit(&opened.editor, &note).unwrap();
        let workspace = LocalWorkspace::new(engine.clone());
        let mut retry = target.prepare(workspace, &|| false).unwrap();
        let actions = client.actions();
        assert!(retry.submit(&actions));
        let outcome = result(&results, retry.token()).await.unwrap();
        assert!(matches!(retry.confirm(&outcome), Resolution::Accepted));
        assert!(!retry.submit(&actions));
        assert!(timeout(LIMIT, requests.recv()).await.unwrap().unwrap() == body);
        assert_eq!(
            client.open_editor(Some(&session), &model).unwrap().draft,
            note
        );
        timeout(LIMIT, engine.shutdown()).await.unwrap();
        assert!(requests.is_empty());
    });
}

#[test]
fn a_changed_snapshot_cannot_convert_a_saved_editor_into_a_side_chat() {
    use bytebite_code_contracts::TurnStatus;
    let directory = tempfile::tempdir().unwrap();
    let (starts, _requests) = async_channel::bounded(1);
    let peer = Peer {
        probes: Arc::default(),
        starts,
        outcome: Outcome::Completed,
    };
    launch(async {
        let (engine, model, client, results) = open(directory.path(), &peer);
        let new = client.open_editor(None, &model).unwrap();
        client.edit(&new.editor, &draft(FIRST)).unwrap();
        let token = client
            .send(&new.editor, &draft(FIRST), first(FIRST), false, None, None)
            .unwrap();
        let accepted = result(&results, &token.token).await.unwrap();
        let id = accepted.receipt().session_id.clone().unwrap();
        let (_, mut changed, _) = Connection::start(engine.clone()).unwrap();
        let row = changed
            .snapshot
            .sessions
            .iter_mut()
            .find(|s| s.id == id)
            .unwrap();
        row.side_chat_parent_id = Some("invented".into());
        row.latest_turn_status = TurnStatus::Working;
        assert!(client.open_editor(Some(&id), &changed).is_err());
        assert!(client.active_controls(&id, &changed).is_none());
        // An old snapshot may legitimately predate the newly created main Session.
        let main = client.open_editor(Some(&id), &model).unwrap();
        client.edit(&main.editor, &draft("saved")).unwrap();
        // A caller cannot turn a new Send into an unresolvable receipt check.
        let command = Command::SendMessage {
            command_id: "presentation".into(),
            session_id: id.clone(),
            text: "saved".into(),
        };
        assert!(
            client
                .send(
                    &main.editor,
                    &draft("saved"),
                    command,
                    false,
                    Some(bytebite_code_engine::LocalTarget::receipt_only()),
                    None,
                )
                .is_err()
        );
        assert!(!client.has_pending(&main.editor));
        let delivered = client.received(&new.editor, accepted).unwrap();
        assert_eq!(delivered.next.draft, draft("saved"));
        timeout(LIMIT, engine.shutdown()).await.unwrap();
    });
}

#[test]
fn held_first_receipt_keeps_the_later_edit_after_delete_or_archive() {
    use bytebite_code_contracts::{EngineUpdate, TurnStatus};
    for delete in [true, false] {
        let directory = tempfile::tempdir().unwrap();
        let (starts, _requests) = async_channel::bounded(1);
        let peer = Peer {
            probes: Arc::default(),
            starts,
            outcome: Outcome::Completed,
        };
        let id = launch(async {
            let (engine, model, client, results) = open(directory.path(), &peer);
            let mut events = engine.subscribe().events;
            let new = client.open_editor(None, &model).unwrap();
            client.edit(&new.editor, &draft(FIRST)).unwrap();
            let token = client
                .send(&new.editor, &draft(FIRST), first(FIRST), false, None, None)
                .unwrap();
            let accepted = result(&results, &token.token).await.unwrap();
            assert!(accepted.receipt().accepted);
            let id = accepted.receipt().session_id.clone().unwrap();
            client.edit(&new.editor, &draft(EDIT)).unwrap();
            timeout(LIMIT, async {
                loop {
                    let update = events.recv().await.unwrap().update;
                    if let EngineUpdate::SessionChanged { session } = update
                        && session.id == id
                        && session.latest_turn_status == TurnStatus::Completed
                    {
                        break;
                    }
                }
            })
            .await
            .unwrap();
            let (_, stale, _) = Connection::start(engine.clone()).unwrap();
            let opened = client.open_editor(Some(&id), &stale).unwrap();
            client.edit(&opened.editor, &draft("existing")).unwrap();
            let action = if delete {
                Command::DeleteSession {
                    command_id: "remove".into(),
                    session_id: id.clone(),
                    remove_worktree: false,
                }
            } else {
                Command::ArchiveSession {
                    command_id: "remove".into(),
                    session_id: id.clone(),
                }
            };
            assert!(
                client
                    .actions()
                    .send(crate::dispatch::Purpose::Other, action)
            );
            let removed = result(&results, "remove").await.unwrap();
            assert!(removed.receipt().accepted, "{:?}", removed.receipt());
            // Even before the UI sees the removal, never merge into that destination.
            let delivered = client.received(&new.editor, accepted).unwrap();
            assert!(delivered.unavailable && delivered.keep_editor);
            assert!(delivered.next.editor.session().is_none());
            assert_eq!(delivered.next.draft, draft("later edit"));
            assert!(!delivered.next.uncertain);
            client.session_removed(&id).unwrap();
            if delete {
                assert!(client.edit(&opened.editor, &draft("resurrect")).is_err());
                assert!(client.open_editor(Some(&id), &stale).is_err());
            } else {
                let (_, archived, _) = Connection::start(engine.clone()).unwrap();
                assert!(archived.session(&id).is_none());
                let reopened = client.open_editor(Some(&id), &archived).unwrap();
                assert_eq!(reopened.draft, draft("existing"));
            }
            timeout(LIMIT, engine.shutdown()).await.unwrap();
            id
        });
        if !delete {
            // Reopen after the runtime drops both stores. Neither the
            // settlement nor removal may displace the archived draft.
            let store = DraftStore::open(&directory.path().join("profile")).unwrap();
            assert_eq!(
                store
                    .composer(super::LOCAL, &crate::drafts::draft_key("new"))
                    .unwrap(),
                (draft("later edit"), false)
            );
            assert_eq!(
                store
                    .load(super::LOCAL, &crate::drafts::session_key(&id))
                    .unwrap(),
                draft("existing")
            );
        }
    }
}
