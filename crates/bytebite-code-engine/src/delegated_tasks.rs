//! Delegated tasks (GEN-69): the durable record of a brief an agent handed
//! to a child Session, what became of it and whether its outcome reached
//! the parent's agent. A task commits with its child Session, the child's
//! first Turn, the child entry in the parent's Turn and the call's receipt
//! (`agent_delegate`).
//!
//! A task settles from its child's last Turn once the child has no active
//! Turn and owes nothing (no task of its own running, no result delivery
//! of its own queued and not held). Its settlement, its child entry and its
//! delivery entry in the parent's queue commit together, so a restart
//! keeps unconfirmed input available. A parent's working Turn that takes
//! steering receives the entry pushed (`delivery_push`); otherwise the
//! entry starts a delivery Turn in queue order. Evidence of provider work
//! commits delivery and queue removal together. An entry that
//! leaves the queue unstarted (the user removes it, the parent is stopped or
//! deleted) disposes its tasks in the same commit. The parent's agent
//! reading a settled result through `task_status` first acknowledges it:
//! the result leaves its entry, and an entry left empty leaves the queue.
use super::history_store::AgentRecords;
use super::provider_continuation::late_hold_reason;
use super::{Engine, State, default_runtime_mode, history_canonical, id, now, subagents};
use bytebite_code_contracts::agent_calls::{AgentIsolation, AgentTaskRole};
use bytebite_code_contracts::{
    EntityUpdate, HistoryItem, InteractionMode, Item, QueuedMessage, RunningDelegatedTask,
    SubagentState, TurnStatus,
};
use rusqlite::{Connection, OptionalExtension, Transaction, params};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

/// The most bytes of results one delivery Turn's provider input carries
/// (T3 `DELEGATED_RESULT_INLINE_BYTES`).
pub(super) const DELIVERY_BYTES: usize = 16_000;

/// Why a result delivery queued at startup waits for the user, as every
/// queue a restart finds waiting does.
const RESTART_HOLD: &str = "Application restarted or closed";

/// Where a task stands (session delegation spec, task states). Waiting is
/// not stored: it is a running task with a Request open below it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum TaskState {
    Running,
    Completed,
    Failed,
    Interrupted,
    Cancelled,
}

/// Where a task's outcome stands on its way to the parent's agent. It ends
/// once: delivered, acknowledged or disposed.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum DeliveryState {
    /// Owed once the task settles.
    Pending,
    /// Rides in the queued entry `delivery_entry_id`.
    Queued,
    Delivered,
    Acknowledged,
    Disposed,
}

/// One delegated task, as its row's record holds it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct DelegatedTask {
    pub id: String,
    pub parent_session_id: String,
    /// The parent's Turn that called `delegate`, and the child entry in it.
    pub origin_turn_id: String,
    pub entry_item_id: String,
    pub child_session_id: String,
    pub child_turn_id: String,
    /// The task the parent Session itself works for, when it is a child.
    pub parent_task_id: Option<String>,
    /// The child's first message exactly as sent, with its role line.
    pub brief: String,
    pub role: Option<AgentTaskRole>,
    pub title: String,
    pub provider_instance: String,
    pub provider: String,
    pub model: String,
    pub effort: Option<String>,
    pub runtime_mode: Option<String>,
    pub interaction_mode: Option<InteractionMode>,
    pub isolation: AgentIsolation,
    pub state: TaskState,
    /// The final reply of the child's last Turn, at most `DELIVERY_BYTES`.
    pub result: Option<String>,
    /// Pin lookup to the actual final reply, including after queued child work.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub result_item_id: Option<String>,
    /// Whether the reply was longer than `result` keeps.
    #[serde(default)]
    pub result_truncated: bool,
    /// The error of the child's last Turn, when it did not complete.
    pub failure: Option<String>,
    pub started_at_ms: f64,
    pub settled_at_ms: Option<f64>,
    pub delivery: DeliveryState,
    pub delivery_entry_id: Option<String>,
}

impl DelegatedTask {
    pub(super) fn result_lookup(&self) -> String {
        match &self.result_item_id {
            Some(item) => format!(
                "Use {}",
                super::agent_calls::message_lookup(&self.child_session_id, item)
            ),
            None => format!(
                "Use read_session with session_id `{}` to read the result.",
                self.child_session_id
            ),
        }
    }
}

impl TaskState {
    fn name(self) -> &'static str {
        match self {
            Self::Running => "running",
            Self::Completed => "completed",
            Self::Failed => "failed",
            Self::Interrupted => "interrupted",
            Self::Cancelled => "cancelled",
        }
    }

    /// The child entry's state for a settled task: interrupted and
    /// cancelled both show as stopped.
    fn entry_state(self) -> SubagentState {
        match self {
            Self::Running => SubagentState::Running,
            Self::Completed => SubagentState::Completed,
            Self::Failed => SubagentState::Failed,
            Self::Interrupted | Self::Cancelled => SubagentState::Stopped,
        }
    }
}

impl DeliveryState {
    fn name(self) -> &'static str {
        match self {
            Self::Pending => "pending",
            Self::Queued => "queued",
            Self::Delivered => "delivered",
            Self::Acknowledged => "acknowledged",
            Self::Disposed => "disposed",
        }
    }
}

/// Write a task's row in the transaction of the change that made it.
pub(super) fn write(tx: &Transaction<'_>, task: &DelegatedTask) -> Result<(), String> {
    tx.execute(
        "INSERT INTO delegated_tasks VALUES (?1,?2,?3,?4,?5,?6,?7,?8)
         ON CONFLICT(id) DO UPDATE SET state=excluded.state,delivery=excluded.delivery,
           delivery_entry_id=excluded.delivery_entry_id,record=excluded.record",
        params![
            task.id,
            task.parent_session_id,
            task.child_session_id,
            task.parent_task_id,
            task.state.name(),
            task.delivery.name(),
            task.delivery_entry_id,
            serde_json::to_string(task).map_err(|error| error.to_string())?,
        ],
    )
    .map(|_| ())
    .map_err(|error| error.to_string())
}

