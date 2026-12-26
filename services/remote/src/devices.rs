use super::*;
use bytebite_code_contracts::{
    RemoteDeviceKind as Kind, RemoteDirectoryDevice, RemoteDirectorySnapshot as Snapshot,
    RemoteProofPurpose as Purpose,
};
use iroh::{EndpointId, Signature};

// Activity is display metadata only. A crash may lose this much history,
// but never extends a lease or restores a token.
const ACTIVITY_CHECKPOINT_MS: u64 = 5 * 60 * 1000;
pub(super) struct Claim {
    pub account: String,
    pub endpoint: String,
    pub role: Role,
}
pub(super) struct Proof {
    claim: Claim,
    enrollment: Option<String>,
}

fn identity(endpoint: &str) -> Result<EndpointId> {
    let id = endpoint.parse::<EndpointId>().map_err(|_| Error::Invalid)?;
    if id.to_string() != endpoint {
        return Err(Error::Invalid);
    }
    Ok(id)
}

fn enrolled(db: &Connection, claim: &Claim) -> Result<bool> {
    let row = db
        .query_row(
            "SELECT account,host,suspended,signed_in FROM devices WHERE endpoint=?",
            [&claim.endpoint],
            |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, bool>(1)?,
                    r.get::<_, bool>(2)?,
                    r.get::<_, bool>(3)?,
                ))
            },
        )
        .optional()
        .map_err(unavailable)?;
    match row {
        Some((account, host, false, signed_in))
            if account == claim.account && host == (claim.role == Role::Host) =>
        {
            Ok(signed_in)
        }
        Some(_) => Err(Error::Forbidden),
        None => Ok(false),
    }
}

pub(super) fn challenge(
    db: &Connection,
    origin: &str,
    token: Option<&str>,
    claim: Claim,
    purpose: Purpose,
    time: u64,
) -> Result<Reply> {
    identity(&claim.endpoint)?;
    let enrollment = match purpose {
        Purpose::Enroll => {
            if session(db, token, time)? != (claim.account.clone(), None) {
                return Err(Error::Forbidden);
            }
            token
        }
        Purpose::Renew => {
            if !enrolled(db, &claim)? {
                return Err(Error::Unauthorized);
            }
            None
        }
    };
    if db
        .query_row("SELECT count(*) FROM challenges", [], |r| {
            r.get::<_, usize>(0)
        })
        .map_err(unavailable)?
        >= 4096
    {
        return Err(Error::RateLimited);
    }
    let challenge = format!(
        "ByteBite directory proof v1\n{origin}\n{}\n{}\n{:?}\n{purpose:?}\n{}",
        claim.account,
        claim.endpoint,
        claim.role,
        random()
    );
    db.execute(
        "INSERT INTO challenges VALUES(?,?,?,?,?,?)",
        params![
            challenge,
            claim.account,
            claim.endpoint,
            claim.role == Role::Host,
            enrollment,
            time + 30000
        ],
    )
    .map_err(unavailable)?;
    Ok(Reply::Challenge { challenge })
}

pub(super) fn consume(db: &Connection, challenge: &str) -> Result<Proof> {
    db.query_row(
        "DELETE FROM challenges WHERE challenge=? RETURNING account,endpoint,host,enrollment",
        [challenge],
        |r| {
            Ok(Proof {
                claim: Claim {
                    account: r.get(0)?,
                    endpoint: r.get(1)?,
                    role: if r.get::<_, bool>(2)? {
                        Role::Host
                    } else {
                        Role::Client
                    },
                },
                enrollment: r.get(3)?,
            })
        },
    )
    .optional()
    .map_err(unavailable)?
    .ok_or(Error::Expired)
}

fn valid_label(label: &str) -> Result<&str> {
    let label = label.trim();
    if label.is_empty()
        || label.chars().count() > 64
        || label
            .chars()
            .any(|c| c.is_control() || matches!(c,'\u{202a}'..='\u{202e}'|'\u{2066}'..='\u{2069}'))
    {
        return Err(Error::Invalid);
    }
    Ok(label)
}

