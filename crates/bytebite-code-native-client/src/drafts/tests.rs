use super::*;
use serde_json::json;
use tempfile::tempdir;

fn draft(text: &str) -> Draft {
    Draft {
        text: text.into(),
        ..Default::default()
    }
}

fn send(id: &str, text: &str) -> Command {
    Command::SendMessage {
        command_id: id.into(),
        session_id: "one".into(),
        text: text.into(),
    }
}

fn receipt(command: &Command, accepted: bool) -> CommandReceipt {
    serde_json::from_value(json!({
        "commandId":command.id(), "sessionId":"one", "accepted":accepted
    }))
    .unwrap()
}

#[test]
fn large_edits_keep_trailing_whitespace_and_the_pending_command_across_reopen() {
    let dir = tempdir().unwrap();
    let key = session_key("one");
    let original = send("old", "pending");
    let store = DraftStore::open(dir.path()).unwrap();
    store.save(LOCAL, &key, &draft("pending")).unwrap();
    store.prepare(LOCAL, &key, original.clone()).unwrap();
    drop(store);
    for n in [1980, 2048, 2175, 32768, 2047, 1] {
        let edit = draft(&format!("{}  \n  ", "ş".repeat(n)));
        let store = DraftStore::open(dir.path()).unwrap();
        store.save(LOCAL, &key, &edit).unwrap();
        drop(store);
        let store = DraftStore::open(dir.path()).unwrap();
        assert_eq!(store.load(LOCAL, &key).unwrap(), edit);
        assert_eq!(
            store.pending(LOCAL, &key).unwrap(),
            std::slice::from_ref(&original)
        );
    }
}

#[test]
fn an_unchanged_draft_is_not_written_again() {
    for paired in [false, true] {
        let dir = tempdir().unwrap();
        let key = session_key("one");
        let mut store = DraftStore::open(dir.path()).unwrap();
        let tx = store.transaction().unwrap();
        database::prepare_recovery(&tx).unwrap();
        tx.commit().unwrap();
        store.paired = paired;
        store.save(LOCAL, &key, &draft("words")).unwrap();
        let written = store.db.total_changes();
        store.save(LOCAL, &key, &draft("words")).unwrap();
        assert_eq!(store.db.total_changes(), written);
        store.save(LOCAL, &key, &draft("more words")).unwrap();
        assert!(store.db.total_changes() > written);
        assert_eq!(store.load(LOCAL, &key).unwrap(), draft("more words"));
    }
}

#[test]
fn a_late_receipt_preserves_indent_on_either_side_of_the_newline() {
    for prefix in ["line", "line\n", "line\r\n"] {
        let dir = tempdir().unwrap();
        let key = session_key("one");
        let store = DraftStore::open(dir.path()).unwrap();
        store.save(LOCAL, &key, &draft(prefix)).unwrap();
        let command = store.prepare(LOCAL, &key, send("first", prefix)).unwrap();
        let text = if prefix.ends_with('\n') {
            format!("{prefix}  code")
        } else {
            "line\n  code".into()
        };
        store.save(LOCAL, &key, &draft(&text)).unwrap();
        store.settle(LOCAL, &key, &receipt(&command, true)).unwrap();
        drop(store);
        assert_eq!(
            DraftStore::open(dir.path())
                .unwrap()
                .load(LOCAL, &key)
                .unwrap(),
            draft("  code")
        );
    }
}

#[test]
fn local_retry_preserves_its_observation_and_legacy_attempts_only_recover_receipts() {
    let dir = tempdir().unwrap();
    let key = session_key("one");
    let summary = serde_json::from_value(json!({
        "id":"one", "provider":"test", "providerInstance":"profile","workspace":"/test",
        "title":"session", "latestTurnStatus":"working", "pendingRequests":0,
        "latestModelSelection":{"provider":"test","model":"test"},
        "createdAtMs":0, "lastActivityAtMs":0
    }))
    .unwrap();
    let text = json!({"preview":"field","complete":true,"byteLength":"5","textRef":{"id":"m","revision":"1"}});
    let turn = serde_json::from_value(json!({
        "sessionId":"one","id":"running","position":1,"origin":"user","status":"working","startedAtMs":1,
        "modelProvider":text,"modelId":text,"runtimeMode":text,"itemCount":0,
        "requestCount":0,"noticeCount":0,"planCount":0,
        "hasUnfinishedContent":false,"hasUnfinishedMessageContent":false
    }))
    .unwrap();
    let observed = LocalTarget::message("original", &summary, Some(&turn)).unwrap();
    let store = DraftStore::open(dir.path()).unwrap();
    let op: Command = serde_json::from_value(json!({
        "kind":"queueMessage","sessionId":"one","text":"next","commandId":"first",
        "modelSelection":{"provider":"test","model":"test"}
    }))
    .unwrap();
    store.save(LOCAL, &key, &draft("next")).unwrap();
    assert!(
        store
            .prepare_local(&key, op.clone(), false, None, None)
            .is_err()
    );
    store
        .prepare_local(&key, op.clone(), false, None, Some(observed.clone()))
        .unwrap();
    drop(store);
    let store = DraftStore::open(dir.path()).unwrap();
    let saved = store.retry_local(&key, Mode::Queue, None).unwrap().unwrap();
    assert_eq!(saved.command, op);
    assert_eq!(saved.observed, Some(observed.clone()));
    let now = LocalTarget::message("new", &summary, Some(&turn)).unwrap();
    let repeated = store
        .prepare_local(&key, send("second", "next"), false, None, Some(now))
        .unwrap();
    assert_eq!(repeated.command, op);
    assert_eq!(repeated.observed, Some(observed));
    store.settle(LOCAL, &key, &receipt(&op, false)).unwrap();
    store.prepare(LOCAL, &key, send("old", "next")).unwrap();
    let legacy = store.retry_local(&key, Mode::Send, None).unwrap().unwrap();
    assert_eq!(legacy.observed, Some(LocalTarget::receipt_only()));
}