fn select(
    connection: &Connection,
    filter: &str,
    arguments: impl rusqlite::Params,
) -> Result<Vec<DelegatedTask>, String> {
    let mut statement = connection
        .prepare(&format!(
            "SELECT record FROM delegated_tasks WHERE {filter} ORDER BY rowid"
        ))
        .map_err(|error| error.to_string())?;
    let rows = statement
        .query_map(arguments, |row| row.get::<_, String>(0))
        .map_err(|error| error.to_string())?;
    rows.map(|row| {
        let record = row.map_err(|error| error.to_string())?;
        serde_json::from_str(&record).map_err(|error| format!("Invalid saved task: {error}"))
    })
    .collect()
}

/// The tasks a parent Session delegated, oldest first.
#[cfg(test)]
pub(super) fn of_parent(
    connection: &Connection,
    parent_session_id: &str,
) -> Result<Vec<DelegatedTask>, String> {
    select(connection, "parent_session_id=?1", [parent_session_id])
}

/// The tasks a Session delegated that still run.
pub(super) fn running_of_parent(
    connection: &Connection,
    parent_session_id: &str,
) -> Result<Vec<DelegatedTask>, String> {
    select(
        connection,
        "parent_session_id=?1 AND state='running'",
        [parent_session_id],
    )
}

/// The settled tasks of a parent Session whose delivery is still owed.
pub(super) fn owed_of_parent(
    connection: &Connection,
    parent_session_id: &str,
) -> Result<Vec<DelegatedTask>, String> {
    select(
        connection,
        "parent_session_id=?1 AND delivery='pending' AND state<>'running'",
        [parent_session_id],
    )
}

/// The tasks a Session delegated that still run or whose result its agent
/// has not yet been given (`task_wait`'s default).
pub(super) fn unread_of_parent(
    connection: &Connection,
    parent_session_id: &str,
) -> Result<Vec<DelegatedTask>, String> {
    select(
        connection,
        "parent_session_id=?1 AND (state='running' OR delivery IN ('pending','queued'))",
        [parent_session_id],
    )
}

/// The running task a child Session works for, if any.
pub(super) fn running_of_child(
    connection: &Connection,
    child_session_id: &str,
) -> Result<Option<DelegatedTask>, String> {
    Ok(select(
        connection,
        "child_session_id=?1 AND state='running'",
        [child_session_id],
    )?
    .pop())
}

/// The delegation limits `delegate` enforces. Tests raise them to build
/// deeper trees than a user's Session may.
#[derive(Clone, Copy, Debug)]
pub(super) struct DelegationLimits {
    pub depth: u32,
    pub running: u32,
}

impl Default for DelegationLimits {
    fn default() -> Self {
        Self {
            depth: bytebite_code_contracts::agent_calls::AGENT_DELEGATION_DEPTH,
            running: bytebite_code_contracts::agent_calls::AGENT_RUNNING_TASKS,
        }
    }
}

/// How many delegations lie above a Session: 0 for one the user started,
/// 1 for its child. A deleted parent still counts as a level.
pub(super) fn depth(state: &State, session_id: &str) -> u32 {
    let mut depth = 0;
    let mut current = session_id;
    while let Some(lineage) = state
        .sessions
        .get(current)
        .and_then(|session| session.summary.delegated_by.as_ref())
    {
        depth += 1;
        // A cycle cannot be committed; this only bounds the walk.
        if depth > 64 {
            break;
        }
        current = &lineage.parent_session_id;
    }
    depth
}

/// The topmost Session above `session_id` that still exists.
pub(super) fn root<'a>(state: &'a State, session_id: &'a str) -> &'a str {
    let mut current = session_id;
    for _ in 0..64 {
        match state
            .sessions
            .get(current)
            .and_then(|session| session.summary.delegated_by.as_ref())
        {
            Some(lineage) if state.sessions.contains_key(&lineage.parent_session_id) => {
                current = &lineage.parent_session_id;
            }
            _ => break,
        }
    }
    current
}

/// The delegated tasks running in the tree below `root`, at any depth:
/// those whose parent Session `root` reaches through task rows, settled or
/// not, also across a deleted Session. The walk starts from the running
/// tasks and goes up, so the tasks a tree settled long ago cost nothing.
pub(super) fn running_in_tree(state: &State, root: &str) -> Result<u32, String> {
    if state.running_tasks.is_empty() {
        return Ok(0);
    }
    state
        .store
        .as_ref()
        .ok_or("History is unavailable")?
        .connection
        .query_row(
            "WITH RECURSIVE up(task, session, depth) AS (
               SELECT id, parent_session_id, 0 FROM delegated_tasks WHERE state='running'
               UNION SELECT up.task, task.parent_session_id, up.depth + 1
                 FROM up JOIN delegated_tasks task ON task.child_session_id = up.session
                 WHERE up.session <> ?1 AND up.depth < 64)
             SELECT count(DISTINCT task) FROM up WHERE session = ?1",
            [root],
            |row| row.get(0),
        )
        .map_err(|error| error.to_string())
}

/// The tasks a Session delegated that still run, oldest first, as a refused
/// archive names them, read without their whole records.
pub(super) fn running_of_parent_named(
    state: &State,
    parent_session_id: &str,
) -> Result<Vec<RunningDelegatedTask>, String> {
    if !state.running_tasks.of_parent(parent_session_id) {
        return Ok(vec![]);
    }
    let connection = &state
        .store
        .as_ref()
        .ok_or("History is unavailable")?
        .connection;
    let mut statement = connection
        .prepare(
            "SELECT id, json_extract(record,'$.title'), json_extract(record,'$.provider'),
               json_extract(record,'$.startedAtMs')
             FROM delegated_tasks
             WHERE parent_session_id=?1 AND state='running' ORDER BY rowid",
        )
        .map_err(|error| error.to_string())?;
    statement
        .query_map([parent_session_id], |row| {
            Ok(RunningDelegatedTask {
                task_id: row.get(0)?,
                title: row.get(1)?,
                provider: row.get(2)?,
                started_at_ms: row.get(3)?,
            })
        })
        .map_err(|error| error.to_string())?
        .map(|task| task.map_err(|error| error.to_string()))
        .collect()
}

