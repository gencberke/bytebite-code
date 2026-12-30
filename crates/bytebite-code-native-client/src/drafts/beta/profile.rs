//! Rehearsal only. The caller owns an isolated, locked candidate directory
//! and retains the original WebView export for recovery. Never open an engine,
//! apply a setting or replay an imported command as part of the transfer.
use super::{DraftStore, error, preferences, storage};
use rusqlite::{Connection, OptionalExtension, Transaction, params};
use serde::Deserialize;
use sha2::{Digest, Sha256};

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Profile {
    version: u32,
    transfer_id: String,
    #[serde(deserialize_with = "storage::decode")]
    local_storage: storage::Items,
}

pub(super) fn has_receipt(db: &Connection) -> Result<bool, String> {
    db.query_row(
        "SELECT EXISTS(SELECT 1 FROM sqlite_schema WHERE name='beta_transfer_v1')",
        [],
        |r| r.get(0),
    )
    .map_err(error)
}

impl DraftStore {
    /// Supply {"version":1,"transferId":"...","localStorage":{...}} and
    /// independently verified grants. Use a fresh disposable destination.
    /// Returns the number of new targets, fork tickets and preferences.
    /// Retry the original input after interruption or a lost completion reply.
    pub fn import_beta_profile(&self, json: &str, grants: &[&str]) -> Result<usize, String> {
        let tx = self.transaction()?;
        let count = Self::stage_profile(&tx, json, grants)?;
        tx.commit().map_err(error)?;
        Ok(count)
    }

    pub(super) fn stage_profile(
        tx: &Transaction<'_>,
        json: &str,
        grants: &[&str],
    ) -> Result<usize, String> {
        if json.len() > storage::MAX_BYTES {
            return Err("Beta profile exceeds 16 MiB.".into());
        }
        let profile: Profile =
            serde_json::from_str(json).map_err(|_| "Invalid beta profile envelope.")?;
        if profile.version != 1
            || !(1..=128).contains(&profile.transfer_id.len())
            || !profile
                .transfer_id
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"_-".contains(&b))
        {
            return Err("Unsupported beta profile version or transfer ID.".into());
        }
        // Recheck grants even for an already committed transfer. The receipt
        // is an idempotency guard, never evidence of present authorization.
        for key in profile.local_storage.keys() {
            storage::scoped(key, grants)?;
        }
        let digest = Sha256::digest(serde_json::to_vec(&profile.local_storage).map_err(error)?);
        if has_receipt(tx)? {
            let same: bool = tx
                .query_row(
                    "SELECT transfer_id=? AND digest=? FROM beta_transfer_v1 WHERE singleton=1",
                    params![profile.transfer_id, &digest[..]],
                    |r| r.get(0),
                )
                .map_err(error)?;
            return if same {
                Ok(0)
            } else {
                Err("This destination already belongs to another profile export.".into())
            };
        }
        let occupied: bool = tx
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM composer) OR EXISTS(
             SELECT 1 FROM sqlite_schema WHERE name IN ('beta_forks_v1','beta_preferences_v1'))",
                [],
                |r| r.get(0),
            )
            .map_err(error)?;
        if occupied {
            return Err("Rehearse the transfer in a new isolated profile.".into());
        }
        tx.execute_batch(
            "CREATE TABLE beta_transfer_v1(
                singleton INTEGER PRIMARY KEY CHECK(singleton=1),
                transfer_id TEXT NOT NULL, digest BLOB NOT NULL
             );
             CREATE TABLE beta_preferences_v1(
                scope TEXT NOT NULL, name TEXT NOT NULL, value TEXT NOT NULL,
                PRIMARY KEY(scope,name)
             ) WITHOUT ROWID;",
        )
        .map_err(error)?;
        let preferences = preferences::write(tx, &profile.local_storage)?;
        let count = Self::write_beta(tx, profile.local_storage, grants)?;
        tx.execute(
            "INSERT INTO beta_transfer_v1 VALUES(1,?,?)",
            params![profile.transfer_id, &digest[..]],
        )
        .map_err(error)?;
        Ok(count + preferences)
    }

    /// Read an archived value, without changing the active app's settings.
    /// Local names are full beta keys. A verified remote scope uses "sidebar".
    pub fn beta_preference(
        &self,
        scope: &str,
        name: &str,
        grants: &[&str],
    ) -> Result<Option<String>, String> {
        if !scope.is_empty() {
            storage::check_grant(scope, grants)?;
        }
        if !has_receipt(&self.db)? {
            return Ok(None);
        }
        self.db
            .query_row(
                "SELECT value FROM beta_preferences_v1 WHERE scope=? AND name=?",
                [scope, name],
                |r| r.get(0),
            )
            .optional()
            .map_err(error)
    }

    /// Call only on authoritative revocation, never on a lease timeout. Keep
    /// the transfer receipt so retry cannot resurrect this pairing's data.
    #[cfg(test)]
    pub fn revoke_beta_grant(&self, scope: &str) -> Result<(), String> {
        storage::check_grant(scope, &[scope])?;
        let tx = self.transaction()?;
        if !has_receipt(&tx)? {
            return Err("Expected an isolated beta transfer.".into());
        }
        tx.execute("DELETE FROM composer WHERE scope=?", [scope])
            .map_err(error)?;
        tx.execute("DELETE FROM beta_preferences_v1 WHERE scope=?", [scope])
            .map_err(error)?;
        if tx
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM sqlite_schema WHERE name='beta_forks_v1')",
                [],
                |r| r.get::<_, bool>(0),
            )
            .map_err(error)?
        {
            tx.execute("DELETE FROM beta_forks_v1 WHERE scope=?", [scope])
                .map_err(error)?;
        }
        tx.commit().map_err(error)
    }
}
