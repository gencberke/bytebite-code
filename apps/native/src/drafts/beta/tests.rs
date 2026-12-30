use super::{DraftStore, LOCAL};
use crate::drafts::{Draft, session_key};
use serde_json::json;
use tempfile::tempdir;

#[test]
fn grant_checked_rehearsal_preserves_a_fork_and_delivery_without_replay() {
    let dir = tempdir().unwrap();
    let scope = json!(["acct", "host", "device", "grant:\"1"]).to_string();
    let root = format!("bytebite.remote.{}:", json!(scope));
    let point = json!(["s", "turn"]).to_string();
    let key = session_key("s");
    let ticket = format!("{root}fork.v1:{point}");
    let mut export = json!({
        (format!("sphyrna.composerDraft.v2:{key}")):"local",
        (format!("{root}composerDraft.v2:{key}")):"Review\n\nLater",
        (format!("{root}composerPending.v1:{key}")):json!([{
            "commandId":"delivery","mode":"send","text":"Review","attachmentIds":["client"],
            "consumeIds":["client"],"command":{"kind":"submitAttachedMessage","commandId":"delivery",
            "text":"Review","target":{"kind":"session","sessionId":"s"},"attachmentIds":["host-file"]}
        }]).to_string(),
        (ticket.clone()):json!({"intentId":"fork_1","revision":"reviewed"}).to_string()
    });
    let bytes = export.to_string();
    {
        let store = DraftStore::open(dir.path()).unwrap();
        assert!(store.import_beta(&bytes).is_err());
        assert!(
            store
                .import_beta_for_grants(&bytes, &[&scope.replace("grant", "replacement")])
                .is_err()
        );
        assert_eq!(store.load(LOCAL, &key).unwrap(), Draft::default());
        assert_eq!(store.import_beta_for_grants(&bytes, &[&scope]).unwrap(), 3);
    }
    let store = DraftStore::open(dir.path()).unwrap();
    assert_eq!(store.import_beta_for_grants(&bytes, &[&scope]).unwrap(), 0);
    assert_eq!(store.load(LOCAL, &key).unwrap().text, "local");
    assert!(store.pending(LOCAL, &key).unwrap().is_empty());
    let remote = store.load(&scope, &key).unwrap();
    assert_eq!(remote.text, "Review\n\nLater");
    assert_eq!(remote.attachment_ids, ["client"]);
    assert_eq!(store.pending(&scope, &key).unwrap()[0].id(), "delivery");
    export[&ticket] = json!(json!({"intentId":"replacement","revision":"later"}).to_string());
    assert!(
        store
            .import_beta_for_grants(&export.to_string(), &[&scope])
            .is_err()
    );
    let saved: (String, String) = store
        .db
        .query_row(
            "SELECT intent,revision FROM beta_forks_v1 WHERE scope=? AND point=?",
            [&scope, &point],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .unwrap();
    assert_eq!(saved, ("fork_1".into(), "reviewed".into()));
}

#[test]
fn damaged_context_or_future_version_cannot_turn_into_text_only_work() {
    let dir = tempdir().unwrap();
    let store = DraftStore::open(dir.path()).unwrap();
    let key = session_key("s");
    for (field, body) in [
        ("composerSkills.v1", "[{}]"),
        (
            "composerReviewComments.v1",
            r#"[{"quote":"  ","comment":"bad"}]"#,
        ),
        ("composerPending.v2", "[]"),
        ("composerDraft.v3", "future"),
    ] {
        let export = json!({
            (format!("sphyrna.composerDraft.v2:{key}")):"text",
            (format!("sphyrna.{field}:{key}")):body
        });
        assert!(store.import_beta(&export.to_string()).is_err());
        assert_eq!(store.load(LOCAL, &key).unwrap(), Draft::default());
    }
}

#[test]
fn duplicate_or_oversized_values_and_noncanonical_scopes_are_rejected() {
    let dir = tempdir().unwrap();
    let store = DraftStore::open(dir.path()).unwrap();
    let key = session_key("s");
    let name = json!(format!("sphyrna.composerDraft.v2:{key}"));
    assert!(
        store
            .import_beta(&format!(r#"{{{name}:"a",{name}:"b"}}"#))
            .is_err()
    );
    let large = format!("[{}null]", "null,".repeat(40_000));
    let oversized = json!({(format!("sphyrna.composerSkills.v1:{key}")):large});
    assert!(store.import_beta(&oversized.to_string()).is_err());
    for scope in [
        "",
        r#"["a","h","d"]"#,
        r#"["a", "h","d","g"]"#,
        r#"["a","h","d",""]"#,
    ] {
        let export =
            json!({(format!("bytebite.remote.{}:composerDraft.v2:{key}",json!(scope))):"private"});
        assert!(
            store
                .import_beta_for_grants(&export.to_string(), &[scope])
                .is_err()
        );
    }
    assert_eq!(store.load(LOCAL, &key).unwrap(), Draft::default());
}

#[test]
fn a_wrong_delivery_target_rolls_back_the_fork_reservation_too() {
    let dir = tempdir().unwrap();
    let store = DraftStore::open(dir.path()).unwrap();
    let scope = json!(["acct", "host", "device", "grant"]).to_string();
    let root = format!("bytebite.remote.{}:", json!(scope));
    let point = json!(["s", "t"]).to_string();
    let key = session_key("s");
    let rejected = json!({
        (format!("{root}fork.v1:{point}")):json!({"intentId":"bad","revision":"one"}).to_string(),
        (format!("{root}composerPending.v1:{key}")):json!([{
            "commandId":"id","mode":"send","text":"hello","attachmentIds":[],
            "command":{"kind":"sendMessage","commandId":"id","text":"hello","sessionId":"other"}
        }]).to_string()
    });
    assert!(
        store
            .import_beta_for_grants(&rejected.to_string(), &[&scope])
            .is_err()
    );
    let corrected = json!({
        (format!("{root}fork.v1:{point}")):json!({"intentId":"valid","revision":"two"}).to_string()
    });
    assert_eq!(
        store
            .import_beta_for_grants(&corrected.to_string(), &[&scope])
            .unwrap(),
        1
    );
    assert!(store.pending(&scope, &key).unwrap().is_empty());
}

fn profile(scope: &str) -> serde_json::Value {
    let root = format!("bytebite.remote.{}:", json!(scope));
    let key = session_key("s");
    let point = json!(["s", "turn"]).to_string();
    json!({
        "version":1, "transferId":"rehearsal-1", "localStorage":{
            "sphyrna.composerDrafts.v1":json!({(key.clone()):"legacy"}).to_string(),
            (format!("sphyrna.composerDraft.v2:{key}")):"local",
            (format!("sphyrna.composerSkills.v1:{key}")):json!([{
                "providerInstance":"example","workspace":"/synthetic","name":"review",
                "userInvocationOnly":false,"source":"project"
            }]).to_string(),
            (format!("sphyrna.composerReviewComments.v1:{key}")):json!([
                {"quote":"before","comment":"why"}
            ]).to_string(),
            (format!("{root}composerDraft.v2:{key}")):"remote",
            (format!("{root}composerPending.v1:{key}")):json!([{
                "commandId":"send_1","mode":"send","text":"remote","attachmentIds":[],
                "command":{"kind":"sendMessage","commandId":"send_1","text":"remote","sessionId":"s"}
            }]).to_string(),
            (format!("{root}fork.v1:{point}")):json!({"intentId":"fork_1","revision":"reviewed"}).to_string(),
            (format!("bytebite.remote.sidebar.{scope}")):json!({"view":"activity","cards":{"layout":"compact"}}).to_string(),
            "bytebite.lastProject":"p",
            "bytebite.projectModel.p":json!({"instance":"demo","model":"test"}).to_string(),
            "bytebite.activityFilters":json!({"filters":{"date":["today"]}}).to_string(),
            "sphyrna.windowLayout.v1.sidebar":"320",
            "bytebite.appUpdateChannel":"beta",
            "unrelated":"ignored"
        }
    })
}

#[test]
fn interrupted_profile_transfer_retries_without_touching_prior_profile_or_history() {
    let source = tempdir().unwrap();
    let destination = tempdir().unwrap();
    let scope = json!(["a", "h", "d", "g"]).to_string();
    let key = session_key("s");
    let json = profile(&scope).to_string();
    let export = source.path().join("export.json");
    let history = source.path().join("history.sqlite3");
    std::fs::write(&export, &json).unwrap();
    let prior = rusqlite::Connection::open(&history).unwrap();
    prior
        .execute_batch(
            "CREATE TABLE history(message TEXT); INSERT INTO history VALUES('original');",
        )
        .unwrap();
    drop(prior);
    let original = std::fs::read(&history).unwrap();
    {
        let store = DraftStore::open(destination.path()).unwrap();
        // Fail the second composer insert after preferences, fork and local draft.
        store
            .db
            .execute_batch(
                "CREATE TEMP TRIGGER interrupt BEFORE INSERT ON composer
            WHEN NEW.scope<>'' BEGIN SELECT RAISE(ABORT,'interrupted transfer'); END;",
            )
            .unwrap();
        let failure = store.import_beta_profile(&json, &[&scope]).unwrap_err();
        assert!(failure.contains("interrupted transfer"), "{failure}");
    }
    {
        let store = DraftStore::open(destination.path()).unwrap();
        assert_eq!(store.load(LOCAL, &key).unwrap(), Draft::default());
        assert!(
            store
                .beta_preference(LOCAL, "bytebite.appUpdateChannel", &[])
                .unwrap()
                .is_none()
        );
        assert_eq!(store.import_beta_profile(&json, &[&scope]).unwrap(), 9);
    }
    let store = DraftStore::open(destination.path()).unwrap();
    assert_eq!(store.import_beta_profile(&json, &[&scope]).unwrap(), 0);
    let local = store.load(LOCAL, &key).unwrap();
    assert_eq!(local.skills[0].name, "review");
    assert_eq!(local.outgoing_text(), "local\n\n> before\n\nwhy");
    assert_eq!(
        store.retry(&scope, &key, false).unwrap().unwrap().id(),
        "send_1"
    );
    assert!(store.pending(LOCAL, &key).unwrap().is_empty());
    let fork: (String, String) = store
        .db
        .query_row(
            "SELECT intent,revision FROM beta_forks_v1 WHERE scope=? AND point=?",
            [&scope, &json!(["s", "turn"]).to_string()],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .unwrap();
    assert_eq!(fork, ("fork_1".into(), "reviewed".into()));
    for name in [
        "bytebite.appUpdateChannel",
        "bytebite.lastProject",
        "bytebite.projectModel.p",
        "bytebite.activityFilters",
        "sphyrna.windowLayout.v1.sidebar",
    ] {
        assert_eq!(
            store.beta_preference(LOCAL, name, &[]).unwrap().as_deref(),
            profile(&scope)["localStorage"][name].as_str()
        );
    }
    assert_eq!(
        store.beta_preference(LOCAL, "unrelated", &[]).unwrap(),
        None
    );
    drop(store);
    // Roll back by discarding just the isolated destination, then reopen the old data.
    destination.close().unwrap();
    assert_eq!(std::fs::read_to_string(export).unwrap(), json);
    assert_eq!(std::fs::read(&history).unwrap(), original);
    let prior =
        rusqlite::Connection::open_with_flags(history, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY)
            .unwrap();
    assert_eq!(
        prior
            .query_row("SELECT message FROM history", [], |r| r.get::<_, String>(0))
            .unwrap(),
        "original"
    );
}

#[test]
fn revoked_pairing_loses_sidebar_fork_and_retry_but_other_pairing_and_local_survive() {
    let dir = tempdir().unwrap();
    let scope = json!(["a", "h", "d", "old"]).to_string();
    let other = json!(["a", "h", "d", "new"]).to_string();
    let key = session_key("s");
    let mut input = profile(&scope);
    input["localStorage"][format!("bytebite.remote.{}:composerDraft.v2:{key}", json!(other))] =
        json!("other");
    let bytes = input.to_string();
    let store = DraftStore::open(dir.path()).unwrap();
    let grants = [scope.as_str(), other.as_str()];
    store.import_beta_profile(&bytes, &grants).unwrap();
    assert!(store.beta_preference(&scope, "sidebar", &[&other]).is_err());
    assert!(
        store
            .beta_preference(&scope, "sidebar", &grants)
            .unwrap()
            .unwrap()
            .contains("compact")
    );
    assert!(store.revoke_beta_grant(LOCAL).is_err());
    store.revoke_beta_grant(&scope).unwrap();
    drop(store);
    let store = DraftStore::open(dir.path()).unwrap();
    assert!(store.import_beta_profile(&bytes, &[&other]).is_err());
    assert_eq!(store.import_beta_profile(&bytes, &grants).unwrap(), 0);
    assert!(
        store
            .import_beta_for_grants(&input["localStorage"].to_string(), &grants)
            .is_err()
    );
    assert_eq!(
        store.beta_preference(&scope, "sidebar", &grants).unwrap(),
        None
    );
    assert_eq!(store.load(&scope, &key).unwrap(), Draft::default());
    assert!(store.pending(&scope, &key).unwrap().is_empty());
    assert_eq!(
        store
            .db
            .query_row(
                "SELECT count(*) FROM beta_forks_v1 WHERE scope=?",
                [&scope],
                |r| r.get::<_, i64>(0)
            )
            .unwrap(),
        0
    );
    assert_eq!(store.load(&other, &key).unwrap().text, "other");
    assert_eq!(store.load(LOCAL, &key).unwrap().text, "local");
}

#[test]
fn profile_rejects_unverified_sidebar_unknown_version_and_destination_collisions() {
    let dir = tempdir().unwrap();
    let store = DraftStore::open(dir.path()).unwrap();
    let scope = json!(["a", "h", "d", "g"]).to_string();
    let sidebar = json!({"version":1,"transferId":"a","localStorage":{
        (format!("bytebite.remote.sidebar.{scope}")):"{}"
    }});
    assert!(
        store
            .import_beta_profile(&sidebar.to_string(), &[])
            .is_err()
    );
    let mut input = profile(&scope);
    input["version"] = json!(2);
    assert!(
        store
            .import_beta_profile(&input.to_string(), &[&scope])
            .is_err()
    );
    input["version"] = json!(1);
    input["localStorage"]["bytebite.appUpdateChannel"] = json!("preview");
    assert!(
        store
            .import_beta_profile(&input.to_string(), &[&scope])
            .is_err()
    );
    input["localStorage"]["bytebite.appUpdateChannel"] = json!("stable");
    store
        .import_beta_profile(&input.to_string(), &[&scope])
        .unwrap();
    assert!(
        store
            .import_beta_profile(&profile(&scope).to_string(), &[&scope])
            .is_err()
    );
    input["transferId"] = json!("b");
    assert!(
        store
            .import_beta_profile(&input.to_string(), &[&scope])
            .is_err()
    );
    assert_eq!(
        store
            .beta_preference(LOCAL, "bytebite.appUpdateChannel", &[])
            .unwrap()
            .as_deref(),
        Some("stable")
    );
    let other = tempdir().unwrap();
    let store = DraftStore::open(other.path()).unwrap();
    store
        .save(LOCAL, &session_key("s"), &Draft::default())
        .unwrap();
    assert!(
        store
            .import_beta_profile(&input.to_string(), &[&scope])
            .is_err()
    );
    assert_eq!(
        store.load(LOCAL, &session_key("s")).unwrap(),
        Draft::default()
    );
}

#[test]
fn process_exit_before_profile_commit_recovers_the_same_transfer_and_pending_ids() {
    use std::{
        env, fs,
        process::{Command, Stdio},
        thread,
        time::{Duration, Instant},
    };

    const CHILD: &str = "BYTEBITE_TEST_BETA_TRANSFER_EXIT";
    const PREFIX: &str = "bytebite-beta-exit-";
    const EXIT: i32 = 37;
    let scope = json!(["a", "h", "d", "g"]).to_string();
    let key = session_key("s");
    let mut payload = profile(&scope);
    // Enough overflow pages to force a real write to the main database.
    let body = "saved work\n".repeat(32_768);
    payload["localStorage"][format!("sphyrna.composerDraft.v2:{key}")] = json!(body);
    let bytes = payload.to_string();

    if let Some(marker) = env::var_os(CHILD) {
        // The marker is only a basename. Never accept a target path from the environment.
        let root = env::current_dir().unwrap().canonicalize().unwrap();
        assert_eq!(
            root.parent().unwrap(),
            env::temp_dir().canonicalize().unwrap()
        );
        assert_eq!(root.file_name().unwrap(), marker.as_os_str());
        assert!(marker.to_string_lossy().starts_with(PREFIX));
        let destination = root.join("candidate");
        fs::create_dir(&destination).unwrap();
        let store = DraftStore::open(&destination).unwrap();
        store
            .db
            .execute_batch(
                "PRAGMA journal_mode=DELETE; PRAGMA cache_size=4; PRAGMA cache_spill=ON;",
            )
            .unwrap();
        let tx = store.transaction().unwrap();
        assert_eq!(
            DraftStore::stage_profile(&tx, &bytes, &[&scope]).unwrap(),
            9
        );
        tx.cache_flush().unwrap();
        // Terminate with the transaction still live. No Drop, rollback or connection close.
        std::process::exit(EXIT);
    }

    let root = tempfile::Builder::new().prefix(PREFIX).tempdir().unwrap();
    let source = root.path().join("prior");
    fs::create_dir(&source).unwrap();
    let export = source.join("export.json");
    fs::write(&export, bytes.as_bytes()).unwrap();
    let history = source.join("history.sqlite3");
    let prior = rusqlite::Connection::open(&history).unwrap();
    prior
        .execute_batch(
            "CREATE TABLE history(message TEXT); INSERT INTO history VALUES('original');",
        )
        .unwrap();
    drop(prior);
    let original = fs::read(&history).unwrap();

    let mut child = Command::new(env::current_exe().unwrap())
        .arg("--exact")
        .arg("drafts::beta::tests::process_exit_before_profile_commit_recovers_the_same_transfer_and_pending_ids")
        .arg("--nocapture")
        .current_dir(root.path())
        .env(CHILD, root.path().file_name().unwrap())
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .spawn()
        .unwrap();
    let deadline = Instant::now() + Duration::from_secs(20);
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) if Instant::now() < deadline => thread::sleep(Duration::from_millis(20)),
            result => {
                let _ = child.kill();
                let _ = child.wait();
                panic!("Interrupted transfer child failed to finish: {result:?}");
            }
        }
    };
    assert_eq!(status.code(), Some(EXIT));
    let destination = root.path().join("candidate");
    assert!(
        fs::metadata(destination.join("composer.sqlite3-journal"))
            .unwrap()
            .len()
            > 512
    );
    assert!(
        fs::metadata(destination.join("composer.sqlite3"))
            .unwrap()
            .len()
            > body.len() as u64 / 2
    );
    let unchanged = || {
        assert_eq!(fs::read(&history).unwrap(), original);
        assert_eq!(fs::read(&export).unwrap(), bytes.as_bytes());
    };
    unchanged();
    let replacement = json!(["a", "h", "d", "replacement"]).to_string();
    let retry = fs::read_to_string(&export).unwrap();
    {
        let store = DraftStore::open(&destination).unwrap();
        assert_eq!(store.load(LOCAL, &key).unwrap(), Draft::default());
        assert!(store.pending(&scope, &key).unwrap().is_empty());
        assert_eq!(
            store
                .beta_preference(LOCAL, "bytebite.appUpdateChannel", &[])
                .unwrap(),
            None
        );
        assert!(store.import_beta_profile(&retry, &[&replacement]).is_err());
        assert_eq!(store.import_beta_profile(&retry, &[&scope]).unwrap(), 9);
    }
    let store = DraftStore::open(&destination).unwrap();
    assert_eq!(store.import_beta_profile(&retry, &[&scope]).unwrap(), 0);
    assert_eq!(store.load(LOCAL, &key).unwrap().text, body);
    assert_eq!(
        store
            .beta_preference(LOCAL, "bytebite.appUpdateChannel", &[])
            .unwrap()
            .as_deref(),
        Some("beta")
    );
    assert_eq!(store.load(&replacement, &key).unwrap(), Draft::default());
    assert!(store.pending(&replacement, &key).unwrap().is_empty());
    assert!(store.pending(LOCAL, &key).unwrap().is_empty());
    assert_eq!(store.pending(&scope, &key).unwrap().len(), 1);
    assert_eq!(
        store.retry(&scope, &key, false).unwrap().unwrap().id(),
        "send_1"
    );
    let fork: (String, String, String, String) = store
        .db
        .query_row(
            "SELECT scope,point,intent,revision FROM beta_forks_v1",
            [],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?)),
        )
        .unwrap();
    assert_eq!(
        fork,
        (
            scope,
            json!(["s", "turn"]).to_string(),
            "fork_1".into(),
            "reviewed".into()
        )
    );
    drop(store);
    fs::remove_dir_all(&destination).unwrap();
    unchanged();
}

