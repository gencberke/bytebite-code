//! Build a candidate beside its unpublished staging directory.
//! Never discover a profile, launch an engine or dispatch imported commands.
#[cfg(feature = "acceptance")]
use super::profile;
use super::{DraftStore, LOCAL, error};
#[cfg(all(test, feature = "acceptance"))]
use bytebite_code_contracts::{Setting, SettingsSnapshot};
#[cfg(feature = "acceptance")]
use rusqlite::OpenFlags;
use rusqlite::{Connection, params};
use serde_json::{Value, json};
use std::path::Path;

#[cfg(all(test, feature = "acceptance"))]
const CHANNEL: &str = "bytebite.appUpdateChannel";

impl DraftStore {
    #[cfg(feature = "acceptance")]
    pub(crate) fn verify_beta_candidate(
        dir: &Path,
        json: &str,
        grants: &[&str],
    ) -> Result<(), String> {
        let mut db = Connection::open_with_flags(
            dir.join("composer.sqlite3"),
            OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NOFOLLOW,
        )
        .map_err(error)?;
        let tx = db.transaction().map_err(error)?;
        if !profile::has_receipt(&tx)? {
            return Err("The candidate is not a beta rehearsal.".into());
        }
        Self::stage_profile(&tx, json, grants)?;
        Ok(())
    }

    /// Project only into a disposable view of the current settings. Never write
    /// pairing choices to the host. Recompute from the original settings on
    /// grant changes so a revoked sidebar cannot survive in a shared snapshot.
    #[cfg(all(test, feature = "acceptance"))]
    pub fn beta_settings(
        &self,
        scope: &str,
        grants: &[&str],
        current: &SettingsSnapshot,
    ) -> Result<SettingsSnapshot, String> {
        let (name, key) = if scope == LOCAL {
            (CHANNEL, CHANNEL)
        } else {
            ("sidebar", crate::activity::SIDEBAR_SETTING_KEY)
        };
        let mut view = current.clone();
        if let Some(raw) = self.beta_preference(scope, name, grants)?
            && !view.settings.iter().any(|s| s.key == key)
        {
            view.settings.push(Setting {
                key: key.into(),
                value: if scope == LOCAL {
                    Value::String(raw)
                } else {
                    serde_json::from_str(&raw).map_err(error)?
                },
            });
        }
        Ok(view)
    }

    pub(crate) fn seed_local_preferences(&self, dir: &Path) -> Result<(), String> {
        let mut layout = serde_json::Map::new();
        let mut projects = Connection::open(dir.join("projects.sqlite3")).map_err(error)?;
        let tx = projects.transaction().map_err(error)?;
        tx.execute_batch(
            "CREATE TABLE defaults(project TEXT PRIMARY KEY,instance TEXT NOT NULL,model TEXT NOT NULL);
             CREATE TABLE recent(slot INTEGER PRIMARY KEY,project TEXT);",
        ).map_err(error)?;
        let mut stmt = self
            .db
            .prepare("SELECT name,value FROM beta_preferences_v1 WHERE scope=?")
            .map_err(error)?;
        let mut rows = stmt.query([LOCAL]).map_err(error)?;
        while let Some(row) = rows.next().map_err(error)? {
            let name: String = row.get(0).map_err(error)?;
            let raw: String = row.get(1).map_err(error)?;
            match name.as_str() {
                "bytebite.lastProject" | "bytebite.draftProject" => {
                    tx.execute(
                        "INSERT INTO recent VALUES(?,?)",
                        params![name == "bytebite.draftProject", raw],
                    )
                    .map_err(error)?;
                }
                "bytebite.activityFilters" => write_preference(dir, "activity-filters.json", &raw)?,
                "bytebite.foldedGroups" => {
                    let groups: Vec<Option<String>> = serde_json::from_str(&raw).map_err(error)?;
                    let keys: Vec<_> = groups
                        .iter()
                        .map(|group| format!("projects:{}", group.as_deref().unwrap_or("recents")))
                        .collect();
                    layout.insert("collapsed".into(), json!(keys));
                }
                "sphyrna.windowLayout.v1.collapsed" => {
                    layout.insert("sidebar".into(), json!(raw == "false"));
                }
                "sphyrna.windowLayout.v1.sidebar" | "sphyrna.windowLayout.v1.workspace" => {
                    let field = if name.ends_with(".sidebar") {
                        "sidebar_width"
                    } else {
                        "panel_width"
                    };
                    layout.insert(field.into(), json!(raw.parse::<f32>().map_err(error)?));
                }
                _ => {
                    if let Some(id) = name.strip_prefix("bytebite.projectModel.") {
                        let choice: Value = serde_json::from_str(&raw).map_err(error)?;
                        tx.execute(
                            "INSERT INTO defaults VALUES(?,?,?)",
                            params![id, choice["instance"].as_str(), choice["model"].as_str()],
                        )
                        .map_err(error)?;
                    }
                }
            }
        }
        tx.commit().map_err(error)?;
        if !layout.is_empty() {
            write_preference(
                dir,
                "window-layout.json",
                &Value::Object(layout).to_string(),
            )?;
        }
        Ok(())
    }
}

fn write_preference(dir: &Path, name: &str, raw: &str) -> Result<(), String> {
    use std::io::Write;
    if raw.len() > 1024 * 1024 {
        return Err("The preference exceeds the native reader's limit.".into());
    }
    let mut file = tempfile::NamedTempFile::new_in(dir).map_err(error)?;
    file.write_all(raw.as_bytes()).map_err(error)?;
    file.as_file().sync_all().map_err(error)?;
    file.persist_noclobber(dir.join(name)).map_err(error)?;
    Ok(())
}