#[test]
fn only_an_unconfirmed_side_message_can_be_recovered_after_restart() {
    let dir = tempdir().unwrap();
    let key = session_key("one");
    for accepted in [false, true] {
        let mut original = draft("private");
        original.comments.push(ReviewComment::Reply {
            quote: "literal > and\nmore".into(),
            comment: String::new(),
        });
        let command = send(if accepted { "a" } else { "b" }, &original.outgoing_text());
        let store = DraftStore::open(dir.path()).unwrap();
        assert!(
            store
                .prepare_side(&key, &draft("different"), command.clone())
                .is_err()
        );
        assert_eq!(store.load(LOCAL, &key).unwrap(), Draft::default());
        store
            .prepare_side(&key, &original, command.clone())
            .unwrap();
        drop(store);
        let store = DraftStore::open(dir.path()).unwrap();
        assert_eq!(
            store.retry(LOCAL, &key, false).unwrap(),
            Some(command.clone())
        );
        let mut foreign = receipt(&command, accepted);
        foreign.session_id = Some("other".into());
        assert!(store.settle_side(&key, &foreign).is_err());
        assert!(
            store
                .prepare_side(&key, &draft("new"), send("other", "new"))
                .is_err()
        );
        assert_eq!(
            store.pending(LOCAL, &key).unwrap(),
            std::slice::from_ref(&command)
        );
        assert_eq!(
            store
                .settle_side(&key, &receipt(&command, accepted))
                .unwrap(),
            original
        );
        drop(store);
        let store = DraftStore::open(dir.path()).unwrap();
        assert_eq!(store.load(LOCAL, &key).unwrap(), Draft::default());
        assert!(store.pending(LOCAL, &key).unwrap().is_empty());
    }
}

#[test]
fn interrupted_queue_retries_the_same_command_after_restart_and_keeps_later_typing() {
    let dir = tempdir().unwrap();
    let key = session_key("one");
    let original: Command = serde_json::from_value(json!({
        "kind":"queueMessage","commandId":"first","sessionId":"one",
        "text":"Fix this","stoppingTurnId":"turn-1","modelSelection":{"provider":"example","model":"test"}
    })).unwrap();
    {
        let store = DraftStore::open(dir.path()).unwrap();
        store.save(LOCAL, &key, &draft("Fix this")).unwrap();
        assert_eq!(
            store.prepare(LOCAL, &key, original.clone()).unwrap(),
            original
        );
        store
            .save(LOCAL, &key, &draft("Fix this\n\n    and this"))
            .unwrap();
        // Process exits without a receipt.
    }
    let store = DraftStore::open(dir.path()).unwrap();
    let replay = store
        .prepare(LOCAL, &key, send("next", "Fix this\n\n    and this"))
        .unwrap();
    assert_eq!(replay, original);
    store.settle(LOCAL, &key, &receipt(&replay, true)).unwrap();
    assert_eq!(store.load(LOCAL, &key).unwrap().text, "    and this");
    assert!(store.pending(LOCAL, &key).unwrap().is_empty());
    store.save(LOCAL, &key, &draft("Fix this")).unwrap();
    store.settle(LOCAL, &key, &receipt(&replay, true)).unwrap();
    assert_eq!(
        store
            .prepare(LOCAL, &key, send("fresh", "Fix this"))
            .unwrap()
            .id(),
        "fresh"
    );
}

#[test]
fn refused_alternate_keeps_primary_retry_and_a_correction_survives_late_acceptance() {
    let dir = tempdir().unwrap();
    let store = DraftStore::open(dir.path()).unwrap();
    let key = session_key("one");
    store.save(LOCAL, &key, &draft("test")).unwrap();
    let primary = store.prepare(LOCAL, &key, send("1", "test")).unwrap();
    let steer = serde_json::from_value(json!({
        "kind":"steerTurn","commandId":"2","sessionId":"one","expectedTurnId":"turn",
        "expectedProviderInstance":"provider","text":"test"
    }))
    .unwrap();
    let alternate = store.prepare_action(LOCAL, &key, steer, true).unwrap();
    store
        .settle(LOCAL, &key, &receipt(&alternate, false))
        .unwrap();
    assert_eq!(store.pending(LOCAL, &key).unwrap(), vec![primary.clone()]);
    assert_eq!(store.load(LOCAL, &key).unwrap().text, "test");
    store.save(LOCAL, &key, &draft("tests")).unwrap();
    store.settle(LOCAL, &key, &receipt(&primary, true)).unwrap();
    assert_eq!(store.load(LOCAL, &key).unwrap().text, "tests");
}

#[test]
fn failed_first_message_settlement_is_atomic_and_retry_moves_follow_up_once() {
    let dir = tempdir().unwrap();
    let store = DraftStore::open(dir.path()).unwrap();
    let key = draft_key("new");
    let destination = session_key("one");
    let reference = "[[read_session session_id=\"two\"]]";
    store.save(LOCAL, &destination, &draft("Existing")).unwrap();
    store.save(LOCAL, &key, &draft("Start")).unwrap();
    let first = store
        .prepare(
            LOCAL,
            &key,
            Command::StartSession {
                command_id: "opening".into(),
                text: "Start".into(),
                expected_draft_revision: None,
            },
        )
        .unwrap();
    let edited = draft(&format!("Start next\n\n{reference}"));
    store.save(LOCAL, &key, &edited).unwrap();
    store
        .db
        .execute_batch(
            "CREATE TEMP TRIGGER fail BEFORE UPDATE OF attempts ON composer
        BEGIN SELECT RAISE(ABORT,'interrupted'); END;",
        )
        .unwrap();
    assert!(store.settle(LOCAL, &key, &receipt(&first, true)).is_err());
    drop(store);
    let store = DraftStore::open(dir.path()).unwrap();
    assert_eq!(store.load(LOCAL, &destination).unwrap().text, "Existing");
    assert_eq!(store.load(LOCAL, &key).unwrap(), edited);
    assert_eq!(store.pending(LOCAL, &key).unwrap(), vec![first.clone()]);
    for _ in 0..2 {
        store.settle(LOCAL, &key, &receipt(&first, true)).unwrap();
    }
    assert_eq!(store.load(LOCAL, &key).unwrap(), Draft::default());
    assert_eq!(
        store.load(LOCAL, &destination).unwrap().text,
        format!("Existing\n\nnext\n\n{reference}")
    );
}

