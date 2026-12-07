//! Delegated tasks (GEN-69): the durable record of a brief an agent handed
//! to a child Session, what became of it and whether its outcome reached
//! the parent's agent. A task commits with its child Session, the child's
//! first Turn, the child entry in the parent's Turn and the call's receipt
//! (`agent_delegate`). Settlement and result delivery build on this record.
#[cfg(test)]
use rusqlite::Connection;
use rusqlite::{Transaction, params};
use serde::{Deserialize, Serialize};
use sphyrna_contracts::InteractionMode;
use sphyrna_contracts::agent_calls::{AgentIsolation, AgentTaskRole};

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
    pub result: Option<String>,
    pub failure: Option<String>,
    pub started_at_ms: f64,
    pub settled_at_ms: Option<f64>,
    pub delivery: DeliveryState,
    pub delivery_entry_id: Option<String>,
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

/// The tasks a parent Session delegated, oldest first.
#[cfg(test)]
pub(super) fn of_parent(
    connection: &Connection,
    parent_session_id: &str,
) -> Result<Vec<DelegatedTask>, String> {
    let mut statement = connection
        .prepare("SELECT record FROM delegated_tasks WHERE parent_session_id=?1 ORDER BY rowid")
        .map_err(|error| error.to_string())?;
    let rows = statement
        .query_map([parent_session_id], |row| row.get::<_, String>(0))
        .map_err(|error| error.to_string())?;
    rows.map(|row| {
        let record = row.map_err(|error| error.to_string())?;
        serde_json::from_str(&record).map_err(|error| format!("Invalid saved task: {error}"))
    })
    .collect()
}
