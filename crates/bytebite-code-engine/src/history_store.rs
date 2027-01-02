//! One SQLite owner; current entity rows and command receipts commit together.
use super::prepared_statements::{self, PreparedStatements};
use bytebite_code_contracts::{
    CommandReceipt, EntityUpdate, FileChange, Item, ItemKind, Project, Session, SessionSummary,
    Setting, TurnStatus, WorkItem,
};
use rusqlite::{Connection, OptionalExtension, Transaction, params};
use serde::{Deserialize, Serialize};
use std::{
    borrow::Cow,
    collections::{HashMap, HashSet, hash_map::RandomState},
    fs::{File, OpenOptions},
    path::{Path, PathBuf},
    time::Duration,
};

#[derive(Serialize, Deserialize)]
pub(super) struct SavedHistory {
    pub sequence: u32,
    pub sessions: Vec<Session>,
}

// Completed bodies are already durable as supplied. For unfinished Items, build
// the saved form without copying the transient text, output or diffs.
/// A Session's summary as saved: its delegated children's open Requests are
/// live only, since a restart expires every Request, and so is a request to
/// archive it once its delegated tasks end, which a restart drops, and the
/// count of its running tasks, read again at startup (GEN-69). A wait for its
/// subagents ends with the process.
fn saved_summary(summary: &SessionSummary) -> Cow<'_, SessionSummary> {
    if summary.child_requests.is_none()
        && summary.archive_wait.is_none()
        && summary.running_delegated_tasks.is_none()
        && summary.subagent_wait.is_none()
    {
        return Cow::Borrowed(summary);
    }
    Cow::Owned(SessionSummary {
        child_requests: None,
        archive_wait: None,
        prompt_unsent: false,
        running_delegated_tasks: None,
        subagent_wait: None,
        ..summary.clone()
    })
}

pub(super) fn saved_item(item: &Item) -> Cow<'_, Item> {
    if item.completed {
        return Cow::Borrowed(item);
    }
    Cow::Owned(Item {
        child_request: item.child_request.clone(),
        skills: item.skills.clone(),
        attachments: item.attachments.clone(),
        position: item.position,
        completed: false,
        id: item.id.clone(),
        session_id: item.session_id.clone(),
        turn_id: item.turn_id.clone(),
        kind: item.kind,
        text: String::new(),
        created_at_ms: item.created_at_ms,
        provider_reference: item.provider_reference.clone(),
        subagent: item.subagent.clone(),
        child_item_id: item.child_item_id.clone(),
        sender_session_id: item.sender_session_id.clone(),
        compaction: item.compaction.clone(),
        inline_compaction: item.inline_compaction,
        delegated_task_ids: item.delegated_task_ids.clone(),
        work: item.work.as_ref().map(|work| WorkItem {
            title: work.title.clone(),
            status: work.status,
            output: String::new(),
            output_dropped_bytes: 0,
            action: work.action.clone(),
            changes: work
                .changes
                .iter()
                .map(|change| FileChange {
                    path: change.path.clone(),
                    change: change.change.clone(),
                    diff: String::new(),
                })
                .collect(),
        }),
    })
}

pub(super) struct HistoryStore {
    pub(super) connection: Connection,
    _ownership: Option<File>,
    pub path: PathBuf,
    pub(super) attachments_dir: PathBuf,
    temporary_attachments_dir: bool,
    local_drafts: bool,
    /// An older store could not be rewritten to track freed pages; it works as before.
    pub(super) rewrite_failed: bool,
    pub(super) epoch: String,
    pub(super) cursor_key: RandomState,
}

impl Drop for HistoryStore {
    fn drop(&mut self) {
        if self.temporary_attachments_dir {
            let _ = std::fs::remove_dir_all(&self.attachments_dir);
        }
    }
}

pub(super) enum CommitError {
    Write(String),
    Projection(String),
}
impl From<String> for CommitError {
    fn from(error: String) -> Self {
        Self::Write(error)
    }
}

// Older readers require a Turn per Session and discard fork lineage on writes.
const CURRENT_SCHEMA: u32 = 17;
const READ_WAIT: Duration = Duration::from_millis(250);
const WRITE_WAIT: Duration = Duration::from_secs(2);

// WAL separates readers from commits, but another writer can still hold the lock.
// Let SQLite wait in place, without replaying a transition or its effects.
// The engine lock gives this operation sole use of the connection.
pub(super) struct WriteWait<'a>(&'a Connection);

impl Drop for WriteWait<'_> {
    fn drop(&mut self) {
        // A timeout reset must never turn a successful commit into a refusal.
        let _ = self.0.busy_timeout(READ_WAIT);
    }
}

/// A Session's own completed user and assistant messages, the Items an
/// agent's `read_session` pages through (GEN-300). A query must repeat this
/// condition exactly to read through the partial index made from it.
pub(super) const MESSAGE_ITEMS: &str = "child_item_id IS NULL AND completed=1 \
     AND kind IN ('\"userMessage\"','\"assistantMessage\"')";

const SCHEMA: &str = "
CREATE TABLE metadata (id INTEGER PRIMARY KEY CHECK(id=1), sequence INTEGER NOT NULL);
INSERT INTO metadata VALUES (1, 0);
CREATE TABLE sessions (id TEXT PRIMARY KEY, payload TEXT NOT NULL);
CREATE TABLE turns (id TEXT PRIMARY KEY, session_id TEXT NOT NULL REFERENCES sessions(id), position INTEGER NOT NULL, payload TEXT NOT NULL, UNIQUE(session_id,position));
CREATE TABLE items (id TEXT PRIMARY KEY, session_id TEXT NOT NULL REFERENCES sessions(id), turn_id TEXT NOT NULL REFERENCES turns(id), position INTEGER NOT NULL, payload TEXT NOT NULL, UNIQUE(session_id,position));
CREATE TABLE requests (id TEXT PRIMARY KEY, session_id TEXT NOT NULL REFERENCES sessions(id), turn_id TEXT NOT NULL REFERENCES turns(id), payload TEXT NOT NULL);
CREATE INDEX requests_session ON requests(session_id);";

const RUNTIME_SCHEMA: &str = "CREATE TABLE owned_runtimes (id TEXT PRIMARY KEY, token TEXT NOT NULL); PRAGMA user_version=3;";
const PROJECT_SCHEMA: &str = "CREATE TABLE projects (id TEXT PRIMARY KEY, root TEXT NOT NULL UNIQUE, position INTEGER NOT NULL, payload TEXT NOT NULL); PRAGMA user_version=4;";
const SETTINGS_SCHEMA: &str = "CREATE TABLE settings (key TEXT PRIMARY KEY NOT NULL, value TEXT NOT NULL); PRAGMA user_version=5;";
const RUNTIME_INSTANCE_SCHEMA: &str = "ALTER TABLE owned_runtimes ADD COLUMN provider_instance TEXT NOT NULL DEFAULT 'default'; PRAGMA user_version=6;";

fn migrate_background_tasks(tx: &Transaction<'_>) -> Result<(), String> {
    tx.execute_batch(super::background_task_store::SCHEMA)
        .map_err(|error| error.to_string())?;
    migrate_turn_origin(tx)
}

fn migrate_turn_origin(tx: &Transaction<'_>) -> Result<(), String> {
    // Legacy headers and queue entries have implicit user origin. Publishing
    // schema 11 prevents an older reader from dispatching a task as user work.
    tx.pragma_update(None, "user_version", 11)
        .map_err(|error| error.to_string())?;
    migrate_session_archive(tx)
}

fn migrate_session_archive(tx: &Transaction<'_>) -> Result<(), String> {
    // Saved Sessions without archive state are unarchived. Publishing schema 12
    // prevents an older reader from listing an archived Session as active and
    // accepting work for it.
    tx.pragma_update(None, "user_version", 12)
        .map_err(|error| error.to_string())?;
    migrate_session_worktrees(tx)
}

fn migrate_session_worktrees(tx: &Transaction<'_>) -> Result<(), String> {
    // GEN-74: saved Sessions without a worktree binding work in their folder
    // as before. Publishing schema 13 prevents an older reader from starting
    // work in a Session whose worktree it does not know is still being made.
    tx.pragma_update(None, "user_version", 13)
        .map_err(|error| error.to_string())?;
    migrate_subagents(tx)
}

fn migrate_subagents(tx: &Transaction<'_>) -> Result<(), String> {
    // GEN-68: a child's activity names its `subagent` Item in an indexed column, so
    // a child's work and a Session's children are read without scanning headers, and
    // a Turn's own pages without stepping over a long child's work.
    // Saved history without subagent Items reads as before. Publishing schema 14
    // prevents an older reader from failing on a `subagent` Item or treating a
    // child's own work as the parent's.
    // Tables made by this build's history schema already have the column.
    let has_column: bool = tx
        .query_row(
            "SELECT EXISTS(SELECT 1 FROM pragma_table_info('paging_items') WHERE name='child_item_id')",
            [],
            |row| row.get(0),
        )
        .map_err(|error| error.to_string())?;
    if !has_column {
        tx.execute_batch(
            "ALTER TABLE paging_items ADD COLUMN child_item_id TEXT;
             UPDATE paging_items SET child_item_id=json_extract(header,'$.childItemId')
               WHERE json_valid(header) AND json_extract(header,'$.childItemId') IS NOT NULL;",
        )
        .map_err(|error| error.to_string())?;
    }
    tx.execute_batch(
        "CREATE INDEX IF NOT EXISTS paging_items_child
           ON paging_items(session_id,child_item_id,position) WHERE child_item_id IS NOT NULL;
         CREATE INDEX IF NOT EXISTS paging_items_subagents
           ON paging_items(session_id,position) WHERE kind='\"subagent\"';",
    )
    .map_err(|error| error.to_string())?;
    tx.pragma_update(None, "user_version", 14)
        .map_err(|error| error.to_string())?;
    migrate_agent_requests(tx)
}

fn migrate_agent_requests(tx: &Transaction<'_>) -> Result<(), String> {
    // GEN-300: a Session an agent started names the calling Session in its
    // saved summary; saved Sessions without one were started by the user. An
    // agent's `start_session` with a `request_id` keeps its first receipt
    // here, keyed by the calling Session, so a retry answers it again across
    // restarts. Publishing schema 15 prevents an older reader from rewriting
    // a Session row without its creator.
    tx.execute_batch(
        "CREATE TABLE IF NOT EXISTS agent_requests (
           caller_session_id TEXT NOT NULL, request_id TEXT NOT NULL,
           input_digest TEXT NOT NULL, payload TEXT NOT NULL,
           PRIMARY KEY(caller_session_id,request_id)
         );",
    )
    .map_err(|error| error.to_string())?;
    tx.pragma_update(None, "user_version", 15)
        .map_err(|error| error.to_string())?;
    migrate_delegated_tasks(tx)
}

fn migrate_delegated_tasks(tx: &Transaction<'_>) -> Result<(), String> {
    // GEN-69 and GEN-301: one row per delegated task, read by its parent
    // Session (its children, owed deliveries, the parent's Stop) and by its
    // child Session (settling it when the child's Turn ends). Deleting
    // only a child preserves the parent's entry, brief and result. Deleting
    // the parent removes the task records with its entire descendant tree.
    // `record` holds the task's fixed fields and outcome as JSON. Saved
    // Sessions, Items and queued entries without lineage, sender or
    // deliveries read as before. Publishing schema 16 prevents an older
    // reader from rewriting a Session or queue without them, which would
    // dispatch a result delivery as an ordinary message.
    tx.execute_batch(
        "CREATE TABLE IF NOT EXISTS delegated_tasks (
           id TEXT PRIMARY KEY,
           parent_session_id TEXT NOT NULL,
           child_session_id TEXT NOT NULL,
           parent_task_id TEXT,
           state TEXT NOT NULL,
           delivery TEXT NOT NULL,
           delivery_entry_id TEXT,
           record TEXT NOT NULL
         );
         CREATE INDEX IF NOT EXISTS delegated_tasks_parent
           ON delegated_tasks(parent_session_id);
         CREATE INDEX IF NOT EXISTS delegated_tasks_child
           ON delegated_tasks(child_session_id);",
    )
    .map_err(|error| error.to_string())?;
    tx.pragma_update(None, "user_version", CURRENT_SCHEMA)
        .map_err(|error| error.to_string())
}

