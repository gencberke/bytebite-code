//! Single-process account directory. Authority and presence are memory-only.
//! Durable account data and optional aggregate usage live in the private directory.
mod accounts;
mod devices;
mod google;
mod ingress;
#[cfg(any(unix, test))]
mod loopback;
mod pairing;
#[cfg(feature = "web-push")]
mod push;
mod relay;
#[cfg(unix)]
mod socket;
#[cfg(test)]
mod tests;
mod usage;
mod web;

pub use web::{Options, serve};

use bytebite_code_contracts::{
    RemoteDirectoryCall as Call, RemoteDirectoryError as Error, RemoteDirectoryReply as Reply,
    RemoteRole as Role,
};
use rusqlite::{Connection, OptionalExtension, params};
use sha2::{Digest, Sha256};
use std::{
    collections::HashMap,
    fs::{self, File},
    net::IpAddr,
    path::Path,
    sync::{Arc, Mutex, MutexGuard},
    time::{SystemTime, UNIX_EPOCH},
};

type Result<T> = std::result::Result<T, Error>;

fn unavailable<T>(_: T) -> Error {
    Error::Unavailable
}
fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64
}
fn digest(value: &str) -> String {
    hex::encode(Sha256::digest(value.as_bytes()))
}
fn random() -> String {
    hex::encode(iroh::SecretKey::generate().to_bytes())
}

#[derive(Clone)]
struct Directory {
    db: Arc<Mutex<Connection>>,
    limits: Arc<Mutex<Limits>>,
    origin: Arc<str>,
    _lock: Arc<File>,
    #[cfg(feature = "web-push")]
    push: Option<Arc<push::Push>>,
    google: Option<Arc<google::Google>>,
}

#[derive(Default)]
struct Limits {
    minute: u64,
    counts: HashMap<String, u32>,
}
impl Limits {
    fn take(&mut self, key: String, max: u32, time: u64) -> Result<()> {
        let minute = time / 60000;
        if minute != self.minute {
            self.minute = minute;
            self.counts.clear()
        }
        if self.counts.len() >= 16384 && !self.counts.contains_key(&key) {
            return Err(Error::RateLimited);
        }
        let count = self.counts.entry(key).or_default();
        if *count >= max {
            return Err(Error::RateLimited);
        }
        *count += 1;
        Ok(())
    }
}

// A loopback-only build can initialize an empty private directory and
// reopen its own data. Never run migrations or even create a lock file
// in an existing unmarked directory, including a push-free production one.
#[cfg(not(feature = "web-push"))]
fn require_loopback_store(path: &Path) -> anyhow::Result<()> {
    use std::io::Write;
    const OWNER: &[u8] = b"ByteBite Code loopback HTTP v1\n";
    let marker = path.join(".loopback-http");
    anyhow::ensure!(
        fs::symlink_metadata(path)?.is_dir(),
        "expected a private directory"
    );
    if fs::read_dir(path)?.next().is_none() {
        let mut file = File::create_new(&marker)?;
        file.write_all(OWNER)?;
        file.sync_all()?;
    } else {
        anyhow::ensure!(
            fs::symlink_metadata(&marker)
                .is_ok_and(|m| m.is_file() && m.len() == OWNER.len() as u64)
                && fs::read(marker)? == OWNER,
            "loopback HTTP requires an empty directory or a previous loopback store"
        );
        for entry in fs::read_dir(path)? {
            anyhow::ensure!(
                entry?.file_type()?.is_file(),
                "unexpected entry in loopback data directory"
            );
        }
    }
    Ok(())
}