/// The device behind a key: its group, name and kind.
fn device_of(
    db: &Connection,
    account: &str,
    endpoint: &str,
) -> Result<(String, String, Option<String>)> {
    db.query_row(
        "SELECT coalesce(device,endpoint),label,kind FROM devices WHERE account=? AND endpoint=?",
        params![account, endpoint],
        |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
    )
    .optional()
    .map_err(unavailable)?
    .ok_or(Error::Forbidden)
}

pub(super) fn same(db: &Connection, account: &str, a: &str, b: &str) -> Result<bool> {
    Ok(device_of(db, account, a)?.0 == device_of(db, account, b)?.0)
}

/// Only a computer has a second key. Records from the first API carry no kind.
pub(super) fn may_have_companion(db: &Connection, account: &str, endpoint: &str) -> Result<bool> {
    let kind = device_of(db, account, endpoint)?.2;
    Ok(kind.is_none_or(|kind| matches!(kind.as_str(), "desktop" | "laptop")))
}

/// A companion sign-in adds the other key of its device. A key of that role
/// left by an interrupted sign-in is retired: its computer never saved it.
fn companion(
    db: &Connection,
    claim: &Claim,
    parent: &str,
    kind: Option<Kind>,
    time: u64,
) -> Result<(String, String, Option<String>)> {
    if actor(db, &claim.account, parent, time)?.role == claim.role {
        return Err(Error::Forbidden);
    }
    let (device, label, known) = device_of(db, &claim.account, parent)?;
    let left: Vec<String> = db
        .prepare(
            "SELECT endpoint FROM devices WHERE account=? AND coalesce(device,endpoint)=?
             AND host=? AND endpoint<>? AND forgotten=0",
        )
        .and_then(|mut rows| {
            rows.query_map(
                params![
                    claim.account,
                    device,
                    claim.role == Role::Host,
                    claim.endpoint
                ],
                |r| r.get(0),
            )?
            .collect()
        })
        .map_err(unavailable)?;
    for endpoint in left {
        invalidate(db, &claim.account, &endpoint, true, true)?;
    }
    let kind = known.or(kind.map(kind_name));
    db.execute(
        "UPDATE devices SET kind=? WHERE account=? AND coalesce(device,endpoint)=?",
        params![kind, claim.account, device],
    )
    .map_err(unavailable)?;
    Ok((device, label, kind))
}

