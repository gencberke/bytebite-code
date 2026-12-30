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
        assert!(client.actions().send(Command::DeleteSession {
            command_id: "delete-fork".into(),
            session_id: fork,
            remove_worktree: false,
        }));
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