#[test]
fn later_context_without_new_files_follows_the_first_receipt() {
    let dir = tempdir().unwrap();
    let store = DraftStore::open(dir.path()).unwrap();
    let key = draft_key("new");
    let destination = session_key("one");
    let start = Command::StartSession {
        command_id: "first".into(),
        text: "open".into(),
        expected_draft_revision: None,
    };
    store.save(LOCAL, &key, &draft("open")).unwrap();
    store.prepare(LOCAL, &key, start.clone()).unwrap();
    let mut edited = draft("open");
    edited.comments.push(ReviewComment::Reply {
        quote: "line".into(),
        comment: "explain".into(),
    });
    edited.skills.push(
        serde_json::from_value(json!({
            "providerInstance":"example","workspace":"/test","name":"review","source":"project"
        }))
        .unwrap(),
    );
    store.save(LOCAL, &key, &edited).unwrap();
    let mut prior = draft("keep");
    prior.skills = edited.skills.clone();
    store.save(LOCAL, &destination, &prior).unwrap();
    drop(store);

    let store = DraftStore::open(dir.path()).unwrap();
    let retry = store.retry(LOCAL, &key, false).unwrap();
    assert_eq!(retry, Some(start.clone()));
    for first in [true, false] {
        let Settlement {
            matched_attempt,
            draft: after,
            uncertain,
            keep_editor,
            ..
        } = store.settle(LOCAL, &key, &receipt(&start, true)).unwrap();
        assert_eq!(matched_attempt, first);
        assert!(!keep_editor);
        assert!(!uncertain);
        assert_eq!(after.text, "keep");
        assert_eq!(after.skills, edited.skills);
        assert_eq!(after.comments, edited.comments);
        assert!(after.attachment_ids.is_empty());
    }
    assert_eq!(store.load(LOCAL, &key).unwrap(), Draft::default());
}

#[test]
fn unreadable_destination_keeps_the_exact_retry_until_editor_state_can_be_returned() {
    let dir = tempdir().unwrap();
    let store = DraftStore::open(dir.path()).unwrap();
    let key = draft_key("new");
    let destination = session_key("one");
    store
        .save(LOCAL, &destination, &draft("Separate notes"))
        .unwrap();
    store.save(LOCAL, &key, &draft("Run tests")).unwrap();
    let send = store
        .prepare(
            LOCAL,
            &key,
            Command::StartSession {
                command_id: "original".into(),
                text: "Run tests".into(),
                expected_draft_revision: None,
            },
        )
        .unwrap();
    // Corrupt only the result visible after attempts are removed, inside
    // this transaction. Retiring the id before reading would lose it.
    store
        .db
        .execute_batch(
            "CREATE TEMP TRIGGER interrupt AFTER UPDATE OF attempts ON composer
        BEGIN UPDATE composer SET draft='{' WHERE target != NEW.target; END;",
        )
        .unwrap();
    assert!(store.settle(LOCAL, &key, &receipt(&send, true)).is_err());
    drop(store);
    let store = DraftStore::open(dir.path()).unwrap();
    assert_eq!(
        store.retry(LOCAL, &key, false).unwrap().as_ref(),
        Some(&send)
    );
    let result = store.settle(LOCAL, &key, &receipt(&send, true)).unwrap();
    assert_eq!(result.draft, draft("Separate notes"));
    assert!(!result.uncertain && !result.keep_editor);
    assert_eq!(
        store.composer(LOCAL, &key).unwrap(),
        (Draft::default(), false)
    );
}

#[test]
fn beta_export_preserves_context_and_grant_boundaries_without_resurrecting_cleared_drafts() {
    let dir = tempdir().unwrap();
    let store = DraftStore::open(dir.path()).unwrap();
    let one = session_key("one");
    let two = session_key("two");
    let grant = json!(["a", "h", "d", "g:1"]).to_string();
    let remote = format!("bytebite.remote.{}:", json!(grant));
    let export = json!({
        "sphyrna.composerDrafts.v1":json!({(one.clone()):"old",(two.clone()):"legacy"}).to_string(),
        (format!("sphyrna.composerDraft.v2:{one}")):"current\n\n[[read_session session_id=\"two\"]]",
        (format!("sphyrna.composerSkills.v1:{one}")):json!([{
            "providerInstance":"example","workspace":"/test","name":"review",
            "userInvocationOnly":false,"source":"project"
        }]).to_string(),
        (format!("sphyrna.composerReviewComments.v1:{one}")):json!([
            {"quote":"one\r\ntwo","comment":"explain"},
            {"path":"src/test.rs","layer":"staged","label":"+1","sectionIndex":0,
             "diff":"@@ -0,0 +1,1 @@\n+test","comment":"check"}
        ]).to_string(),
        (format!("{remote}composerDraft.v2:{one}")):"private",
        (format!("{remote}composerPending.v1:{one}")):json!([{
            "commandId":"lost","command":send("lost","private"),"mode":"send","text":"private","attachmentIds":[]
        }]).to_string()
    }).to_string();
    assert_eq!(store.import_beta_for_grants(&export, &[&grant]).unwrap(), 3);
    let local = store.load(LOCAL, &one).unwrap();
    assert_eq!(local.skills[0].name, "review");
    assert_eq!(
        local.outgoing_text(),
        concat!(
            "current\n\n> one\n> two\n\nexplain\n\nReview comments\n\n",
            "```\nsrc/test.rs (staged, section 1, +1)\n    check\n\n@@ -0,0 +1,1 @@\n+test\n```",
            "\n\n[[read_session session_id=\"two\"]]"
        )
    );
    assert_eq!(store.load(LOCAL, &two).unwrap().text, "legacy");
    assert_eq!(store.load(&grant, &one).unwrap().text, "private");
    assert_eq!(
        store.load(&grant.replace("g:1", "g:2"), &one).unwrap(),
        Draft::default()
    );
    assert!(store.pending(LOCAL, &one).unwrap().is_empty());
    let retry = store.prepare(&grant, &one, send("new", "private")).unwrap();
    assert_eq!(retry.id(), "lost");
    store.settle(&grant, &one, &receipt(&retry, true)).unwrap();
    store.save(LOCAL, &two, &draft("edited")).unwrap();
    assert_eq!(store.import_beta_for_grants(&export, &[&grant]).unwrap(), 0);
    assert_eq!(store.load(LOCAL, &two).unwrap().text, "edited");
    assert!(store.pending(&grant, &one).unwrap().is_empty());
    assert_eq!(store.load(&grant, &one).unwrap(), Draft::default());
}

#[test]
fn invalid_cross_session_attempt_rolls_back_the_entire_import() {
    let dir = tempdir().unwrap();
    let store = DraftStore::open(dir.path()).unwrap();
    let first = session_key("one");
    let export = json!({
        (format!("sphyrna.composerDraft.v2:{first}")):"valid",
        (format!("sphyrna.composerPending.v1:{}",session_key("two"))):json!([{
            "commandId":"id","command":send("id","wrong"),"mode":"send","text":"wrong","attachmentIds":[]
        }]).to_string()
    });
    assert!(store.import_beta(&export.to_string()).is_err());
    assert_eq!(store.load(LOCAL, &first).unwrap(), Draft::default());
}