/// The delegated tasks still running, each with its parent and child
/// Session and its child entry. Every commit that writes a task keeps it in
/// step with the store (`record`), so the checks each commit and each Stop
/// make ask the store nothing for a Session that runs no task (fifth outside
/// review).
#[derive(Default)]
pub(super) struct RunningTasks(HashMap<String, RunningTask>);

/// Where a running task lives: its parent Session, its child Session and
/// the child entry in the parent's history.
pub(super) struct RunningTask {
    pub parent: String,
    pub child: String,
    pub entry: String,
}

impl RunningTasks {
    /// The running tasks as the store holds them, at startup.
    pub(super) fn load(connection: &Connection) -> Result<Self, String> {
        let mut statement = connection
            .prepare(
                "SELECT id, parent_session_id, child_session_id,
                   json_extract(record,'$.entryItemId')
                 FROM delegated_tasks WHERE state='running'",
            )
            .map_err(|error| error.to_string())?;
        let rows = statement
            .query_map([], |row| {
                Ok((
                    row.get(0)?,
                    RunningTask {
                        parent: row.get(1)?,
                        child: row.get(2)?,
                        entry: row.get(3)?,
                    },
                ))
            })
            .map_err(|error| error.to_string())?;
        rows.collect::<Result<_, _>>()
            .map(Self)
            .map_err(|error| error.to_string())
    }

    /// Follow tasks a commit has just written.
    pub(super) fn record(&mut self, tasks: &[DelegatedTask]) {
        for task in tasks {
            if task.state == TaskState::Running {
                self.0.insert(
                    task.id.clone(),
                    RunningTask {
                        parent: task.parent_session_id.clone(),
                        child: task.child_session_id.clone(),
                        entry: task.entry_item_id.clone(),
                    },
                );
            } else {
                self.0.remove(&task.id);
            }
        }
    }

    pub(super) fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub(super) fn matches_review(
        &self,
        parent: &str,
        reviewed: &std::collections::BTreeSet<String>,
    ) -> bool {
        let mut count = 0;
        for (id, task) in &self.0 {
            if task.parent == parent {
                if !reviewed.contains(id) {
                    return false;
                }
                count += 1;
            }
        }
        count == reviewed.len()
    }

    /// Whether `session` delegated a task that still runs.
    pub(super) fn of_parent(&self, session: &str) -> bool {
        self.0.values().any(|task| task.parent == session)
    }

    /// How many tasks `session` delegated still run, as its summary shows
    /// them: none is `None`.
    pub(super) fn shown_for_parent(&self, session: &str) -> Option<u32> {
        let count = self
            .0
            .values()
            .filter(|task| task.parent == session)
            .count();
        u32::try_from(count).ok().filter(|count| *count > 0)
    }

    /// The running tasks `session` delegated.
    pub(super) fn delegated_by<'a>(
        &'a self,
        session: &'a str,
    ) -> impl Iterator<Item = &'a RunningTask> + 'a {
        self.0.values().filter(move |task| task.parent == session)
    }

    /// The parent Sessions of the running tasks.
    pub(super) fn parents(&self) -> impl Iterator<Item = &str> {
        self.0.values().map(|task| task.parent.as_str())
    }

    /// Whether `session` is the child of a task that still runs.
    pub(super) fn of_child(&self, session: &str) -> bool {
        self.task_of_child(session).is_some()
    }

    /// The running task `session` is the child of.
    pub(super) fn task_of_child(&self, session: &str) -> Option<&RunningTask> {
        self.0.values().find(|task| task.child == session)
    }

    /// The id of the running task `session` is the child of.
    pub(super) fn id_of_child(&self, session: &str) -> Option<&str> {
        self.0
            .iter()
            .find(|(_, task)| task.child == session)
            .map(|(id, _)| id.as_str())
    }
}

/// Cut each saved child entry's brief to what an entry keeps. An entry
/// written before the cut could hold a brief of 120,000 characters, past
/// the size a history read accepts, so its parent's history could not be
/// read (sixth outside review). Runs as the store opens; it reads each
/// task's entry header length and rewrites only an entry past the cut. The
/// task records keep the brief whole.
pub(super) fn cut_saved_entry_briefs(connection: &Connection) -> Result<(), String> {
    let mut statement = connection
        .prepare(
            "SELECT item.id, item.header FROM delegated_tasks task
             JOIN paging_items item ON item.id=json_extract(
               CASE WHEN json_valid(task.record) THEN task.record END,'$.entryItemId')
             WHERE length(CAST(item.header AS BLOB))>?1",
        )
        .map_err(|error| error.to_string())?;
    let long: Vec<(String, String)> = statement
        .query_map([subagents::BRIEF_BYTES as i64], |row| {
            Ok((row.get(0)?, row.get(1)?))
        })
        .map_err(|error| error.to_string())?
        .collect::<Result<_, _>>()
        .map_err(|error| error.to_string())?;
    for (id, header) in long {
        // A header that does not decode stays as it is, for the read that
        // finds it to report.
        let Ok(mut item) = serde_json::from_str::<HistoryItem>(&header) else {
            continue;
        };
        let Some(subagent) = item.subagent.as_mut() else {
            continue;
        };
        if subagent
            .brief
            .as_ref()
            .is_none_or(|brief| brief.len() <= subagents::BRIEF_BYTES)
        {
            continue;
        }
        subagent.brief = subagent.brief.take().and_then(subagents::entry_brief);
        let header = serde_json::to_string(&item).map_err(|error| error.to_string())?;
        connection
            .execute(
                "UPDATE paging_items SET header=?2 WHERE id=?1",
                params![id, header],
            )
            .map_err(|error| error.to_string())?;
    }
    Ok(())
}

/// The child Sessions of the tasks that still run, oldest task first, read
/// through the index of running tasks.
fn running_children(connection: &Connection) -> Result<Vec<String>, String> {
    let mut statement = connection
        .prepare(
            "SELECT child_session_id FROM delegated_tasks
             WHERE rowid IN (SELECT rowid FROM delegated_tasks WHERE state='running')
             ORDER BY rowid",
        )
        .map_err(|error| error.to_string())?;
    statement
        .query_map([], |row| row.get::<_, String>(0))
        .map_err(|error| error.to_string())?
        .map(|child| child.map_err(|error| error.to_string()))
        .collect()
}

