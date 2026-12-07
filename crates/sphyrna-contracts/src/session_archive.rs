use serde::{Deserialize, Serialize};
use ts_rs::TS;

/// The saved inactivity period: a whole number of days from
/// [`INACTIVITY_ARCHIVE_MIN_DAYS`] to [`INACTIVITY_ARCHIVE_MAX_DAYS`]. Absent means Off.
pub const INACTIVITY_ARCHIVE_SETTING_KEY: &str = "general.archiveAfterInactiveDays";
pub const INACTIVITY_ARCHIVE_MIN_DAYS: u32 = 1;
pub const INACTIVITY_ARCHIVE_MAX_DAYS: u32 = 90;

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

/// One row of the archived Session list.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct ArchivedSession {
    pub session_id: String,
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
