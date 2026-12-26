use super::*;
use bytebite_code_contracts::{
    RemoteDirectorySnapshot as Snapshot, RemoteProofPurpose as Purpose, RemoteScope as Scope,
};
use iroh::SecretKey;

const ORIGIN: &str = "https://bytebite.test";
const PASSWORD: &str = "synthetic test password";

fn open(root: &tempfile::TempDir) -> Directory {
    Directory::open(&root.path().join("private"), ORIGIN).unwrap()
}
fn call(db: &Directory, token: &str, call: Call) -> Result<Reply> {
    db.handle(
        IpAddr::from([127, 0, 0, 1]),
        (!token.is_empty()).then_some(token),
        call,
    )
}
fn denied(reply: Result<Reply>, expected: Error) {
    assert_eq!(reply.err(), Some(expected));
}

fn register(db: &Directory, user: &str) -> (String, String, String) {
    let Reply::Account {
        account_id,
        token,
        recovery_code: Some(code),
    } = call(
        db,
        "",
        Call::Register {
            username: user.into(),
            password: PASSWORD.into(),
        },
    )
    .unwrap()
    else {
        panic!()
    };
    (account_id, token, code)
}

fn login(db: &Directory, user: &str) -> String {
    let Reply::Account { token, .. } = call(
        db,
        "",
        Call::Login {
            username: user.into(),
            password: PASSWORD.into(),
        },
    )
    .unwrap() else {
        panic!()
    };
    token
}

fn challenge(
    db: &Directory,
    token: &str,
    account: &str,
    key: &SecretKey,
    role: Role,
) -> Result<Call> {
    let Reply::Challenge { challenge } = call(
        db,
        token,
        Call::Challenge {
            account_id: account.into(),
            endpoint_id: key.public().to_string(),
            role,
            purpose: if token.is_empty() {
                Purpose::Renew
            } else {
                Purpose::Enroll
            },
        },
    )?
    else {
        panic!()
    };
    let signature = hex::encode(key.sign(challenge.as_bytes()).to_bytes());
    Ok(Call::Prove {
        challenge,
        signature,
        label: "Controller".into(),
        device_kind: None,
    })
}

fn prove(db: &Directory, token: &str, account: &str, key: &SecretKey, role: Role) -> String {
    let proof = challenge(db, token, account, key, role).unwrap();
    let Reply::Session { token: session, .. } = call(db, token, proof.clone()).unwrap() else {
        panic!()
    };
    denied(call(db, token, proof), Error::Expired);
    session
}

fn invite(db: &Directory, host: &str) -> Call {
    let Reply::Invitation { code, .. } = call(db, host, Call::Invite).unwrap() else {
        panic!()
    };
    Call::Redeem {
        code,
        scopes: vec![Scope::Read, Scope::FileRead],
    }
}

fn state(db: &Directory, token: &str) -> Snapshot {
    let Reply::Snapshot { snapshot } = call(db, token, Call::Sync).unwrap() else {
        panic!()
    };
    snapshot
}

fn allowed(db: &Directory, key: &SecretKey) -> bool {
    let db = db.lock().unwrap();
    let id = key.public().to_string();
    let owner: String = db
        .query_row("SELECT account FROM devices WHERE endpoint=?", [&id], |r| {
            r.get(0)
        })
        .unwrap();
    assert!(!relay::admitted(&db, "different-account", &id, now()));
    relay::admitted(&db, &owner, &id, now())
}