#[test]
fn restored_attachment_refusal_never_falls_back_to_sending_without_the_files() {
    let dir = tempdir().unwrap();
    let key = session_key("one");
    let export = json!({
        (format!("sphyrna.composerDraft.v2:{key}")):"Review",
        (format!("sphyrna.composerPending.v1:{key}")):json!([{
            "commandId":"attached","mode":"send","text":"Review",
            "attachmentIds":["client"],"consumeIds":["client"],
            "command":{"kind":"submitAttachedMessage","commandId":"attached","text":"Review",
                "target":{"kind":"session","sessionId":"one"},"attachmentIds":["host"]}
        }]).to_string()
    });
    let store = DraftStore::open(dir.path()).unwrap();
    store.import_beta(&export.to_string()).unwrap();
    let retry = store.prepare(LOCAL, &key, send("new", "Review")).unwrap();
    assert_eq!(retry.id(), "attached");
    store.settle(LOCAL, &key, &receipt(&retry, false)).unwrap();
    drop(store);
    let store = DraftStore::open(dir.path()).unwrap();
    assert!(store.pending(LOCAL, &key).unwrap().is_empty());
    assert_eq!(store.load(LOCAL, &key).unwrap().attachment_ids, ["client"]);
    assert!(store.prepare(LOCAL, &key, send("again", "Review")).is_err());
    assert_eq!(store.load(LOCAL, &key).unwrap().text, "Review");
}

#[test]
fn a_failed_delivery_write_cannot_authorize_dispatch() {
    let dir = tempdir().unwrap();
    let store = DraftStore::open(dir.path()).unwrap();
    let key = session_key("one");
    store.save(LOCAL, &key, &draft("Keep me")).unwrap();
    store
        .db
        .execute_batch(
            "CREATE TEMP TRIGGER skip BEFORE UPDATE OF attempts ON composer
         BEGIN SELECT RAISE(IGNORE); END;",
        )
        .unwrap();
    assert!(
        store
            .prepare(LOCAL, &key, send("first", "Keep me"))
            .is_err()
    );
    assert!(store.pending(LOCAL, &key).unwrap().is_empty());
    assert_eq!(store.load(LOCAL, &key).unwrap().text, "Keep me");
}

#[test]
fn a_modifier_only_selects_an_offered_alternate_after_a_lost_send() {
    let dir = tempdir().unwrap();
    let store = DraftStore::open(dir.path()).unwrap();
    let key = session_key("one");
    let first = draft("First.");
    let idle = ReceiptHints::default().shortcuts(&first, None, Mode::Send, Mode::Send);
    let (action, alternate) = idle.select(true);
    assert_eq!(action.mode, Mode::Send);
    assert!(!alternate);
    store.save(LOCAL, &key, &first).unwrap();
    store
        .prepare_action(LOCAL, &key, send("a", "First."), alternate)
        .unwrap();
    let hints = store.receipt_hints(&key).unwrap();
    let appended = draft("First. Next");
    assert!(!hints.independent_edit(&appended));
    assert!(hints.independent_edit(&draft("Corrected")));
    assert!(!ReceiptHints::default().independent_edit(&draft("Corrected")));
    let working = hints.shortcuts(&appended, Some("t1"), Mode::Queue, Mode::Queue);
    assert_eq!(
        working.select(true),
        (
            Action {
                mode: Mode::Send,
                checking: true
            },
            false
        )
    );
    assert_eq!(working.select(true), working.select(false));
    // The same rule applies to older records saved with a raw modifier.
    let legacy_key = session_key("legacy");
    store.save(LOCAL, &legacy_key, &first).unwrap();
    let legacy = Command::SendMessage {
        command_id: "legacy-send".into(),
        session_id: "legacy".into(),
        text: first.text.clone(),
    };
    store
        .prepare_action(LOCAL, &legacy_key, legacy, true)
        .unwrap();
    let old = store.receipt_hints(&legacy_key).unwrap().shortcuts(
        &first,
        Some("t1"),
        Mode::Queue,
        Mode::Queue,
    );
    assert_eq!(old, working);
    let steerable = hints.shortcuts(&appended, Some("t1"), Mode::Queue, Mode::Steer);
    assert_eq!(
        steerable.select(true),
        (
            Action {
                mode: Mode::Steer,
                checking: false
            },
            true
        )
    );
    let changed = hints.shortcuts(&draft("Correction"), Some("t1"), Mode::Queue, Mode::Queue);
    assert_eq!(
        changed.select(true),
        (
            Action {
                mode: Mode::Queue,
                checking: false
            },
            false
        )
    );
}

#[test]
fn a_lost_alternate_queue_leaves_primary_steer_available() {
    for swap_before_steer in [false, true] {
        let dir = tempdir().unwrap();
        let store = DraftStore::open(dir.path()).unwrap();
        let key = session_key("one");
        let message = draft("next");
        store.save(LOCAL, &key, &message).unwrap();
        let queue = serde_json::from_value(json!({
            "kind":"queueMessage","sessionId":"one","text":"next","commandId":"first",
            "modelSelection":{"provider":"test","model":"test"}
        }))
        .unwrap();
        store.prepare_action(LOCAL, &key, queue, true).unwrap();
        let keys = store.receipt_hints(&key).unwrap().shortcuts(
            &message,
            Some("t1"),
            Mode::Steer,
            Mode::Queue,
        );
        assert_eq!(
            keys.select(true),
            (
                Action {
                    mode: Mode::Queue,
                    checking: true
                },
                true
            )
        );
        // Changing the preference between attempts can put both commands
        // on the same modifier. The second action must still be fresh Steer.
        let (action, alternate) = if swap_before_steer {
            store
                .receipt_hints(&key)
                .unwrap()
                .shortcuts(&message, Some("t1"), Mode::Queue, Mode::Steer)
                .select(true)
        } else {
            keys.select(false)
        };
        assert_eq!(
            action,
            Action {
                mode: Mode::Steer,
                checking: false
            }
        );
        assert_eq!(alternate, swap_before_steer);
        let steer = Command::SteerTurn {
            command_id: "second".into(),
            session_id: "one".into(),
            expected_turn_id: "t1".into(),
            expected_provider_instance: "provider".into(),
            text: message.text.clone(),
            skills: None,
        };
        let actual = store
            .prepare_action(LOCAL, &key, steer.clone(), alternate)
            .unwrap();
        assert_eq!(actual, steer);

        let hints = store.receipt_hints(&key).unwrap();
        for (primary, modified) in [(Mode::Queue, Mode::Steer), (Mode::Steer, Mode::Queue)] {
            let keys = hints.shortcuts(&message, Some("t1"), primary, modified);
            let mut ids = Vec::new();
            for modifier in [false, true] {
                let (action, binding) = keys.select(modifier);
                assert!(action.checking);
                assert_eq!(binding, modifier);
                ids.push(
                    store
                        .retry_local(&key, action.mode, Some("t1"))
                        .unwrap()
                        .unwrap()
                        .command
                        .id()
                        .to_owned(),
                );
            }
            if swap_before_steer && primary == Mode::Queue {
                assert_eq!(ids, ["first", "second"]);
            } else {
                assert_eq!(ids, ["second", "first"]);
            }
        }
    }
}

