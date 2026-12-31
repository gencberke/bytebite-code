//! Real opening receipts, including the gap between the two stores.
use super::*;
use crate::branches::{Branches, Intent};
use bytebite_code_contracts::TurnStatus;

fn peer() -> (Peer, async_channel::Receiver<String>) {
    let (starts, requests) = async_channel::unbounded();
    (
        Peer {
            probes: Arc::default(),
            starts,
            outcome: Outcome::Completed,
        },
        requests,
    )
}

async fn source(engine: &Engine, calls: &async_channel::Receiver<String>) -> (String, String) {
    let mut events = engine.subscribe().events;
    let receipt = engine.dispatch(first(FIRST));
    assert!(receipt.accepted, "{receipt:?}");
    let session = receipt.session_id.unwrap();
    assert_eq!(timeout(LIMIT, calls.recv()).await.unwrap().unwrap(), FIRST);
    timeout(LIMIT, async {
        loop {
            let control = engine.read_session_activity(&session).unwrap();
            if !control.runtime_present
                && control.summary.latest_turn_status == TurnStatus::Completed
            {
                return;
            }
            events.recv().await.unwrap();
        }
    })
    .await
    .unwrap();
    (session, receipt.turn_id.unwrap())
}

#[test]
#[cfg(feature = "driver")]
fn checking_a_crashed_opening_releases_the_editor_and_excludes_late_admission() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path();
    let (peer, calls) = peer();
    let (parent, token, held) = launch(async {
        let (engine, _, client, _) = open(path, &peer);
        let (parent, _) = source(&engine, &calls).await;
        let held = client.actions().hold_lane(false).unwrap();
        let mut branches = Branches::open(path, engine.clone(), client.actions()).unwrap();
        let token = branches
            .start(
                parent.clone(),
                Intent::SideChat {
                    text: "Private question".into(),
                },
            )
            .unwrap();
        timeout(LIMIT, engine.shutdown()).await.unwrap();
        (parent, token, held)
    });
    drop(held);
    launch(async {
        let (engine, _, client, results) = open(path, &peer);
        let mut branches = Branches::open(path, engine.clone(), client.actions()).unwrap();
        branches.check(&token).unwrap();
        let outcome = result(&results, &token)
            .await
            .expect("the opening is still locked");
        assert!(!outcome.receipt().accepted);
        assert_eq!(outcome.receipt().session_id.as_ref(), Some(&parent));
        // A second crash between recording the decision and handing the
        // question back to the editor must resolve to the same refusal.
        drop(branches);
        let mut recovered = Branches::open(path, engine.clone(), client.actions()).unwrap();
        let text = recovered.initial_question(&parent).unwrap();
        assert_eq!(text, "Private question");
        let delayed = Command::StartSideChat {
            session_id: parent,
            command_id: token.clone(),
            text,
        };
        assert_eq!(&engine.dispatch(delayed), outcome.receipt());
        recovered.check(&token).unwrap();
        let checked = result(&results, &token).await.unwrap();
        assert_eq!(checked.receipt(), outcome.receipt());
        assert!(recovered.received(&token, Some(&checked)).is_err());
        assert!(recovered.pending().is_empty());
        assert_eq!(engine.subscribe().snapshot.sessions.len(), 1);
        timeout(LIMIT, engine.shutdown()).await.unwrap();
    });
    assert!(calls.is_empty());
}

