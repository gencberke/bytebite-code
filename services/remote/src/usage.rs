//! Optional, non-authoritative host totals. No query from another device,
//! event log, provider messages or API credentials belong here.
use super::*;
use bytebite_code_contracts::RemoteModelUsage;
use std::collections::HashSet;

const DAY: u64 = 86_400_000;

pub(super) fn open(db: &Connection) -> rusqlite::Result<()> {
    // Additive and readable by previous schema-3 gateways during rollback.
    db.execute_batch(
        "CREATE TABLE IF NOT EXISTS daily_usage(
            day INTEGER NOT NULL, host TEXT NOT NULL REFERENCES devices(endpoint),
            run TEXT NOT NULL, model TEXT NOT NULL, turns INTEGER NOT NULL,
            input_tokens INTEGER NOT NULL, output_tokens INTEGER NOT NULL,
            PRIMARY KEY(day,host,run,model)
        ) STRICT, WITHOUT ROWID;
        CREATE INDEX IF NOT EXISTS usage_host ON daily_usage(host);
        CREATE TRIGGER IF NOT EXISTS forget_usage AFTER UPDATE OF signed_in ON devices
        WHEN NEW.signed_in=0
        BEGIN
            DELETE FROM daily_usage WHERE host=NEW.endpoint;
        END;",
    )?;
    expire(db, now())
}

fn expire(db: &Connection, time: u64) -> rusqlite::Result<()> {
    db.execute(
        "DELETE FROM daily_usage WHERE day < ?",
        [(time / DAY).saturating_sub(6)],
    )?;
    Ok(())
}

pub(super) async fn maintain(directory: Directory) {
    loop {
        tokio::time::sleep(std::time::Duration::from_secs(3600)).await;
        let directory = directory.clone();
        let ok = tokio::task::spawn_blocking(move || {
            directory.lock().is_ok_and(|db| expire(&db, now()).is_ok())
        })
        .await;
        if !matches!(ok, Ok(true)) {
            eprintln!("Could not expire usage totals. Retrying in one hour.");
        }
    }
}

pub(super) fn report(
    db: &Connection,
    actor: &devices::Claim,
    time: u64,
    day: u32,
    run: String,
    totals: Vec<RemoteModelUsage>,
) -> Result<Reply> {
    if actor.role != Role::Host {
        return Err(Error::Forbidden);
    }
    let today = time / DAY;
    let mut models = HashSet::new();
    if !(today.saturating_sub(1)..=today).contains(&u64::from(day))
        || run.len() != 32
        || !run.bytes().all(|b| b.is_ascii_hexdigit())
        || !(1..=64).contains(&totals.len())
        || totals.iter().any(|m| {
            m.model != RemoteModelUsage::public_model(&m.model)
                || !models.insert(&m.model)
                || !(1..=4096).contains(&m.turns)
                || m.input_tokens.max(m.output_tokens) > u64::from(m.turns) * u64::from(u32::MAX)
        })
    {
        return Err(Error::Invalid);
    }
    let runs: u32 = db
        .query_row(
            "SELECT count(DISTINCT run) FROM daily_usage WHERE day=? AND host=? AND run<>?",
            params![day, actor.endpoint, run],
            |r| r.get(0),
        )
        .map_err(unavailable)?;
    if runs >= 32 {
        return Err(Error::RateLimited);
    }
    // Lost replies and out-of-order updates never add a second copy.
    let mut write = db
        .prepare_cached(
            "INSERT INTO daily_usage VALUES(?,?,?,?,?,?,?)
         ON CONFLICT(day,host,run,model) DO UPDATE SET turns=excluded.turns,
           input_tokens=excluded.input_tokens,output_tokens=excluded.output_tokens
         WHERE excluded.turns>daily_usage.turns AND excluded.input_tokens>=daily_usage.input_tokens
           AND excluded.output_tokens>=daily_usage.output_tokens",
        )
        .map_err(unavailable)?;
    for m in &totals {
        write
            .execute(params![
                day,
                actor.endpoint,
                run,
                m.model,
                m.turns,
                m.input_tokens,
                m.output_tokens
            ])
            .map_err(unavailable)?;
    }
    Ok(Reply::Ok)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn retention_keeps_today_and_six_previous_utc_days() {
        let db = Connection::open_in_memory().unwrap();
        db.execute_batch(include_str!("schema.sql")).unwrap();
        open(&db).unwrap();
        db.execute_batch(
            "INSERT INTO accounts(id,username,password,recovery) VALUES('a','u','p','r');
             INSERT INTO devices(account,endpoint,host,label,last_seen) VALUES('a','h',1,'pc',0);
             INSERT INTO daily_usage VALUES(1,'h','one','other',1,1,1),(2,'h','two','other',1,2,2);"
        ).unwrap();
        expire(&db, 8 * DAY).unwrap();
        let kept: (u32, u32) = db
            .query_row("SELECT count(*),min(day) FROM daily_usage", [], |r| {
                Ok((r.get(0)?, r.get(1)?))
            })
            .unwrap();
        assert_eq!(kept, (1, 2));
    }
}