/// An agent request's first receipt, committed with the work it started.
#[derive(Clone, Copy)]
pub(super) struct AgentRequestRecord<'a> {
    pub(super) caller_session_id: &'a str,
    pub(super) request_id: &'a str,
    pub(super) input_digest: &'a str,
    pub(super) payload: &'a str,
}

/// Rows an agent's call commits with the change it made: its receipt
/// (GEN-300) and the delegated tasks it created or changed (GEN-69).
#[derive(Default)]
pub(super) struct AgentRecords<'a> {
    pub(super) request: Option<AgentRequestRecord<'a>>,
    pub(super) tasks: Vec<super::delegated_tasks::DelegatedTask>,
}

impl HistoryStore {
    pub fn memory() -> Result<Self, String> {
        let attachments_dir =
            std::env::temp_dir().join(format!("bytebite-code-attachments-{}", super::id()));
        Self::initialize(
            Connection::open_in_memory().map_err(|e| e.to_string())?,
            None,
            PathBuf::from(":memory:"),
            attachments_dir,
            true,
            &HashSet::new(),
        )
    }
    pub fn open(directory: &Path) -> Result<Self, String> {
        Self::open_retaining(directory, &HashSet::new())
    }
    pub(super) fn open_retaining(
        directory: &Path,
        drafts: &HashSet<(Option<String>, String)>,
    ) -> Result<Self, String> {
        #[cfg(feature = "measure")]
        let started = std::time::Instant::now();
        std::fs::create_dir_all(directory).map_err(|e| e.to_string())?;
        let path = directory.join("history.sqlite3");
        let mut options = OpenOptions::new();
        options.create(true).truncate(false).read(true).write(true);
        #[cfg(target_os = "macos")]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.custom_flags(O_CLOFORK);
        }
        #[cfg(target_os = "linux")]
        {
            // The store includes provider recovery capabilities. SQLite derives
            // new WAL and shared-memory permissions from the database mode.
            use std::os::unix::fs::OpenOptionsExt;
            options.mode(0o600).custom_flags(libc::O_NOFOLLOW);
        }
        let file = options.open(&path).map_err(|e| e.to_string())?;
        lock_owner(&file)?;
        let path =
            bytebite_code_contracts::path_spelling::canonical(path).map_err(|e| e.to_string())?;
        let attachments_dir = path.parent().unwrap_or(directory).join("attachments");
        let connection = Connection::open(&path).map_err(|e| e.to_string())?;
        #[cfg(feature = "measure")]
        let from_schema: Option<u32> = connection
            .pragma_query_value(None, "user_version", |r| r.get(0))
            .ok();
        let store = Self::initialize(connection, Some(file), path, attachments_dir, false, drafts);
        #[cfg(feature = "measure")]
        if let Ok(store) = &store {
            let to_schema: Option<u32> = store
                .connection
                .pragma_query_value(None, "user_version", |r| r.get(0))
                .ok();
            super::measurement::record_event(
                "startup.storeOpened",
                None,
                None,
                None,
                Some(serde_json::json!({
                    "migrated": from_schema.is_some_and(|from| from != 0) && from_schema != to_schema,
                    "created": from_schema == Some(0),
                    "fromSchema": from_schema,
                    "toSchema": to_schema,
                    "ms": started.elapsed().as_secs_f64() * 1000.0,
                })),
            );
        }
        store
    }
    fn initialize(
        mut connection: Connection,
        ownership: Option<File>,
        path: PathBuf,
        attachments_dir: PathBuf,
        temporary_attachments_dir: bool,
        drafts: &HashSet<(Option<String>, String)>,
    ) -> Result<Self, String> {
        // Initialization owns the connection through migration and startup cleanup.
        connection
            .busy_timeout(WRITE_WAIT)
            .map_err(|e| e.to_string())?;
        let version: u32 = connection
            .pragma_query_value(None, "user_version", |r| r.get(0))
            .map_err(|e| e.to_string())?;
        if version > CURRENT_SCHEMA {
            return Err(format!(
                "History schema {version} is newer than supported schema {CURRENT_SCHEMA}"
            ));
        }
        if version == 0 {
            let count: u32 = connection
                .query_row(
                    "SELECT count(*) FROM sqlite_master WHERE name NOT LIKE 'sqlite_%'",
                    [],
                    |r| r.get(0),
                )
                .map_err(|e| e.to_string())?;
            if count != 0 {
                return Err("Unrecognized history schema; the existing file was preserved".into());
            }
            super::history_space::track_from_creation(&connection).map_err(|e| e.to_string())?;
        }
        // Validate/read v1 before any mutation. All schema/data changes below share one transaction.
        let legacy = if version == 1 {
            Some(read_legacy(&connection)?)
        } else {
            None
        };
        connection
            .pragma_update(None, "foreign_keys", "ON")
            .map_err(|e| e.to_string())?;
        if version < 2 {
            let tx = connection.transaction().map_err(|e| e.to_string())?;
            tx.execute_batch(SCHEMA).map_err(|e| e.to_string())?;
            if let Some(history) = legacy {
                for session in history.sessions {
                    write_update(
                        &tx,
                        &EntityUpdate::SessionChanged {
                            session: session.summary(),
                        },
                    )?;
                    for turn in session.turns {
                        write_update(
                            &tx,
                            &EntityUpdate::TurnChanged {
                                session_id: session.id.clone(),
                                turn,
                            },
                        )?;
                    }
                    for item in session.items {
                        write_update(
                            &tx,
                            &EntityUpdate::ItemChanged {
                                session_id: session.id.clone(),
                                item,
                            },
                        )?;
                    }
                    for request in session.requests {
                        write_update(
                            &tx,
                            &EntityUpdate::RequestChanged {
                                session_id: session.id.clone(),
                                request,
                            },
                        )?;
                    }
                }
                tx.execute("UPDATE metadata SET sequence=?1", [history.sequence])
                    .map_err(|e| e.to_string())?;
                // Removal belongs to the same transaction as the new rows.
                tx.execute_batch("DROP TABLE effects; DROP TABLE events; DROP TABLE projection;")
                    .map_err(|e| e.to_string())?;
            } else {
                tx.execute_batch(
                    "CREATE TABLE receipts (command_id TEXT PRIMARY KEY, payload TEXT NOT NULL);",
                )
                .map_err(|e| e.to_string())?;
            }
            tx.execute_batch(RUNTIME_SCHEMA)
                .map_err(|e| e.to_string())?;
            tx.execute_batch(PROJECT_SCHEMA)
                .map_err(|e| e.to_string())?;
            tx.execute_batch(SETTINGS_SCHEMA)
                .map_err(|e| e.to_string())?;
            tx.execute_batch(RUNTIME_INSTANCE_SCHEMA)
                .map_err(|e| e.to_string())?;
            super::history_index::migrate(&tx)?;
            super::history_canonical::migrate(&tx)?;
            tx.execute_batch(super::attachments::SCHEMA)
                .map_err(|e| e.to_string())?;
            migrate_background_tasks(&tx)?;
            tx.commit().map_err(|e| e.to_string())?;
        } else if version == 2 {
            let tx = connection.transaction().map_err(|e| e.to_string())?;
            tx.execute_batch(RUNTIME_SCHEMA)
                .map_err(|e| e.to_string())?;
            tx.execute_batch(PROJECT_SCHEMA)
                .map_err(|e| e.to_string())?;
            tx.execute_batch(SETTINGS_SCHEMA)
                .map_err(|e| e.to_string())?;
            tx.execute_batch(RUNTIME_INSTANCE_SCHEMA)
                .map_err(|e| e.to_string())?;
            super::history_index::migrate(&tx)?;
            super::history_canonical::migrate(&tx)?;
            tx.execute_batch(super::attachments::SCHEMA)
                .map_err(|e| e.to_string())?;
            migrate_background_tasks(&tx)?;
            tx.commit().map_err(|e| e.to_string())?;
        } else if version == 3 {
            let tx = connection.transaction().map_err(|e| e.to_string())?;
            tx.execute_batch(PROJECT_SCHEMA)
                .map_err(|e| e.to_string())?;
            tx.execute_batch(SETTINGS_SCHEMA)
                .map_err(|e| e.to_string())?;
            tx.execute_batch(RUNTIME_INSTANCE_SCHEMA)
                .map_err(|e| e.to_string())?;
            super::history_index::migrate(&tx)?;
            super::history_canonical::migrate(&tx)?;
            tx.execute_batch(super::attachments::SCHEMA)
                .map_err(|e| e.to_string())?;
            migrate_background_tasks(&tx)?;
            tx.commit().map_err(|e| e.to_string())?;
        } else if version == 4 {
            let tx = connection.transaction().map_err(|e| e.to_string())?;
            tx.execute_batch(SETTINGS_SCHEMA)
                .map_err(|e| e.to_string())?;
            tx.execute_batch(RUNTIME_INSTANCE_SCHEMA)
                .map_err(|e| e.to_string())?;
            super::history_index::migrate(&tx)?;
            super::history_canonical::migrate(&tx)?;
            tx.execute_batch(super::attachments::SCHEMA)
                .map_err(|e| e.to_string())?;
            migrate_background_tasks(&tx)?;
            tx.commit().map_err(|e| e.to_string())?;
        } else if version == 5 {
            let tx = connection.transaction().map_err(|e| e.to_string())?;
            tx.execute_batch(RUNTIME_INSTANCE_SCHEMA)
                .map_err(|e| e.to_string())?;
            super::history_index::migrate(&tx)?;
            super::history_canonical::migrate(&tx)?;
            tx.execute_batch(super::attachments::SCHEMA)
                .map_err(|e| e.to_string())?;
            migrate_background_tasks(&tx)?;
            tx.commit().map_err(|e| e.to_string())?;
        } else if version == 6 {
            let tx = connection.transaction().map_err(|e| e.to_string())?;
            super::history_index::migrate(&tx)?;
            super::history_canonical::migrate(&tx)?;
            tx.execute_batch(super::attachments::SCHEMA)
                .map_err(|e| e.to_string())?;
            migrate_background_tasks(&tx)?;
            tx.commit().map_err(|e| e.to_string())?;
        } else if version == 7 {
            let tx = connection.transaction().map_err(|e| e.to_string())?;
            super::history_canonical::migrate(&tx)?;
            tx.execute_batch(super::attachments::SCHEMA)
                .map_err(|e| e.to_string())?;
            migrate_background_tasks(&tx)?;
            tx.commit().map_err(|e| e.to_string())?;
        } else if version == 8 {
            let tx = connection.transaction().map_err(|e| e.to_string())?;
            tx.execute_batch(super::attachments::SCHEMA)
                .map_err(|e| e.to_string())?;
            migrate_background_tasks(&tx)?;
            tx.commit().map_err(|e| e.to_string())?;
        } else if version == 9 {
            let tx = connection.transaction().map_err(|e| e.to_string())?;
            migrate_background_tasks(&tx)?;
            tx.commit().map_err(|e| e.to_string())?;
        } else if version == 10 {
            let tx = connection.transaction().map_err(|e| e.to_string())?;
            migrate_turn_origin(&tx)?;
            tx.commit().map_err(|e| e.to_string())?;
        } else if version == 11 {
            let tx = connection.transaction().map_err(|e| e.to_string())?;
            migrate_session_archive(&tx)?;
            tx.commit().map_err(|e| e.to_string())?;
        } else if version == 12 {
            let tx = connection.transaction().map_err(|e| e.to_string())?;
            migrate_session_worktrees(&tx)?;
            tx.commit().map_err(|e| e.to_string())?;
        } else if version == 13 {
            let tx = connection.transaction().map_err(|e| e.to_string())?;
            migrate_subagents(&tx)?;
            tx.commit().map_err(|e| e.to_string())?;
        } else if version == 14 {
            let tx = connection.transaction().map_err(|e| e.to_string())?;
            migrate_agent_requests(&tx)?;
            tx.commit().map_err(|e| e.to_string())?;
        } else if version == 15 {
            let tx = connection.transaction().map_err(|e| e.to_string())?;
            migrate_delegated_tasks(&tx)?;
            tx.commit().map_err(|e| e.to_string())?;
        }
        // Earlier migrations need mutable access to the connection. From here
        // the same write timeout can be scoped by the ordinary reset guard.
        let wait = WriteWait(&connection);
        if version == 16 {
            connection
                .pragma_update(None, "user_version", CURRENT_SCHEMA)
                .map_err(|e| e.to_string())?;
        }
        // Existing stores have no changes field. Index only pending measurements
        // so startup can resolve orphaned captures without paging settled history.
        // A Turn's own Items page apart from its children's work; a schema 14 store written
        // before this index existed gets it here too (GEN-68).
        // Delegated tasks are read by those still running and those whose result is still
        // owed, so startup, a Stop and an archive never step over the settled history (GEN-69,
        // fifth outside review). An index changes nothing an older reader relies on.
        connection
            .execute_batch(
                "CREATE TABLE IF NOT EXISTS side_chat_openings (
                session_id TEXT PRIMARY KEY REFERENCES sessions(id) ON DELETE CASCADE, prefix TEXT NOT NULL
             );
             CREATE TABLE IF NOT EXISTS fork_bindings (
                session_id TEXT PRIMARY KEY REFERENCES sessions(id) ON DELETE CASCADE, turn_id TEXT NOT NULL
             );
             CREATE TABLE IF NOT EXISTS extension_skill_guards (
                config TEXT NOT NULL, name TEXT NOT NULL, destination TEXT NOT NULL,
                origin TEXT NOT NULL, revision TEXT NOT NULL, PRIMARY KEY(config, name)
             );
             CREATE TABLE IF NOT EXISTS side_chat_usage (
                session_id TEXT NOT NULL, conversation TEXT, settled_at REAL NOT NULL, header TEXT NOT NULL
             );
             CREATE INDEX IF NOT EXISTS side_chat_usage_time ON side_chat_usage(settled_at);
             -- Session deletion checks these child keys for every Item and Turn.
             -- The same attachment index locates unclaimed drafts.
             CREATE INDEX IF NOT EXISTS message_attachments_item_queue
               ON message_attachments(item_id,queued_message_id);
             CREATE INDEX IF NOT EXISTS requests_turn ON requests(turn_id);
             CREATE INDEX IF NOT EXISTS paging_turn_changes_pending ON paging_turns(id)
             WHERE json_valid(header) AND json_extract(header,'$.changes.status')='pending';
             CREATE INDEX IF NOT EXISTS paging_turns_local_usage
               ON paging_turns(json_extract(header,'$.settledAtMs'))
               WHERE json_valid(header)
                 AND json_extract(header,'$.modelProvider.preview') IN ('Antigravity','OpenCode');
             -- UNIQUE(session_id,owner_id,field) already finds a Session's texts.
             DROP INDEX IF EXISTS paging_texts_session;
             CREATE INDEX IF NOT EXISTS paging_texts_large_output
               ON paging_texts(session_id,owner_id) WHERE field='output' AND byte_length>4096;
             CREATE INDEX IF NOT EXISTS paging_items_own
               ON paging_items(session_id,turn_id,position) WHERE child_item_id IS NULL;
             CREATE INDEX IF NOT EXISTS paging_subagent_priority
               ON paging_items(session_id,completed,position DESC) WHERE kind='\"subagent\"';
             CREATE INDEX IF NOT EXISTS delegated_tasks_running_parent
               ON delegated_tasks(parent_session_id) WHERE state='running';
             CREATE INDEX IF NOT EXISTS delegated_tasks_running_child
               ON delegated_tasks(child_session_id) WHERE state='running';
             CREATE INDEX IF NOT EXISTS delegated_tasks_owed
               ON delegated_tasks(parent_session_id) WHERE delivery='pending';",
            )
            .map_err(|error| error.to_string())?;
        // An agent pages a Session's messages without stepping over its other
        // Items (GEN-300); any store gets this index, as it gets the one above.
        connection
            .execute_batch(&format!(
                "CREATE INDEX IF NOT EXISTS paging_items_messages
                   ON paging_items(session_id,position) WHERE {MESSAGE_ITEMS};"
            ))
            .map_err(|error| error.to_string())?;
        connection
            .execute_batch(super::background_task_store::OUTPUT_PARTS)
            .map_err(|error| error.to_string())?;
        connection
            .execute_batch(super::background_task_store::LIVE_INDEX)
            .map_err(|error| error.to_string())?;
        super::attachments::removal::initialize(&connection)?;
        // Switching journal modes changes the file header. Only do this after
        // migration succeeds so a rejected legacy store remains byte-for-byte intact.
        if ownership.is_some() {
            // A diagnostic snapshot must not hold up commits across all Sessions.
            // SQLite can report the old mode without returning an error.
            let mode = "wal";
            #[cfg(feature = "acceptance")]
            let mode = if std::env::var_os("BYTEBITE_CODE_TEST_READ_LOCK").is_some() {
                // Native Retry cases need BEGIN EXCLUSIVE to block reads.
                "delete"
            } else {
                mode
            };
            let actual: String = connection
                .pragma_update_and_check(None, "journal_mode", mode, |row| row.get(0))
                .map_err(|e| e.to_string())?;
            if actual != mode {
                return Err(format!(
                    "Cannot enable history journal mode {mode}: got {actual}"
                ));
            }
        }
        connection
            .pragma_update(None, "synchronous", "FULL")
            .map_err(|e| e.to_string())?;
        prepared_statements::keep(&connection).map_err(|e| e.to_string())?;
        // A cut that fails leaves the entries as they were, for the read
        // that meets one to report; it never keeps the history from opening.
        let _ = super::delegated_tasks::cut_saved_entry_briefs(&connection);
        // Only the owning client's explicitly retained local drafts survive.
        // Queued and message-owned files are durable regardless of the client.
        super::attachments::reclaim_pending(&attachments_dir);
        let abandoned = super::attachments::reclaim_drafts(&connection, drafts)?;
        super::attachments::removal::retry(&connection, &attachments_dir, abandoned);
        let rewrite_failed = ownership.is_some()
            && super::history_space::track_existing(&connection, &path).is_err();
        drop(wait);
        Ok(Self {
            connection,
            _ownership: ownership,
            path,
            attachments_dir,
            temporary_attachments_dir,
            local_drafts: false,
            rewrite_failed,
            epoch: uuid::Uuid::new_v4().to_string(),
            cursor_key: RandomState::new(),
        })
    }
    #[cfg(any(test, feature = "diagnostics"))]
    pub fn load_history(&self) -> Result<SavedHistory, String> {
        let sequence = self
            .connection
            .query_row("SELECT sequence FROM metadata WHERE id=1", [], |r| r.get(0))
            .map_err(|e| e.to_string())?;
        let mut sessions = Vec::new();
        for summary in read_rows::<SessionSummary>(
            &self.connection,
            "SELECT payload FROM sessions ORDER BY json_extract(payload,'$.createdAtMs') DESC, rowid DESC",
            None,
        )? {
            let turns = read_ids(
                &self.connection,
                "SELECT id FROM paging_turns WHERE session_id=?1 ORDER BY position",
                &summary.id,
            )?
            .into_iter()
            .map(|id| super::history_canonical::turn(&self.connection, &id))
            .collect::<Result<Vec<_>, _>>()?;
            if turns.is_empty() && summary.fork.is_none() {
                return Err("Missing Session history".into());
            }
            let items = read_ids(
                &self.connection,
                "SELECT id FROM paging_items WHERE session_id=?1 ORDER BY position",
                &summary.id,
            )?
            .into_iter()
            .map(|id| super::history_canonical::item(&self.connection, &id))
            .collect::<Result<_, _>>()?;
            let requests = read_rows(
                &self.connection,
                "SELECT payload FROM requests WHERE session_id=?1 ORDER BY rowid",
                Some(&summary.id),
            )?;
            sessions.push(Session {
                provider_config_home: summary.provider_config_home,
                next_model_selection: summary.next_model_selection,
                next_work_modes: summary.next_work_modes,
                queue: summary.queue,
                project_id: summary.project_id,
                pinned: summary.pinned,
                unread: summary.unread,
                id: summary.id,
                title: summary.title,
                workspace: summary.workspace,
                provider: summary.provider,
                provider_instance: summary.provider_instance,
                provider_conversation_reference: summary.provider_conversation_reference,
                created_at_ms: summary.created_at_ms,
                last_activity_at_ms: summary.last_activity_at_ms,
                turns,
                items,
                requests,
            });
        }
        validate(&sessions)?;
        Ok(SavedHistory { sequence, sessions })
    }
    pub(super) fn summaries(&self) -> Result<Vec<SessionSummary>, String> {
        let mut statement = self
            .connection
            .prepare("SELECT id,payload,rowid FROM sessions")
            .map_err(|e| e.to_string())?;
        let mut rows = statement.query([]).map_err(|e| e.to_string())?;
        let mut decoded: Vec<(SessionSummary, i64)> = Vec::new();
        while let Some(row) = rows.next().map_err(|e| e.to_string())? {
            let id: String = row.get(0).map_err(|e| e.to_string())?;
            let payload: String = row.get(1).map_err(|e| e.to_string())?;
            let rowid: i64 = row.get(2).map_err(|e| e.to_string())?;
            let mut summary: SessionSummary = serde_json::from_str(&payload)
                .map_err(|e| format!("Invalid saved Session: {e}"))?;
            if id.is_empty()
                || summary.id != id
                || summary.pending_questions > summary.pending_requests
            {
                return Err("Invalid saved Session identity".into());
            }
            if summary.latest_turn_preview.is_none() {
                summary.latest_turn_preview = super::session_preview::saved(&self.connection, &id)?;
            }
            decoded.push((summary, rowid));
        }
        decoded.sort_by(|a, b| {
            b.0.created_at_ms
                .total_cmp(&a.0.created_at_ms)
                .then_with(|| b.1.cmp(&a.1))
        });
        Ok(decoded.into_iter().map(|(summary, _)| summary).collect())
    }
    pub(super) fn all_positions(
        &self,
        summaries: &[SessionSummary],
    ) -> Result<Vec<(u64, u64)>, String> {
        let mut statement = self
            .connection
            .prepare(
                "SELECT p.session_id, p.next_turn, p.next_item,
                        (SELECT position FROM paging_turns WHERE session_id=p.session_id ORDER BY position DESC LIMIT 1),
                        (SELECT position FROM paging_items WHERE session_id=p.session_id ORDER BY position DESC LIMIT 1)
                 FROM paging_positions p",
            )
            .map_err(|e| e.to_string())?;
        let mut rows = statement.query([]).map_err(|e| e.to_string())?;
        let mut by_session: HashMap<String, (i64, i64, Option<i64>, Option<i64>)> =
            HashMap::with_capacity(summaries.len());
        while let Some(row) = rows.next().map_err(|e| e.to_string())? {
            by_session.insert(
                row.get(0).map_err(|e| e.to_string())?,
                (
                    row.get(1).map_err(|e| e.to_string())?,
                    row.get(2).map_err(|e| e.to_string())?,
                    row.get(3).map_err(|e| e.to_string())?,
                    row.get(4).map_err(|e| e.to_string())?,
                ),
            );
        }
        let limit = i64::from(u32::MAX) + 1;
        let mut positions = Vec::with_capacity(summaries.len());
        for summary in summaries {
            let &(turn, item, latest_turn, latest_item) = by_session
                .get(&summary.id)
                .ok_or_else(|| "Query returned no rows".to_string())?;
            if summary.fork.is_some()
                && summary.provider_conversation_reference.is_none()
                && summary.latest_turn_started_at_ms.is_none()
                && (turn, item, latest_turn, latest_item) == (0, 0, None, None)
            {
                positions.push((0, 0));
                continue;
            }
            if !(1..=limit).contains(&turn)
                || !(1..=limit).contains(&item)
                || latest_turn.and_then(|position| position.checked_add(1)) != Some(turn)
                || latest_item.and_then(|position| position.checked_add(1)) != Some(item)
            {
                return Err("Invalid saved history position counters".into());
            }
            positions.push((turn as u64, item as u64));
        }
        Ok(positions)
    }
    #[cfg(test)]
    pub fn load(&self) -> Result<(SavedHistory, HashMap<String, CommandReceipt>), String> {
        Ok((self.load_history()?, read_receipts(&self.connection)?))
    }

    /// Bound to the single native writer before accepting local commands.
    /// Keep the last launch until the client has durably rotated its epoch.
    /// A crash during draft cleanup can then repeat the exact same deletes.
    pub(super) fn begin_local_drafts(
        &mut self,
        previous: Option<&str>,
    ) -> Result<Vec<String>, String> {
        if self.local_drafts {
            return Err("Local drafts already opened for this store.".into());
        }
        let tx = self
            .connection
            .unchecked_transaction()
            .map_err(|e| e.to_string())?;
        tx.execute_batch(
            "CREATE TABLE IF NOT EXISTS local_draft_removals(
                session_id TEXT PRIMARY KEY NOT NULL, epoch TEXT NOT NULL
            ) WITHOUT ROWID;",
        )
        .map_err(|e| e.to_string())?;
        // Never treat a missing or replaced history as a deletion. Only
        // the preceding launch can own the current composer's old notes.
        tx.execute(
            "DELETE FROM local_draft_removals WHERE epoch IS NOT ?1",
            [previous],
        )
        .map_err(|e| e.to_string())?;
        let ids = tx
            .prepare(
                "SELECT session_id FROM local_draft_removals r
             WHERE epoch=?1 AND NOT EXISTS (SELECT 1 FROM sessions WHERE id=r.session_id)",
            )
            .map_err(|e| e.to_string())?
            .query_map([previous], |r| r.get(0))
            .map_err(|e| e.to_string())?
            .collect::<rusqlite::Result<Vec<_>>>()
            .map_err(|e| e.to_string())?;
        tx.commit().map_err(|e| e.to_string())?;
        self.local_drafts = true;
        Ok(ids)
    }
    #[cfg(test)]
    pub fn commit(
        &mut self,
        sequence: u32,
        updates: &[EntityUpdate],
        receipt: Option<&CommandReceipt>,
    ) -> Result<(), String> {
        self.commit_with(sequence, updates.to_vec(), receipt, None, |_, _| Ok(()))
            .map_err(|error| match error {
                CommitError::Write(error) | CommitError::Projection(error) => error,
            })
    }
    pub(super) fn write_wait(&self) -> Result<WriteWait<'_>, String> {
        self.connection
            .busy_timeout(WRITE_WAIT)
            .map_err(|e| e.to_string())?;
        Ok(WriteWait(&self.connection))
    }
    pub(super) fn commit_with<T>(
        &self,
        sequence: u32,
        mut updates: Vec<EntityUpdate>,
        receipt: Option<&CommandReceipt>,
        agent: Option<&AgentRecords<'_>>,
        project: impl FnOnce(&Self, Vec<EntityUpdate>) -> Result<T, String>,
    ) -> Result<T, CommitError> {
        #[cfg(feature = "measure")]
        let _timer = super::measurement::CommitTimer::start();
        let _wait = self.write_wait()?;
        // The engine lock serializes access to this connection. Keep the candidate
        // rows visible to the projection reads until every event is prepared.
        let tx = self
            .connection
            .unchecked_transaction()
            .map_err(|e| e.to_string())?;
        let preview_sessions: HashSet<String> = updates
            .iter()
            .filter_map(|update| match update {
                EntityUpdate::ItemChanged { session_id, item }
                    if item.completed
                        && matches!(
                            item.kind,
                            ItemKind::UserMessage | ItemKind::AssistantMessage
                        ) =>
                {
                    Some(session_id.clone())
                }
                EntityUpdate::TurnChanged { session_id, turn }
                    if turn.status == TurnStatus::Failed =>
                {
                    Some(session_id.clone())
                }
                _ => None,
            })
            .collect();
        // Collect disk attachment paths for removed Sessions before ON DELETE CASCADE clears their rows.
        let mut removed_attachments = Vec::new();
        for update in &updates {
            if let EntityUpdate::SessionRemoved { session_id } = update {
                // These providers may have no separate native usage log. Keep only
                // metering fields, never messages, tool input, task lists or paths.
                tx.execute(
                    "INSERT INTO side_chat_usage(session_id,conversation,settled_at,header)
                     SELECT s.id,json_extract(s.payload,'$.providerConversationReference'),
                       json_extract(t.header,'$.settledAtMs'),
                       json_object('settledAtMs',json_extract(t.header,'$.settledAtMs'),
                         'modelProvider',json_extract(t.header,'$.modelProvider'),
                         'modelId',json_extract(t.header,'$.modelId'),
                         'resolvedModel',json_extract(t.header,'$.resolvedModel'),
                         'progress',json_remove(json_extract(t.header,'$.progress'),'$.tasks','$.context'))
                     FROM sessions s JOIN paging_turns t ON t.session_id=s.id
                     WHERE s.id=?1 AND json_extract(s.payload,'$.sideChatParentId') IS NOT NULL
                       AND json_valid(t.header)
                       AND json_extract(t.header,'$.modelProvider.preview') IN ('Antigravity','OpenCode')
                       AND json_extract(t.header,'$.settledAtMs') IS NOT NULL
                       AND json_extract(t.header,'$.progress.usage') IS NOT NULL",
                    [session_id],
                ).map_err(|e| e.to_string())?;
                removed_attachments.extend(super::attachments::collect_rows(
                    &tx,
                    "SELECT id, metadata FROM message_attachments WHERE session_id=?1",
                    [session_id],
                )?);
            }
        }
        // A Session's summary uses the candidate content index. Deletions
        // still remove the references in the current Request table first.
        for update in &updates {
            if !matches!(update, EntityUpdate::SessionRemoved { .. }) {
                super::history_index::index_update(&tx, update)?;
            }
        }
        for update in &mut updates {
            if let EntityUpdate::SessionChanged { session } = update
                && preview_sessions.contains(&session.id)
            {
                session.latest_turn_preview = super::session_preview::saved(&tx, &session.id)?;
            }
            if let EntityUpdate::SessionChanged { session } = update
                && session.side_chat_parent_id.is_some()
                && session.provider_conversation_reference.is_some()
            {
                tx.execute(
                    "DELETE FROM side_chat_openings WHERE session_id=?1",
                    [&session.id],
                )
                .map_err(|e| e.to_string())?;
            }
            write_current_update(&tx, update)?;
            if let EntityUpdate::SessionRemoved { session_id } = update {
                if self.local_drafts {
                    tx.execute(
                        "INSERT OR REPLACE INTO local_draft_removals(session_id,epoch) VALUES(?1,?2)",
                        params![session_id.as_str(), self.epoch],
                    ).map_err(|e| e.to_string())?;
                }
                super::history_index::index_update(&tx, update)?;
            }
        }
        removed_attachments.extend(super::attachments::claim(&tx, &updates)?);
        super::attachments::removal::record(&tx, &removed_attachments)?;
        if let Some(receipt) = receipt {
            // CreateFork returns the new id, but its marker and replay protection
            // belong to the source. Other commands keep their usual owner.
            let owner = updates
                .iter()
                .find_map(|update| {
                    let EntityUpdate::SessionChanged { session } = update else {
                        return None;
                    };
                    // A late first Send must still resolve after its Side chat expires.
                    if receipt.session_id.as_ref() == Some(&session.id)
                        && session.side_chat_parent_id.is_some() && updates.iter().any(|change|
                            matches!(change,EntityUpdate::TurnChanged{turn,..} if turn.position==0 && Some(&turn.id)==receipt.turn_id.as_ref())) {
                        return session.side_chat_parent_id.as_ref();
                    }
                    let marker = session.fork_markers.as_ref()?.last()?;
                    (receipt.session_id.as_ref() == Some(&marker.fork_id)).then_some(&session.id)
                })
                .or(receipt.session_id.as_ref());
            tx.execute(
                "INSERT INTO receipts(command_id,payload,session_id) VALUES (?1,?2,?3)",
                params![receipt.command_id, json(receipt)?, owner],
            )
            .map_err(|e| e.to_string())?;
        }
        if let Some(request) = agent.and_then(|agent| agent.request.as_ref()) {
            tx.execute(
                "INSERT INTO agent_requests VALUES (?1,?2,?3,?4)",
                params![
                    request.caller_session_id,
                    request.request_id,
                    request.input_digest,
                    request.payload
                ],
            )
            .map_err(|e| e.to_string())?;
        }
        for task in agent.map_or(&[][..], |agent| &agent.tasks) {
            super::delegated_tasks::write(&tx, task)?;
        }
        // Do this after disposals, which upsert the task's complete payload.
        // Follow old edges across missing intermediate Sessions, but keep
        // the incoming edge of a deleted child while its parent survives.
        for update in &updates {
            if let EntityUpdate::SessionRemoved { session_id } = update {
                tx.execute(
                    "WITH RECURSIVE removed(id) AS (
                        SELECT ?1 UNION
                        SELECT t.child_session_id FROM delegated_tasks t
                        JOIN removed r ON t.parent_session_id=r.id
                        WHERE NOT EXISTS (SELECT 1 FROM sessions s WHERE s.id=t.child_session_id)
                    )
                    DELETE FROM delegated_tasks WHERE parent_session_id IN removed",
                    [session_id],
                )
                .map_err(|e| e.to_string())?;
            }
        }
        tx.execute_prepared("UPDATE metadata SET sequence=?1 WHERE id=1", [sequence])
            .map_err(|e| e.to_string())?;
        let projected = project(self, updates).map_err(CommitError::Projection)?;
        tx.commit().map_err(|e| e.to_string())?;
        if !removed_attachments.is_empty() {
            super::attachments::removal::retry(
                &self.connection,
                &self.attachments_dir,
                removed_attachments.len(),
            );
        }
        Ok(projected)
    }
    pub fn receipt(&self, command_id: &str) -> Result<Option<CommandReceipt>, String> {
        let payload: Option<String> = self
            .connection
            .query_row(
                "SELECT payload FROM receipts WHERE command_id=?1",
                [command_id],
                |row| row.get(0),
            )
            .optional()
            .map_err(|e| e.to_string())?;
        Self::decode_receipt(command_id, payload)
    }

    /// Called inside the transaction that first publishes a fork's distinct
    /// provider conversation. Never infer a binding from later Session updates.
    pub(super) fn save_fork_binding(&self, session: &str, turn: &str) -> Result<(), String> {
        self.connection
            .execute(
                "INSERT INTO fork_bindings(session_id,turn_id) VALUES(?1,?2)",
                [session, turn],
            )
            .map_err(|e| e.to_string())?;
        Ok(())
    }

    /// A pre-upgrade fork can be bound without a recorded boundary. Only
    /// its latest Turn is certain to be at or beyond that boundary.
    pub(super) fn fork_bound_for(&self, session: &str, turn: &str) -> Result<bool, String> {
        // NULL leaves the receipt pending if a binding row is damaged or an
        // older client did not record enough to classify an earlier Turn.
        self.connection
            .query_row(
                "SELECT CASE WHEN f.turn_id IS NULL THEN
                   CASE WHEN t.position=(SELECT MAX(position) FROM paging_turns WHERE session_id=?1)
                        THEN 1 END
                 ELSE t.position >= b.position END
                 FROM paging_turns t
                 LEFT JOIN fork_bindings f ON f.session_id=t.session_id
                 LEFT JOIN paging_turns b ON b.id=f.turn_id AND b.session_id=t.session_id
                 WHERE t.session_id=?1 AND t.id=?2",
                [session, turn],
                |row| row.get(0),
            )
            .map_err(|_| {
                "Cannot verify which message connected this fork. Review the session.".into()
            })
    }

    pub(super) fn session_receipt(
        &self,
        command_id: &str,
        source: &str,
    ) -> Result<Option<CommandReceipt>, String> {
        let payload = self
            .connection
            .query_row(
                "SELECT payload FROM receipts WHERE command_id=?1 AND session_id=?2",
                [command_id, source],
                |row| row.get(0),
            )
            .optional()
            .map_err(|e| e.to_string())?;
        Self::decode_receipt(command_id, payload)
    }

    fn decode_receipt(
        command_id: &str,
        payload: Option<String>,
    ) -> Result<Option<CommandReceipt>, String> {
        let receipt: Option<CommandReceipt> = payload
            .map(|value| {
                serde_json::from_str(&value)
                    .map_err(|e| format!("Invalid saved command receipt: {e}"))
            })
            .transpose()?;
        if receipt
            .as_ref()
            .is_some_and(|value| value.command_id != command_id)
        {
            return Err("Invalid saved command receipt identity".into());
        }
        Ok(receipt)
    }
    /// The input digest and first receipt of a calling Session's agent request.
    pub(super) fn agent_request(
        &self,
        caller_session_id: &str,
        request_id: &str,
    ) -> Result<Option<(String, String)>, String> {
        self.connection
            .query_row(
                "SELECT input_digest,payload FROM agent_requests
                 WHERE caller_session_id=?1 AND request_id=?2",
                params![caller_session_id, request_id],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .optional()
            .map_err(|e| e.to_string())
    }
    pub fn owned_runtimes(&self) -> Result<Vec<(String, String, String)>, String> {
        let mut statement = self
            .connection
            .prepare("SELECT id,token,provider_instance FROM owned_runtimes ORDER BY rowid")
            .map_err(|e| e.to_string())?;
        let rows = statement
            .query_map([], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)))
            .map_err(|e| e.to_string())?;
        rows.collect::<Result<Vec<_>, _>>()
            .map_err(|e| e.to_string())
    }
    pub fn projects(&self) -> Result<Vec<Project>, String> {
        read_rows(
            &self.connection,
            "SELECT payload FROM projects ORDER BY position,id",
            None,
        )
    }
    pub fn settings(&self) -> Result<Vec<Setting>, String> {
        let mut statement = self
            .connection
            .prepare("SELECT key,value FROM settings ORDER BY key")
            .map_err(|e| e.to_string())?;
        let mut rows = statement.query([]).map_err(|e| e.to_string())?;
        let mut settings = Vec::new();
        while let Some(row) = rows.next().map_err(|e| e.to_string())? {
            let key: String = row.get(0).map_err(|e| e.to_string())?;
            let value: String = row.get(1).map_err(|e| e.to_string())?;
            if key.trim().is_empty() {
                return Err("Invalid saved setting key".into());
            }
            settings.push(Setting {
                key,
                value: serde_json::from_str(&value)
                    .map_err(|e| format!("Invalid saved setting value: {e}"))?,
            });
        }
        Ok(settings)
    }
    pub fn store_runtime(&mut self, id: &str, token: &str, instance: &str) -> Result<(), String> {
        let _wait = self.write_wait()?;
        let changed = self.connection.execute("INSERT INTO owned_runtimes (id,token,provider_instance) VALUES (?1,?2,?3) ON CONFLICT(id) DO UPDATE SET token=excluded.token WHERE provider_instance=excluded.provider_instance", params![id, token, instance]).map_err(|e| e.to_string())?;
        if changed == 0 {
            return Err("Owned runtime belongs to another provider instance".into());
        }
        Ok(())
    }
    pub fn remove_runtime(&mut self, id: &str, instance: &str) -> Result<(), String> {
        let _wait = self.write_wait()?;
        let changed = self
            .connection
            .execute(
                "DELETE FROM owned_runtimes WHERE id=?1 AND provider_instance=?2",
                params![id, instance],
            )
            .map_err(|e| e.to_string())?;
        if changed == 0 {
            let existing: Option<String> = self
                .connection
                .query_row(
                    "SELECT provider_instance FROM owned_runtimes WHERE id=?1",
                    [id],
                    |row| row.get(0),
                )
                .optional()
                .map_err(|e| e.to_string())?;
            if existing.is_some() {
                return Err("Owned runtime belongs to another provider instance".into());
            }
        }
        Ok(())
    }
}
fn json(value: &impl Serialize) -> Result<String, String> {
    serde_json::to_string(value).map_err(|e| e.to_string())
}
pub(super) fn write_current_update(
    tx: &Transaction<'_>,
    update: &EntityUpdate,
) -> Result<(), String> {
    match update {
        EntityUpdate::TurnChanged { .. } | EntityUpdate::ItemChanged { .. } => Ok(()),
        EntityUpdate::SessionRemoved { session_id } => {
            tx.execute(
                "DELETE FROM background_tasks WHERE session_id=?1",
                [session_id],
            )
            .map_err(|e| e.to_string())?;
            tx.execute("DELETE FROM requests WHERE session_id=?1", [session_id])
                .map_err(|e| e.to_string())?;
            tx.execute("DELETE FROM receipts WHERE session_id=?1", [session_id])
                .map_err(|e| e.to_string())?;
            tx.execute(
                "DELETE FROM agent_requests WHERE caller_session_id=?1",
                [session_id],
            )
            .map_err(|e| e.to_string())?;
            tx.execute("DELETE FROM sessions WHERE id=?1", [session_id])
                .map_err(|e| e.to_string())?;
            Ok(())
        }
        _ => write_update(tx, update),
    }
}
#[cfg(any(test, feature = "diagnostics"))]
fn read_ids(connection: &Connection, sql: &str, id: &str) -> Result<Vec<String>, String> {
    let mut statement = connection.prepare(sql).map_err(|e| e.to_string())?;
    let rows = statement
        .query_map([id], |row| row.get(0))
        .map_err(|e| e.to_string())?;
    rows.collect::<Result<Vec<_>, _>>()
        .map_err(|e| e.to_string())
}
fn write_update(tx: &Transaction<'_>, update: &EntityUpdate) -> Result<(), String> {
    let result = match update {
        EntityUpdate::ProviderProfilesChanged { profiles: active, retired } => {
            use super::provider_profiles::{SETTING_KEY, SavedProfiles, history_revisions};
            let saved: Option<String> = tx.query_row(
                "SELECT value FROM settings WHERE key=?1", [SETTING_KEY], |row| row.get(0),
            ).optional().map_err(|error| error.to_string())?;
            let old = saved.as_deref().map(serde_json::from_str::<SavedProfiles>)
                .transpose().map_err(|error| error.to_string())?.unwrap_or_default();
            let revisions = history_revisions(&old.active, &old.history_revisions, active);
            tx.execute(
                "INSERT INTO settings VALUES (?1,?2) ON CONFLICT(key) DO UPDATE SET value=excluded.value",
                params![SETTING_KEY, json(&serde_json::json!({
                    "active": active, "retired": retired, "history_revisions": revisions,
                }))?],
            )
        }
        EntityUpdate::RemovedProvidersChanged { removed } => tx.execute(
            "INSERT INTO settings VALUES (?1,?2) ON CONFLICT(key) DO UPDATE SET value=excluded.value",
            params![super::provider_removal::SETTING_KEY, json(&removed.iter().map(|entry| &entry.provider_instance).collect::<Vec<_>>())?],
        ),
        EntityUpdate::BackgroundTaskChanged { session_id, record } => return super::background_task_store::write_task(tx, session_id, record),
        EntityUpdate::SettingChanged { setting } => tx.execute_prepared("INSERT INTO settings VALUES (?1,?2) ON CONFLICT(key) DO UPDATE SET value=excluded.value", params![setting.key, json(&setting.value)?]),
        EntityUpdate::SettingRemoved { key } => tx.execute_prepared("DELETE FROM settings WHERE key=?1", [key]),
        EntityUpdate::ProjectChanged { project } => tx.execute_prepared("INSERT INTO projects VALUES (?1,?2,?3,?4) ON CONFLICT(id) DO UPDATE SET root=excluded.root,position=excluded.position,payload=excluded.payload", params![project.id, project.root, project.position, json(project)?]),
        EntityUpdate::ProjectRemoved { project_id } => tx.execute_prepared("DELETE FROM projects WHERE id=?1", [project_id]),
        EntityUpdate::SessionChanged { session } => tx.execute_prepared("INSERT INTO sessions VALUES (?1,?2) ON CONFLICT(id) DO UPDATE SET payload=excluded.payload", params![session.id, json(&saved_summary(session))?]),
        EntityUpdate::TurnChanged { session_id, turn } => tx.execute_prepared("INSERT INTO turns VALUES (?1,?2,?3,?4) ON CONFLICT(id) DO UPDATE SET payload=excluded.payload", params![turn.id, session_id, turn.position, json(turn)?]),
        EntityUpdate::ItemChanged { session_id, item } => tx.execute_prepared("INSERT INTO items VALUES (?1,?2,?3,?4,?5) ON CONFLICT(id) DO UPDATE SET payload=excluded.payload", params![item.id, session_id, item.turn_id, item.position, json(&saved_item(item))?]),
        EntityUpdate::RequestChanged { session_id, request } => tx.execute_prepared("INSERT INTO requests VALUES (?1,?2,?3,?4) ON CONFLICT(id) DO UPDATE SET payload=excluded.payload", params![request.id, session_id, request.turn_id, json(request)?]),
        _ => return Ok(()),
    };
    result.map(|_| ()).map_err(|e| e.to_string())
}
fn read_rows<T: serde::de::DeserializeOwned>(
    connection: &Connection,
    sql: &str,
    id: Option<&str>,
) -> Result<Vec<T>, String> {
    let mut statement = connection.prepare(sql).map_err(|e| e.to_string())?;
    let mut rows = if let Some(id) = id {
        statement.query([id])
    } else {
        statement.query([])
    }
    .map_err(|e| e.to_string())?;
    let mut values = Vec::new();
    while let Some(row) = rows.next().map_err(|e| e.to_string())? {
        let payload: String = row.get(0).map_err(|e| e.to_string())?;
        values.push(
            serde_json::from_str(&payload).map_err(|e| format!("Invalid saved history: {e}"))?,
        );
    }
    Ok(values)
}
fn read_receipts(connection: &Connection) -> Result<HashMap<String, CommandReceipt>, String> {
    let mut statement = connection
        .prepare("SELECT command_id,payload FROM receipts")
        .map_err(|e| e.to_string())?;
    let rows = statement
        .query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))
        .map_err(|e| e.to_string())?;
    let mut receipts = HashMap::new();
    for row in rows {
        let (id, payload) = row.map_err(|e| e.to_string())?;
        let receipt: CommandReceipt = serde_json::from_str(&payload).map_err(|e| e.to_string())?;
        if receipt.command_id != id {
            return Err("Invalid saved command receipt identity".into());
        }
        receipts.insert(id, receipt);
    }
    Ok(receipts)
}
fn validate(sessions: &[Session]) -> Result<(), String> {
    let mut identities = std::collections::HashSet::new();
    for s in sessions {
        if s.id.is_empty() || !identities.insert(&s.id) {
            return Err("Invalid saved Session identity".into());
        }
        let turns: std::collections::HashSet<_> = s.turns.iter().map(|t| &t.id).collect();
        if s.turns.iter().any(|t| t.session_id != s.id)
            || s.items
                .iter()
                .any(|i| i.session_id != s.id || !turns.contains(&i.turn_id))
            || s.requests.iter().any(|r| !turns.contains(&r.turn_id))
        {
            return Err("Invalid saved Session/Turn relationships".into());
        }
    }
    Ok(())
}
fn read_legacy(connection: &Connection) -> Result<SavedHistory, String> {
    let payload: Option<String> = connection
        .query_row("SELECT payload FROM projection WHERE id=1", [], |r| {
            r.get(0)
        })
        .optional()
        .map_err(|e| e.to_string())?;
    let latest: Option<u32> = connection
        .query_row("SELECT max(sequence) FROM events", [], |r| r.get(0))
        .map_err(|e| e.to_string())?;
    let saved: Option<SavedHistory> = payload
        .map(|p| serde_json::from_str(&p))
        .transpose()
        .map_err(|e| format!("Invalid history projection: {e}"))?;
    if saved.as_ref().map(|s| s.sequence) != latest {
        return Err("History event/projection sequence is inconsistent".into());
    }
    read_receipts(connection)?;
    let mut saved = saved.unwrap_or(SavedHistory {
        sequence: 0,
        sessions: vec![],
    });
    if saved.sessions.iter().any(|s| s.turns.is_empty()) {
        return Err("Missing legacy Session history".into());
    }
    validate(&saved.sessions)?;
    for s in &mut saved.sessions {
        s.provider_instance = "default".into();
        s.created_at_ms = s.turns[0].started_at_ms;
        s.last_activity_at_ms = s
            .turns
            .last()
            .map(|t| t.settled_at_ms.unwrap_or(t.started_at_ms))
            .unwrap();
        for (position, turn) in s.turns.iter_mut().enumerate() {
            turn.position = position as u32;
        }
        for (position, item) in s.items.iter_mut().enumerate() {
            item.position = position as u32;
        }
    }
    Ok(saved)
}
// SQLite's POSIX VFS locks bytes at 0x40000000 and above. The ownership
// record uses byte zero and an open-file-description lock, independent of
// SQLite connection closes and process-scoped fcntl locks. It is nonblocking,
// inode based (including hardlink aliases), and released by close or death.
//
// A child process shares its parent's open file descriptions from fork until
// exec, so a provider being spawned would keep the lock held after this
// owner closed. macOS drops the descriptor at fork with O_CLOFORK, which the
// libc crate does not export for Apple targets. Linux has no equivalent.
#[cfg(target_os = "macos")]
const O_CLOFORK: i32 = 0x0800_0000;
#[cfg(any(target_os = "macos", target_os = "linux"))]
pub(super) fn lock_owner(file: &File) -> Result<(), String> {
    use std::os::fd::AsRawFd;
    // SAFETY: flock is a plain C record. All fields are initialized before the
    // nonblocking fcntl call; the borrowed file remains open for the store lifetime.
    let mut lock: libc::flock = unsafe { std::mem::zeroed() };
    lock.l_type = libc::F_WRLCK as _;
    lock.l_whence = libc::SEEK_SET as _;
    lock.l_start = 0;
    lock.l_len = 1;
    let result = unsafe { libc::fcntl(file.as_raw_fd(), libc::F_OFD_SETLK, &lock) };
    if result == -1 {
        Err(format!(
            "History is already open or cannot be locked: {}",
            std::io::Error::last_os_error()
        ))
    } else {
        Ok(())
    }
}
// A Windows byte-range lock is mandatory and belongs to one handle: held on
// byte zero it would stop SQLite's own handle from reading the first page.
// The ownership byte therefore lies far beyond any page a database can have
// (SQLite's limit is 2^48 bytes) and beyond SQLite's own lock bytes at
// 0x40000000; Windows locks bytes past the end of a file. Like the lock above
// it is nonblocking, covers every name of the file and is released by close
// or death. A provider being spawned cannot keep it: std opens files with
// handles that child processes do not inherit.
#[cfg(windows)]
pub(super) fn lock_owner(file: &File) -> Result<(), String> {
    use std::os::windows::io::AsRawHandle;
    use windows_sys::Win32::{
        Storage::FileSystem::{LOCKFILE_EXCLUSIVE_LOCK, LOCKFILE_FAIL_IMMEDIATELY, LockFileEx},
        System::IO::OVERLAPPED,
    };
    const OWNER_BYTE: u64 = 1 << 62;
    // SAFETY: OVERLAPPED is a plain C record, zeroed and then given the lock's
    // offset. The call is synchronous on a handle opened without overlapped
    // I/O, and the borrowed file remains open for the store lifetime.
    let mut region: OVERLAPPED = unsafe { std::mem::zeroed() };
    region.Anonymous.Anonymous.Offset = OWNER_BYTE as u32;
    region.Anonymous.Anonymous.OffsetHigh = (OWNER_BYTE >> 32) as u32;
    let locked = unsafe {
        LockFileEx(
            file.as_raw_handle(),
            LOCKFILE_EXCLUSIVE_LOCK | LOCKFILE_FAIL_IMMEDIATELY,
            0,
            1,
            0,
            &mut region,
        )
    };
    if locked == 0 {
        Err(format!(
            "History is already open or cannot be locked: {}",
            std::io::Error::last_os_error()
        ))
    } else {
        Ok(())
    }
}
#[cfg(not(any(target_os = "macos", target_os = "linux", windows)))]
pub(super) fn lock_owner(_file: &File) -> Result<(), String> {
    Err("History ownership locking is not supported on this platform".into())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn schema_16_upgrade_waits_for_a_reader_then_restores_the_read_timeout() {
        let dir = tempfile::tempdir().unwrap();
        let store = HistoryStore::open(dir.path()).unwrap();
        store
            .connection
            .pragma_update(None, "user_version", 16)
            .unwrap();
        let reader = Connection::open(&store.path).unwrap();
        drop(store);
        reader
            .execute_batch("BEGIN; SELECT * FROM metadata;")
            .unwrap();
        let release = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(500));
            reader.execute_batch("ROLLBACK").unwrap();
        });
        let store = HistoryStore::open(dir.path()).unwrap();
        release.join().unwrap();
        let pragma = |name| {
            store
                .connection
                .pragma_query_value(None, name, |row| row.get::<_, u32>(0))
                .unwrap()
        };
        assert_eq!(pragma("user_version"), CURRENT_SCHEMA);
        assert_eq!(pragma("busy_timeout"), READ_WAIT.as_millis() as u32);
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn ownership_is_released_on_close_while_children_are_being_spawned() {
        use std::sync::{
            Arc,
            atomic::{AtomicBool, Ordering},
        };
        let directory = tempfile::tempdir().unwrap();
        let stop = Arc::new(AtomicBool::new(false));
        let spawners: Vec<_> = (0..4)
            .map(|_| {
                let stop = stop.clone();
                std::thread::spawn(move || {
                    while !stop.load(Ordering::Relaxed) {
                        let _ = std::process::Command::new("/usr/bin/true").status();
                    }
                })
            })
            .collect();
        let refused: Vec<String> = (0..300)
            .filter_map(|_| HistoryStore::open(directory.path()).err())
            .collect();
        stop.store(true, Ordering::Relaxed);
        for spawner in spawners {
            spawner.join().unwrap();
        }
        assert_eq!(refused, Vec::<String>::new());
    }
    #[cfg(target_os = "linux")]
    #[test]
    fn recovery_records_are_private_and_do_not_follow_a_redirected_store() {
        use std::os::unix::fs::{PermissionsExt, symlink};
        let directory = tempfile::tempdir().unwrap();
        let owner = HistoryStore::open(directory.path()).unwrap();
        // SQLite creates the sidecars lazily on the first write in WAL mode.
        owner
            .connection
            .execute("UPDATE metadata SET sequence=sequence+1", [])
            .unwrap();
        for name in [
            "history.sqlite3",
            "history.sqlite3-wal",
            "history.sqlite3-shm",
        ] {
            let mode = std::fs::metadata(directory.path().join(name))
                .unwrap()
                .permissions()
                .mode();
            assert_eq!(mode & 0o077, 0, "{name}");
        }
        drop(owner);
        let alias = tempfile::tempdir().unwrap();
        symlink(
            directory.path().join("history.sqlite3"),
            alias.path().join("history.sqlite3"),
        )
        .unwrap();
        assert!(HistoryStore::open(alias.path()).is_err());
    }

    #[test]
    fn one_owner_holds_a_store_until_it_closes_and_reads_it_meanwhile() {
        let directory = tempfile::tempdir().unwrap();
        let owner = HistoryStore::open(directory.path()).unwrap();
        // The owner's own SQLite connection is not locked out by its ownership.
        let tables: u32 = owner
            .connection
            .query_row("SELECT count(*) FROM sqlite_master", [], |row| row.get(0))
            .unwrap();
        assert!(tables > 0);
        let refused = HistoryStore::open(directory.path()).err().unwrap();
        assert!(refused.contains("already open"), "{refused}");
        // Another name of the same file is the same store.
        let alias = tempfile::tempdir().unwrap();
        std::fs::hard_link(
            directory.path().join("history.sqlite3"),
            alias.path().join("history.sqlite3"),
        )
        .unwrap();
        let refused = HistoryStore::open(alias.path()).err().unwrap();
        assert!(refused.contains("already open"), "{refused}");
        drop(owner);
        drop(HistoryStore::open(directory.path()).unwrap());
    }
    const COMPLETED: &str =
        include_str!("../../../tests/fixtures/session-foundation/completed-v1.sql");
    const PENDING: &str = include_str!("../../../tests/fixtures/session-foundation/pending-v1.sql");
    const MIXED_V3: &str =
        include_str!("../../../tests/fixtures/projects-and-sessions/mixed-v3.sql");
    fn raw_payloads(db: &Connection, table: &str) -> Vec<String> {
        let legacy: bool = db
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE type='table' AND name=?1)",
                [table],
                |row| row.get(0),
            )
            .unwrap();
        let mut values: Vec<String> = match (table, legacy) {
            ("turns", false) => db
                .prepare("SELECT id FROM paging_turns")
                .unwrap()
                .query_map([], |row| row.get::<_, String>(0))
                .unwrap()
                .map(|id| {
                    serde_json::to_string(
                        &super::super::history_canonical::turn(db, &id.unwrap()).unwrap(),
                    )
                    .unwrap()
                })
                .collect(),
            ("items", false) => db
                .prepare("SELECT id FROM paging_items")
                .unwrap()
                .query_map([], |row| row.get::<_, String>(0))
                .unwrap()
                .map(|id| {
                    serde_json::to_string(
                        &super::super::history_canonical::item(db, &id.unwrap()).unwrap(),
                    )
                    .unwrap()
                })
                .collect(),
            ("turns", true) => db
                .prepare("SELECT payload FROM turns")
                .unwrap()
                .query_map([], |row| row.get::<_, String>(0))
                .unwrap()
                .map(|raw| {
                    serde_json::to_string(
                        &serde_json::from_str::<bytebite_code_contracts::Turn>(&raw.unwrap())
                            .unwrap(),
                    )
                    .unwrap()
                })
                .collect(),
            ("items", true) => db
                .prepare("SELECT payload FROM items")
                .unwrap()
                .query_map([], |row| row.get::<_, String>(0))
                .unwrap()
                .map(|raw| {
                    serde_json::to_string(&serde_json::from_str::<Item>(&raw.unwrap()).unwrap())
                        .unwrap()
                })
                .collect(),
            _ => db
                .prepare(&format!("SELECT payload FROM {table}"))
                .unwrap()
                .query_map([], |row| row.get(0))
                .unwrap()
                .map(Result::unwrap)
                .collect(),
        };
        values.sort();
        values
    }

    #[test]
    fn v5_runtime_migration_backfills_default_and_rolls_back_all_steps() {
        for (version, fail) in [(5, false), (5, true), (4, true)] {
            let dir = tempfile::tempdir().unwrap();
            let path = dir.path().join("history.sqlite3");
            let db = Connection::open(&path).unwrap();
            db.execute_batch("PRAGMA foreign_keys=OFF;").unwrap();
            db.execute_batch(MIXED_V3).unwrap();
            db.execute_batch(PROJECT_SCHEMA).unwrap();
            db.execute(
                "INSERT INTO owned_runtimes VALUES ('legacy','original-token')",
                [],
            )
            .unwrap();
            if version == 5 {
                db.execute_batch(SETTINGS_SCHEMA).unwrap();
                db.execute("INSERT INTO settings VALUES ('key','{\"value\":true}')", [])
                    .unwrap();
            }
            let tables = ["sessions", "turns", "items", "requests", "receipts"];
            let payloads: Vec<_> = tables
                .iter()
                .map(|table| raw_payloads(&db, table))
                .collect();
            if fail {
                // v4 creates settings before the duplicate-column failure;
                // that table and the schema version must both roll back.
                db.execute_batch("ALTER TABLE owned_runtimes ADD COLUMN provider_instance TEXT NOT NULL DEFAULT 'fault'").unwrap();
            }
            drop(db);
            let before = std::fs::read(&path).unwrap();
            if fail {
                assert!(HistoryStore::open(dir.path()).is_err());
                assert_eq!(std::fs::read(&path).unwrap(), before);
            } else {
                let store = HistoryStore::open(dir.path()).unwrap();
                assert_eq!(
                    store.owned_runtimes().unwrap(),
                    vec![("legacy".into(), "original-token".into(), "default".into())]
                );
                assert_eq!(
                    store.settings().unwrap()[0].value,
                    serde_json::json!({"value": true})
                );
                for (table, before) in tables.iter().zip(payloads) {
                    assert_eq!(raw_payloads(&store.connection, table), before);
                }
                let version: u32 = store
                    .connection
                    .pragma_query_value(None, "user_version", |r| r.get(0))
                    .unwrap();
                assert_eq!(version, CURRENT_SCHEMA);
            }
        }
    }

    #[test]
    fn runtime_records_cannot_be_replaced_or_removed_by_another_instance() {
        let mut store = HistoryStore::memory().unwrap();
        store.store_runtime("id", "alpha-token", "alpha").unwrap();
        assert!(store.store_runtime("id", "beta-token", "beta").is_err());
        assert!(store.remove_runtime("id", "beta").is_err());
        assert_eq!(
            store.owned_runtimes().unwrap(),
            vec![("id".into(), "alpha-token".into(), "alpha".into())]
        );
        store.remove_runtime("id", "alpha").unwrap();
        assert!(store.owned_runtimes().unwrap().is_empty());
    }

    #[test]
    fn v4_settings_migration_preserves_existing_data_and_failed_migrations_roll_back() {
        for (version, fail) in [(4, false), (4, true), (3, true)] {
            let dir = tempfile::tempdir().unwrap();
            let path = dir.path().join("history.sqlite3");
            let db = Connection::open(&path).unwrap();
            db.execute_batch("PRAGMA foreign_keys=OFF;").unwrap();
            db.execute_batch(MIXED_V3).unwrap();
            if version == 4 {
                db.execute_batch(PROJECT_SCHEMA).unwrap();
                db.execute("INSERT INTO projects VALUES ('p','/project',0,'{\"id\":\"p\",\"name\":\"Project\",\"root\":\"/project\",\"pinned\":false,\"position\":0}')", []).unwrap();
            }
            db.execute("INSERT INTO owned_runtimes VALUES ('runtime','token')", [])
                .unwrap();
            let tables = ["sessions", "turns", "items", "requests", "receipts"];
            let payloads: Vec<_> = tables
                .iter()
                .map(|table| raw_payloads(&db, table))
                .collect();
            let sequence: u32 = db
                .query_row("SELECT sequence FROM metadata WHERE id=1", [], |r| r.get(0))
                .unwrap();
            if fail {
                // On v3, the Project table/version is created before this
                // conflict. Both must roll back with the failed settings step.
                db.execute_batch("CREATE TABLE settings (fault TEXT)")
                    .unwrap();
            }
            drop(db);
            let before = std::fs::read(&path).unwrap();
            if fail {
                assert!(HistoryStore::open(dir.path()).is_err());
                assert_eq!(std::fs::read(&path).unwrap(), before);
            } else {
                let store = HistoryStore::open(dir.path()).unwrap();
                for (table, before) in tables.iter().zip(payloads) {
                    assert_eq!(raw_payloads(&store.connection, table), before);
                }
                assert_eq!(store.load().unwrap().0.sequence, sequence);
                assert_eq!(
                    store.owned_runtimes().unwrap(),
                    vec![("runtime".into(), "token".into(), "default".into())]
                );
                assert_eq!(store.projects().unwrap()[0].id, "p");
                assert!(store.settings().unwrap().is_empty());
                let migrated: u32 = store
                    .connection
                    .pragma_query_value(None, "user_version", |r| r.get(0))
                    .unwrap();
                assert_eq!(migrated, CURRENT_SCHEMA);
            }
        }
    }

    /// GEN-300: a store this build's predecessor wrote at schema 14 gains the
    /// agent request receipts in one step, keeps every saved row, and reads its
    /// Sessions as the user's.
    #[test]
    fn schema_14_stores_gain_agent_request_receipts_and_keep_their_history() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("history.sqlite3");
        let db = Connection::open(&path).unwrap();
        db.execute_batch("PRAGMA foreign_keys=OFF;").unwrap();
        db.execute_batch(MIXED_V3).unwrap();
        drop(db);
        drop(HistoryStore::open(dir.path()).unwrap());
        // As schema 14 left it: no receipt table.
        let db = Connection::open(&path).unwrap();
        db.execute_batch("DROP TABLE agent_requests; PRAGMA user_version=14;")
            .unwrap();
        let tables = ["sessions", "turns", "items", "requests", "receipts"];
        let payloads: Vec<_> = tables
            .iter()
            .map(|table| raw_payloads(&db, table))
            .collect();
        drop(db);

        let store = HistoryStore::open(dir.path()).unwrap();
        let version: u32 = store
            .connection
            .pragma_query_value(None, "user_version", |row| row.get(0))
            .unwrap();
        assert_eq!(version, CURRENT_SCHEMA);
        for (table, before) in tables.iter().zip(payloads) {
            assert_eq!(raw_payloads(&store.connection, table), before, "{table}");
        }
        let summaries = store.summaries().unwrap();
        assert!(!summaries.is_empty());
        assert!(
            summaries
                .iter()
                .all(|summary| summary.created_by_session_id.is_none())
        );
        let caller = summaries[0].id.clone();
        assert_eq!(store.agent_request(&caller, "request").unwrap(), None);
        store
            .commit_with(
                1,
                vec![],
                None,
                Some(&AgentRecords {
                    request: Some(AgentRequestRecord {
                        caller_session_id: &caller,
                        request_id: "request",
                        input_digest: "digest",
                        payload: "{}",
                    }),
                    tasks: vec![],
                }),
                |_, _| Ok(()),
            )
            .map_err(|_| "commit failed")
            .unwrap();
        assert_eq!(
            store.agent_request(&caller, "request").unwrap(),
            Some(("digest".into(), "{}".into()))
        );
        drop(store);
        // Opening again runs no step twice.
        let store = HistoryStore::open(dir.path()).unwrap();
        assert!(store.agent_request(&caller, "request").unwrap().is_some());
    }

    /// GEN-69: a store written at schema 15, with a Session, a provider's
    /// subagent Item, a command receipt and an agent request receipt, gains
    /// the delegated task table in one step and keeps every row; the version
    /// it then publishes is one an older reader refuses, as this build
    /// refuses a newer one, leaving the file as it was.
    #[test]
    fn schema_15_stores_gain_delegated_tasks_and_keep_their_history() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("history.sqlite3");
        let mut store = HistoryStore::open(dir.path()).unwrap();
        let turn = bytebite_code_contracts::Turn {
            native_boundary: None,
            changes: None,
            background_task_id: None,
            origin: Default::default(),
            compaction: None,
            automatic_restart_chain: None,
            delegated_task_ids: None,
            progress: None,
            work_modes: None,
            position: 0,
            id: "turn".into(),
            session_id: "session".into(),
            model_selection: bytebite_code_contracts::ModelSelection {
                provider: "Provider".into(),
                model: "model".into(),
                effort: None,
                modes: vec![],
            },
            resolved_model: None,
            runtime_mode: "mode".into(),
            status: TurnStatus::Completed,
            error: None,
            failure_detail: None,
            limit: None,
            limit_continuation: None,
            started_at_ms: 1.0,
            settled_at_ms: Some(2.0),
        };
        let item = |position: u32, kind: ItemKind, text: &str| Item {
            delegated_task_ids: None,
            child_request: None,
            attachments: None,
            skills: None,
            position,
            completed: true,
            id: format!("item-{position}"),
            session_id: "session".into(),
            turn_id: "turn".into(),
            kind,
            text: text.into(),
            created_at_ms: 1.0,
            provider_reference: None,
            work: None,
            subagent: None,
            child_item_id: None,
            sender_session_id: None,
            compaction: None,
            inline_compaction: None,
        };
        let child = Item {
            subagent: Some(bytebite_code_contracts::Subagent {
                origin: None,
                task_id: None,
                child_session_id: None,
                provider_instance: None,
                provider: None,
                state: bytebite_code_contracts::SubagentState::Completed,
                title: "Child".into(),
                role: None,
                brief: Some("Look around".into()),
                model: None,
                effort: None,
                progress: None,
                last_message: None,
                result: Some("Found it".into()),
                failure: None,
                total_tokens: None,
                background: false,
                started_at_ms: 1.0,
                ended_at_ms: Some(2.0),
                unreported: vec![],
                lost_at: None,
            }),
            ..item(1, ItemKind::Subagent, "")
        };
        let session = Session {
            provider_config_home: None,
            next_model_selection: None,
            next_work_modes: None,
            queue: Default::default(),
            project_id: None,
            pinned: false,
            unread: false,
            provider_instance: "default".into(),
            provider_conversation_reference: Some("native".into()),
            created_at_ms: 1.0,
            last_activity_at_ms: 2.0,
            id: "session".into(),
            title: "Saved".into(),
            workspace: "/workspace".into(),
            provider: "Provider".into(),
            turns: vec![turn.clone()],
            items: vec![item(0, ItemKind::UserMessage, "Ping"), child.clone()],
            requests: vec![],
        };
        let mut updates = vec![
            EntityUpdate::SessionChanged {
                session: session.summary(),
            },
            EntityUpdate::TurnChanged {
                session_id: "session".into(),
                turn,
            },
        ];
        updates.extend(session.items.iter().map(|item| EntityUpdate::ItemChanged {
            session_id: "session".into(),
            item: item.clone(),
        }));
        let receipt = CommandReceipt {
            provider_profile_id: None,
            project_id: None,
            command_id: "command".into(),
            accepted: true,
            session_id: Some("session".into()),
            turn_id: Some("turn".into()),
            error: None,
            archive_blocker: None,
            refusal: None,
        };
        store.commit(1, &updates, Some(&receipt)).unwrap();
        store
            .commit_with(
                2,
                vec![],
                None,
                Some(&AgentRecords {
                    request: Some(AgentRequestRecord {
                        caller_session_id: "session",
                        request_id: "request",
                        input_digest: "digest",
                        payload: "{}",
                    }),
                    tasks: vec![],
                }),
                |_, _| Ok(()),
            )
            .map_err(|_| "commit failed")
            .unwrap();
        drop(store);
        // As schema 15 left it: no delegated task table.
        let db = Connection::open(&path).unwrap();
        db.execute_batch("DROP TABLE delegated_tasks; PRAGMA user_version=15;")
            .unwrap();
        let tables = ["sessions", "turns", "items", "requests", "receipts"];
        let payloads: Vec<_> = tables
            .iter()
            .map(|table| raw_payloads(&db, table))
            .collect();
        drop(db);

        let store = HistoryStore::open(dir.path()).unwrap();
        let version: u32 = store
            .connection
            .pragma_query_value(None, "user_version", |row| row.get(0))
            .unwrap();
        assert_eq!(version, CURRENT_SCHEMA);
        for (table, before) in tables.iter().zip(payloads) {
            assert_eq!(raw_payloads(&store.connection, table), before, "{table}");
        }
        let (history, receipts) = store.load().unwrap();
        assert_eq!(history.sessions[0].items[1], child);
        assert_eq!(receipts["command"], receipt);
        assert_eq!(
            store.agent_request("session", "request").unwrap(),
            Some(("digest".into(), "{}".into()))
        );
        let summary = &store.summaries().unwrap()[0];
        assert_eq!(summary.delegated_by, None);
        let indexes: Vec<String> = store
            .connection
            .prepare(
                "SELECT name FROM sqlite_master WHERE type='index'
                   AND tbl_name='delegated_tasks' AND name LIKE 'delegated_tasks_%' ORDER BY name",
            )
            .unwrap()
            .query_map([], |row| row.get(0))
            .unwrap()
            .map(Result::unwrap)
            .collect();
        assert_eq!(
            indexes,
            [
                "delegated_tasks_child",
                "delegated_tasks_owed",
                "delegated_tasks_parent",
                "delegated_tasks_running_child",
                "delegated_tasks_running_parent"
            ]
        );
        let tasks: i64 = store
            .connection
            .query_row("SELECT count(*) FROM delegated_tasks", [], |row| row.get(0))
            .unwrap();
        assert_eq!(tasks, 0);
        drop(store);

        // 0.2.26 used schema 16 with a rollback journal. The 0.3 beta
        // and stable use the same schema 17 and WAL. Exercise both opens.
        let db = Connection::open(&path).unwrap();
        db.execute_batch("PRAGMA journal_mode=DELETE; PRAGMA user_version=16;")
            .unwrap();
        drop(db);
        for _ in 0..2 {
            let reopened = HistoryStore::open(dir.path()).unwrap();
            let db = &reopened.connection;
            assert_eq!(
                db.pragma_query_value(None, "user_version", |row| row.get::<_, u32>(0))
                    .unwrap(),
                17
            );
            assert_eq!(
                db.pragma_query_value(None, "journal_mode", |row| row.get::<_, String>(0))
                    .unwrap(),
                "wal"
            );
            let (history, receipts) = reopened.load().unwrap();
            assert_eq!(history.sessions[0].items, session.items);
            assert_eq!(history.sessions[0].turns, session.turns);
            assert_eq!(receipts["command"], receipt);
            assert_eq!(
                reopened.agent_request("session", "request").unwrap(),
                Some(("digest".into(), "{}".into()))
            );
        }

        // A reader one schema behind refuses this store and leaves it as it was.
        Connection::open(&path)
            .unwrap()
            .pragma_update(None, "user_version", CURRENT_SCHEMA + 1)
            .unwrap();
        let before = std::fs::read(&path).unwrap();
        let refused = HistoryStore::open(dir.path()).err().unwrap();
        assert!(refused.contains("newer than supported"), "{refused}");
        assert_eq!(std::fs::read(&path).unwrap(), before);
    }
    #[test]
    fn real_v3_migrates_without_rewriting_history_and_rolls_back_on_failure() {
        for fail in [false, true] {
            let dir = tempfile::tempdir().unwrap();
            let path = dir.path().join("history.sqlite3");
            let db = Connection::open(&path).unwrap();
            db.execute_batch("PRAGMA foreign_keys=OFF;").unwrap();
            db.execute_batch(MIXED_V3).unwrap();
            let sessions =
                read_rows::<SessionSummary>(&db, "SELECT payload FROM sessions ORDER BY id", None)
                    .unwrap();
            assert!(
                sessions
                    .iter()
                    .any(|s| s.provider_conversation_reference.is_some())
            );
            assert!(
                sessions
                    .iter()
                    .any(|s| s.provider_conversation_reference.is_none())
            );
            let receipts = read_receipts(&db).unwrap();
            let tables = ["sessions", "turns", "items", "requests", "receipts"];
            let payloads: Vec<_> = tables
                .iter()
                .map(|table| raw_payloads(&db, table))
                .collect();
            if fail {
                db.execute_batch("CREATE TABLE projects (fault TEXT)")
                    .unwrap();
            }
            drop(db);
            let before = std::fs::read(&path).unwrap();
            if fail {
                assert!(HistoryStore::open(dir.path()).is_err());
                assert_eq!(std::fs::read(&path).unwrap(), before);
            } else {
                let store = HistoryStore::open(dir.path()).unwrap();
                let (history, migrated_receipts) = store.load().unwrap();
                for (table, before) in tables.iter().zip(payloads) {
                    assert_eq!(raw_payloads(&store.connection, table), before);
                }
                assert_eq!(migrated_receipts, receipts);
                assert_eq!(history.sessions.len(), sessions.len());
                for original in sessions {
                    let saved = history
                        .sessions
                        .iter()
                        .find(|s| s.id == original.id)
                        .unwrap();
                    assert_eq!(
                        saved.provider_conversation_reference,
                        original.provider_conversation_reference
                    );
                    assert!(saved.project_id.is_none() && !saved.pinned && !saved.unread);
                }
                assert!(store.projects().unwrap().is_empty());
            }
        }
    }
    #[test]
    fn genuine_v1_migration_preserves_history_receipts_and_rolls_back_midway() {
        for fixture in [COMPLETED, PENDING] {
            let dir = tempfile::tempdir().unwrap();
            let path = dir.path().join("history.sqlite3");
            let db = Connection::open(&path).unwrap();
            db.execute_batch(fixture).unwrap();
            let before = read_legacy(&db).unwrap();
            let receipts = read_receipts(&db).unwrap();
            drop(db);
            let store = HistoryStore::open(dir.path()).unwrap();
            let (after, actual_receipts) = store.load().unwrap();
            assert_eq!(after.sessions, before.sessions);
            assert_eq!(actual_receipts, receipts);
            assert_eq!(after.sequence, before.sequence);
            let version: u32 = store
                .connection
                .pragma_query_value(None, "user_version", |r| r.get(0))
                .unwrap();
            assert_eq!(version, CURRENT_SCHEMA);
            for table in ["projection", "events", "effects"] {
                assert!(
                    store
                        .connection
                        .prepare(&format!("SELECT * FROM {table}"))
                        .is_err()
                );
            }
            drop(store);
            // Recreate the supported v2 layout from the genuine v1 projection,
            // then verify its records survive the entire v2-to-v8 path.
            let v2_dir = tempfile::tempdir().unwrap();
            let v2_path = v2_dir.path().join("history.sqlite3");
            let mut db = Connection::open(&v2_path).unwrap();
            db.execute_batch(fixture).unwrap();
            let source = read_legacy(&db).unwrap();
            let tx = db.transaction().unwrap();
            tx.execute_batch(SCHEMA).unwrap();
            for session in &source.sessions {
                write_update(
                    &tx,
                    &EntityUpdate::SessionChanged {
                        session: session.summary(),
                    },
                )
                .unwrap();
                for turn in &session.turns {
                    write_update(
                        &tx,
                        &EntityUpdate::TurnChanged {
                            session_id: session.id.clone(),
                            turn: turn.clone(),
                        },
                    )
                    .unwrap();
                }
                for item in &session.items {
                    write_update(
                        &tx,
                        &EntityUpdate::ItemChanged {
                            session_id: session.id.clone(),
                            item: item.clone(),
                        },
                    )
                    .unwrap();
                }
                for request in &session.requests {
                    write_update(
                        &tx,
                        &EntityUpdate::RequestChanged {
                            session_id: session.id.clone(),
                            request: request.clone(),
                        },
                    )
                    .unwrap();
                }
            }
            tx.execute("UPDATE metadata SET sequence=?1", [source.sequence])
                .unwrap();
            tx.execute_batch("DROP TABLE effects; DROP TABLE events; DROP TABLE projection; PRAGMA user_version=2; UPDATE sessions SET payload=json_remove(payload,'$.continuationUnavailableReason');").unwrap();
            tx.commit().unwrap();
            drop(db);
            let migrated = HistoryStore::open(v2_dir.path()).unwrap();
            let (v3, v3_receipts) = migrated.load().unwrap();
            assert_eq!(v3.sessions, before.sessions);
            assert_eq!(v3_receipts, receipts);
            assert_eq!(v3.sequence, before.sequence);
            assert!(migrated.owned_runtimes().unwrap().is_empty());
        }
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("history.sqlite3");
        let db = Connection::open(&path).unwrap();
        db.execute_batch(COMPLETED).unwrap();
        // CREATE metadata/sessions/turns succeeds before the conflicting fourth table fails.
        db.execute_batch("CREATE TABLE items (fault TEXT)").unwrap();
        drop(db);
        let bytes = std::fs::read(&path).unwrap();
        assert!(
            HistoryStore::open(dir.path())
                .err()
                .unwrap()
                .contains("already exists")
        );
        assert_eq!(std::fs::read(path).unwrap(), bytes);

        // A conflict at the last migration step must also leave the original v1
        // tables and data untouched, not a partially migrated schema v2.
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("history.sqlite3");
        let db = Connection::open(&path).unwrap();
        db.execute_batch(COMPLETED).unwrap();
        db.execute_batch("CREATE TABLE owned_runtimes (fault TEXT)")
            .unwrap();
        drop(db);
        let bytes = std::fs::read(&path).unwrap();
        assert!(HistoryStore::open(dir.path()).is_err());
        assert_eq!(std::fs::read(path).unwrap(), bytes);
    }
}