#[test]
fn checking_a_side_follow_up_after_a_crash_excludes_late_dispatch() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path();
    let (peer, calls) = peer();
    let (side, command) = launch(async {
        let (engine, _, client, _) = open(path, &peer);
        let (parent, _) = source(&engine, &calls).await;
        let opened = engine.dispatch(Command::StartSideChat {
            session_id: parent,
            command_id: "open-side".into(),
            text: "Question".into(),
        });
        assert!(opened.accepted, "{opened:?}");
        let side = opened.session_id.unwrap();
        timeout(LIMIT, calls.recv()).await.unwrap().unwrap();
        let command = Command::SendMessage {
            session_id: side.clone(),
            command_id: "side-follow-up".into(),
            text: EDIT.into(),
        };
        client
            .store
            .prepare_side(
                &crate::drafts::session_key(&side),
                &draft(EDIT),
                command.clone(),
            )
            .unwrap();
        timeout(LIMIT, engine.shutdown()).await.unwrap();
        (side, command)
    });
    launch(async {
        let (engine, model, client, _) = open(path, &peer);
        let mut opened = client.open_editor(Some(&side), &model).unwrap();
        assert!(opened.uncertain);
        let expired = client.check_pending(&opened.editor).unwrap();
        assert!(expired.wait(std::time::Duration::ZERO).await.is_err());
        assert!(engine.local_message_receipt(&command).unwrap().is_none());
        assert!(!opened.editor.has_earlier_checks());
        let proof = pending(&client, &mut opened.editor).await.unwrap();
        assert!(!proof.receipt().accepted);
        assert_eq!(&engine.dispatch(command.clone()), proof.receipt());
        timeout(LIMIT, engine.shutdown()).await.unwrap();
    });
    launch(async {
        let (engine, model, client, _) = open(path, &peer);
        let mut opened = client.open_editor(Some(&side), &model).unwrap();
        let proof = pending(&client, &mut opened.editor).await.unwrap();
        assert!(!proof.receipt().accepted);
        let settled = client.received(&opened.editor, proof).unwrap();
        assert_eq!(settled.side_sent, Some(draft(EDIT)));
        assert!(!client.has_pending(&opened.editor));
        timeout(LIMIT, engine.shutdown()).await.unwrap();
    });
    assert!(calls.is_empty());
}

#[test]
fn a_deleted_fork_releases_its_verified_opening_without_recreating_it() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path();
    let (peer, calls) = peer();
    let (token, parent, turn) = launch(async {
        let (engine, _, client, results) = open(path, &peer);
        let (parent, turn) = source(&engine, &calls).await;
        let mut branches = Branches::open(path, engine.clone(), client.actions()).unwrap();
        let token = branches
            .start(
                parent.clone(),
                Intent::Fork {
                    turn_id: turn.clone(),
                },
            )
            .unwrap();
        let outcome = result(&results, &token).await.unwrap();
        assert!(outcome.receipt().accepted, "{:?}", outcome.receipt());
        let fork = outcome.receipt().session_id.clone().unwrap();
        assert!(client.actions().send(
            crate::dispatch::Purpose::Other,
            Command::DeleteSession {
                command_id: "delete-fork".into(),
                session_id: fork,
                remove_worktree: false,
            }
        ));
        let deleted = result(&results, "delete-fork").await.unwrap();
        assert!(deleted.receipt().accepted, "{:?}", deleted.receipt());
        // Simulate losing the acceptance before the journal was settled.
        timeout(LIMIT, engine.shutdown()).await.unwrap();
        (token, parent, turn)
    });
    launch(async {
        let (engine, _, client, results) = open(path, &peer);
        let mut branches = Branches::open(path, engine.clone(), client.actions()).unwrap();
        branches.check(&token).unwrap();
        let outcome = result(&results, &token).await.unwrap();
        branches.received(&token, Some(&outcome)).unwrap();
        drop(branches);
        let mut branches = Branches::open(path, engine.clone(), client.actions()).unwrap();
        let checked = branches
            .verify_destination(&token)
            .unwrap()
            .await
            .unwrap()
            .unwrap();
        assert!(!checked.available());
        branches.reconcile(checked).unwrap();
        assert_eq!(engine.subscribe().snapshot.sessions.len(), 1);
        let next = branches
            .start(parent, Intent::Fork { turn_id: turn })
            .unwrap();
        assert_ne!(next, token);
        let outcome = result(&results, &next).await.unwrap();
        branches.received(&next, Some(&outcome)).unwrap();
        let verified = branches
            .verify_destination(&next)
            .unwrap()
            .await
            .unwrap()
            .unwrap();
        assert!(verified.available());
        branches.reconcile(verified).unwrap();
        assert_eq!(engine.subscribe().snapshot.sessions.len(), 2);
        timeout(LIMIT, engine.shutdown()).await.unwrap();
    });
    assert!(calls.is_empty(), "creating a fork must not run the model");
}

