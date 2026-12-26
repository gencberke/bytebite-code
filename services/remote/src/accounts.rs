use super::*;
use argon2::{Argon2, PasswordHash, PasswordHasher, PasswordVerifier, password_hash::SaltString};

fn hash(password: &str) -> Result<String> {
    let salt = SaltString::encode_b64(&iroh::SecretKey::generate().to_bytes()[..16])
        .map_err(unavailable)?;
    Argon2::default()
        .hash_password(password.as_bytes(), &salt)
        .map(|h| h.to_string())
        .map_err(unavailable)
}

fn account(db: &Connection, username: &str) -> Result<Option<(String, String, String)>> {
    db.query_row(
        "SELECT id,password,recovery FROM accounts WHERE username=?",
        [username],
        |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
    )
    .optional()
    .map_err(unavailable)
}

impl Directory {
    pub(super) fn credentials(&self, ip: IpAddr, call: Call) -> Result<Reply> {
        let time = now();
        self.limit(format!("account:{ip}"), 20, time)?;
        let (username, password, register, code) = match call {
            Call::Register { username, password } => {
                self.limit(format!("register:{ip}"), 5, time)?;
                (username, password, true, None)
            }
            Call::Login { username, password } => (username, password, false, None),
            Call::Recover {
                username,
                new_password,
                recovery_code,
            } => (username, new_password, false, Some(recovery_code)),
            _ => return Err(Error::Invalid),
        };
        let username = username.to_ascii_lowercase();
        if !(3..=32).contains(&username.len())
            || !username
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"_.-".contains(&b))
            || !(12..=256).contains(&password.len())
        {
            return Err(Error::Invalid);
        }
        self.limit(format!("user:{username}"), 12, time)?;
        let previous = account(&*self.lock()?, &username)?;
        // Never hold the database lock during Argon2: a login burst must not stall renewal.
        let replacement = if register || code.is_some() {
            Some(hash(&password)?)
        } else {
            let Some((_, stored, _)) = &previous else {
                hash(&password)?;
                return Err(Error::Unauthorized);
            };
            let verifier = PasswordHash::new(stored).map_err(unavailable)?;
            Argon2::default()
                .verify_password(password.as_bytes(), &verifier)
                .map_err(|_| Error::Unauthorized)?;
            None
        };
        let mut db = self.lock()?;
        let tx = db.transaction().map_err(unavailable)?;
        if account(&tx, &username)? != previous {
            return Err(Error::Conflict);
        }
        let recovery_code = replacement.as_ref().map(|_| random());
        let recovery = recovery_code.as_deref().map(digest);
        let id = if register {
            if previous.is_some() {
                return Err(Error::Conflict);
            }
            if tx
                .query_row("SELECT count(*) FROM accounts", [], |r| {
                    r.get::<_, usize>(0)
                })
                .map_err(unavailable)?
                >= 10000
            {
                return Err(Error::RateLimited);
            }
            let id = random();
            tx.execute(
                "INSERT INTO accounts(id,username,password,recovery) VALUES(?,?,?,?)",
                params![id, username, replacement, recovery],
            )
            .map_err(unavailable)?;
            id
        } else {
            let (id, _, _) = previous.ok_or(Error::Unauthorized)?;
            if let Some(code) = code {
                if tx
                    .execute(
                        "UPDATE accounts SET password=?,recovery=? WHERE id=? AND recovery=?",
                        params![replacement, recovery, id, digest(&code)],
                    )
                    .map_err(unavailable)?
                    != 1
                {
                    return Err(Error::Unauthorized);
                }
                reset_devices(&tx, &id)?;
            }
            id
        };
        let result = issue_account(&tx, id, recovery_code, now())?;
        tx.commit().map_err(unavailable)?;
        Ok(result)
    }
}

fn reset_devices(db: &Connection, account: &str) -> Result<()> {
    google::unlink(db, account)?;
    db.execute(
        "DELETE FROM leases WHERE endpoint IN (SELECT endpoint FROM devices WHERE account=?)",
        [account],
    )
    .map_err(unavailable)?;
    for table in ["bindings", "tokens", "challenges", "invitations", "pending"] {
        db.execute(&format!("DELETE FROM {table} WHERE account=?"), [account])
            .map_err(unavailable)?;
    }
    db.execute(
        "UPDATE devices SET signed_in=0,suspended=1,forgotten=1 WHERE account=?",
        [account],
    )
    .map_err(unavailable)?;
    Ok(())
}

pub(crate) fn issue_account(
    db: &Connection,
    account_id: String,
    recovery_code: Option<String>,
    time: u64,
) -> Result<Reply> {
    Ok(Reply::Account {
        token: issue(db, &account_id, None, time)?,
        account_id,
        recovery_code,
    })
}
