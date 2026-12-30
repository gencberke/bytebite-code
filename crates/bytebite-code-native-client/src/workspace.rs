//! Device-local project choices. The engine owns provider model and effort
//! memory. A project default stores only its instance and model, never effort.
use rusqlite::{Connection as Db, OpenFlags, params};
use std::{collections::HashMap, path::Path, time::Duration};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LaunchChoice {
    pub instance: String,
    pub model: String,
}

pub struct WorkspacePreferences {
    db: Option<Db>,
    defaults: HashMap<String, LaunchChoice>,
    last: Option<String>,
    draft: Option<String>,
}

impl WorkspacePreferences {
    pub(crate) fn open(dir: &Path) -> Self {
        Self::load(dir).unwrap_or_else(|_| Self {
            db: None,
            defaults: HashMap::new(),
            last: None,
            draft: None,
        })
    }

    pub fn project_default(&self, project: &str) -> Option<&LaunchChoice> {
        self.defaults.get(project)
    }

    pub fn last_project(&self) -> Option<&str> {
        self.last.as_deref()
    }

    pub fn draft_project(&self) -> Option<&str> {
        self.draft.as_deref()
    }

    fn load(dir: &Path) -> rusqlite::Result<Self> {
        let db = Db::open_with_flags(
            dir.join("projects.sqlite3"),
            OpenFlags::default() | OpenFlags::SQLITE_OPEN_NOFOLLOW,
        )?;
        db.busy_timeout(Duration::ZERO)?;
        db.execute_batch("CREATE TABLE IF NOT EXISTS defaults(project TEXT PRIMARY KEY,instance TEXT NOT NULL,model TEXT NOT NULL);
           CREATE TABLE IF NOT EXISTS recent(slot INTEGER PRIMARY KEY,project TEXT);")?;
        let defaults = db
            .prepare("SELECT project,instance,model FROM defaults")?
            .query_map([], |row| {
                Ok((
                    row.get(0)?,
                    LaunchChoice {
                        instance: row.get(1)?,
                        model: row.get(2)?,
                    },
                ))
            })?
            .collect::<rusqlite::Result<_>>()?;
        let read = |slot: i32| {
            db.query_row("SELECT project FROM recent WHERE slot=?", [slot], |row| {
                row.get(0)
            })
            .unwrap_or(None)
        };
        Ok(Self {
            defaults,
            last: read(0),
            draft: read(1),
            db: Some(db),
        })
    }

    #[must_use]
    pub fn save_default(&mut self, project: &str, value: Option<LaunchChoice>) -> bool {
        let Some(db) = &self.db else { return false };
        if let Some(choice) = value {
            if db
                .execute(
                    "INSERT OR REPLACE INTO defaults VALUES(?,?,?)",
                    params![project, choice.instance, choice.model],
                )
                .is_err()
            {
                return false;
            }
            self.defaults.insert(project.into(), choice);
        } else {
            if db
                .execute("DELETE FROM defaults WHERE project=?", [project])
                .is_err()
            {
                return false;
            }
            self.defaults.remove(project);
        }
        true
    }

    pub fn remember_session(&mut self, project: &str) {
        self.remember(Some(project), false);
    }

    /// Clearing the draft project must leave the last visited project intact.
    pub fn remember_draft(&mut self, project: Option<&str>) {
        self.remember(project, true);
    }

    fn remember(&mut self, project: Option<&str>, draft: bool) {
        let Some(db) = &self.db else { return };
        for (slot, current) in [(0, &mut self.last), (1, &mut self.draft)] {
            if (slot == 0 && project.is_none())
                || (slot == 1 && !draft)
                || current.as_deref() == project
            {
                continue;
            }
            if db
                .execute(
                    "INSERT OR REPLACE INTO recent VALUES(?,?)",
                    params![slot, project],
                )
                .is_ok()
            {
                *current = project.map(str::to_owned);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{Db, LaunchChoice, WorkspacePreferences};

    #[test]
    fn project_defaults_are_local_to_the_id_and_never_include_effort() {
        let directory = tempfile::tempdir().unwrap();
        // The host resolves the store parent before using SQLite NOFOLLOW.
        // macOS temporary directories often start with the /var symlink.
        let root = bytebite_code_contracts::path_spelling::canonical(directory.path()).unwrap();
        let mut prefs = WorkspacePreferences::open(&root);
        let choice = LaunchChoice {
            instance: "work".into(),
            model: "large".into(),
        };
        assert!(prefs.save_default("project-a", Some(choice.clone())));
        prefs.remember_draft(Some("project-a"));
        prefs.remember_session("project-b");
        drop(prefs);

        let mut prefs = WorkspacePreferences::open(&root);
        assert_eq!(prefs.project_default("project-a"), Some(&choice));
        assert!(prefs.project_default("project-b").is_none());
        assert_eq!(prefs.last_project(), Some("project-b"));
        assert_eq!(prefs.draft_project(), Some("project-a"));

        // A competing writer must not make an unsaved change visible to the picker.
        let writer = Db::open(root.join("projects.sqlite3")).unwrap();
        writer.execute_batch("BEGIN IMMEDIATE").unwrap();
        assert!(!prefs.save_default("project-a", None));
        prefs.remember_draft(Some("project-c"));
        assert_eq!(prefs.project_default("project-a"), Some(&choice));
        assert_eq!(prefs.last_project(), Some("project-b"));
        assert_eq!(prefs.draft_project(), Some("project-a"));
        writer.execute_batch("ROLLBACK").unwrap();

        assert!(prefs.save_default("project-a", None));
        prefs.remember_draft(None);
        drop(prefs);
        let reopened = WorkspacePreferences::open(&root);
        assert!(reopened.project_default("project-a").is_none());
        assert_eq!(reopened.last_project(), Some("project-b"));
        assert_eq!(reopened.draft_project(), None);
    }
}