#[test]
fn isolation_denial_scope_reduction_and_revocation() {
    let root = tempfile::tempdir().unwrap();
    let db = open(&root);
    let (account, token, _) = register(&db, "alpha");
    let host_key = SecretKey::generate();
    let host = prove(&db, &token, &account, &host_key, Role::Host);
    let client_key = SecretKey::generate();
    let client = prove(
        &db,
        &login(&db, "alpha"),
        &account,
        &client_key,
        Role::Client,
    );
    let (other, other_token, _) = register(&db, "beta");
    let outsider = prove(
        &db,
        &other_token,
        &other,
        &SecretKey::generate(),
        Role::Client,
    );
    assert_eq!(state(&db, &outsider).devices.len(), 1);
    denied(
        call(
            &db,
            &outsider,
            Call::Suspend {
                endpoint_id: host_key.public().to_string(),
            },
        ),
        Error::Forbidden,
    );
    denied(call(&db, &client, Call::Invite), Error::Forbidden);
    denied(
        challenge(&db, &client, &account, &SecretKey::generate(), Role::Host).map(|_| Reply::Ok),
        Error::Forbidden,
    );
    assert!(!allowed(&db, &client_key));
    let invitation = invite(&db, &host);
    denied(call(&db, &outsider, invitation.clone()), Error::Expired);
    let Reply::Pending { request } = call(&db, &client, invitation.clone()).unwrap() else {
        panic!()
    };
    denied(call(&db, &client, invitation), Error::Expired);
    assert_eq!(state(&db, &host).pending[0].digits, request.digits);
    assert!(!allowed(&db, &client_key));
    let deny = Call::Decide {
        request_id: request.request_id,
        approve: false,
        scopes: vec![],
    };
    denied(call(&db, &client, deny.clone()), Error::Forbidden);
    call(&db, &host, deny.clone()).unwrap();
    denied(call(&db, &host, deny), Error::Expired);
    assert!(state(&db, &client).bindings.is_empty());
    let Reply::Pending { request } = call(&db, &client, invite(&db, &host)).unwrap() else {
        panic!()
    };
    let approve = |scopes| Call::Decide {
        request_id: request.request_id.clone(),
        approve: true,
        scopes,
    };
    denied(
        call(&db, &host, approve(vec![Scope::Read, Scope::Terminal])),
        Error::Forbidden,
    );
    call(&db, &host, approve(vec![Scope::Read])).unwrap();
    let snapshot = state(&db, &client);
    assert!(snapshot.bindings[0].active);
    assert_eq!(snapshot.bindings[0].scopes, [Scope::Read]);
    assert!(allowed(&db, &client_key));
    let revoke = Call::Revoke {
        client_id: client_key.public().to_string(),
    };
    denied(call(&db, &client, revoke.clone()), Error::Forbidden);
    call(&db, &host, revoke).unwrap();
    assert!(!allowed(&db, &client_key));
    assert!(state(&db, &client).bindings.is_empty());
    call(
        &db,
        &host,
        Call::Suspend {
            endpoint_id: client_key.public().to_string(),
        },
    )
    .unwrap();
    denied(call(&db, &client, Call::Sync), Error::Unauthorized);
    assert!(matches!(
        challenge(&db, "", &account, &client_key, Role::Client),
        Err(Error::Forbidden)
    ));
    let fresh = login(&db, "alpha");
    let retry = challenge(&db, &fresh, &account, &client_key, Role::Client).unwrap();
    denied(call(&db, &fresh, retry), Error::Forbidden);
}

#[test]
fn expiry_restart_renewal_and_logout_fail_closed() {
    let root = tempfile::tempdir().unwrap();
    let db = open(&root);
    let (account, token, _) = register(&db, "alpha");
    let key = SecretKey::generate();
    let host = prove(&db, &token, &account, &key, Role::Host);
    let client_key = SecretKey::generate();
    let client = prove(
        &db,
        &login(&db, "alpha"),
        &account,
        &client_key,
        Role::Client,
    );
    let stale = invite(&db, &host);
    db.lock()
        .unwrap()
        .execute("UPDATE invitations SET expires=0", [])
        .unwrap();
    denied(call(&db, &client, stale), Error::Expired);
    let Reply::Pending { request } = call(&db, &client, invite(&db, &host)).unwrap() else {
        panic!()
    };
    call(
        &db,
        &host,
        Call::Decide {
            request_id: request.request_id,
            approve: true,
            scopes: vec![Scope::Read],
        },
    )
    .unwrap();
    let stale = challenge(&db, "", &account, &key, Role::Host).unwrap();
    db.lock()
        .unwrap()
        .execute("UPDATE challenges SET expires=0", [])
        .unwrap();
    denied(call(&db, "", stale), Error::Expired);
    db.lock()
        .unwrap()
        .execute(
            "UPDATE leases SET expires=0 WHERE endpoint=?",
            [client_key.public().to_string()],
        )
        .unwrap();
    assert!(!allowed(&db, &client_key));
    assert!(!state(&db, &host).bindings[0].active);
    denied(call(&db, &client, Call::Sync), Error::Unauthorized);
    let prior = prove(&db, "", &account, &key, Role::Host);
    assert!(!state(&db, &host).bindings[0].active);
    drop(db);
    let db = open(&root);
    denied(call(&db, &prior, Call::Sync), Error::Unauthorized);
    assert!(!allowed(&db, &key));
    let host = prove(&db, "", &account, &key, Role::Host);
    assert!(!state(&db, &host).bindings[0].active);
    prove(&db, "", &account, &client_key, Role::Client);
    assert!(state(&db, &host).bindings[0].active);
    let stale = challenge(&db, "", &account, &key, Role::Host).unwrap();
    call(&db, &host, Call::Logout).unwrap();
    denied(call(&db, "", stale), Error::Expired);
    assert!(!allowed(&db, &key));
    assert!(!allowed(&db, &client_key));
    assert!(matches!(
        challenge(&db, "", &account, &key, Role::Host),
        Err(Error::Unauthorized)
    ));
}

