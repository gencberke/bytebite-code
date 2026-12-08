//! What the app and the provider processes it started use, sampled only while
//! the status bar's readout is shown
//! ([resource usage and Keep awake](../../../docs/specs/resource-usage-and-keep-awake.md), GEN-44).
use serde::{Deserialize, Serialize};
use ts_rs::TS;

/// CPU and memory of a group of owned processes.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct ResourceFigures {
    /// Time the processes ran during the interval as a percentage of one core,
    /// so it can exceed 100. Absent until a second reading of a process exists.
    pub cpu_percent: Option<f64>,
    /// The sum of the processes' physical footprints, in bytes.
    pub memory_bytes: f64,
}

/// A Session a row belongs to, with its title at the sample.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct ResourceRowSession {
    pub session_id: String,
    pub title: String,
}

/// One live provider runtime: a Session's own, or one several Sessions share
/// (Codex), whose use is never split between them.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct ResourceUsageRow {
    pub provider_instance: String,
    /// The provider's name, as on its Sessions (`Codex`, `Claude`).
    pub provider: String,
    pub shared: bool,
    /// The Session whose runtime it is, or the Sessions attached to a shared one.
    pub sessions: Vec<ResourceRowSession>,
    pub figures: ResourceFigures,
}

/// Whether every owned process was read.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum ResourceCoverage {
    Complete,
    /// Some processes ended mid-pass or could not be read; they are left out.
    Partial {
        unread: u32,
    },
}

/// One sample. A window ignores one from an older `generation` or with a lower
/// `sequence`; each watch starts a new generation.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct ResourceUsageSample {
    pub generation: u32,
    pub sequence: u32,
    pub sampled_at_ms: f64,
    /// Everything the app owns, each process once; absent when the pass failed.
    pub total: Option<ResourceFigures>,
    pub rows: Vec<ResourceUsageRow>,
    pub coverage: ResourceCoverage,
    /// False when the window's own processes are not in the total: the app does
    /// not own its coalition, as when it was started from a terminal.
    pub window_counted: bool,
    /// Why the whole pass failed; earlier figures are not current.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub error: Option<String>,
}