#[test]
fn a_saved_steer_is_bound_to_its_own_turn_even_on_the_primary_shortcut() {
    for alternate in [false, true] {
        let dir = tempdir().unwrap();
        let store = DraftStore::open(dir.path()).unwrap();
        let key = session_key("one");
        let message = draft("First.");
        let steer = |id: &str, turn: &str| Command::SteerTurn {
            command_id: id.into(),
            session_id: "one".into(),
            expected_turn_id: turn.into(),
            expected_provider_instance: "provider".into(),
            text: message.text.clone(),
            skills: None,
        };
        store.save(LOCAL, &key, &message).unwrap();
        let first = steer("a", "t1");
        store
            .prepare_action(LOCAL, &key, first.clone(), alternate)
            .unwrap();
        let hints = store.receipt_hints(&key).unwrap();
        let settled = hints.shortcuts(&message, Some("t1"), Mode::Send, Mode::Send);
        assert_eq!(
            settled.select(alternate).0,
            Action {
                mode: Mode::Steer,
                checking: true
            }
        );
        assert_eq!(
            store
                .retry_local(&key, Mode::Steer, Some("t1"))
                .unwrap()
                .unwrap()
                .command,
            first
        );
        assert!(
            store
                .retry_local(&key, Mode::Steer, Some("t2"))
                .unwrap()
                .is_none()
        );
        let (normal, other) = if alternate {
            (Mode::Queue, Mode::Steer)
        } else {
            (Mode::Steer, Mode::Queue)
        };
        // Switching preferences while the same Turn works must not turn
        // a press on the unresolved Steer binding into a new paid Queue.
        let switched = hints.shortcuts(&message, Some("t1"), other, normal);
        assert_eq!(
            switched.select(alternate).0,
            Action {
                mode: Mode::Steer,
                checking: true
            }
        );
        let next = hints.shortcuts(&message, Some("t2"), normal, other);
        assert_eq!(
            next.select(alternate).0,
            Action {
                mode: Mode::Steer,
                checking: false
            }
        );
        let prepared = store
            .prepare_local(
                &key,
                steer("b", "t2"),
                alternate,
                Some(Edit::Stored(&message, Some("t2"))),
                Some(LocalTarget::receipt_only()),
            )
            .unwrap();
        assert_eq!(prepared.command, steer("b", "t2"));
        assert!(prepared.admission.is_some());
    }
}

#[test]
fn primary_retry_keeps_its_identity_when_the_provider_becomes_steerable() {
    let dir = tempdir().unwrap();
    let store = DraftStore::open(dir.path()).unwrap();
    let key = session_key("one");
    store
        .save(LOCAL, &key, &draft("accepted without a receipt"))
        .unwrap();
    let first = store
        .prepare(LOCAL, &key, send("original", "accepted without a receipt"))
        .unwrap();
    let steering = Command::SteerTurn {
        command_id: "new".into(),
        session_id: "one".into(),
        expected_turn_id: "later".into(),
        expected_provider_instance: "default".into(),
        text: "accepted without a receipt".into(),
        skills: None,
    };
    assert_eq!(store.prepare(LOCAL, &key, steering).unwrap(), first);
    assert_eq!(store.pending(LOCAL, &key).unwrap(), vec![first]);
}

#[test]
fn failed_fork_replaces_only_the_verified_handles_without_losing_later_edits() {
    use bytebite_code_contracts::AttachedMessageTarget;
    let dir = tempdir().unwrap();
    let key = session_key("one");
    let store = DraftStore::open(dir.path()).unwrap();
    let mut message = draft("inherited");
    message.attachment_ids = vec!["file-a".into(), "file-b".into()];
    let command = Command::SubmitAttachedMessage {
        command_id: "fork-start".into(),
        target: AttachedMessageTarget::Session {
            session_id: "one".into(),
        },
        attachment_ids: message.attachment_ids.clone(),
        text: message.text.clone(),
        skills: None,
    };
    store.save(LOCAL, &key, &message).unwrap();
    store.prepare(LOCAL, &key, command.clone()).unwrap();
    message.text = "new wording".into();
    message.attachment_ids = vec!["file-c".into(), "file-a".into()];
    store.save(LOCAL, &key, &message).unwrap();
    let handles = [
        ("file-a".into(), "copy-a".into()),
        ("file-b".into(), "copy-b".into()),
    ];
    assert!(
        store
            .restore_failed_fork(&key, "unrelated", &handles)
            .is_err()
    );
    assert!(
        store
            .restore_failed_fork(&key, command.id(), &handles[1..])
            .is_err()
    );
    assert_eq!(store.pending(LOCAL, &key).unwrap(), vec![command.clone()]);
    assert_eq!(store.load(LOCAL, &key).unwrap(), message);
    let saved = store
        .restore_failed_fork(&key, command.id(), &handles)
        .unwrap();
    drop(store);
    let reopened = DraftStore::open(dir.path()).unwrap();
    assert_eq!(reopened.load(LOCAL, &key).unwrap(), saved);
    assert!(reopened.pending(LOCAL, &key).unwrap().is_empty());
    assert_eq!(saved.text, "new wording");
    assert_eq!(saved.attachment_ids, vec!["file-c", "copy-a"]);
    assert!(
        reopened
            .restore_failed_fork(&key, command.id(), &handles)
            .is_err()
    );
}