#[test]
fn recovery_replaces_secrets_and_stops_existing_keys() {
    let root = tempfile::tempdir().unwrap();
    let db = open(&root);
    let (account, token, code) = register(&db, "test");
    let key = SecretKey::generate();
    let host = prove(&db, &token, &account, &key, Role::Host);
    let recover = Call::Recover {
        username: "test".into(),
        recovery_code: code.clone(),
        new_password: "new synthetic password".into(),
    };
    let Reply::Account {
        recovery_code: Some(replacement),
        ..
    } = call(&db, "", recover.clone()).unwrap()
    else {
        panic!()
    };
    assert_ne!(replacement, code);
    denied(call(&db, "", recover), Error::Unauthorized);
    denied(
        call(
            &db,
            "",
            Call::Login {
                username: "test".into(),
                password: PASSWORD.into(),
            },
        ),
        Error::Unauthorized,
    );
    denied(call(&db, &host, Call::Sync), Error::Unauthorized);
    assert!(!allowed(&db, &key));
    assert!(matches!(
        challenge(&db, "", &account, &key, Role::Host),
        Err(Error::Forbidden)
    ));
}

#[test]
fn wrong_key_consumes_challenge_and_preferences_require_current_revision() {
    let root = tempfile::tempdir().unwrap();
    let db = open(&root);
    let (account, token, _) = register(&db, "example");
    let key = SecretKey::generate();
    let proof = challenge(&db, &token, &account, &key, Role::Host).unwrap();
    let mut fake = proof.clone();
    if let Call::Prove {
        challenge,
        signature,
        ..
    } = &mut fake
    {
        *signature = hex::encode(SecretKey::generate().sign(challenge.as_bytes()).to_bytes())
    }
    denied(call(&db, &token, fake), Error::Unauthorized);
    denied(call(&db, &token, proof), Error::Expired);
    let host = prove(&db, &token, &account, &key, Role::Host);
    let change = Call::Preferences {
        version: 0,
        language: "tr".into(),
        theme: "dark".into(),
    };
    call(&db, &host, change.clone()).unwrap();
    denied(call(&db, &host, change), Error::Conflict);
    assert_eq!(state(&db, &host).language, "tr");
}

#[test]
fn rate_limit_and_browser_origin_fail_closed() {
    use axum::http::{HeaderMap, HeaderValue};
    let mut limits = Limits::default();
    limits.take("ip".into(), 1, 100).unwrap();
    assert_eq!(limits.take("ip".into(), 1, 200), Err(Error::RateLimited));
    limits.take("ip".into(), 1, 60100).unwrap();
    let mut h = HeaderMap::new();
    h.insert("host", HeaderValue::from_static("bytebite.test"));
    assert!(web::valid_headers(&h, ORIGIN));
    h.insert("origin", HeaderValue::from_static("https://evil.test"));
    assert!(!web::valid_headers(&h, ORIGIN));
    h.insert("origin", HeaderValue::from_static(ORIGIN));
    h.insert("host", HeaderValue::from_static("evil.test"));
    assert!(!web::valid_headers(&h, ORIGIN));
}

