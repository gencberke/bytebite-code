use super::devices::Claim;
use super::*;
use bytebite_code_contracts::{
    RemoteDirectoryBinding as Binding, RemotePairRequest as Request, RemoteScope as Scope,
};

fn validate(scopes: &[Scope]) -> Result<()> {
    if !Scope::valid_set(scopes) {
        return Err(Error::Invalid);
    }
    Ok(())
}

fn code() -> String {
    const SYMBOLS: &[u8; 32] = b"0123456789ABCDEFGHJKMNPQRSTVWXYZ";
    iroh::SecretKey::generate().to_bytes()[..12]
        .iter()
        .map(|b| SYMBOLS[(b & 31) as usize] as char)
        .collect()
}

fn digits(host: &str, client: &str, request: &str) -> String {
    let hash = Sha256::digest(format!("ByteBite pair v1\n{host}\n{client}\n{request}"));
    let n = u32::from_be_bytes([hash[0], hash[1], hash[2], hash[3]]);
    format!("{:08}", n % 100000000)
}

impl Claim {
    pub(super) fn pair(&self, db: &Connection, call: Call, time: u64) -> Result<Reply> {
        let account = &self.account;
        let endpoint = &self.endpoint;
        match (self.role, call) {
            (Role::Host, Call::Invite) => {
                let code = code();
                let expires_at_ms = time + 120000;
                db.execute(
                    "INSERT OR REPLACE INTO invitations VALUES(?,?,?,?)",
                    params![account, endpoint, digest(&code), expires_at_ms],
                )
                .map_err(unavailable)?;
                Ok(Reply::Invitation {
                    code,
                    host_id: endpoint.clone(),
                    expires_at_ms,
                })
            }
            (Role::Client, Call::Redeem { code, scopes }) => {
                validate(&scopes)?;
                let code = code.replace([' ', '-'], "").to_ascii_uppercase();
                let host_id: String = db
                    .query_row(
                        "DELETE
             FROM invitations
             WHERE account=? AND digest=? AND expires>?
             RETURNING host",
                        params![account, digest(&code), time],
                        |r| r.get(0),
                    )
                    .optional()
                    .map_err(unavailable)?
                    .ok_or(Error::Expired)?;
                self.ask(db, host_id, scopes, time)
            }
            (Role::Client, Call::Request { host_id, scopes }) => {
                validate(&scopes)?;
                self.ask(db, host_id, scopes, time)
            }
            (
                Role::Host,
                Call::Decide {
                    request_id,
                    approve,
                    scopes,
                },
            ) => {
                let (client, requested): (String, String) = db
                    .query_row(
                        "DELETE
             FROM pending
             WHERE account=? AND host=? AND request=? AND expires>?
             RETURNING client,scopes",
                        params![account, endpoint, request_id, time],
                        |r| Ok((r.get(0)?, r.get(1)?)),
                    )
                    .optional()
                    .map_err(unavailable)?
                    .ok_or(Error::Expired)?;
                if approve {
                    validate(&scopes)?;
                    let requested: Vec<Scope> =
                        serde_json::from_str(&requested).map_err(unavailable)?;
                    if scopes.iter().any(|s| !requested.contains(s)) {
                        return Err(Error::Forbidden);
                    }
                    db.execute(
                        "INSERT OR REPLACE INTO bindings VALUES(?,?,?,?,?)",
                        params![
                            account,
                            endpoint,
                            client,
                            request_id,
                            serde_json::to_string(&scopes).map_err(unavailable)?
                        ],
                    )
                    .map_err(unavailable)?;
                }
                Ok(Reply::Ok)
            }
            (Role::Host, Call::Revoke { client_id }) => {
                for table in ["pending", "bindings"] {
                    db.execute(
                        &format!("DELETE FROM {table} WHERE account=? AND host=? AND client=?"),
                        params![account, endpoint, client_id],
                    )
                    .map_err(unavailable)?;
                }
                Ok(Reply::Ok)
            }
            _ => Err(Error::Forbidden),
        }
    }

    /// The computer has to be online: its owner decides there within two minutes.
    fn ask(
        &self,
        db: &Connection,
        host_id: String,
        scopes: Vec<Scope>,
        time: u64,
    ) -> Result<Reply> {
        if devices::actor(db, &self.account, &host_id, time)?.role != Role::Host {
            return Err(Error::Forbidden);
        }
        if devices::same(db, &self.account, &self.endpoint, &host_id)? {
            return Err(Error::Invalid);
        }
        let request_id = random();
        db.execute(
            "INSERT OR REPLACE INTO pending VALUES(?,?,?,?,?,?)",
            params![
                self.account,
                host_id,
                self.endpoint,
                request_id,
                serde_json::to_string(&scopes).map_err(unavailable)?,
                time + 120000
            ],
        )
        .map_err(unavailable)?;
        let request = self
            .pending(db, time)?
            .into_iter()
            .find(|r| r.request_id == request_id)
            .ok_or(Error::Unavailable)?;
        Ok(Reply::Pending { request })
    }

    pub(super) fn pending(&self, db: &Connection, time: u64) -> Result<Vec<Request>> {
        let mut stmt=db.prepare("SELECT p.host,p.client,p.request,p.scopes,p.expires,d.label FROM pending p JOIN devices d ON p.client=d.endpoint AND d.account=p.account WHERE p.account=?1 AND (p.host=?2 OR p.client=?2) AND p.expires>?3 ORDER BY p.expires,p.request").map_err(unavailable)?;
        let mut rows = stmt
            .query(params![self.account, self.endpoint, time])
            .map_err(unavailable)?;
        let mut requests = Vec::new();
        while let Some(row) = rows.next().map_err(unavailable)? {
            let host_id: String = row.get(0).map_err(unavailable)?;
            let client_id: String = row.get(1).map_err(unavailable)?;
            let request_id: String = row.get(2).map_err(unavailable)?;
            requests.push(Request {
                digits: digits(&host_id, &client_id, &request_id),
                host_id,
                client_id,
                request_id,
                scopes: serde_json::from_str(&row.get::<_, String>(3).map_err(unavailable)?)
                    .map_err(unavailable)?,
                expires_at_ms: row.get(4).map_err(unavailable)?,
                label: row.get(5).map_err(unavailable)?,
            });
        }
        Ok(requests)
    }

    pub(super) fn bindings(&self, db: &Connection, time: u64) -> Result<Vec<Binding>> {
        let mut stmt=db.prepare("SELECT b.host,b.client,b.request,b.scopes,
    min(coalesce(h.expires,0),coalesce(c.expires,0))>?3
    FROM bindings b LEFT JOIN leases h ON h.endpoint=b.host LEFT JOIN leases c ON c.endpoint=b.client
    WHERE b.account=?1 AND (b.host=?2 OR b.client=?2) ORDER BY b.request").map_err(unavailable)?;
        let mut rows = stmt
            .query(params![self.account, self.endpoint, time])
            .map_err(unavailable)?;
        let mut bindings = Vec::new();
        while let Some(row) = rows.next().map_err(unavailable)? {
            bindings.push(Binding {
                host_id: row.get(0).map_err(unavailable)?,
                client_id: row.get(1).map_err(unavailable)?,
                request_id: row.get(2).map_err(unavailable)?,
                scopes: serde_json::from_str(&row.get::<_, String>(3).map_err(unavailable)?)
                    .map_err(unavailable)?,
                active: row.get(4).map_err(unavailable)?,
            });
        }
        Ok(bindings)
    }
}
