//! Sidebar Activity and Projects projections.
//!
//! Pure projections over the engine's snapshot and settings, matching the
//! desktop client's sidebar grouping, ordering, age labels and filters. They
//! never truncate a group; expansion, section folds and controls stay in the UI.

mod activity_view;
mod filters;
mod listed;
pub use listed::listed_sessions;
mod projects;
pub use projects::{project_rows, project_sort_key, sorted_project_rows};
mod settings;
pub mod state;
#[cfg(test)]
mod tests;
mod time;

use bytebite_code_contracts::{SettingsSnapshot, Snapshot};

pub use activity_view::{ActivityRow, merged, merged_with_checkouts};
pub use filters::ActivityFilters;
pub use settings::{
    ActivityGrouping, ProjectSort, SIDEBAR_SETTING_KEY, grouping_for, sidebar_grouping,
};
#[cfg(test)]
use time::age;
pub use time::age_with_deadline;
pub(crate) use time::local_day_start_ms;

/// One sidebar group: a section in Activity or a Pinned, Project or Recents
/// group in Projects. `sessions` holds IDs or borrowed rows in display order.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Group<T = String> {
    pub id: String,
    pub title: String,
    pub sessions: Vec<T>,
    pub project_id: Option<String>,
}

/// The sidebar's groups in display order.
///
/// `activity` selects the Activity view; `false` selects Projects. Activity
/// grouping flags come from the saved `general.sidebar` setting.
pub fn groups(
    snapshot: &Snapshot,
    settings: &SettingsSnapshot,
    activity: bool,
    now_ms: i64,
) -> Vec<Group> {
    if activity {
        groups_with_filters(snapshot, settings, now_ms, &ActivityFilters::default())
    } else {
        let sidebar = settings
            .settings
            .iter()
            .find(|s| s.key == SIDEBAR_SETTING_KEY)
            .map(|s| &s.value);
        sorted_project_rows(snapshot, sidebar, None)
            .into_iter()
            .map(|g| Group {
                id: g.id,
                title: g.title,
                project_id: g.project_id,
                sessions: g
                    .sessions
                    .into_iter()
                    .map(|r| r.session.id.clone())
                    .collect(),
            })
            .collect()
    }
}

/// Activity groups after applying the device-local Activity filters.
///
/// Filters are applied before grouping and ordering, so counts and empty
/// sections follow the visible Sessions. Projects view never applies them.
fn groups_with_filters(
    snapshot: &Snapshot,
    settings: &SettingsSnapshot,
    now_ms: i64,
    filters: &ActivityFilters,
) -> Vec<Group> {
    activity_view::groups(snapshot, sidebar_grouping(settings), now_ms, filters)
}