#[test]
fn forgetting_a_suspended_device_releases_capacity_but_never_revives_its_key() {
    let root = tempfile::tempdir().unwrap();
    let db = open(&root);
    let (account, token, _) = register(&db, "new-account");
    let host = prove(&db, &token, &account, &SecretKey::generate(), Role::Host);
    let snapshot = state(&db, &host);
    assert_eq!(snapshot.username, "new-account");
    assert_eq!(snapshot.devices.len(), 1);
    assert!(snapshot.pending.is_empty() && snapshot.bindings.is_empty());
    let old = SecretKey::generate();
    let endpoint_id = old.public().to_string();
    prove(
        &db,
        &login(&db, "new-account"),
        &account,
        &old,
        Role::Client,
    );
    // Fill unused slots without repeating password hashes or network-style sign-ins.
    {
        let connection = db.lock().unwrap();
        for _ in 2..32 {
            connection.execute("INSERT INTO devices(account,endpoint,host,label,last_seen) VALUES(?,?,0,'existing',0)",params![account,SecretKey::generate().public().to_string()]).unwrap();
        }
    }
    let next = SecretKey::generate();
    let token = login(&db, "new-account");
    let attempt = challenge(&db, &token, &account, &next, Role::Client).unwrap();
    denied(call(&db, &token, attempt), Error::RateLimited);
    call(
        &db,
        &host,
        Call::Suspend {
            endpoint_id: endpoint_id.clone(),
        },
    )
    .unwrap();
    call(
        &db,
        &host,
        Call::Forget {
            endpoint_id: endpoint_id.clone(),
        },
    )
    .unwrap();
    assert_eq!(state(&db, &host).devices.len(), 31);
    let replacement = prove(&db, &token, &account, &next, Role::Client);
    let snapshot = state(&db, &replacement);
    assert_eq!(snapshot.devices.len(), 32);
    assert!(
        !snapshot
            .devices
            .iter()
            .any(|d| d.endpoint_id == endpoint_id)
    );
    assert!(matches!(
        challenge(&db, "", &account, &old, Role::Client),
        Err(Error::Forbidden)
    ));
}

#[test]
fn renewal_keeps_live_activity_exact_without_writing_the_main_database() {
    let root = tempfile::tempdir().unwrap();
    let directory = open(&root);
    let (account, token, _) = register(&directory, "presence");
    let key = SecretKey::generate();
    prove(&directory, &token, &account, &key, Role::Host);
    let db = Connection::open(root.path().join("private/directory.sqlite3")).unwrap();
    let version = || {
        db.query_row("PRAGMA data_version", [], |r| r.get::<_, i64>(0))
            .unwrap()
    };
    let durable = || {
        db.query_row("SELECT last_seen FROM devices", [], |r| r.get::<_, u64>(0))
            .unwrap()
    };
    let previous = now() - 60_000;
    db.execute("UPDATE devices SET last_seen=?", [previous])
        .unwrap();
    let before = version();
    let latest = prove(&directory, "", &account, &key, Role::Host);
    let seen = state(&directory, &latest).devices[0].last_seen_ms;
    assert!(seen > previous);
    assert_eq!(version(), before, "renewal must touch only temporary state");
    assert_eq!(durable(), previous);
    call(&directory, &latest, Call::Logout).unwrap();
    assert_eq!(durable(), seen);
    assert!(!allowed(&directory, &key));
}

fn companion(db: &Directory, session: &str) -> String {
    let Reply::Account { token, .. } = call(db, session, Call::Companion).unwrap() else {
        panic!()
    };
    token
}

fn device_id(snapshot: &Snapshot, key: &SecretKey) -> Option<String> {
    let id = key.public().to_string();
    snapshot
        .devices
        .iter()
        .find(|d| d.endpoint_id == id)
        .and_then(|d| d.device_id.clone())
}

