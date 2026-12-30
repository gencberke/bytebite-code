//! A launch can change the engine selection before its receipt reaches the UI.
//! Reserve the exact operation before dispatch, then hold its destination until
//! the session appears. Loading this journal never dispatches a command.
use super::*;
use rusqlite::{Connection as Db, OpenFlags, OptionalExtension, params};
use std::path::Path;

pub(super) struct Journal(Db);

#[derive(Clone)]
pub(super) struct Launch {
    pub command: Command,
    pub destination: Option<String>,
    pub origin: Option<fork::Origin>,
    pub sending: bool,
}

impl Launch {
    pub fn source(&self) -> &str {
        match &self.command {
            Command::CreateFork { session_id, .. } | Command::StartSideChat { session_id, .. } => {
                session_id
            }
            _ => unreachable!("only validated branch commands enter the journal"),
        }
    }

    pub fn fork(&self) -> bool {
        matches!(self.command, Command::CreateFork { .. })
    }

    pub fn matches(&self, row: &SessionSummary) -> bool {
        self.destination.as_ref() == Some(&row.id)
            && match &self.command {
                Command::CreateFork {
                    session_id,
                    turn_id: Some(turn),
                    ..
                } => row
                    .fork
                    .as_ref()
                    .is_some_and(|f| f.source_id == *session_id && f.turn_id == *turn),
                Command::StartSideChat { session_id, .. } => {
                    row.side_chat_parent_id.as_ref() == Some(session_id)
                }
                _ => false,
            }
    }
}

fn valid(command: &Command) -> bool {
    !command.id().is_empty()
        && match command {
            Command::CreateFork {
                session_id,
                turn_id: Some(turn),
                ..
            } => !session_id.is_empty() && !turn.is_empty(),
            Command::StartSideChat {
                session_id, text, ..
            } => !session_id.is_empty() && !text.trim().is_empty(),
            _ => false,
        }
}

pub(super) const STORAGE: &str =
    "Could not save or read Side chat and fork data. Check the profile storage before continuing.";

impl Journal {
    pub fn open(dir: &Path) -> Result<(Self, Vec<Launch>), String> {
        let dir = bytebite_code_contracts::path_spelling::canonical(dir).map_err(|_| STORAGE)?;
        let db = Db::open_with_flags(
            dir.join("branches.sqlite3"),
            OpenFlags::default() | OpenFlags::SQLITE_OPEN_NOFOLLOW,
        )
        .map_err(|_| STORAGE)?;
        db.busy_timeout(Duration::ZERO).map_err(|_| STORAGE)?;
        db.execute_batch(
            "PRAGMA synchronous=FULL; PRAGMA secure_delete=ON;
            CREATE TABLE IF NOT EXISTS drafts(parent TEXT PRIMARY KEY, body TEXT NOT NULL);
            CREATE TABLE IF NOT EXISTS launches(
                token TEXT PRIMARY KEY, parent TEXT NOT NULL, fork INTEGER NOT NULL,
                command TEXT NOT NULL, destination TEXT, UNIQUE(parent,fork)
            );",
        )
        .map_err(|_| STORAGE)?;
        let mut pending = Vec::new();
        {
            let mut query = db
                .prepare("SELECT token,parent,fork,command,destination FROM launches")
                .map_err(|_| STORAGE)?;
            let mut rows = query.query([]).map_err(|_| STORAGE)?;
            while let Some(row) = rows.next().map_err(|_| STORAGE)? {
                let encoded: String = row.get(3).map_err(|_| STORAGE)?;
                let command: Command = serde_json::from_str(&encoded).map_err(|_| STORAGE)?;
                let launch = Launch {
                    command,
                    destination: row.get(4).map_err(|_| STORAGE)?,
                    origin: None,
                    sending: false,
                };
                if !valid(&launch.command)
                    || launch.command.id() != row.get::<_, String>(0).map_err(|_| STORAGE)?
                    || launch.source() != row.get::<_, String>(1).map_err(|_| STORAGE)?
                    || launch.fork() != row.get::<_, bool>(2).map_err(|_| STORAGE)?
                {
                    return Err(STORAGE.into());
                }
                pending.push(launch);
            }
        }
        Ok((Self(db), pending))
    }

    pub fn draft(&self, parent: &str) -> Result<String, String> {
        Ok(self
            .0
            .query_row("SELECT body FROM drafts WHERE parent=?1", [parent], |row| {
                row.get(0)
            })
            .optional()
            .map_err(|_| STORAGE)?
            .unwrap_or_default())
    }

    pub fn save(&self, parent: &str, body: &str) -> Result<(), String> {
        if body.is_empty() {
            self.0
                .execute("DELETE FROM drafts WHERE parent=?1", [parent])
                .map_err(|_| STORAGE)?;
        } else {
            self.0
                .execute(
                    "INSERT OR REPLACE INTO drafts VALUES(?1,?2)",
                    [parent, body],
                )
                .map_err(|_| STORAGE)?;
        }
        Ok(())
    }