#[tokio::test]
async fn engine_restart_keeps_only_attachments_owned_by_the_saved_local_draft() {
    use bytebite_code_codex::CodexProvider;
    use bytebite_code_engine::{Engine, ProviderRegistry};
    use std::sync::Arc;
    let tmp = tempfile::tempdir().unwrap();
    let root = bytebite_code_contracts::path_spelling::canonical(tmp.path()).unwrap();
    let provider = || {
        ProviderRegistry::new(
            "default",
            Arc::new(CodexProvider::new(root.join("unused-scripted-provider"))),
        )
        .unwrap()
    };
    let key = draft_key("new");
    let (saved, other) = {
        let engine = Engine::open_with_managed_workspaces(root.clone(), provider(), root.clone());
        let file = |name| {
            engine
                .prepare_message_attachment_bytes(None, name, "aGVsbG8=")
                .unwrap()
                .id
        };
        let saved = file("work note.txt");
        let abandoned = file("discard.txt");
        let store = DraftStore::open(&root).unwrap();
        let mut value = draft("later");
        value.attachment_ids = vec![saved.clone()];
        store.save(LOCAL, &key, &value).unwrap();
        (saved, abandoned)
    };
    {
        let mut retained = attachments::retained(&root).unwrap();
        retained.insert((Some("wrong-session".into()), other.clone()));
        let engine = Engine::open_with_managed_drafts(
            root.clone(),
            provider(),
            root.clone(),
            None,
            &retained,
        );
        assert_eq!(
            engine.draft_attachment_metadata(None, &saved).unwrap().name,
            "work note.txt"
        );
        assert!(engine.read_draft_attachment(None, &saved).is_ok());
        assert!(engine.read_draft_attachment(None, &other).is_err());
        assert!(
            engine
                .draft_attachment_metadata(Some("wrong-session"), &saved)
                .is_err()
        );
    }
    let engine = Engine::open_with_managed_workspaces(root.clone(), provider(), root.clone());
    assert!(engine.read_draft_attachment(None, &saved).is_err());
}

#[test]
fn corrected_draft_never_replays_unconfirmed_text_and_consumed_files_stay_consumed() {
    use bytebite_code_contracts::AttachedMessageTarget;
    let dir = tempdir().unwrap();
    let key = session_key("one");
    let store = DraftStore::open(dir.path()).unwrap();
    let mut original = draft("one");
    original.attachment_ids = vec!["used".into()];
    let op = Command::SubmitAttachedMessage {
        command_id: "sent".into(),
        target: AttachedMessageTarget::Session {
            session_id: "one".into(),
        },
        text: original.text.clone(),
        attachment_ids: original.attachment_ids.clone(),
        skills: None,
    };
    store.save(LOCAL, &key, &original).unwrap();
    store.prepare(LOCAL, &key, op.clone()).unwrap();
    let mut corrected = draft("two");
    corrected.attachment_ids = vec!["new".into(), "used".into()];
    store.save(LOCAL, &key, &corrected).unwrap();
    drop(store);
    let store = DraftStore::open(dir.path()).unwrap();
    assert!(store.retry(LOCAL, &key, false).unwrap().is_none());
    store.settle(LOCAL, &key, &receipt(&op, true)).unwrap();
    drop(store);
    let saved = DraftStore::open(dir.path())
        .unwrap()
        .load(LOCAL, &key)
        .unwrap();
    assert_eq!(saved.text, "two");
    assert_eq!(saved.attachment_ids, ["new"]);
}

#[test]
fn a_new_file_added_after_an_unconfirmed_send_stays_visible_with_later_words() {
    for (with_file, follow_up) in [(false, ""), (false, "Follow up"), (true, "Follow up")] {
        let dir = tempdir().unwrap();
        let key = draft_key("new");
        let store = DraftStore::open(dir.path()).unwrap();
        let mut draft_a = draft("Review");
        let submission = if with_file {
            draft_a.attachment_ids.push("first".into());
            Command::SubmitAttachedMessage {
                command_id: "original".into(),
                target: bytebite_code_contracts::AttachedMessageTarget::Draft {
                    expected_draft_revision: None,
                },
                text: draft_a.text.clone(),
                attachment_ids: draft_a.attachment_ids.clone(),
                skills: None,
            }
        } else {
            Command::StartSession {
                command_id: "original".into(),
                expected_draft_revision: None,
                text: draft_a.text.clone(),
            }
        };
        store.save(LOCAL, &key, &draft_a).unwrap();
        let sent = store.prepare(LOCAL, &key, submission).unwrap();
        draft_a.append_text(follow_up);
        draft_a.attachment_ids.push("later".into());
        draft_a.comments.push(ReviewComment::Reply {
            quote: "line".into(),
            comment: "explain".into(),
        });
        store.save(LOCAL, &key, &draft_a).unwrap();
        drop(store);
        let store = DraftStore::open(dir.path()).unwrap();
        if with_file {
            assert!(store.retry_local(&key, Mode::Send, None).unwrap().is_none());
        }
        let editor = store.settle(LOCAL, &key, &receipt(&sent, true)).unwrap();
        assert!(editor.keep_editor && !editor.uncertain);
        assert_eq!(editor.draft.text, follow_up);
        assert_eq!(editor.draft.attachment_ids, ["later"]);
        assert_eq!(editor.draft.comments, draft_a.comments);
        drop(store);
        let store = DraftStore::open(dir.path()).unwrap();
        assert_eq!(store.load(LOCAL, &key).unwrap(), editor.draft);
        assert_eq!(
            store.load(LOCAL, &session_key("one")).unwrap(),
            Draft::default()
        );
    }
}

#[test]
fn removing_a_chip_preserves_the_pending_host_receipt_after_restart() {
    let dir = tempdir().unwrap();
    let key = session_key("one");
    let export = json!({
        (format!("sphyrna.composerDraft.v2:{key}")):"Review",
        (format!("sphyrna.composerPending.v1:{key}")):json!([{
            "commandId":"op","mode":"send","text":"Review","attachmentIds":["client"],
            "consumeIds":["client"],"command":{"kind":"submitAttachedMessage","commandId":"op",
            "text":"Review","target":{"kind":"session","sessionId":"one"},"attachmentIds":["host"]}
        }]).to_string()
    });
    let store = DraftStore::open(dir.path()).unwrap();
    store.import_beta(&export.to_string()).unwrap();
    store.save(LOCAL, &key, &draft("Corrected")).unwrap();
    drop(store);
    let retained = attachments::retained(dir.path()).unwrap();
    assert!(retained.contains(&(Some("one".into()), "host".into())));
    let store = DraftStore::open(dir.path()).unwrap();
    assert!(store.retry_local(&key, Mode::Send, None).unwrap().is_none());
    let original = store
        .pending_journal(&key)
        .unwrap()
        .commands(&key)
        .unwrap()
        .remove(0);
    assert_eq!(original.id(), "op");
    let result = store
        .settle(LOCAL, &key, &receipt(&original, true))
        .unwrap();
    assert_eq!(result.draft, draft("Corrected"));
    assert!(!result.uncertain);
}

