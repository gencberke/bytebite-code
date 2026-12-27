//! Explicit remote Session lifecycle actions (GEN-380).
//!
//! The host maps each variant onto its canonical command. The wire never names
//! an arbitrary command, so permanent deletion and unrelated local operations
//! are not reachable from a pairing.
use super::ArchiveDelegatedTasks;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

/// Only the binding state and availability cross the device boundary.
/// Provider conversation references and native fork boundaries stay on the host.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct RemoteForkState {
    pub bound: bool,
    pub available: bool,
}

/// One session-scoped change a peer may request with Operate permission.
///
/// Every variant is bound to the exact Session and intent ID of its call.
/// Archiving never interrupts work; `ArchiveWithDelegatedTasks` is the explicit
/// instruction that may stop the Session's running delegated tasks.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase",
    deny_unknown_fields
)]
pub enum RemoteSessionAction {
    /// Branch from a reviewed source revision without selecting it on the host.
    Fork {
        revision: String,
        turn_id: Option<String>,
    },
    /// Change the Session's title in the sidebar and tab.
    Rename { title: String },
    /// Pin or unpin the Session in the host's sidebar.
    Pin { pinned: bool },
    /// Mark the Session unread or read for this Remote account.
    MarkUnread { unread: bool },
    /// Archive the Session when it is idle. Refused with its blocker while it
    /// has work; never interrupts that work.
    Archive,
    /// Answer a delegated-task archive blocker: wait for the running tasks to
    /// end, or explicitly stop them and archive now.
    ArchiveWithDelegatedTasks { tasks: ArchiveDelegatedTasks },
    /// Drop a pending request to archive once delegated tasks end.
    CancelArchiveWait,
    /// Return an archived Session to the active lists.
    Restore,
}

pub(crate) fn declarations(config: &ts_rs::Config) -> Vec<String> {
    vec![
        RemoteForkState::decl(config),
        RemoteSessionAction::decl(config),
    ]
}