#[allow(clippy::too_many_arguments)]
pub(super) fn prove(
    db: &Connection,
    proof: Proof,
    token: Option<&str>,
    challenge: &str,
    signature: &str,
    label: &str,
    kind: Option<Kind>,
    time: u64,
) -> Result<Reply> {
    let claim = proof.claim;
    let mut bytes = [0; 64];
    hex::decode_to_slice(signature, &mut bytes).map_err(|_| Error::Invalid)?;
    identity(&claim.endpoint)?
        .verify(challenge.as_bytes(), &Signature::from_bytes(&bytes))
        .map_err(|_| Error::Unauthorized)?;
    let signed_in = enrolled(db, &claim)?;
    if let Some(enrollment) = proof.enrollment {
        if Some(enrollment.as_str()) != token
            || session(db, token, time)? != (claim.account.clone(), None)
        {
            return Err(Error::Unauthorized);
        }
        let parent: Option<String> = db
            .query_row(
                "SELECT companion FROM tokens WHERE digest=?",
                [&enrollment],
                |r| r.get(0),
            )
            .map_err(unavailable)?;
        let (device, label, kind) = match &parent {
            Some(parent) => companion(db, &claim, parent, kind, time)?,
            None => (
                claim.endpoint.clone(),
                valid_label(label)?.to_owned(),
                kind.map(kind_name),
            ),
        };
        let (visible, total) = db
            .query_row(
                "SELECT count(*) FILTER (WHERE forgotten=0), count(*)
             FROM devices
             WHERE account=? AND endpoint<>?",
                params![claim.account, claim.endpoint],
                |r| Ok((r.get::<_, usize>(0)?, r.get::<_, usize>(1)?)),
            )
            .map_err(unavailable)?;
        if visible >= 32 || total >= 1024 {
            return Err(Error::RateLimited);
        }
        db.execute("DELETE FROM tokens WHERE digest=?", [enrollment])
            .map_err(unavailable)?;
        db.execute(
            "INSERT INTO devices(account,endpoint,host,label,last_seen,device,kind)
             VALUES(?1,?2,?3,?4,?5,?6,?7)
             ON CONFLICT(endpoint) DO UPDATE SET signed_in=1,label=excluded.label,
             device=CASE WHEN ?8 THEN excluded.device ELSE coalesce(device,excluded.device) END,
             kind=coalesce(excluded.kind,kind)",
            params![
                claim.account,
                claim.endpoint,
                claim.role == Role::Host,
                label,
                time,
                device,
                kind,
                parent.is_some()
            ],
        )
        .map_err(unavailable)?;
    } else if !signed_in {
        return Err(Error::Unauthorized);
    }
    db.execute(
        "UPDATE devices SET last_seen=?1 WHERE endpoint=?2 AND last_seen<=?3",
        params![
            time,
            claim.endpoint,
            time.saturating_sub(ACTIVITY_CHECKPOINT_MS)
        ],
    )
    .map_err(unavailable)?;
    db.execute(
        "INSERT INTO leases(endpoint,expires,seen) VALUES(?,?,?)
         ON CONFLICT(endpoint) DO UPDATE SET expires=excluded.expires, seen=excluded.seen",
        params![claim.endpoint, time + 45000, time],
    )
    .map_err(unavailable)?;
    let token = issue(db, &claim.account, Some(&claim.endpoint), time)?;
    Ok(Reply::Session {
        token,
        snapshot: claim.snapshot(db, time)?,
    })
}

pub(super) fn actor(db: &Connection, account: &str, endpoint: &str, time: u64) -> Result<Claim> {
    db.query_row(
        "SELECT host
             FROM devices JOIN leases USING(endpoint)
             WHERE account=? AND endpoint=? AND suspended=0 AND signed_in=1 AND expires>?",
        params![account, endpoint, time],
        |r| {
            Ok(Claim {
                account: account.into(),
                endpoint: endpoint.into(),
                role: if r.get::<_, bool>(0)? {
                    Role::Host
                } else {
                    Role::Client
                },
            })
        },
    )
    .optional()
    .map_err(unavailable)?
    .ok_or(Error::Unauthorized)
}

impl Claim {
    pub(super) fn snapshot(&self, db: &Connection, time: u64) -> Result<Snapshot> {
        let (username, version, language, theme) = db
            .query_row(
                "SELECT username,version,language,theme FROM accounts WHERE id=?",
                [&self.account],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
            )
            .map_err(unavailable)?;
        let lease_until_ms = db
            .query_row(
                "SELECT expires FROM leases WHERE endpoint=?",
                [&self.endpoint],
                |r| r.get(0),
            )
            .map_err(unavailable)?;
        let mut stmt = db
            .prepare(
                "SELECT endpoint,host,label,suspended,
                    max(last_seen,coalesce(seen,0)),coalesce(expires,0)>?,
                    coalesce(device,endpoint),kind
             FROM devices LEFT JOIN leases USING(endpoint)
             WHERE account=? AND forgotten=0 ORDER BY host DESC,label,endpoint",
            )
            .map_err(unavailable)?;
        let devices = stmt
            .query_map(params![time, self.account], |r| {
                Ok(RemoteDirectoryDevice {
                    endpoint_id: r.get(0)?,
                    role: if r.get::<_, bool>(1)? {
                        Role::Host
                    } else {
                        Role::Client
                    },
                    label: r.get(2)?,
                    suspended: r.get(3)?,
                    last_seen_ms: r.get(4)?,
                    online: r.get(5)?,
                    device_id: Some(r.get(6)?),
                    kind: r.get::<_, Option<String>>(7)?.as_deref().and_then(kind_of),
                })
            })
            .map_err(unavailable)?
            .collect::<rusqlite::Result<Vec<_>>>()
            .map_err(unavailable)?;
        Ok(Snapshot {
            account_id: self.account.clone(),
            username,
            devices,
            lease_until_ms,
            version,
            language,
            theme,
            pending: self.pending(db, time)?,
            bindings: self.bindings(db, time)?,
        })
    }
}