#[test]
fn one_sign_in_covers_both_keys_of_a_device_and_nothing_else() {
    let root = tempfile::tempdir().unwrap();
    let db = open(&root);
    let (account, token, _) = register(&db, "alpha");
    let client_key = SecretKey::generate();
    let client = prove(&db, &token, &account, &client_key, Role::Client);

    // The sign-in cannot act on the account, enroll the same role or be reused.
    let ticket = companion(&db, &client);
    denied(call(&db, &ticket, Call::Sync), Error::Forbidden);
    denied(call(&db, &ticket, Call::Companion), Error::Forbidden);
    let second = challenge(&db, &ticket, &account, &SecretKey::generate(), Role::Client).unwrap();
    denied(call(&db, &ticket, second), Error::Forbidden);
    let mut host_key = SecretKey::generate();
    let mut host = prove(&db, &ticket, &account, &host_key, Role::Host);
    assert!(challenge(&db, &ticket, &account, &SecretKey::generate(), Role::Host).is_err());
    // A key left by an interrupted sign-in gives way to the one that is saved.
    let ticket = companion(&db, &client);
    let abandoned = std::mem::replace(&mut host_key, SecretKey::generate());
    let replaced = std::mem::replace(
        &mut host,
        prove(&db, &ticket, &account, &host_key, Role::Host),
    );
    assert_eq!(device_id(&state(&db, &client), &abandoned), None);
    denied(call(&db, &replaced, Call::Sync), Error::Unauthorized);

    let snapshot = state(&db, &client);
    assert_eq!(snapshot.devices.len(), 2);
    assert_eq!(
        device_id(&snapshot, &client_key),
        device_id(&snapshot, &host_key)
    );
    // A computer does not ask itself for access.
    denied(
        call(
            &db,
            &client,
            Call::Request {
                host_id: host_key.public().to_string(),
                scopes: vec![Scope::Read],
            },
        ),
        Error::Invalid,
    );

    // One name for the whole device.
    call(
        &db,
        &host,
        Call::Rename {
            endpoint_id: client_key.public().to_string(),
            label: " Mac Air ".into(),
        },
    )
    .unwrap();
    assert!(
        state(&db, &client)
            .devices
            .iter()
            .all(|d| d.label == "Mac Air")
    );

    // Turning off incoming access for good leaves outgoing access in place.
    call(
        &db,
        &host,
        Call::Forget {
            endpoint_id: host_key.public().to_string(),
        },
    )
    .unwrap();
    assert_eq!(state(&db, &client).devices.len(), 1);
    let replacement = SecretKey::generate();
    prove(
        &db,
        &companion(&db, &client),
        &account,
        &replacement,
        Role::Host,
    );

    // Another device removes both keys and any unused sign-in at once.
    let phone_key = SecretKey::generate();
    let phone = prove(
        &db,
        &login(&db, "alpha"),
        &account,
        &phone_key,
        Role::Client,
    );
    let ticket = companion(&db, &client);
    call(
        &db,
        &phone,
        Call::Suspend {
            endpoint_id: client_key.public().to_string(),
        },
    )
    .unwrap();
    denied(call(&db, &client, Call::Sync), Error::Unauthorized);
    assert!(challenge(&db, &ticket, &account, &SecretKey::generate(), Role::Host).is_err());
    let snapshot = state(&db, &phone);
    assert_eq!(snapshot.devices.iter().filter(|d| d.suspended).count(), 2);
    assert_ne!(
        device_id(&snapshot, &phone_key),
        device_id(&snapshot, &replacement)
    );
}

#[test]
fn separately_enrolled_keys_join_one_device_and_keep_their_pairings() {
    let root = tempfile::tempdir().unwrap();
    let db = open(&root);
    let (account, token, _) = register(&db, "alpha");
    let (host_key, client_key, phone_key) = (
        SecretKey::generate(),
        SecretKey::generate(),
        SecretKey::generate(),
    );
    let host = prove(&db, &token, &account, &host_key, Role::Host);
    let enroll = |key: &SecretKey| prove(&db, &login(&db, "alpha"), &account, key, Role::Client);
    let client = enroll(&client_key);
    let phone = enroll(&phone_key);
    let Reply::Pending { request } = call(&db, &phone, invite(&db, &host)).unwrap() else {
        panic!()
    };
    call(
        &db,
        &host,
        Call::Decide {
            request_id: request.request_id,
            approve: true,
            scopes: vec![Scope::Read],
        },
    )
    .unwrap();
    let before = state(&db, &client);
    assert_ne!(
        device_id(&before, &host_key),
        device_id(&before, &client_key)
    );
    let host = prove(
        &db,
        &companion(&db, &client),
        &account,
        &host_key,
        Role::Host,
    );
    let after = state(&db, &host);
    assert_eq!(after.devices.len(), 3);
    assert_eq!(device_id(&after, &host_key), device_id(&after, &client_key));
    assert_eq!(after.bindings.len(), 1);
}

#[test]
fn a_direct_request_needs_an_online_computer_on_the_same_account_and_its_approval() {
    let root = tempfile::tempdir().unwrap();
    let db = open(&root);
    let (account, token, _) = register(&db, "alpha");
    let host_key = SecretKey::generate();
    let host = prove(&db, &token, &account, &host_key, Role::Host);
    let phone_key = SecretKey::generate();
    let phone = prove(
        &db,
        &login(&db, "alpha"),
        &account,
        &phone_key,
        Role::Client,
    );
    let (other, other_token, _) = register(&db, "beta");
    let outsider = prove(
        &db,
        &other_token,
        &other,
        &SecretKey::generate(),
        Role::Client,
    );
    let ask = |host_id: String| Call::Request {
        host_id,
        scopes: vec![Scope::Read],
    };
    let id = host_key.public().to_string();
    denied(call(&db, &outsider, ask(id.clone())), Error::Unauthorized);
    denied(call(&db, &host, ask(id.clone())), Error::Forbidden);
    denied(
        call(&db, &phone, ask(phone_key.public().to_string())),
        Error::Forbidden,
    );
    let Reply::Pending { request } = call(&db, &phone, ask(id.clone())).unwrap() else {
        panic!()
    };
    assert_eq!(state(&db, &host).pending[0].digits, request.digits);
    assert!(state(&db, &phone).bindings.is_empty());
    assert!(!allowed(&db, &phone_key));
    call(&db, &host, Call::Logout).unwrap();
    denied(call(&db, &phone, ask(id)), Error::Unauthorized);
}