#[test]
fn a_failed_engine_commit_is_not_a_confirmed_side_refusal() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path();
    let (peer, calls) = peer();
    launch(async {
        let (engine, _, client, results) = open(path, &peer);
        let (parent, _) = source(&engine, &calls).await;
        let mut branches = Branches::open(path, engine.clone(), client.actions()).unwrap();
        let db = rusqlite::Connection::open_with_flags(
            path.join("profile/history.sqlite3"),
            rusqlite::OpenFlags::SQLITE_OPEN_READ_WRITE,
        )
        .unwrap();
        db.execute_batch("CREATE TRIGGER fail_receipt BEFORE INSERT ON receipts BEGIN SELECT RAISE(ABORT, 'unwritable'); END;").unwrap();
        let token = branches
            .start(
                parent.clone(),
                Intent::SideChat {
                    text: "Keep me".into(),
                },
            )
            .unwrap();
        let outcome = result(&results, &token).await;
        assert!(branches.received(&token, outcome.as_ref().ok()).is_err());
        drop(branches);
        let mut branches = Branches::open(path, engine.clone(), client.actions()).unwrap();
        // An explicit check cannot convert a storage failure into a refusal.
        branches.check(&token).unwrap();
        let checked = result(&results, &token).await;
        assert!(checked.is_err());
        assert!(branches.received(&token, None).is_err());
        assert_eq!(branches.initial_question(&parent).unwrap(), "Keep me");
        assert_eq!(branches.pending()[0].token(), token);
        timeout(LIMIT, engine.shutdown()).await.unwrap();
    });
    assert!(calls.is_empty());
}

#[tokio::test]
async fn a_declined_side_question_is_no_longer_a_restart_candidate() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path();
    let (peer, calls) = peer();
    let (engine, _, client, results) = open(path, &peer);
    let open_log = || Branches::open(path, engine.clone(), client.actions()).unwrap();
    let ask = || Intent::SideChat {
        text: "Private question".into(),
    };
    #[cfg(feature = "driver")]
    {
        // No worker runs until this current-thread task yields. Filling the
        // lane before submission must leave no phantom delivery to check.
        let mut busy = open_log();
        assert!(client.actions().fill_ordinary());
        assert!(busy.start("removed".into(), ask()).is_err());
        assert!(busy.pending().is_empty());
        timeout(LIMIT, async {
            while client.actions().ordinary_full() {
                tokio::task::yield_now().await;
            }
        })
        .await
        .unwrap();
    }
    let mut first = open_log();
    let token = first.start("removed".into(), ask()).unwrap();
    let refused = result(&results, &token).await.unwrap();
    assert!(!refused.receipt().accepted);
    drop(first);
    let mut recovered = open_log();
    assert_eq!(
        recovered.initial_question("removed").unwrap(),
        "Private question"
    );
    recovered.check(&token).unwrap();
    let checked = result(&results, &token).await.unwrap();
    assert_eq!(checked.receipt(), refused.receipt());
    assert!(recovered.received(&token, Some(&checked)).is_err());
    let reopened = open_log();
    assert!(reopened.pending().is_empty());
    assert_eq!(reopened.initial_question("removed").unwrap(), "");
    timeout(LIMIT, engine.shutdown()).await.unwrap();
    assert!(calls.is_empty());
}