    pub fn reserve(&self, command: Command) -> Result<Launch, String> {
        if !valid(&command) {
            return Err(STORAGE.into());
        }
        let launch = Launch {
            command,
            destination: None,
            origin: None,
            sending: false,
        };
        let encoded = serde_json::to_string(&launch.command).map_err(|_| STORAGE)?;
        let tx = self.0.unchecked_transaction().map_err(|_| STORAGE)?;
        if let Command::StartSideChat { text, .. } = &launch.command {
            tx.execute(
                "INSERT OR REPLACE INTO drafts VALUES(?1,?2)",
                [launch.source(), text],
            )
            .map_err(|_| STORAGE)?;
        }
        tx.execute(
            "INSERT INTO launches(token,parent,fork,command) VALUES(?1,?2,?3,?4)",
            params![launch.command.id(), launch.source(), launch.fork(), encoded],
        )
        .map_err(|_| STORAGE)?;
        tx.commit().map_err(|_| STORAGE)?;
        Ok(launch)
    }

    pub fn accept(&self, launch: &Launch, dest: &str) -> Result<(), String> {
        if dest.is_empty() || dest == launch.source() {
            return Err("Invalid session receipt.".into());
        }
        let tx = self.0.unchecked_transaction().map_err(|_| STORAGE)?;
        let updated = tx
            .execute(
                "UPDATE launches SET destination=?1 WHERE token=?2 AND destination IS NULL",
                [dest, launch.command.id()],
            )
            .map_err(|_| STORAGE)?;
        if updated != 1 {
            return Err(STORAGE.into());
        }
        if let Command::StartSideChat { text, .. } = &launch.command {
            tx.execute(
                "DELETE FROM drafts WHERE parent=?1 AND body=?2",
                [launch.source(), text],
            )
            .map_err(|_| STORAGE)?;
        }
        tx.commit().map_err(|_| STORAGE)?;
        Ok(())
    }

    pub fn reject(&self, launch: &Launch) -> Result<(), String> {
        let tx = self.0.unchecked_transaction().map_err(|_| STORAGE)?;
        if tx
            .execute(
                "DELETE FROM launches WHERE token=?1 AND parent=?2 AND destination IS NULL",
                [launch.command.id(), launch.source()],
            )
            .map_err(|_| STORAGE)?
            != 1
        {
            return Err(STORAGE.into());
        }
        if let Command::StartSideChat { text, .. } = &launch.command {
            tx.execute(
                "DELETE FROM drafts WHERE parent=?1 AND body=?2",
                [launch.source(), text],
            )
            .map_err(|_| STORAGE)?;
        }
        tx.commit().map_err(|_| STORAGE)?;
        Ok(())
    }

    pub fn finish(&self, token: &str) -> Result<(), String> {
        self.0
            .execute("DELETE FROM launches WHERE token=?1", [token])
            .map_err(|_| STORAGE)?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::{Command, Journal};

    #[test]
    fn a_lost_receipt_cannot_replace_a_fork_or_move_its_boundary() {
        let dir = tempfile::tempdir().unwrap();
        let fork = |token: &str, turn: &str| Command::CreateFork {
            command_id: token.into(),
            session_id: "source".into(),
            turn_id: Some(turn.into()),
        };
        let (store, _) = Journal::open(dir.path()).unwrap();
        store.reserve(fork("a", "first")).unwrap();
        drop(store);
        let (store, loaded) = Journal::open(dir.path()).unwrap();
        assert_eq!(loaded[0].command, fork("a", "first"));
        assert!(!loaded[0].sending && loaded[0].origin.is_none());
        assert!(store.reserve(fork("b", "second")).is_err());
        store.accept(&loaded[0], "child").unwrap();
        drop(store);
        let (store, loaded) = Journal::open(dir.path()).unwrap();
        assert_eq!(loaded[0].destination.as_deref(), Some("child"));
        assert!(store.reserve(fork("c", "second")).is_err());
        store.finish("a").unwrap();
        store.reserve(fork("c", "second")).unwrap();
    }

    #[test]
    fn a_declined_side_question_is_no_longer_a_restart_candidate() {
        let dir = tempfile::tempdir().unwrap();
        let (store, _) = Journal::open(dir.path()).unwrap();
        let launch = store
            .reserve(Command::StartSideChat {
                command_id: "original".into(),
                session_id: "parent".into(),
                text: "private question".into(),
            })
            .unwrap();
        drop(store);
        let (store, loaded) = Journal::open(dir.path()).unwrap();
        assert_eq!(loaded[0].command, launch.command);
        store.reject(&loaded[0]).unwrap();
        drop(store);
        let (store, loaded) = Journal::open(dir.path()).unwrap();
        assert!(loaded.is_empty());
        assert_eq!(store.draft("parent").unwrap(), "");
    }

    #[test]
    fn a_duplicate_start_rolls_back_and_acceptance_preserves_an_edited_draft() {
        let dir = tempfile::tempdir().unwrap();
        let (store, _) = Journal::open(dir.path()).unwrap();
        let start = |token: &str, text: &str| Command::StartSideChat {
            command_id: token.into(),
            session_id: "parent".into(),
            text: text.into(),
        };
        let launch = store.reserve(start("first", "sent")).unwrap();
        assert!(store.reserve(start("another", "replacement")).is_err());
        assert_eq!(store.draft("parent").unwrap(), "sent");
        store.save("parent", "next").unwrap();
        store.accept(&launch, "side").unwrap();
        drop(store);
        let (store, loaded) = Journal::open(dir.path()).unwrap();
        assert_eq!(loaded[0].command, start("first", "sent"));
        assert_eq!(store.draft("parent").unwrap(), "next");
        assert_eq!(store.draft("other").unwrap(), "");
    }
}