impl Directory {
    fn open(path: &Path, origin: &str) -> anyhow::Result<Self> {
        #[cfg(unix)]
        {
            use std::os::unix::fs::{DirBuilderExt, PermissionsExt};
            fs::DirBuilder::new()
                .recursive(true)
                .mode(0o700)
                .create(path)?;
            let meta = fs::symlink_metadata(path)?;
            anyhow::ensure!(
                meta.is_dir() && meta.permissions().mode() & 0o077 == 0,
                "data directory must be private (chmod 700)"
            );
        }
        #[cfg(not(unix))]
        fs::create_dir_all(path)?;
        #[cfg(not(feature = "web-push"))]
        require_loopback_store(path)?;
        #[cfg(feature = "web-push")]
        anyhow::ensure!(
            !path.join(".loopback-http").try_exists()?,
            "a loopback HTTP store cannot be used in production"
        );
        let lock = File::options()
            .write(true)
            .create(true)
            .truncate(false)
            .open(path.join("directory.lock"))?;
        lock.try_lock()?;
        let file = path.join("directory.sqlite3");
        #[cfg(unix)]
        {
            use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
            let db_file = File::options()
                .write(true)
                .create(true)
                .truncate(false)
                .mode(0o600)
                .open(&file)?;
            db_file.set_permissions(fs::Permissions::from_mode(0o600))?;
        }
        let mut db = Connection::open(file)?;
        db.execute_batch("PRAGMA foreign_keys=ON; PRAGMA temp_store=MEMORY; PRAGMA secure_delete=ON; PRAGMA trusted_schema=OFF;")?;
        let tx = db.transaction()?;
        let version = tx.query_row("PRAGMA user_version", [], |r| r.get::<_, u32>(0))?;
        anyhow::ensure!(version <= 4, "unsupported directory schema version");
        if version == 0 {
            tx.execute_batch(include_str!("schema.sql"))?;
        }
        if version < 2 {
            tx.execute_batch(include_str!("push.sql"))?;
        }
        // The isolated HTTP build must never take over a push-enabled store.
        // Even a normal sign-out could otherwise cascade into its outbox.
        #[cfg(not(feature = "web-push"))]
        anyhow::ensure!(
            !tx.query_row(
                "SELECT EXISTS(SELECT 1 FROM vapid) OR EXISTS(SELECT 1 FROM subscriptions)
                 OR EXISTS(SELECT 1 FROM notifications)",
                [],
                |row| row.get::<_, bool>(0),
            )?,
            "this directory contains push data and requires the web-push feature"
        );
        if version < 3 {
            tx.execute_batch(
                "CREATE TABLE google_links (
                account TEXT PRIMARY KEY NOT NULL REFERENCES accounts(id),
                subject TEXT NOT NULL UNIQUE
            ) STRICT;
            PRAGMA user_version=3;",
            )?;
        }
        if version < 4 {
            // `device` groups the keys of one device. A key without it stands alone.
            tx.execute_batch(
                "ALTER TABLE devices ADD COLUMN device TEXT;
            ALTER TABLE devices ADD COLUMN kind TEXT;
            PRAGMA user_version=4;",
            )?;
        }
        usage::open(&tx)?;
        tx.commit()?;
        db.execute_batch(include_str!("transient.sql"))?;
        Ok(Self {
            db: Arc::new(Mutex::new(db)),
            limits: Arc::default(),
            origin: origin.into(),
            _lock: Arc::new(lock),
            #[cfg(feature = "web-push")]
            push: None,
            google: None,
        })
    }

    fn lock(&self) -> Result<MutexGuard<'_, Connection>> {
        self.db.lock().map_err(unavailable)
    }

    fn limit(&self, key: String, max: u32, time: u64) -> Result<()> {
        self.limits
            .lock()
            .map_err(unavailable)?
            .take(key, max, time)
    }

    fn handle(&self, ip: IpAddr, bearer: Option<&str>, call: Call) -> Result<Reply> {
        let time = now();
        self.limit(format!("api:{ip}"), 900, time)?;
        match call {
            Call::GoogleStatus
            | Call::GoogleBegin { .. }
            | Call::GoogleFinish { .. }
            | Call::GoogleUnlink { .. } => return self.google_call(ip, bearer, call),
            Call::Register { .. } | Call::Login { .. } | Call::Recover { .. } => {
                return self.credentials(ip, call);
            }
            Call::Challenge { .. } | Call::Prove { .. } => {
                self.limit(format!("proof:{ip}"), 240, time)?
            }
            Call::Invite | Call::Redeem { .. } | Call::Request { .. } => {
                self.limit(format!("pair:{ip}"), 24, time)?
            }
            _ => {}
        }
        let mut db = self.lock()?;
        let time = now();
        for sql in [
            "DELETE FROM tokens WHERE expires<=?",
            "DELETE FROM challenges WHERE expires<=?",
            "DELETE FROM leases WHERE expires<=?",
            "DELETE FROM invitations WHERE expires<=?",
            "DELETE FROM pending WHERE expires<=?",
        ] {
            db.prepare_cached(sql)
                .and_then(|mut statement| statement.execute([time]))
                .map_err(unavailable)?;
        }
        let token = bearer.map(digest);
        // Consume the nonce even when signature verification fails.
        let proof = if let Call::Prove { challenge, .. } = &call {
            Some(devices::consume(&db, challenge)?)
        } else {
            None
        };
        let tx = db.transaction().map_err(unavailable)?;
        let result = match call {
            Call::Challenge {
                account_id,
                endpoint_id,
                role,
                purpose,
            } => devices::challenge(
                &tx,
                &self.origin,
                token.as_deref(),
                devices::Claim {
                    account: account_id,
                    endpoint: endpoint_id,
                    role,
                },
                purpose,
                time,
            ),
            Call::Prove {
                challenge,
                signature,
                label,
                device_kind,
            } => devices::prove(
                &tx,
                proof.ok_or(Error::Unauthorized)?,
                token.as_deref(),
                &challenge,
                &signature,
                &label,
                device_kind,
                time,
            ),
            other => {
                let (account, endpoint) = session(&tx, token.as_deref(), time)?;
                let endpoint = endpoint.ok_or(Error::Forbidden)?;
                let actor = devices::actor(&tx, &account, &endpoint, time)?;
                match other {
                    Call::PushKey
                    | Call::Subscribe { .. }
                    | Call::Unsubscribe
                    | Call::Notify { .. } => {
                        self.limit(format!("push:{endpoint}"), 120, time)?;
                        #[cfg(feature = "web-push")]
                        {
                            push::command(&tx, &actor, self.push.as_deref(), other, time)
                        }
                        #[cfg(not(feature = "web-push"))]
                        match (actor.role, other) {
                            (Role::Client, Call::PushKey) => {
                                Ok(Reply::PushKey { public_key: None })
                            }
                            (Role::Client, Call::Subscribe { .. } | Call::Unsubscribe)
                            | (Role::Host, Call::Notify { .. }) => Err(Error::Unavailable),
                            _ => Err(Error::Forbidden),
                        }
                    }
                    Call::ReportUsage { day, run, totals } => {
                        self.limit(format!("usage:{endpoint}"), 6, time)?;
                        usage::report(&tx, &actor, time, day, run, totals)
                    }
                    Call::Sync => Ok(Reply::Snapshot {
                        snapshot: actor.snapshot(&tx, time)?,
                    }),
                    Call::Invite
                    | Call::Redeem { .. }
                    | Call::Request { .. }
                    | Call::Decide { .. }
                    | Call::Revoke { .. } => {
                        if matches!(
                            other,
                            Call::Redeem { .. } | Call::Request { .. } | Call::Invite
                        ) {
                            self.limit(format!("pair-account:{account}"), 24, time)?
                        }
                        // A denied device cannot keep reopening the dialog there.
                        if let Call::Request { host_id, .. } = &other {
                            self.limit(format!("ask:{endpoint}:{host_id}"), 4, time)?
                        }
                        actor.pair(&tx, other, time)
                    }
                    Call::Companion => {
                        self.limit(format!("companion:{account}"), 12, time)?;
                        if !devices::may_have_companion(&tx, &account, &endpoint)? {
                            return Err(Error::Forbidden);
                        }
                        Ok(Reply::Account {
                            token: issue_companion(&tx, &account, &endpoint, time)?,
                            account_id: account,
                            recovery_code: None,
                        })
                    }
                    Call::Rename { endpoint_id, label } => {
                        devices::rename(&tx, &account, &endpoint_id, &label)
                    }
                    Call::Logout => devices::invalidate(&tx, &account, &endpoint, false, false),
                    Call::Suspend { endpoint_id } => {
                        devices::remove(&tx, &actor, &endpoint_id, false)
                    }
                    Call::Forget { endpoint_id } => {
                        devices::remove(&tx, &actor, &endpoint_id, true)
                    }
                    Call::Preferences {
                        version,
                        theme,
                        language,
                    } => {
                        if !matches!(theme.as_str(), "system" | "light" | "dark")
                            || language.is_empty()
                            || language.len() > 32
                            || !language
                                .bytes()
                                .all(|b| b.is_ascii_alphanumeric() || b == b'-')
                            || version == u32::MAX
                        {
                            return Err(Error::Invalid);
                        }
                        if tx
                            .execute(
                                "UPDATE accounts SET version=version+1,theme=?,language=?
             WHERE id=? AND version=?",
                                params![theme, language, account, version],
                            )
                            .map_err(unavailable)?
                            == 0
                        {
                            return Err(Error::Conflict);
                        }
                        Ok(Reply::Ok)
                    }
                    _ => Err(Error::Invalid),
                }
            }
        }?;
        tx.commit().map_err(unavailable)?;
        Ok(result)
    }
}

