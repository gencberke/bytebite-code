//! A bounded transactional outbox. Only the sender below opens network
//! connections, and only to canonical browser push endpoints.
use super::*;
use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD as B64};
use bytebite_code_contracts::RemotePushPayload;
use std::time::Duration;
use url::Url;
use web_push::{ContentEncoding, SubscriptionInfo, VapidSignatureBuilder, WebPushMessageBuilder};

pub(super) struct Push {
    secret: String,
    public: String,
    contact: String,
    client: reqwest::Client,
    queued: tokio::sync::Notify,
}

impl Push {
    pub(super) fn new(db: &Connection, contact: String) -> anyhow::Result<Self> {
        let url = Url::parse(&contact)?;
        anyhow::ensure!(
            contact.len() <= 512
                && url.username().is_empty()
                && url.password().is_none()
                && url.query().is_none()
                && url.fragment().is_none()
                && ((url.scheme() == "mailto" && url.path().contains('@'))
                    || (url.scheme() == "https" && url.host().is_some())),
            "invalid --push-contact"
        );
        let secret = match db
            .query_row("SELECT secret FROM vapid WHERE singleton=1", [], |r| {
                r.get::<_, String>(0)
            })
            .optional()?
        {
            Some(secret) => secret,
            None => {
                let key = p256::SecretKey::random(&mut p256::elliptic_curve::rand_core::OsRng);
                let secret = B64.encode(key.to_bytes());
                db.execute("INSERT INTO vapid VALUES(1,?)", [&secret])?;
                secret
            }
        };
        let signing = VapidSignatureBuilder::from_base64_no_sub(&secret)
            .map_err(|_| anyhow::anyhow!("invalid VAPID key"))?;
        let client = reqwest::Client::builder()
            .tls_backend_native()
            .redirect(reqwest::redirect::Policy::none())
            .https_only(true)
            .no_proxy()
            .timeout(Duration::from_secs(5))
            .build()?;
        Ok(Self {
            secret,
            public: B64.encode(signing.get_public_key()),
            contact,
            client,
            queued: tokio::sync::Notify::new(),
        })
    }

    fn encrypted(&self, job: &Job) -> Option<reqwest::Request> {
        if !valid_endpoint(&job.endpoint) {
            return None;
        }
        let subscription = SubscriptionInfo::new(
            job.endpoint.as_str(),
            job.p256dh.as_str(),
            job.auth.as_str(),
        );
        let mut signature = VapidSignatureBuilder::from_base64(&self.secret, &subscription).ok()?;
        signature.add_claim("sub", self.contact.clone());
        let mut message = WebPushMessageBuilder::new(&subscription);
        message.set_payload(ContentEncoding::Aes128Gcm, job.payload.as_bytes());
        message.set_vapid_signature(signature.build().ok()?);
        let payload = message.build().ok()?.payload?;
        let mut req = self
            .client
            .post(&job.endpoint)
            .header("Content-Type", "application/octet-stream")
            .header("Content-Encoding", "aes128gcm")
            .header("TTL", "120");
        for (name, value) in payload.crypto_headers {
            req = req.header(name, value)
        }
        req.body(payload.content).build().ok()
    }
}

fn valid_endpoint(endpoint: &str) -> bool {
    if endpoint.len() > 2048 || !endpoint.is_ascii() {
        return false;
    }
    let Ok(url) = Url::parse(endpoint) else {
        return false;
    };
    if url.as_str() != endpoint
        || url.scheme() != "https"
        || url.port().is_some()
        || !url.username().is_empty()
        || url.password().is_some()
        || url.query().is_some()
        || url.fragment().is_some()
    {
        return false;
    }
    let path = url.path();
    let token = match url.host_str() {
        Some("fcm.googleapis.com") => path
            .strip_prefix("/fcm/send/")
            .or_else(|| path.strip_prefix("/wp/")),
        Some("updates.push.services.mozilla.com") => path
            .strip_prefix("/wpush/v1/")
            .or_else(|| path.strip_prefix("/wpush/v2/")),
        Some("web.push.apple.com") => path.strip_prefix('/'),
        _ => None,
    };
    token.is_some_and(|s| {
        s.len() >= 16
            && s.bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"-_:.=".contains(&b))
    })
}

