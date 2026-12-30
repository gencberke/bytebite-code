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

const LIMIT: Duration = Duration::from_secs(10);
const FIRST: &str = "first message";
const EDIT: &str = "first message\nlater edit";

#[derive(Clone)]
struct Peer {
    probes: Arc<AtomicUsize>,
    starts: Sender<String>,
}

#[async_trait]
impl Provider for Peer {
    fn for_turn(&self) -> Arc<dyn Provider> {
        Arc::new(self.clone())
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
                self.starts.try_send(request.text).unwrap();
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
    let store = DraftStore::open(&profile).unwrap();
    let engine = Engine::open(path.into(), Arc::new(peer.clone()), profile);
    let (_, model, _) = Connection::start(engine.clone()).unwrap();
    assert!(model.snapshot.storage.as_ref().unwrap().error.is_none());
    let (client, results) = Composers::new(engine.clone(), store);
    (engine, model, client, results)
}

async fn result(results: &Receipts, expected: &str) -> Result<CommandOutcome, String> {
    let (token, outcome) = timeout(LIMIT, results.recv()).await.unwrap().unwrap();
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
fn a_newer_unconfirmed_edit_cannot_hide_a_committed_receipt() {
    recover(false, "unrelated draft");
}

#[test]
fn a_missing_first_receipt_never_recreates_the_deleted_session() {
    recover(true, EDIT);
}

async fn pending(client: &Composers, editor: &super::Editor) -> Result<CommandOutcome, String> {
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
            !client.actions().send(Command::SelectSession {
                command_id: token.clone(),
                session_id: None,
            }),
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
        let reopened = client.open_editor(None, &model).unwrap();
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
            assert!(client.actions().send(Command::DeleteSession {
                command_id: "delete".into(),
                session_id: session.into(),
                remove_worktree: false,
            }));
            let deleted = result(&results, "delete").await.unwrap();
            assert!(deleted.receipt().accepted, "{:?}", deleted.receipt());
        }
        let check = if replaced {
            // A later attempt was recorded just before a crash. No receipt
            // exists for it, but the committed older message is recoverable.
            client
                .store
                .prepare(super::LOCAL, reopened.editor.key(), first(edit))
                .unwrap();
            pending(&client, &reopened.editor).await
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
            assert!(pending(&client, &reopened.editor).await.is_err());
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
            let duplicate = pending(&client, &reopened.editor).await.unwrap();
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
fn a_caller_cannot_publish_a_lookup_as_a_new_session_message() {
    let directory = tempfile::tempdir().unwrap();
    let (starts, requests) = async_channel::unbounded();
    let peer = Peer {
        probes: Arc::default(),
        starts,
    };
    launch(async {
        let (engine, model, client, _results) = open(directory.path(), &peer);
        let opened = client.open_editor(Some("one"), &model).unwrap();
        let text = draft(FIRST);
        client.edit(&opened.editor, &text).unwrap();
        let command = Command::SendMessage {
            command_id: "presentation".into(),
            session_id: "one".into(),
            text: FIRST.into(),
        };
        let sent = client.send(
            &opened.editor,
            &text,
            command,
            false,
            Some(bytebite_code_engine::LocalTarget::receipt_only()),
            None,
        );
        assert!(sent.is_err());
        assert!(!client.has_pending(&opened.editor));
        assert!(requests.try_recv().is_err());
        timeout(LIMIT, engine.shutdown()).await.unwrap();
    });
}
