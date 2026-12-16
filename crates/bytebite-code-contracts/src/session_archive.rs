use serde::{Deserialize, Serialize};
use ts_rs::TS;

/// The saved inactivity period: a whole number of days from
/// [`INACTIVITY_ARCHIVE_MIN_DAYS`] to [`INACTIVITY_ARCHIVE_MAX_DAYS`]. Absent means Off.
pub const INACTIVITY_ARCHIVE_SETTING_KEY: &str = "general.archiveAfterInactiveDays";
pub const INACTIVITY_ARCHIVE_MIN_DAYS: u32 = 1;
pub const INACTIVITY_ARCHIVE_MAX_DAYS: u32 = 90;

/// Retention starts at archive time. Absent means never delete automatically.
pub const ARCHIVE_RETENTION_SETTING_KEY: &str = "general.deleteAfterArchivedDays";

/// Why a Session was archived.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub enum ArchiveReason {
    Manual,
    Inactivity,
}

/// A Session's committed archive state. Its presence removes the Session from
/// active lists; history stays readable.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct SessionArchive {
    pub archived_at_ms: f64,
    pub reason: ArchiveReason,
}

/// What archiving a Session does with the delegated tasks it still runs.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub enum ArchiveDelegatedTasks {
    /// Archive once the last of them has ended. Their results are not
    /// delivered; each stays on its child entry and in its child Session.
    AfterTheyEnd,
    /// Stop them as the Session's Stop does (cancelled, no delivery) and
    /// archive now.
    StopThem,
}

/// A delegated task that still runs, as a refused archive names it (GEN-69).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct RunningDelegatedTask {
    pub task_id: String,
    pub title: String,
    /// The child Session's provider, which may differ from the parent's.
    pub provider: String,
    pub started_at_ms: f64,
}

/// Why an archive was refused, where the refusal offers a way past it. The
/// receipt's error still words it for the reader.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum ArchiveBlocker {
    /// The Session runs these delegated tasks, oldest first:
    /// `ArchiveWithDelegatedTasks` archives once they end, or stops them.
    DelegatedTasks { tasks: Vec<RunningDelegatedTask> },
}

/// A request to archive a Session once its delegated tasks end, and how it
/// ended when it did not archive (GEN-69). Live only, never saved: a restart
/// drops the request and says nothing.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct ArchiveWait {
    /// The Session's latest Turn when the archive was asked for: the
    /// conversation shows the request after it, and its end stays there.
    pub turn_id: Option<String>,
    pub state: ArchiveWaitState,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum ArchiveWaitState {
    /// Waiting for the last delegated task to end.
    Waiting,
    /// Ended without an archive: work started or was queued in the Session.
    NewWork,
    /// Ended without an archive: when the last task ended, another blocker
    /// refused it, worded as the archive's refusal.
    Blocked { reason: String },
}

/// One row of the archived Session list.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct ArchivedSession {
    pub session_id: String,
    pub provider_conversation_reference: Option<String>,
    pub title: String,
    pub project_id: Option<String>,
    /// The Project's current name, or none when the Session has no Project.
    pub project_name: Option<String>,
    pub workspace: String,
    pub archived_at_ms: f64,
    pub reason: ArchiveReason,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct ArchivedSessionQuery {
    /// The previous page's `next_cursor`; none reads the first page.
    #[serde(default)]
    pub cursor: Option<String>,
    /// Rows per page; none or 0 reads the default page size.
    #[serde(default)]
    pub limit: Option<u32>,
}

/// Archived Sessions, newest archived first.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct ArchivedSessionPage {
    pub sessions: Vec<ArchivedSession>,
    /// Present when more archived Sessions follow this page.
    pub next_cursor: Option<String>,
}