#[test]
fn a_browser_cannot_enroll_a_second_key() {
    let root = tempfile::tempdir().unwrap();
    let db = open(&root);
    let (account, token, _) = register(&db, "alpha");
    let browser = prove(&db, &token, &account, &SecretKey::generate(), Role::Client);
    db.lock()
        .unwrap()
        .execute("UPDATE devices SET kind='phone'", [])
        .unwrap();
    denied(call(&db, &browser, Call::Companion), Error::Forbidden);
}

#[test]
fn a_version_three_directory_opens_with_its_devices_ungrouped() {
    let root = tempfile::tempdir().unwrap();
    let db = open(&root);
    let (account, token, _) = register(&db, "alpha");
    let (host_key, client_key) = (SecretKey::generate(), SecretKey::generate());
    prove(&db, &token, &account, &host_key, Role::Host);
    db.lock()
        .unwrap()
        .execute_batch(
            "ALTER TABLE devices DROP COLUMN device; ALTER TABLE devices DROP COLUMN kind;
             PRAGMA user_version=3;",
        )
        .unwrap();
    drop(db);
    let db = open(&root);
    let client = prove(
        &db,
        &login(&db, "alpha"),
        &account,
        &client_key,
        Role::Client,
    );
    let snapshot = state(&db, &client);
    assert_eq!(snapshot.devices.len(), 2);
    assert_eq!(
        device_id(&snapshot, &host_key),
        Some(host_key.public().to_string())
    );
    // The old key joins this device without being replaced.
    prove(
        &db,
        &companion(&db, &client),
        &account,
        &host_key,
        Role::Host,
    );
    let snapshot = state(&db, &client);
    assert_eq!(
        device_id(&snapshot, &host_key),
        device_id(&snapshot, &client_key)
    );
}

#[test]
fn usage_is_host_only_idempotent_limited_and_forgotten_on_logout() {
    let root = tempfile::tempdir().unwrap();
    let db = open(&root);
    let (account, token, _) = register(&db, "alpha");
    let key = SecretKey::generate();
    let host = prove(&db, &token, &account, &key, Role::Host);
    let client = prove(
        &db,
        &login(&db, "alpha"),
        &account,
        &SecretKey::generate(),
        Role::Client,
    );
    let day = (now() / 86_400_000) as u32;
    let report = |model: &str, turns, day| Call::ReportUsage {
        day,
        run: "00000000000000000000000000000001".into(),
        totals: vec![bytebite_code_contracts::RemoteModelUsage {
            model: model.to_owned(),
            turns,
            input_tokens: 100 * u64::from(turns),
            output_tokens: 20 * u64::from(turns),
        }],
    };
    denied(
        call(&db, &client, report("other", 1, day)),
        Error::Forbidden,
    );
    denied(
        call(&db, &host, report("private-alias", 1, day)),
        Error::Invalid,
    );
    denied(
        call(&db, &host, report("other", 1, day - 2)),
        Error::Invalid,
    );
    for turns in [1, 2, 2, 1] {
        assert!(matches!(
            call(&db, &host, report("gpt-5.4", turns, day)),
            Ok(Reply::Ok)
        ));
    }
    let read =
        |db: &Directory| {
            db.lock().unwrap().query_row(
        "SELECT count(*),coalesce(sum(turns),0),coalesce(sum(input_tokens+output_tokens),0)
         FROM daily_usage WHERE host IN (SELECT endpoint FROM devices WHERE account=?)",
        [&account],|r|Ok((r.get::<_,u32>(0)?,r.get::<_,u32>(1)?,r.get::<_,u32>(2)?))
    ).unwrap()
        };
    assert_eq!(read(&db), (1, 2, 240));
    drop(db);
    let db = open(&root);
    assert_eq!(read(&db), (1, 2, 240));
    let host = prove(&db, "", &account, &key, Role::Host);
    call(&db, &host, Call::Logout).unwrap();
    assert_eq!(read(&db), (0, 0, 0));
}