pub(super) fn by_id(
    connection: &Connection,
    task_id: &str,
) -> Result<Option<DelegatedTask>, String> {
    Ok(select(connection, "id=?1", [task_id])?.pop())
}

/// The final reply of a child's Turn, cut to `DELIVERY_BYTES`, and whether
/// it was longer.
fn final_reply(
    connection: &Connection,
    session: &str,
    turn: &str,
) -> Result<(Option<String>, bool, Option<String>), String> {
    let text: Option<(String, String)> = connection
        .query_row(
            "SELECT text.id,turn.final_item_id FROM paging_turns turn
             JOIN paging_texts text ON text.session_id=turn.session_id
               AND text.owner_id=turn.final_item_id AND text.field='text'
             WHERE turn.session_id=?1 AND turn.id=?2",
            params![session, turn],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .optional()
        .map_err(|error| error.to_string())?;
    let Some((text, item_id)) = text else {
        return Ok((None, false, None));
    };
    let mut statement = connection
        .prepare("SELECT content FROM paging_text_parts WHERE text_id=?1 ORDER BY position")
        .map_err(|error| error.to_string())?;
    let mut rows = statement.query([text]).map_err(|error| error.to_string())?;
    let mut reply = String::new();
    while reply.len() <= DELIVERY_BYTES
        && let Some(row) = rows.next().map_err(|error| error.to_string())?
    {
        reply.push_str(&row.get::<_, String>(0).map_err(|error| error.to_string())?);
    }
    let truncated = reply.len() > DELIVERY_BYTES;
    if truncated {
        let mut end = DELIVERY_BYTES;
        while !reply.is_char_boundary(end) {
            end -= 1;
        }
        reply.truncate(end);
    }
    Ok((
        (!reply.is_empty()).then_some(reply),
        truncated,
        Some(item_id),
    ))
}

/// The visible line of a delivery entry and the Turn it starts: the
/// children it carries the results of.
fn notice(titles: &[String]) -> String {
    match titles {
        [title] => format!("Delegated task ended: {title}"),
        _ => format!("Delegated tasks ended: {}", titles.join(", ")),
    }
}

/// What a delivery Turn's provider receives: each task and its outcome,
/// the results together within `DELIVERY_BYTES` (T3
/// `delegatedCompletionWakeDetail`). A failure leads its task's text; a
/// result that does not fit points to the child Session instead.
pub(super) fn delivery_prompt(
    tasks: &[DelegatedTask],
    session_exists: impl Fn(&str) -> bool,
) -> String {
    // Reserve every task's status and a usable lookup, including separators,
    // before any early result can consume the rest of this batch.
    let compact = |task: &DelegatedTask| {
        format!(
            "Delegated task {} [{}]. Use task_status with this task_id.",
            task.id,
            task.state.name()
        )
    };
    let reserved = tasks.iter().map(|task| compact(task).len()).sum::<usize>()
        + tasks.len().saturating_sub(1) * 2;
    let mut remaining = DELIVERY_BYTES.saturating_sub(reserved);
    let mut parts = Vec::with_capacity(tasks.len());
    for task in tasks {
        let fallback = compact(task);
        let room = remaining + fallback.len();
        let label = format!(
            "Delegated task {} ({}) [{}]",
            task.id,
            task.title,
            task.state.name()
        );
        let failure = task.failure.as_deref().filter(|text| !text.is_empty());
        let result = task.result.as_deref().filter(|text| !text.is_empty());
        let mut detail = if !task.result_truncated {
            let body = [failure, result]
                .into_iter()
                .flatten()
                .collect::<Vec<_>>()
                .join("\n\n");
            Some(if body.is_empty() {
                format!("{label}. No reply was recorded.")
            } else {
                format!("{label}:\n{body}")
            })
        } else {
            None
        }
        .filter(|line| line.len() <= room);
        if detail.is_none() && result.is_some() {
            let pointer = if session_exists(&task.child_session_id) {
                task.result_lookup()
            } else {
                "The child Session was deleted. Use task_status with this task_id for the retained result.".to_owned()
            };
            detail = failure
                .map(|error| format!("{label}:\n{error}\n\n{pointer}"))
                .filter(|line| line.len() <= room)
                .or_else(|| Some(format!("{label}. {pointer}")).filter(|line| line.len() <= room));
        }
        let line = detail.unwrap_or(fallback);
        remaining = room - line.len();
        parts.push(line);
    }
    parts.join("\n\n")
}

/// The line that leads the results of a delivery entry whose push may
/// have reached the agent already (GEN-69, D-79).
pub(super) const POSSIBLE_REPEAT: &str = "This may repeat a result you already received.";

/// The tasks of `task_ids` that ride in the queued delivery entry
/// `entry_id`.
pub(super) fn queued_in(
    state: &State,
    entry_id: &str,
    task_ids: &[String],
) -> Result<Vec<DelegatedTask>, String> {
    let connection = &state
        .store
        .as_ref()
        .ok_or("History is unavailable")?
        .connection;
    let mut tasks = vec![];
    for task_id in task_ids {
        if let Some(task) = by_id(connection, task_id)?
            && task.delivery == DeliveryState::Queued
            && task.delivery_entry_id.as_deref() == Some(entry_id)
        {
            tasks.push(task);
        }
    }
    Ok(tasks)
}

/// Build the input without consuming the queued results. A retry is led by
/// [`POSSIBLE_REPEAT`] when a push of the entry may have reached the agent.
pub(super) fn start_delivery(
    state: &State,
    entry_id: &str,
    task_ids: &[String],
    possible_repeat: bool,
) -> Result<(String, Vec<String>), String> {
    let tasks = queued_in(state, entry_id, task_ids)?;
    if tasks.is_empty() {
        return Err("The delegated task results could not be found".into());
    }
    let mut prompt = delivery_prompt(&tasks, |id| state.sessions.contains_key(id));
    if possible_repeat {
        prompt = format!("{POSSIBLE_REPEAT}\n{prompt}");
    }
    Ok((
        format!("[ByteBite Code] {prompt}"),
        tasks.into_iter().map(|task| task.id).collect(),
    ))
}

/// The tasks of the delivery entry `entry_id` an applied push delivered,
/// marked delivered for the commit that takes the entry out of the queue.
pub(super) fn pushed(
    state: &State,
    entry_id: &str,
    task_ids: &[String],
) -> Result<Vec<DelegatedTask>, String> {
    let mut tasks = queued_in(state, entry_id, task_ids)?;
    for task in &mut tasks {
        task.delivery = DeliveryState::Delivered;
    }
    Ok(tasks)
}

/// Whether `task`'s result is being pushed into its parent's working Turn
/// now: its delivery entry is the one the parent's steer still submits.
pub(super) fn being_pushed(state: &State, task: &DelegatedTask) -> bool {
    task.delivery == DeliveryState::Queued
        && task.delivery_entry_id.as_deref().is_some_and(|entry_id| {
            state
                .sessions
                .get(&task.parent_session_id)
                .is_some_and(|parent| {
                    super::steering::pending_queue_message(&parent.summary, entry_id)
                })
        })
}

/// Deliveries a change ends unstarted, to commit with it: a delivery entry
/// that leaves its queue without starting a Turn (removed by the user,
/// cleared by a Stop) and every delivery owed to a deleted Session are
/// disposed. `explicit` names the tasks the change records itself, such as
/// the ones a starting delivery Turn delivers.
pub(super) fn disposals(
    state: &State,
    changes: &[EntityUpdate],
    explicit: &[DelegatedTask],
) -> Result<Vec<DelegatedTask>, String> {
    let mut disposed: Vec<DelegatedTask> = vec![];
    let mut dispose = |task: DelegatedTask| {
        if !explicit.iter().any(|known| known.id == task.id)
            && !disposed.iter().any(|known| known.id == task.id)
        {
            disposed.push(DelegatedTask {
                delivery: DeliveryState::Disposed,
                ..task
            });
        }
    };
    for change in changes {
        match change {
            EntityUpdate::SessionChanged { session } => {
                let Some(before) = state.sessions.get(&session.id) else {
                    continue;
                };
                for entry in &before.summary.queue.entries {
                    let Some(task_ids) = &entry.delegated_task_ids else {
                        continue;
                    };
                    if session.queue.entries.iter().any(|kept| kept.id == entry.id) {
                        continue;
                    }
                    let connection = &state
                        .store
                        .as_ref()
                        .ok_or("History is unavailable")?
                        .connection;
                    for task_id in task_ids {
                        if let Some(task) = by_id(connection, task_id)?
                            && task.delivery == DeliveryState::Queued
                            && task.delivery_entry_id.as_deref() == Some(entry.id.as_str())
                        {
                            dispose(task);
                        }
                    }
                }
            }
            EntityUpdate::SessionRemoved { session_id } => {
                let connection = &state
                    .store
                    .as_ref()
                    .ok_or("History is unavailable")?
                    .connection;
                // A task still running goes on; its delivery is disposed
                // when it settles, since its parent is gone.
                for task in select(
                    connection,
                    "parent_session_id=?1 AND state<>'running'
                       AND delivery IN ('pending','queued')",
                    [session_id],
                )? {
                    dispose(task);
                }
            }
            _ => {}
        }
    }
    Ok(disposed)
}

/// The child Sessions a committed change may let settle: those whose Turn
/// ended or whose summary changed.
pub(super) fn settling_children(state: &State, changes: &[EntityUpdate]) -> Vec<String> {
    let mut children: Vec<String> = vec![];
    for change in changes {
        let (session_id, delegated) = match change {
            EntityUpdate::TurnChanged { session_id, turn } if !turn.status.is_active() => (
                session_id,
                state
                    .sessions
                    .get(session_id)
                    .is_some_and(|session| session.summary.delegated_by.is_some()),
            ),
            EntityUpdate::SessionChanged { session } => {
                (&session.id, session.delegated_by.is_some())
            }
            _ => continue,
        };
        if delegated && !children.contains(session_id) {
            children.push(session_id.clone());
        }
    }
    children
}

impl Engine {
    /// Settle the running task of each child Session in `children` that
    /// has no active Turn and owes nothing. Runs after a committed change,
    /// under the lock that committed it; each settlement's own commit
    /// lets the parent, when it is a child too, settle in turn.
    pub(super) fn settle_delegated_tasks(&self, state: &mut State, children: &[String]) {
        for child in children {
            if let Err(error) = self.settle_task_of(state, child) {
                self.fail_storage_read(state, &error);
                return;
            }
        }
    }

    fn settle_task_of(&self, state: &mut State, child: &str) -> Result<(), String> {
        let Some(session) = state.sessions.get(child) else {
            return Ok(());
        };
        let Some(lineage) = &session.summary.delegated_by else {
            return Ok(());
        };
        if !state.running_tasks.of_child(child)
            || session.summary.latest_turn_status.is_active()
            || state.deleting_sessions.contains(child)
            || Self::storage_failed(state)
        {
            return Ok(());
        }
        // Work it owes: a result delivery of its own waiting to start, and
        // a message its parent's agent queued behind its Turn, whose reply
        // is the task's result.
        let queue = &session.summary.queue;
        if !queue.paused
            && queue.entries.iter().any(|entry| {
                entry.delegated_task_ids.is_some()
                    || entry.sender_session_id.as_ref() == Some(&lineage.parent_session_id)
            })
        {
            return Ok(());
        }
        let connection = &state
            .store
            .as_ref()
            .ok_or("History is unavailable")?
            .connection;
        if state.running_tasks.of_parent(child) {
            return Ok(());
        }
        let Some(mut task) = running_of_child(connection, child)? else {
            return Ok(());
        };
        if self.load_latest_turn(state, child).is_err() {
            return Ok(());
        }
        let Some(turn) = state
            .sessions
            .get(child)
            .and_then(|session| session.detail.turns.last())
            .cloned()
        else {
            return Ok(());
        };
        task.state = match turn.status {
            TurnStatus::Completed => TaskState::Completed,
            TurnStatus::Failed => TaskState::Failed,
            TurnStatus::Interrupted => TaskState::Interrupted,
            TurnStatus::Working | TurnStatus::Stopping => return Ok(()),
        };
        let connection = &state
            .store
            .as_ref()
            .ok_or("History is unavailable")?
            .connection;
        (task.result, task.result_truncated, task.result_item_id) =
            final_reply(connection, child, &turn.id)?;
        task.failure = (task.state != TaskState::Completed)
            .then_some(turn.error)
            .flatten();
        task.settled_at_ms = Some(now());
        self.commit_settled(state, task)
    }

    /// Commit a settled task with its child entry and, while its parent
    /// exists, its delivery: queued in the parent's queue, joining a
    /// delivery entry that has not started. Kicks the parent's queue when
    /// the delivery can start now. A parent the user archives once its
    /// tasks end keeps the delivery owed: the archive's commit disposes
    /// it, and a request that ends otherwise queues it then.
    pub(super) fn commit_settled(
        &self,
        state: &mut State,
        task: DelegatedTask,
    ) -> Result<(), String> {
        self.commit_settled_together(state, vec![task])
    }

    /// [`Self::commit_settled`] for settled tasks of one parent at once:
    /// one commit, their deliveries joining one entry, one kick of the
    /// parent's queue (sixth outside review).
    fn commit_settled_together(
        &self,
        state: &mut State,
        mut tasks: Vec<DelegatedTask>,
    ) -> Result<(), String> {
        let Some(parent) = tasks.first().map(|task| task.parent_session_id.clone()) else {
            return Ok(());
        };
        if !state.sessions.contains_key(&parent) || state.deleting_sessions.contains(&parent) {
            state.archive_after_tasks.remove(&parent);
            for task in &mut tasks {
                task.delivery = DeliveryState::Disposed;
            }
            self.transition_recording(
                state,
                vec![],
                None,
                true,
                Some(&AgentRecords {
                    request: None,
                    tasks,
                }),
            );
            return Ok(());
        }
        let mut changes = vec![];
        for task in &tasks {
            if let Some(entry) = self.settled_entry(state, task)? {
                changes.push(entry);
            }
        }
        let mut owed: Vec<&mut DelegatedTask> = tasks
            .iter_mut()
            .filter(|task| task.delivery == DeliveryState::Pending)
            .collect();
        let kick = if !owed.is_empty() && !state.archive_after_tasks.contains(&parent) {
            let queue = self.queue_delivery(state, &mut owed)?;
            let kick = queue.as_ref().is_some_and(|(_, kick)| *kick);
            changes.extend(queue.map(|(change, _)| change));
            kick
        } else {
            false
        };
        let records = AgentRecords {
            request: None,
            tasks,
        };
        if self.transition_recording(state, changes, None, true, Some(&records)) {
            if kick {
                self.schedule_queue(state, parent.clone());
            }
            self.archive_after_tasks_end(state, &parent);
            self.push_deliveries(state, &parent);
        }
        Ok(())
    }

    /// The parent's child entry of `task`, live or as saved; none while its
    /// parent is gone.
    fn entry_item(state: &State, task: &DelegatedTask) -> Result<Option<Item>, String> {
        let Some(session) = state.sessions.get(&task.parent_session_id) else {
            return Ok(None);
        };
        match session
            .items
            .get(&task.entry_item_id)
            .and_then(|index| session.detail.items.get(*index))
        {
            Some(item) => Ok(Some(item.clone())),
            None => history_canonical::item(
                &state
                    .store
                    .as_ref()
                    .ok_or("History is unavailable")?
                    .connection,
                &task.entry_item_id,
            )
            .map(Some),
        }
    }

    /// The task `task_id` and its child entry named `title`, the child
    /// Session's generated title, when the delegate call gave none (GEN-69):
    /// `task_status`, the parent's line and its end line then name the child
    /// as its own Session does. Nothing when the task already has it.
    pub(super) fn retitled_task(
        state: &State,
        task_id: &str,
        title: &str,
    ) -> Result<Option<(DelegatedTask, Option<EntityUpdate>)>, String> {
        let connection = &state
            .store
            .as_ref()
            .ok_or("History is unavailable")?
            .connection;
        let Some(mut task) = by_id(connection, task_id)? else {
            return Ok(None);
        };
        if task.title == title {
            return Ok(None);
        }
        title.clone_into(&mut task.title);
        let entry = Self::entry_item(state, &task)?.and_then(|mut item| {
            item.subagent.as_mut()?.title = title.to_string();
            Some(EntityUpdate::ItemChanged {
                session_id: task.parent_session_id.clone(),
                item,
            })
        });
        Ok(Some((task, entry)))
    }

    /// The parent's child entry showing the settled task.
    fn settled_entry(
        &self,
        state: &State,
        task: &DelegatedTask,
    ) -> Result<Option<EntityUpdate>, String> {
        let Some(mut item) = Self::entry_item(state, task)? else {
            return Ok(None);
        };
        let Some(entry) = item.subagent.as_mut() else {
            return Ok(None);
        };
        entry.state = task.state.entry_state();
        entry.result.clone_from(&task.result);
        entry.failure.clone_from(&task.failure);
        entry.progress = None;
        entry.last_message = None;
        entry.ended_at_ms = task.settled_at_ms;
        item.completed = true;
        Ok(Some(EntityUpdate::ItemChanged {
            session_id: task.parent_session_id.clone(),
            item,
        }))
    }

    /// The parent's queue with the tasks' deliveries in it, and whether the
    /// queue can start them now. A delivery waits in a held queue with the
    /// rest (D-51), and is held as a background task's end is after a Turn
    /// that did not complete, or at startup as every waiting queue is.
    fn queue_delivery(
        &self,
        state: &mut State,
        tasks: &mut [&mut DelegatedTask],
    ) -> Result<Option<(EntityUpdate, bool)>, String> {
        let Some(parent) = tasks.first().map(|task| task.parent_session_id.clone()) else {
            return Ok(None);
        };
        if self.load_latest_turn(state, &parent).is_err() {
            return Err("The parent Session's latest Turn could not be read".into());
        }
        let Some(session) = state.sessions.get(&parent) else {
            return Ok(None);
        };
        let Some(latest) = session.detail.turns.last() else {
            return Err("The parent Session has no Turn".into());
        };
        let connection = &state
            .store
            .as_ref()
            .ok_or("History is unavailable")?
            .connection;
        let mut summary = session.summary.clone();
        bytebite_code_queue::clear_stale_pause(&mut summary.queue);
        // An entry being pushed, or one a push may have delivered, takes no
        // other result: a result joining it would be lost or mislabelled.
        let pushing = summary
            .latest_steer
            .as_ref()
            .filter(|steer| steer.status == bytebite_code_contracts::SteerStatus::Submitting)
            .and_then(|steer| steer.queue_message_id.clone());
        let entry_id = match summary.queue.entries.iter_mut().find(|entry| {
            entry.delegated_task_ids.is_some()
                && pushing.as_ref() != Some(&entry.id)
                && !state.runtime_turn(&summary.id).is_some_and(|turn| {
                    entry
                        .delegated_task_ids
                        .iter()
                        .flatten()
                        .any(|id| turn.offered_results.contains(id))
                })
                && entry.possible_repeat != Some(true)
        }) {
            // Results that settle before the entry starts ride in it.
            Some(entry) => {
                let task_ids = entry.delegated_task_ids.get_or_insert_default();
                let mut titles = vec![];
                for task_id in task_ids.iter() {
                    if let Some(earlier) = by_id(connection, task_id)? {
                        titles.push(earlier.title);
                    }
                }
                for task in tasks.iter() {
                    titles.push(task.title.clone());
                    task_ids.push(task.id.clone());
                }
                entry.text = notice(&titles);
                entry.id.clone()
            }
            // The parent's next model selection and work modes, as the
            // user's next message takes them, in modes its provider offers.
            None => {
                let instance = &summary.provider_instance;
                let catalog = state
                    .providers
                    .adapter(instance)
                    .and_then(|provider| provider.work_mode_catalog());
                let work_modes = summary.next_work_modes.clone().or_else(|| {
                    catalog
                        .as_ref()
                        .map(|catalog| catalog.default_modes.clone())
                });
                let runtime_mode = work_modes
                    .as_ref()
                    .zip(catalog.as_ref())
                    .and_then(|(modes, catalog)| catalog.label(modes))
                    .unwrap_or_else(|| latest.runtime_mode.clone());
                let mut entry = QueuedMessage {
                    delivery_turn_id: None,
                    possible_repeat: None,
                    child_request: None,
                    skills: None,
                    id: id(),
                    background_task_id: None,
                    sender_session_id: None,
                    delegated_task_ids: Some(tasks.iter().map(|task| task.id.clone()).collect()),
                    child_request_id: None,
                    text: notice(
                        &tasks
                            .iter()
                            .map(|task| task.title.clone())
                            .collect::<Vec<_>>(),
                    ),
                    attachments: None,
                    work_modes,
                    model_selection: summary
                        .next_model_selection
                        .clone()
                        .unwrap_or_else(|| latest.model_selection.clone()),
                    runtime_mode,
                };
                default_runtime_mode::offered_entry(&state.providers, instance, &mut entry);
                let entry_id = entry.id.clone();
                summary.queue.entries.push(entry);
                entry_id
            }
        };
        if state.holding_deliveries {
            summary.queue = bytebite_code_queue::hold_waiting(&summary.queue, RESTART_HOLD);
        } else if let Some(reason) = late_hold_reason(latest, session.latest_stop_requested) {
            summary.queue = bytebite_code_queue::hold_waiting(&summary.queue, reason);
        }
        let kick = !summary.queue.paused && !latest.status.is_active();
        for task in tasks.iter_mut() {
            task.delivery = DeliveryState::Queued;
            task.delivery_entry_id = Some(entry_id.clone());
        }
        Ok(Some((
            EntityUpdate::SessionChanged { session: summary },
            kick,
        )))
    }

    /// Acknowledge a status lookup or a batch explicitly confirmed by one
    /// parent. Rebuild each affected label once and commit the batch atomically.
    pub(super) fn acknowledge_deliveries(
        &self,
        state: &mut State,
        parent: &str,
        tasks: &mut [DelegatedTask],
    ) -> Result<bool, String> {
        let mut records = AgentRecords {
            request: None,
            tasks: vec![],
        };
        for task in tasks {
            if task.state != TaskState::Running
                && matches!(
                    task.delivery,
                    DeliveryState::Pending | DeliveryState::Queued
                )
                && !being_pushed(state, task)
            {
                task.delivery = DeliveryState::Acknowledged;
                task.delivery_entry_id = None;
                records.tasks.push(task.clone());
            }
        }
        if records.tasks.is_empty() {
            return Ok(true);
        }
        let connection = &state
            .store
            .as_ref()
            .ok_or("History is unavailable")?
            .connection;
        let mut summary = state
            .sessions
            .get(parent)
            .ok_or("Session not found")?
            .summary
            .clone();
        let mut changed = false;
        for entry in &mut summary.queue.entries {
            let Some(ids) = &mut entry.delegated_task_ids else {
                continue;
            };
            let before = ids.len();
            ids.retain(|id| !records.tasks.iter().any(|task| &task.id == id));
            if ids.len() == before {
                continue;
            }
            changed = true;
            if !ids.is_empty() {
                let mut titles = vec![];
                for id in ids {
                    if let Some(other) = by_id(connection, id)? {
                        titles.push(other.title);
                    }
                }
                entry.text = notice(&titles);
            }
        }
        let mut changes = vec![];
        let mut kick = false;
        if changed {
            summary
                .queue
                .entries
                .retain(|entry| !entry.delegated_task_ids.as_ref().is_some_and(Vec::is_empty));
            kick = !summary.queue.paused && !summary.queue.entries.is_empty();
            changes.push(EntityUpdate::SessionChanged { session: summary });
        }
        if !self.transition_recording(state, changes, None, true, Some(&records)) {
            return Ok(false);
        }
        if kick {
            self.schedule_queue(state, parent.into());
        }
        Ok(true)
    }

    /// A Stop of `parent`'s working Turn reaches every task it delegated
    /// that still runs, and through each its own: the task ends cancelled
    /// with no delivery, then its child is stopped as the user's Stop does.
    /// Runs in the Stop's own hold of the lock.
    pub(super) fn stop_delegated_tasks(&self, state: &mut State, parent: &str) {
        if !state.running_tasks.of_parent(parent) {
            return;
        }
        let Some(store) = state.store.as_ref() else {
            return;
        };
        match running_of_parent(&store.connection, parent) {
            Ok(tasks) => {
                for task in tasks {
                    self.cancel_task(state, task);
                }
            }
            Err(error) => self.fail_storage_read(state, &error),
        }
    }

    /// End a running task cancelled, its result kept and not delivered,
    /// and stop its child (`stop_child`). False when the cancellation was
    /// not committed, which the commit has already reported.
    pub(super) fn cancel_task(&self, state: &mut State, task: DelegatedTask) -> bool {
        let (task, entry) = match self.cancelled(state, task) {
            Ok(cancelled) => cancelled,
            Err(error) => {
                self.fail_storage_read(state, &error);
                return false;
            }
        };
        let child = task.child_session_id.clone();
        let parent = task.parent_session_id.clone();
        let records = AgentRecords {
            request: None,
            tasks: vec![task],
        };
        if !self.transition_recording(
            state,
            entry.into_iter().collect(),
            None,
            true,
            Some(&records),
        ) {
            return false;
        }
        self.stop_child(state, &child);
        self.archive_after_tasks_end(state, &parent);
        true
    }

    /// A running task as its cancellation records it, and its child entry
    /// showing it stopped, for the commit that cancels it.
    pub(super) fn cancelled(
        &self,
        state: &State,
        mut task: DelegatedTask,
    ) -> Result<(DelegatedTask, Option<EntityUpdate>), String> {
        task.state = TaskState::Cancelled;
        task.delivery = DeliveryState::Disposed;
        task.settled_at_ms = Some(now());
        let entry = self.settled_entry(state, &task)?;
        Ok((task, entry))
    }

    /// Stop the child of a task committed cancelled: an active Turn through
    /// the user's Stop, which reaches the child's own tasks; with none, its
    /// own tasks directly and its waiting queue held, its own deliveries
    /// disposed as a Stop does.
    pub(super) fn stop_child(&self, state: &mut State, child: &str) {
        if self.load_latest_turn(state, child).is_err() {
            return;
        }
        let Some(session) = state.sessions.get(child) else {
            return;
        };
        let child = child.to_string();
        match session.detail.turns.last() {
            Some(turn) if turn.status == TurnStatus::Working => {
                let interrupt = bytebite_code_contracts::Command::Interrupt {
                    command_id: format!("delegated-stop-{}", id()),
                    session_id: child,
                    turn_id: turn.id.clone(),
                };
                self.dispatch_locked(
                    &mut *state,
                    interrupt,
                    None,
                    &mut None,
                    None,
                    super::CommandReads::default(),
                );
            }
            _ => {
                let mut summary = session.summary.clone();
                summary.queue.entries.retain(|entry| {
                    entry.delegated_task_ids.is_none() && entry.child_request_id.is_none()
                });
                summary.queue = bytebite_code_queue::hold_waiting(
                    &summary.queue,
                    bytebite_code_queue::USER_STOP,
                );
                if summary != session.summary {
                    self.transition(
                        state,
                        vec![EntityUpdate::SessionChanged { session: summary }],
                        None,
                        true,
                    );
                }
                self.stop_delegated_tasks(state, &child);
            }
        }
    }

    /// Queue the deliveries the settled tasks of `parent` still owe, as
    /// their settlement would have: after a request to archive it once its
    /// tasks end ended without archiving it.
    pub(super) fn queue_owed_deliveries(&self, state: &mut State, parent: &str) {
        let owed = match state.store.as_ref() {
            Some(store) => owed_of_parent(&store.connection, parent),
            None => return,
        };
        if let Err(error) = owed.and_then(|owed| self.commit_settled_together(state, owed)) {
            self.fail_storage_read(state, &error);
        }
    }

    /// At startup, before any work is admitted: queue each delivery a
    /// settled task still owes and settle each task whose child has no
    /// active Turn and owes nothing. A restart interrupted every Turn and
    /// held every waiting queue, so each delivery queued here waits for
    /// the user's Resume, as Quit holds every queue.
    pub(super) fn recover_delegated_tasks(&self) {
        let Ok(mut state) = self.0.lock_state() else {
            return;
        };
        let Some(store) = state.store.as_ref() else {
            return;
        };
        let read = select(
            &store.connection,
            // Through the index of owed results, which a plain filter
            // would skip for the rowid order.
            "rowid IN (SELECT rowid FROM delegated_tasks WHERE delivery='pending')
               AND state<>'running'",
            [],
        )
        .and_then(|owed| running_children(&store.connection).map(|running| (owed, running)));
        let (owed, children) = match read {
            Ok(read) => read,
            Err(error) => {
                self.fail_storage_read(&mut state, &error);
                return;
            }
        };
        // Recovery settles these tasks before any restart countdown can
        // start. Only a user can continue their work as an independent Turn.
        for child in &children {
            self.disarm_restart(&mut state, child);
        }
        state.holding_deliveries = true;
        // One commit per parent, in the order its first owed task settled.
        let mut parents: Vec<(String, Vec<DelegatedTask>)> = vec![];
        for task in owed {
            match parents
                .iter_mut()
                .find(|(parent, _)| *parent == task.parent_session_id)
            {
                Some((_, tasks)) => tasks.push(task),
                None => parents.push((task.parent_session_id.clone(), vec![task])),
            }
        }
        let mut result = Ok(());
        for (_, tasks) in parents {
            result = result.and_then(|()| self.commit_settled_together(&mut state, tasks));
        }
        match result {
            Ok(()) => self.settle_delegated_tasks(&mut state, &children),
            Err(error) => self.fail_storage_read(&mut state, &error),
        }
        // A child's Request notice outlives no restart: its Request expired.
        let noticed: Vec<String> = state
            .sessions
            .iter()
            .filter(|(_, session)| {
                session
                    .summary
                    .queue
                    .entries
                    .iter()
                    .any(|entry| entry.child_request_id.is_some())
            })
            .map(|(id, _)| id.clone())
            .collect();
        for parent in noticed {
            self.drop_stale_notices(&mut state, &parent);
        }
        state.holding_deliveries = false;
    }
}