fn kind_name(kind: Kind) -> String {
    match kind {
        Kind::Desktop => "desktop",
        Kind::Laptop => "laptop",
        Kind::Phone => "phone",
        Kind::Tablet => "tablet",
        Kind::Browser => "browser",
    }
    .into()
}
fn kind_of(name: &str) -> Option<Kind> {
    Some(match name {
        "desktop" => Kind::Desktop,
        "laptop" => Kind::Laptop,
        "phone" => Kind::Phone,
        "tablet" => Kind::Tablet,
        "browser" => Kind::Browser,
        _ => return None,
    })
}

pub(super) fn rename(db: &Connection, account: &str, endpoint: &str, label: &str) -> Result<Reply> {
    let label = valid_label(label)?;
    let (device, ..) = device_of(db, account, endpoint)?;
    db.execute(
        "UPDATE devices SET label=? WHERE account=? AND coalesce(device,endpoint)=?",
        params![label, account, device],
    )
    .map_err(unavailable)?;
    Ok(Reply::Ok)
}

/// Removing another device ends every key it holds. Within one device each key
/// signs out by itself, so turning off incoming access keeps outgoing access.
pub(super) fn remove(
    db: &Connection,
    actor: &Claim,
    endpoint: &str,
    forget: bool,
) -> Result<Reply> {
    let account = &actor.account;
    if same(db, account, &actor.endpoint, endpoint)? {
        return invalidate(db, account, endpoint, true, forget);
    }
    let (target, ..) = device_of(db, account, endpoint)?;
    let endpoints = db
        .prepare("SELECT endpoint FROM devices WHERE account=? AND coalesce(device,endpoint)=?")
        .and_then(|mut rows| {
            rows.query_map(params![account, target], |r| r.get::<_, String>(0))?
                .collect::<rusqlite::Result<Vec<_>>>()
        })
        .map_err(unavailable)?;
    for endpoint in endpoints {
        invalidate(db, account, &endpoint, true, forget)?;
    }
    Ok(Reply::Ok)
}

pub(super) fn invalidate(
    db: &Connection,
    account: &str,
    endpoint: &str,
    suspend: bool,
    forget: bool,
) -> Result<Reply> {
    if db
        .execute(
            "UPDATE devices SET suspended=max(suspended,?),forgotten=max(forgotten,?),signed_in=0
             WHERE account=? AND endpoint=?",
            params![suspend, forget, account, endpoint],
        )
        .map_err(unavailable)?
        != 1
    {
        return Err(Error::Forbidden);
    }
    for table in ["tokens", "challenges", "leases", "google_flows"] {
        db.execute(&format!("DELETE FROM {table} WHERE endpoint=?"), [endpoint])
            .map_err(unavailable)?;
    }
    // An unused companion sign-in must not outlive the key that asked for it.
    db.execute("DELETE FROM tokens WHERE companion=?", [endpoint])
        .map_err(unavailable)?;
    db.execute("DELETE FROM invitations WHERE host=?", [endpoint])
        .map_err(unavailable)?;
    db.execute(
        "DELETE FROM pending WHERE host=? OR client=?",
        params![endpoint, endpoint],
    )
    .map_err(unavailable)?;
    if suspend {
        db.execute(
            "DELETE FROM bindings WHERE host=? OR client=?",
            params![endpoint, endpoint],
        )
        .map_err(unavailable)?;
    }
    Ok(Reply::Ok)
}