#[cfg(feature = "acceptance")]
#[test]
fn rehearsal_publishes_native_choices_once_and_rechecks_each_pairing() {
    use bytebite_code_contracts::{Setting, SettingsSnapshot};
    use std::fs;
    let root = tempdir().unwrap();
    let scope = json!(["account", "host", "device", "grant"]).to_string();
    let grants = [scope.as_str()];
    let mut input = profile(&scope);
    let values = &mut input["localStorage"];
    values["bytebite.draftProject"] = json!("edited");
    values["bytebite.foldedGroups"] = json!(json!(["p", null]).to_string());
    values["sphyrna.windowLayout.v1.workspace"] = json!("643");
    values["sphyrna.windowLayout.v1.collapsed"] = json!("true");
    let bytes = input.to_string();
    let path = crate::host::Host::rehearse_beta_profile(&root, &bytes, &grants).unwrap();
    let db = rusqlite::Connection::open(path.join("projects.sqlite3")).unwrap();
    let read = |sql| db.query_row(sql, [], |r| r.get::<_, String>(0)).unwrap();
    assert_eq!(read("SELECT project FROM recent WHERE slot=0"), "p");
    assert_eq!(read("SELECT project FROM recent WHERE slot=1"), "edited");
    assert_eq!(
        read("SELECT instance||':'||model FROM defaults WHERE project='p'"),
        "demo:test"
    );
    let filters = fs::read_to_string(path.join("activity-filters.json")).unwrap();
    assert_eq!(
        crate::activity::ActivityFilters::from_storage_json(&filters).date,
        ["today"]
    );
    let layout = path.join("window-layout.json");
    let saved: serde_json::Value = serde_json::from_slice(&fs::read(&layout).unwrap()).unwrap();
    assert_eq!(
        saved,
        json!({"sidebar":false,"sidebar_width":320.0,"panel_width":643.0,
        "collapsed":["projects:p","projects:recents"]})
    );
    let store = DraftStore::open(&path).unwrap();
    let empty = SettingsSnapshot {
        sequence: 3,
        settings: vec![],
    };
    let active = store.beta_settings(LOCAL, &[], &empty).unwrap();
    assert_eq!(active.settings[0].key, "bytebite.appUpdateChannel");
    assert_eq!(active.settings[0].value, "beta");
    let newer = SettingsSnapshot {
        sequence: 4,
        settings: vec![Setting {
            key: "bytebite.appUpdateChannel".into(),
            value: json!("stable"),
        }],
    };
    assert_eq!(store.beta_settings(LOCAL, &[], &newer).unwrap(), newer);
    let remote = store.beta_settings(&scope, &grants, &empty).unwrap();
    assert_eq!(remote.settings[0].key, crate::activity::SIDEBAR_SETTING_KEY);
    assert_eq!(remote.settings[0].value["view"], "activity");
    assert!(store.beta_settings(&scope, &[], &empty).is_err());
    store.revoke_beta_grant(&scope).unwrap();
    db.execute("DELETE FROM defaults", []).unwrap();
    fs::write(&layout, r#"{"sidebar":true}"#).unwrap();
    assert!(crate::host::Host::rehearse_beta_profile(&root, &bytes, &[]).is_err());
    assert_eq!(
        crate::host::Host::rehearse_beta_profile(&root, &bytes, &grants).unwrap(),
        path
    );
    assert_eq!(store.beta_settings(&scope, &grants, &empty).unwrap(), empty);
    assert_eq!(read("SELECT CAST(count(*) AS TEXT) FROM defaults"), "0");
    assert_eq!(fs::read_to_string(layout).unwrap(), r#"{"sidebar":true}"#);
    input["transferId"] = json!("another");
    assert!(crate::host::Host::rehearse_beta_profile(&root, &input.to_string(), &grants).is_err());
    drop(store);
    drop(db);
    root.close().unwrap();
    assert!(!path.exists());
}

#[cfg(feature = "acceptance")]
#[test]
fn unpublished_rehearsal_failure_leaves_no_partial_candidate_or_source_edits() {
    use std::fs;
    let root = tempdir().unwrap();
    let scope = json!(["account", "host", "device", "grant"]).to_string();
    let grants = [scope.as_str()];
    let mut input = profile(&scope);
    // Valid archive, too large for the native filter reader. Fail after the
    // composer transaction commits and before publishing the directory.
    input["localStorage"]["bytebite.activityFilters"] =
        json!(json!({"filters":{"project":["x".repeat(1024 * 1024)]}}).to_string());
    let invalid = input.to_string();
    let source = root.path().join("export.json");
    fs::write(&source, &invalid).unwrap();
    let failure = crate::host::Host::rehearse_beta_profile(&root, &invalid, &grants).unwrap_err();
    assert!(failure.contains("native reader"), "{failure}");
    assert!(!root.path().join("candidate").exists());
    let bytes = profile(&scope).to_string();
    let path = crate::host::Host::rehearse_beta_profile(&root, &bytes, &grants).unwrap();
    assert_eq!(
        DraftStore::open(&path)
            .unwrap()
            .load(LOCAL, &session_key("s"))
            .unwrap()
            .text,
        "local"
    );
    assert_eq!(fs::read_to_string(source).unwrap(), invalid);
}