#[test]
fn interrupted_local_removal_forgets_only_the_matching_draft_after_reopen() {
    use crate::drafts::{LOCAL, draft_key, session_key};
    use std::fs;

    #[derive(Clone, Copy, PartialEq)]
    enum Reopen {
        Unavailable,
        Locked,
        Restored,
        OlderUpdate,
        OlderInsert,
    }
    use Reopen::*;
    for reopen in [Unavailable, Locked, Restored, OlderUpdate, OlderInsert] {
        let restore = matches!(reopen, Restored | OlderUpdate | OlderInsert);
        let directory = tempfile::tempdir().unwrap();
        let root = directory.path();
        let profile = root.join("profile");
        let history = profile.join("history.sqlite3");
        let (peer, calls) = peer();
        let id = launch(async {
            let (engine, _, client, _) = open(root, &peer);
            let (id, _) = source(&engine, &calls).await;
            client
                .store
                .save(LOCAL, &session_key(&id), &draft("old"))
                .unwrap();
            client
                .store
                .save("other", &session_key(&id), &draft("private"))
                .unwrap();
            client
                .store
                .save(LOCAL, &draft_key("new"), &draft("new"))
                .unwrap();
            engine.shutdown().await;
            id
        });
        let key = session_key(&id);
        let snapshot = root.join("before.sqlite3");
        let deleted = root.join("after.sqlite3");
        assert!(!profile.join("history.sqlite3-wal").exists());
        fs::copy(&history, &snapshot).unwrap();
        launch(async {
            let (engine, _, client, results) = open(root, &peer);
            let lock = rusqlite::Connection::open(profile.join("composer.sqlite3")).unwrap();
            if reopen != OlderInsert {
                lock.execute_batch("BEGIN IMMEDIATE").unwrap();
            }
            assert!(client.actions().send(
                crate::dispatch::Purpose::Other,
                Command::DeleteSession {
                    command_id: "forget".into(),
                    session_id: id.clone(),
                    remove_worktree: false,
                }
            ));
            assert!(result(&results, "forget").await.unwrap().receipt().accepted);
            if reopen == OlderInsert {
                client.session_removed(&id).unwrap();
                assert_eq!(client.store.load(LOCAL, &key).unwrap(), Draft::default());
            } else {
                assert!(client.session_removed(&id).is_err());
                assert_eq!(client.store.load(LOCAL, &key).unwrap(), draft("old"));
            }
            engine.shutdown().await;
        });
        if restore {
            // A later edit under an older history must outlive a stale
            // removal if the user switches back to the deleted history.
            assert!(!profile.join("history.sqlite3-wal").exists());
            fs::rename(&history, &deleted).unwrap();
            fs::rename(&snapshot, &history).unwrap();
            if reopen != Restored {
                // A writer predating the handshake still uses composer v1.
                let store = DraftStore::open(&profile).unwrap();
                store.save(LOCAL, &key, &draft("restore")).unwrap();
                store.save(LOCAL, &key, &draft("restored")).unwrap();
            } else {
                launch(async {
                    let (engine, model, client, _) = open(root, &peer);
                    let open = client.open_editor(Some(&id), &model).unwrap();
                    assert_eq!(open.draft, draft("old"));
                    client.edit(&open.editor, &draft("restored")).unwrap();
                    engine.shutdown().await;
                });
            }
            assert!(!profile.join("history.sqlite3-wal").exists());
            fs::rename(&history, &snapshot).unwrap();
            fs::rename(&deleted, &history).unwrap();
        } else {
            // Editing another Session after a failed open must not revoke
            // cleanup of this one.
            if reopen == Unavailable {
                fs::rename(&history, &deleted).unwrap();
                fs::create_dir(&history).unwrap();
            }
            launch(async {
                let mut store = DraftStore::open(&profile).unwrap();
                let engine = Engine::open(root.into(), Arc::new(peer.clone()), profile.clone());
                let lock = rusqlite::Connection::open(profile.join("composer.sqlite3")).unwrap();
                if reopen == Locked {
                    lock.execute_batch("BEGIN IMMEDIATE").unwrap();
                    assert!(store.recover_local_drafts(&engine).is_err());
                    lock.execute_batch("ROLLBACK").unwrap();
                    let other = session_key("unrelated");
                    store.save(LOCAL, &other, &draft("typing")).unwrap();
                    store.save(LOCAL, &other, &draft("typed")).unwrap();
                } else {
                    assert!(engine.read_settings().is_err());
                    store.recover_local_drafts(&engine).unwrap();
                }
                assert_eq!(store.load(LOCAL, &key).unwrap(), draft("old"));
                engine.shutdown().await;
            });
            if reopen == Unavailable {
                fs::remove_dir(&history).unwrap();
                fs::rename(&deleted, &history).unwrap();
            }
        }
        launch(async {
            let (engine, _, client, _) = open(root, &peer);
            assert!(client.confirmed_missing(&id).unwrap());
            if reopen == Locked {
                assert_eq!(
                    client.store.load(LOCAL, &session_key("unrelated")).unwrap(),
                    draft("typed")
                );
            }
            assert_eq!(client.store.load("other", &key).unwrap(), draft("private"));
            assert_eq!(
                client.store.load(LOCAL, &draft_key("new")).unwrap(),
                draft("new")
            );
            assert_eq!(
                client.store.load(LOCAL, &key).unwrap(),
                if restore {
                    draft("restored")
                } else {
                    Draft::default()
                }
            );
            engine.shutdown().await;
        });
    }
}