#[test]
fn imported_fork_maps_host_copies_to_client_handles() {
    let dir = tempdir().unwrap();
    let key = session_key("one");
    let export = json!({
        (format!("sphyrna.composerDraft.v2:{key}")):"Review",
        (format!("sphyrna.composerPending.v1:{key}")):json!([{
            "commandId":"op","mode":"send","text":"Review","attachmentIds":["client"],
            "consumeIds":["client"],"command":{"kind":"submitAttachedMessage","commandId":"op",
            "text":"Review","target":{"kind":"session","sessionId":"one"},"attachmentIds":["host"]}
        }]).to_string()
    });
    let store = DraftStore::open(dir.path()).unwrap();
    store.import_beta(&export.to_string()).unwrap();
    let mut edited = store.load(LOCAL, &key).unwrap();
    edited.text = "Edit".into();
    store.save(LOCAL, &key, &edited).unwrap();
    let restored = store
        .restore_failed_fork(&key, "op", &[("host".into(), "prepared".into())])
        .unwrap();
    assert_eq!(restored.text, "Edit");
    assert_eq!(restored.attachment_ids, ["prepared"]);
    assert!(store.pending(LOCAL, &key).unwrap().is_empty());
}

#[test]
fn interrupted_sqlite_write_recovers_the_last_committed_composer_before_cleanup() {
    const CHILD: &str = "BYTEBITE_TEST_INTERRUPTED_COMPOSER";
    if let Some(dir) = std::env::var_os(CHILD) {
        // Force dirty pages into the log before the transaction ends.
        let db = rusqlite::Connection::open_with_flags(
            std::path::Path::new(&dir).join("composer.sqlite3"),
            rusqlite::OpenFlags::SQLITE_OPEN_READ_WRITE | rusqlite::OpenFlags::SQLITE_OPEN_NOFOLLOW,
        )
        .unwrap();
        db.execute_batch(
            "PRAGMA cache_size=2; PRAGMA cache_spill=ON; BEGIN IMMEDIATE;
            UPDATE composer SET draft=hex(zeroblob(1048576)),attempts='[]' WHERE scope='';",
        )
        .unwrap();
        std::process::exit(23);
    }
    let dir = tempdir().unwrap();
    let store = DraftStore::open(dir.path()).unwrap();
    let key = draft_key("new");
    let mut saved = draft("preserve");
    saved.attachment_ids = vec!["a".into()];
    store.save(LOCAL, &key, &saved).unwrap();
    let session = session_key("one");
    store.save(LOCAL, &session, &draft("previous")).unwrap();
    let op = store
        .prepare(LOCAL, &session, send("op", "previous"))
        .unwrap();
    drop(store);
    let child=std::process::Command::new(std::env::current_exe().unwrap())
        .args(["--exact","drafts::tests::interrupted_sqlite_write_recovers_the_last_committed_composer_before_cleanup"])
        .env(CHILD,dir.path().canonicalize().unwrap()).output().unwrap();
    assert_eq!(
        child.status.code(),
        Some(23),
        "{}\n{}",
        String::from_utf8_lossy(&child.stdout),
        String::from_utf8_lossy(&child.stderr)
    );
    assert!(dir.path().join("composer.sqlite3-wal").exists());
    for _ in 0..2 {
        assert!(
            attachments::retained(dir.path())
                .unwrap()
                .contains(&(None, "a".into()))
        );
        let store = DraftStore::open(dir.path()).unwrap();
        assert_eq!(store.load(LOCAL, &key).unwrap(), saved);
        assert_eq!(
            store.pending(LOCAL, &session).unwrap(),
            std::slice::from_ref(&op)
        );
    }
}

#[test]
fn failed_admission_restores_older_actions_and_never_forgets_a_retry() {
    let dir = tempdir().unwrap();
    let key = session_key("one");
    let store = DraftStore::open(dir.path()).unwrap();
    let prepare = |op| {
        store
            .prepare_local(&key, op, false, None, Some(LocalTarget::receipt_only()))
            .unwrap()
    };
    store.save(LOCAL, &key, &draft("A")).unwrap();
    let first = prepare(send("a", "A"));
    assert!(!store.not_dispatched(&key, "a", first.admission).unwrap());
    assert_eq!(store.composer(LOCAL, &key).unwrap(), (draft("A"), false));
    let prior = prepare(send("prior", "A"));
    store.save(LOCAL, &key, &draft("B")).unwrap();
    let next = prepare(send("next", "B"));
    assert!(store.not_dispatched(&key, "next", next.admission).unwrap());
    assert_eq!(
        store.pending(LOCAL, &key).unwrap(),
        std::slice::from_ref(&prior.command)
    );
    assert_eq!(store.load(LOCAL, &key).unwrap(), draft("B"));
    store.save(LOCAL, &key, &draft("A")).unwrap();
    let retry = prepare(send("retry", "A"));
    assert_eq!(retry.command, prior.command);
    assert!(
        store
            .not_dispatched(&key, retry.command.id(), retry.admission)
            .unwrap()
    );
    drop(store);
    assert_eq!(
        DraftStore::open(dir.path())
            .unwrap()
            .pending(LOCAL, &key)
            .unwrap(),
        [prior.command]
    );
}

#[test]
fn a_removed_chip_is_released_only_when_its_last_delivery_retires() {
    for rejected in [false, true] {
        let dir = tempdir().unwrap();
        let store = DraftStore::open(dir.path()).unwrap();
        let key = draft_key("new");
        let mut sent = draft("review");
        sent.attachment_ids = vec!["removed".into(), "kept".into()];
        let op = Command::SubmitAttachedMessage {
            command_id: "pending".into(),
            target: bytebite_code_contracts::AttachedMessageTarget::Draft {
                expected_draft_revision: None,
            },
            text: sent.text.clone(),
            attachment_ids: sent.attachment_ids.clone(),
            skills: None,
        };
        store.save(LOCAL, &key, &sent).unwrap();
        store
            .prepare_local(&key, op.clone(), false, None, None)
            .unwrap();
        sent.attachment_ids.push("unrelated".into());
        store.save(LOCAL, &key, &sent).unwrap();
        let (next, unrelated) = store.remove_chip(&key, &sent, 2).unwrap();
        assert_eq!(unrelated.as_deref(), Some("unrelated"));
        assert!(store.remove_chip(&key, &sent, 0).is_err());
        let (updated, held) = store.remove_chip(&key, &next, 0).unwrap();
        assert!(held.is_none());
        sent = updated;
        let release = if rejected {
            store
                .settle(LOCAL, &key, &receipt(&op, false))
                .unwrap()
                .unclaimed
        } else {
            store.release_unclaimed(&key, op.id()).unwrap().1
        };
        assert_eq!(release, ["removed"]);
        assert_eq!(store.load(LOCAL, &key).unwrap(), sent);
    }
}

