//! A remote fork ticket is an uncertain intent, not a local CreateFork command.
//! Preserve the exact point and reviewed revision for later reconciliation.
use super::error;
use rusqlite::{Transaction, params};
use serde::Deserialize;

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(super) struct Ticket {
    pub intent_id: String,
    revision: String,
}

impl Ticket {
    pub fn parse(point: &str, value: &str) -> Result<Self, String> {
        let pair: [String; 2] = serde_json::from_str(point).map_err(error)?;
        let ticket: Self = serde_json::from_str(value).map_err(error)?;
        if pair.iter().any(|s| s.is_empty() || s.contains('\0'))
            || serde_json::to_string(&pair).map_err(error)? != point
            || !(1..=128).contains(&ticket.intent_id.len())
            || !ticket
                .intent_id
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"_-".contains(&b))
            || !(1..=256).contains(&ticket.revision.encode_utf16().count())
        {
            return Err("Invalid remote fork ticket.".into());
        }
        Ok(ticket)
    }
    pub fn store(self, tx: &Transaction<'_>, scope: &str, point: &str) -> Result<usize, String> {
        tx.execute_batch(
            "CREATE TABLE IF NOT EXISTS beta_forks_v1(
            scope TEXT NOT NULL, point TEXT NOT NULL, intent TEXT NOT NULL, revision TEXT NOT NULL,
            PRIMARY KEY(scope,point), UNIQUE(scope,intent)
        ) WITHOUT ROWID;",
        )
        .map_err(error)?;
        let changed = tx
            .execute(
                "INSERT INTO beta_forks_v1(scope,point,intent,revision) VALUES(?,?,?,?)
            ON CONFLICT(scope,point) DO NOTHING",
                params![scope, point, self.intent_id, self.revision],
            )
            .map_err(error)?;
        if changed == 0
            && !tx
                .query_row(
                    "SELECT intent=? AND revision=? FROM beta_forks_v1 WHERE scope=? AND point=?",
                    params![self.intent_id, self.revision, scope, point],
                    |r| r.get::<_, bool>(0),
                )
                .map_err(error)?
        {
            return Err("An unresolved fork already exists for this response.".into());
        }
        Ok(changed)
    }
}