fn opaque(value: &str) -> bool {
    matches!(value.len(), 32 | 64)
        && value
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

pub(super) fn command(
    db: &Connection,
    actor: &devices::Claim,
    push: Option<&Push>,
    call: Call,
    time: u64,
) -> Result<Reply> {
    let account = &actor.account;
    let key = &actor.endpoint;
    match (actor.role, call) {
        (Role::Client, Call::PushKey) => Ok(Reply::PushKey {
            public_key: push.map(|p| p.public.clone()),
        }),
        (
            Role::Client,
            Call::Subscribe {
                endpoint,
                p256dh,
                auth,
            },
        ) => {
            if push.is_none() {
                return Err(Error::Unavailable);
            }
            let public = B64.decode(&p256dh).map_err(|_| Error::Invalid)?;
            if !valid_endpoint(&endpoint)
                || public.len() != 65
                || p256::PublicKey::from_sec1_bytes(&public).is_err()
                || B64.decode(&auth).map_err(|_| Error::Invalid)?.len() != 16
            {
                return Err(Error::Invalid);
            }
            let existing = db
                .query_row(
                    "SELECT client FROM subscriptions WHERE endpoint=?",
                    [&endpoint],
                    |r| r.get::<_, String>(0),
                )
                .optional()
                .map_err(unavailable)?;
            if existing.is_some_and(|k| k != *key) {
                return Err(Error::Conflict);
            }
            db.execute(
                "DELETE
             FROM subscriptions
             WHERE client=? AND (endpoint<>? OR p256dh<>? OR auth<>?)",
                params![key, endpoint, p256dh, auth],
            )
            .map_err(unavailable)?;
            db.execute(
                "INSERT OR IGNORE INTO subscriptions VALUES(?,?,?,?,?)",
                params![account, key, endpoint, p256dh, auth],
            )
            .map_err(unavailable)?;
            Ok(Reply::Ok)
        }
        (Role::Client, Call::Unsubscribe) => {
            db.execute(
                "DELETE FROM subscriptions WHERE account=? AND client=?",
                params![account, key],
            )
            .map_err(unavailable)?;
            Ok(Reply::Ok)
        }
        (
            Role::Host,
            Call::Notify {
                client_id,
                event_id,
                reference,
                category,
            },
        ) => {
            if !opaque(&reference) || !opaque(&event_id) {
                return Err(Error::Invalid);
            }
            let approved = db
                .query_row(
                    "SELECT EXISTS(SELECT 1
             FROM bindings b JOIN devices d ON d.endpoint=b.client AND d.account=b.account
             WHERE b.account=? AND b.host=? AND b.client=? AND d.suspended=0 AND d.signed_in=1)",
                    params![account, key, client_id],
                    |r| r.get::<_, bool>(0),
                )
                .map_err(unavailable)?;
            if !approved {
                return Err(Error::Forbidden);
            }
            let Some(push) = push else {
                return Ok(Reply::Ok);
            };
            let payload = serde_json::to_string(&RemotePushPayload {
                host_id: key.clone(),
                client_id: client_id.clone(),
                reference,
                category,
                event_id: event_id.clone(),
            })
            .map_err(unavailable)?;
            db.execute("DELETE FROM notifications WHERE expires<=?", [time])
                .map_err(unavailable)?;
            if db
                .query_row("SELECT count(*) FROM notifications", [], |r| {
                    r.get::<_, usize>(0)
                })
                .map_err(unavailable)?
                >= 4096
            {
                return Err(Error::RateLimited);
            }
            let added = db.execute("INSERT INTO notifications(account,host,client,event,payload,due,expires)
    SELECT ?1,?2,?3,?4,?5,?6,?7 WHERE EXISTS(SELECT 1 FROM subscriptions WHERE account=?1 AND client=?3)
    ON CONFLICT(account,host,client,event) DO NOTHING",params![account,key,client_id,event_id,payload,time,time+300000]).map_err(unavailable)?;
            if added > 0 {
                // The receiver takes the same database lock after commit.
                // A stored permit covers inserts that race the transition to idle.
                push.queued.notify_one();
            }
            Ok(Reply::Ok)
        }
        _ => Err(Error::Forbidden),
    }
}

struct Job {
    id: i64,
    endpoint: String,
    p256dh: String,
    auth: String,
    payload: String,
}

fn next(db: &Connection, time: u64) -> rusqlite::Result<Option<Job>> {
    db.execute("DELETE FROM notifications WHERE expires<=?", [time])?;
    db.query_row(
        "SELECT n.rowid,s.endpoint,s.p256dh,s.auth,n.payload
 FROM notifications n JOIN subscriptions s ON n.account=s.account AND n.client=s.client
 WHERE n.due<=? AND n.attempts<3 ORDER BY n.due LIMIT 1",
        [time],
        |r| {
            Ok(Job {
                id: r.get(0)?,
                endpoint: r.get(1)?,
                p256dh: r.get(2)?,
                auth: r.get(3)?,
                payload: r.get(4)?,
            })
        },
    )
    .optional()
}

fn finish(db: &Connection, job: &Job, status: u16, time: u64) -> rusqlite::Result<()> {
    // A response to an old subscription cannot remove a replacement or affect a
    // reused SQLite rowid after an unsubscribe or grant change.
    if matches!(status, 404 | 410) {
        db.execute(
            "DELETE
             FROM subscriptions
             WHERE endpoint=? AND p256dh=? AND auth=? AND client IN (SELECT client
             FROM notifications
             WHERE rowid=? AND payload=?)",
            params![job.endpoint, job.p256dh, job.auth, job.id, job.payload],
        )?;
    } else {
        let retry = matches!(status, 0 | 408 | 429 | 500..=599);
        db.execute(
            "UPDATE notifications SET attempts=CASE WHEN ? THEN attempts+1 ELSE 3 END,due=?+15000*(attempts+1)
             WHERE rowid=? AND payload=?",
            params![retry,time,job.id,job.payload])?;
    }
    Ok(())
}

fn next_wake(db: &Connection) -> rusqlite::Result<Option<u64>> {
    db.query_row(
        "SELECT min(CASE WHEN attempts<3 THEN min(due,expires) ELSE expires END)
         FROM notifications",
        [],
        |row| row.get(0),
    )
}

pub(super) async fn run(directory: Directory) -> anyhow::Result<()> {
    let Some(push) = &directory.push else {
        return std::future::pending().await;
    };
    let lock = || {
        directory
            .db
            .lock()
            .map_err(|_| anyhow::anyhow!("push database unavailable"))
    };
    loop {
        // Quiescent gateways do no database work. On restart this also
        // drains any pending deliveries before waiting for the first new job.
        let Some(job) = next(&*lock()?, now())? else {
            let due = next_wake(&*lock()?)?;
            if let Some(deadline) = due {
                tokio::select! {
                    _ = tokio::time::sleep(Duration::from_millis(deadline.saturating_sub(now()).min(300_000))) => {},
                    _ = push.queued.notified() => {},
                }
            } else {
                push.queued.notified().await;
            }
            continue;
        };
        let status = match push.encrypted(&job) {
            Some(request) => push
                .client
                .execute(request)
                .await
                .map(|r| r.status().as_u16())
                .unwrap_or(0),
            None => 400,
        };
        finish(&*lock()?, &job, status, now())?;
        tokio::time::sleep(Duration::from_millis(200)).await;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bytebite_code_contracts::RemotePushCategory;
    const ENDPOINT: &str = "https://fcm.googleapis.com/fcm/send/0123456789abcdef:synthetic";
    #[test]
    fn only_browser_delivery_targets_are_allowed() {
        for url in [
            ENDPOINT,
            "https://updates.push.services.mozilla.com/wpush/v2/0123456789abcdef",
            "https://web.push.apple.com/0123456789abcdef",
        ] {
            assert!(valid_endpoint(url));
        }
        for url in [
            "http://fcm.googleapis.com/fcm/send/0123456789abcdef",
            "https://localhost/fcm/send/0123456789abcdef",
            "https://fcm.googleapis.com.attacker.test/fcm/send/0123456789abcdef",
            "https://fcm.googleapis.com:444/fcm/send/0123456789abcdef",
            "https://attacker@web.push.apple.com/0123456789abcdef",
            "https://fcm.googleapis.com/other/0123456789abcdef",
            "https://web.push.apple.com/0123456789abcdef?x=1",
            "https://web.push.apple.com/0123456789abcdef#fragment",
        ] {
            assert!(!valid_endpoint(url));
        }
    }

    #[test]
    fn encrypted_offline_delivery_deduplicates_and_obeys_revocations() {
        let root = tempfile::tempdir().unwrap();
        let directory =
            Directory::open(&root.path().join("private"), "https://bytebite.test").unwrap();
        let db = directory.lock().unwrap();
        db.execute_batch("INSERT INTO accounts(id,username,password,recovery) VALUES('a','alpha','unused','unused');
   INSERT INTO devices(account,endpoint,host,label,last_seen) VALUES('a','host',1,'H',0),('a','client',0,'C',0);").unwrap();
        let push = Push::new(&db, "mailto:test@example.com".into()).unwrap();
        let second = Push::new(&db, "mailto:test@example.com".into()).unwrap();
        assert_eq!(push.public, second.public);
        let host = devices::Claim {
            account: "a".into(),
            endpoint: "host".into(),
            role: Role::Host,
        };
        let client = devices::Claim {
            account: "a".into(),
            endpoint: "client".into(),
            role: Role::Client,
        };
        let subscribe = Call::Subscribe {
            endpoint: ENDPOINT.into(),
            p256dh: second.public.clone(),
            auth: B64.encode([2; 16]),
        };
        let event = Call::Notify {
            client_id: client.endpoint.clone(),
            category: RemotePushCategory::Approval,
            event_id: random(),
            reference: random(),
        };
        let send =
            |actor: &devices::Claim, call: Call| command(&db, actor, Some(&push), call, 1000);
        assert!(matches!(
            send(&host, subscribe.clone()),
            Err(Error::Forbidden)
        ));
        send(&client, subscribe.clone()).unwrap();
        assert!(matches!(
            send(&client, event.clone()),
            Err(Error::Forbidden)
        ));
        assert!(matches!(send(&host, event.clone()), Err(Error::Forbidden)));
        let grant = || {
            db.execute(
                "INSERT INTO bindings VALUES('a','host','client','grant','[\"read\"]')",
                [],
            )
            .unwrap()
        };
        grant();
        send(&host, event.clone()).unwrap();
        send(&host, event.clone()).unwrap();
        assert_eq!(
            db.query_row("SELECT count(*) FROM notifications", [], |r| r
                .get::<_, usize>(0))
                .unwrap(),
            1
        );
        assert_eq!(next_wake(&db).unwrap(), Some(1000));
        let job = next(&db, 1000).unwrap().unwrap();
        let request = push.encrypted(&job).unwrap();
        assert!(request.headers().contains_key("authorization"));
        let bytes = request.body().unwrap().as_bytes().unwrap();
        assert!(
            !bytes
                .windows(job.payload.len())
                .any(|slice| slice == job.payload.as_bytes())
        );
        finish(&db, &job, 503, 1000).unwrap();
        assert_eq!(next_wake(&db).unwrap(), Some(16000));
        assert!(next(&db, 2000).unwrap().is_none());
        assert!(next(&db, 17000).unwrap().is_some());
        finish(&db, &job, 201, 17000).unwrap();
        send(&host, event.clone()).unwrap();
        assert_eq!(next_wake(&db).unwrap(), Some(301000));
        assert!(next(&db, 18000).unwrap().is_none());
        host.pair(
            &db,
            Call::Revoke {
                client_id: "client".into(),
            },
            20000,
        )
        .unwrap();
        assert_eq!(
            db.query_row("SELECT count(*) FROM notifications", [], |r| r
                .get::<_, usize>(0))
                .unwrap(),
            0
        );
        grant();
        send(&host, event.clone()).unwrap();
        let old = next(&db, 1000).unwrap().unwrap();
        finish(&db, &old, 410, 1000).unwrap();
        assert!(next(&db, 1000).unwrap().is_none());
        send(&client, subscribe).unwrap();
        send(&host, event).unwrap();
        devices::invalidate(&db, "a", "client", false, false).unwrap();
        assert!(next(&db, 1000).unwrap().is_none());
        assert_eq!(
            db.query_row("SELECT count(*) FROM subscriptions", [], |r| r
                .get::<_, usize>(0))
                .unwrap(),
            0
        );
    }
}