#[test]
fn checking_a_corrected_first_message_never_replaces_the_active_draft() {
    use bytebite_code_contracts::AttachedMessageTarget;
    for accepted in [true, false] {
        let dir = tempdir().unwrap();
        let key = draft_key("new");
        let store = DraftStore::open(dir.path()).unwrap();
        let mut original = draft("Send A");
        original.attachment_ids = vec!["file".into()];
        let attached = |id: &str, text: &str, attachment_ids| Command::SubmitAttachedMessage {
            command_id: id.into(),
            target: AttachedMessageTarget::Draft {
                expected_draft_revision: None,
            },
            text: text.into(),
            attachment_ids,
            skills: None,
        };
        let op = attached("pending", &original.text, original.attachment_ids.clone());
        store.save(LOCAL, &key, &original).unwrap();
        store
            .prepare_local(&key, op.clone(), false, None, None)
            .unwrap();
        let mut corrected = draft("Corrected B");
        corrected.attachment_ids = vec!["second".into(), "file".into()];
        store.save(LOCAL, &key, &corrected).unwrap();
        store
            .save(LOCAL, &session_key("one"), &draft("Separate"))
            .unwrap();
        drop(store);
        let store = DraftStore::open(dir.path()).unwrap();
        assert!(store.retry_local(&key, Mode::Send, None).unwrap().is_none());
        let proposal = attached("new", &corrected.text, corrected.attachment_ids.clone());
        assert!(
            store
                .prepare_local(&key, proposal.clone(), false, None, None)
                .is_err()
        );
        assert_eq!(
            store
                .pending_journal(&key)
                .unwrap()
                .commands(&key)
                .unwrap()
                .remove(0),
            op
        );
        if accepted {
            let editor = store.settle(LOCAL, &key, &receipt(&op, true)).unwrap();
            corrected.attachment_ids.pop();
            assert!(editor.keep_editor && !editor.uncertain);
            assert_eq!(editor.draft, corrected);
        } else {
            assert!(store.release_unclaimed(&key, "wrong").is_err());
            assert!(!store.release_unclaimed(&key, op.id()).unwrap().0);
            assert_eq!(
                store.composer(LOCAL, &key).unwrap(),
                (corrected.clone(), false)
            );
            assert_eq!(
                store
                    .prepare_local(&key, proposal.clone(), false, None, None)
                    .unwrap()
                    .command,
                proposal
            );
        }
        assert_eq!(
            store.load(LOCAL, &session_key("one")).unwrap(),
            draft("Separate")
        );
        assert_eq!(store.load(LOCAL, &key).unwrap(), corrected);
    }
}

#[test]
fn correcting_an_unconfirmed_message_preserves_both_receipts_after_restart() {
    let dir = tempdir().unwrap();
    let key = session_key("one");
    let store = DraftStore::open(dir.path()).unwrap();
    store.save(LOCAL, &key, &draft("first")).unwrap();
    let first = store.prepare(LOCAL, &key, send("old", "first")).unwrap();
    store.save(LOCAL, &key, &draft("corrected")).unwrap();
    let corrected = store
        .prepare(LOCAL, &key, send("new", "corrected"))
        .unwrap();
    drop(store);
    let store = DraftStore::open(dir.path()).unwrap();
    assert_eq!(
        store.pending(LOCAL, &key).unwrap(),
        [first.clone(), corrected.clone()]
    );
    let late = store.settle(LOCAL, &key, &receipt(&first, true)).unwrap();
    assert!(late.matched_attempt && late.uncertain);
    assert_eq!(late.draft, draft("corrected"));
    assert_eq!(
        store.pending(LOCAL, &key).unwrap(),
        std::slice::from_ref(&corrected)
    );
    let settled = store
        .settle(LOCAL, &key, &receipt(&corrected, true))
        .unwrap();
    assert!(settled.matched_attempt && !settled.uncertain);
    assert_eq!(settled.draft, Draft::default());
}

#[test]
fn a_correction_protects_retyped_text_even_if_both_receipts_were_lost() {
    let key = session_key("one");
    for newer_first in [false, true] {
        let dir = tempdir().unwrap();
        let store = DraftStore::open(dir.path()).unwrap();
        let issue = |id, text| {
            store.save(LOCAL, &key, &draft(text)).unwrap();
            store.prepare(LOCAL, &key, send(id, text)).unwrap()
        };
        let old = issue("first", "review");
        let new = issue("correction", "replace");
        let retyped = draft("review this new change");
        store.save(LOCAL, &key, &retyped).unwrap();
        let (first, last) = if newer_first {
            (&new, &old)
        } else {
            (&old, &new)
        };
        let settled = store.settle(LOCAL, &key, &receipt(first, true)).unwrap();
        assert!(settled.uncertain);
        assert_eq!(settled.draft, retyped);
        drop(store);
        let store = DraftStore::open(dir.path()).unwrap();
        let settled = store.settle(LOCAL, &key, &receipt(last, true)).unwrap();
        assert!(!settled.uncertain);
        assert_eq!(settled.draft, retyped);
        assert_eq!(store.load(LOCAL, &key).unwrap(), retyped);
    }
}

#[test]
fn a_late_alternate_receipt_cannot_consume_the_same_text_typed_again() {
    let dir = tempdir().unwrap();
    let key = session_key("one");
    let store = DraftStore::open(dir.path()).unwrap();
    let edited = draft("review");
    store.save(LOCAL, &key, &edited).unwrap();
    let queue = serde_json::from_value(json!({
        "kind":"queueMessage","commandId":"queue","sessionId":"one","text":"review",
        "modelSelection":{"provider":"example","model":"test"}
    }))
    .unwrap();
    let queue = store.prepare_action(LOCAL, &key, queue, true).unwrap();
    let steer = serde_json::from_value(json!({
        "kind":"steerTurn","commandId":"steer","sessionId":"one","expectedTurnId":"turn",
        "expectedProviderInstance":"provider","text":"review"
    }))
    .unwrap();
    let steer = store.prepare_action(LOCAL, &key, steer, false).unwrap();
    let resolved = store.settle(LOCAL, &key, &receipt(&steer, true)).unwrap();
    assert_eq!(resolved.draft, Draft::default());
    store.save(LOCAL, &key, &edited).unwrap();
    drop(store);
    let store = DraftStore::open(dir.path()).unwrap();
    assert_eq!(
        store.pending(LOCAL, &key).unwrap(),
        std::slice::from_ref(&queue)
    );
    assert!(store.retry(LOCAL, &key, true).unwrap().is_none());
    let late = store.settle(LOCAL, &key, &receipt(&queue, true)).unwrap();
    assert!(late.matched_attempt && !late.uncertain);
    assert_eq!(late.draft, edited);
    drop(store);
    assert_eq!(
        DraftStore::open(dir.path())
            .unwrap()
            .load(LOCAL, &key)
            .unwrap(),
        edited
    );
}