fn session(db: &Connection, token: Option<&str>, time: u64) -> Result<(String, Option<String>)> {
    db.query_row(
        "SELECT account,endpoint FROM tokens WHERE digest=? AND expires>?",
        params![token, time],
        |r| Ok((r.get(0)?, r.get(1)?)),
    )
    .optional()
    .map_err(unavailable)?
    .ok_or(Error::Unauthorized)
}

fn issue(db: &Connection, account: &str, endpoint: Option<&str>, time: u64) -> Result<String> {
    insert_token(db, account, endpoint, None, time)
}

/// Signs in the other key of `endpoint`'s device, once, and only as such.
fn issue_companion(db: &Connection, account: &str, endpoint: &str, time: u64) -> Result<String> {
    insert_token(db, account, None, Some(endpoint), time)
}

fn insert_token(
    db: &Connection,
    account: &str,
    endpoint: Option<&str>,
    companion: Option<&str>,
    time: u64,
) -> Result<String> {
    db.execute("DELETE FROM tokens WHERE expires<=?", [time])
        .map_err(unavailable)?;
    if db
        .query_row("SELECT count(*) FROM tokens", [], |r| r.get::<_, usize>(0))
        .map_err(unavailable)?
        >= 16384
    {
        return Err(Error::RateLimited);
    }
    let token = random();
    db.execute(
        "INSERT INTO tokens VALUES(?,?,?,?,?)",
        params![digest(&token), account, endpoint, time + 120000, companion],
    )
    .map_err(unavailable)?;
    Ok(token)
}
