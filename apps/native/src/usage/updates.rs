//! Provider updates as the status bar's popover shows them
//! (`screens/provider-mapping.ts`, `components/status-bar/provider-update-indicator.tsx`,
//! `provider-update-wording.ts`).

use bytebite_code_contracts::{ProviderUpdateCheckState, ProviderUpdateState, Snapshot};

use crate::usage::instances::{display_name, instances};

#[derive(Clone, Debug)]
pub(crate) struct UpdatesView {
    pub entries: Vec<UpdateEntry>,
    pub check_state: Option<ProviderUpdateCheckState>,
    pub checks_enabled: bool,
}

#[derive(Clone, Debug)]
pub(crate) struct UpdateEntry {
    pub instance_id: String,
    pub provider_name: String,
    /// The provider kind, shared by all its instances, for one Update all request per kind.
    pub provider_kind: String,
    pub state: ProviderUpdateState,
    pub current_version: Option<String>,
    pub latest_version: String,
    pub output: Option<String>,
    pub manual_command: Option<String>,
    pub fallback_command: Option<String>,
}

impl UpdateEntry {
    /// The command the user runs in a terminal, when ByteBite Code cannot run the update itself.
    pub(crate) fn command(&self) -> Option<&str> {
        self.manual_command
            .as_deref()
            .or(self.fallback_command.as_deref())
    }
}

/// The provider updates a real instance can show; updates for an instance
/// the snapshot no longer holds are not listed.
pub(crate) fn view(snapshot: &Snapshot) -> UpdatesView {
    let known = instances(snapshot);
    let updates = &snapshot.provider_updates;
    let entries = updates
        .entries
        .iter()
        .filter_map(|update| {
            let instance = known
                .iter()
                .find(|instance| instance.id == update.provider_instance)?;
            let mut provider_name = display_name(&instance.provider);
            if known
                .iter()
                .any(|other| other.id != instance.id && other.provider == instance.provider)
            {
                provider_name = format!("{provider_name} · {}", instance.name);
            }
            Some(UpdateEntry {
                instance_id: instance.id.clone(),
                provider_name,
                provider_kind: instance.provider.clone(),
                state: update.state,
                current_version: update.current_version.clone(),
                latest_version: update.latest_version.clone(),
                output: update.output.clone(),
                manual_command: update.manual_command.clone(),
                fallback_command: update.fallback_command.clone(),
            })
        })
        .collect();
    UpdatesView {
        entries,
        check_state: updates.check_state,
        checks_enabled: updates.checks_enabled,
    }
}

/// Which state the status bar icon shows when providers differ: a running
/// update first, then what needs the user.
pub(crate) fn indicator_state(view: &UpdatesView) -> Option<ProviderUpdateState> {
    const PRECEDENCE: [ProviderUpdateState; 5] = [
        ProviderUpdateState::Updating,
        ProviderUpdateState::Failed,
        ProviderUpdateState::Outdated,
        ProviderUpdateState::Updated,
        ProviderUpdateState::Available,
    ];
    PRECEDENCE
        .into_iter()
        .find(|state| view.entries.iter().any(|entry| entry.state == *state))
}

/// Only a completed release lookup can establish that no updates were found.
pub(crate) fn check_message(view: &UpdatesView) -> String {
    if view.check_state == Some(ProviderUpdateCheckState::Checking) {
        return "Checking for updates…".into();
    }
    if view.check_state == Some(ProviderUpdateCheckState::Unavailable) {
        return "Could not check all providers. Check your setup or refresh again.".into();
    }
    if !view.entries.is_empty() {
        return String::new();
    }
    if view.check_state == Some(ProviderUpdateCheckState::Current) {
        return "No updates found.".into();
    }
    if !view.checks_enabled {
        return "Automatic checks are off. You can still refresh manually.".into();
    }
    "Refresh to check for provider updates.".into()
}

/// The tooltip line's summary, in T3 Code's words.
fn summarize(state: ProviderUpdateState, entries: &[&UpdateEntry]) -> String {
    let Some(first) = entries.first() else {
        return String::new();
    };
    let one = entries.len() == 1;
    let name = first.provider_name.as_str();
    match state {
        ProviderUpdateState::Available => {
            let updates = entries
                .iter()
                .map(|entry| format!("{} {}", entry.provider_name, entry.latest_version))
                .collect::<Vec<_>>()
                .join(", ");
            format!(
                "{} available: {updates}",
                if one { "Update" } else { "Updates" }
            )
        }
        ProviderUpdateState::Updating => {
            if one {
                format!("Updating {name}")
            } else {
                format!("Updating {} providers", entries.len())
            }
        }
        ProviderUpdateState::Updated => {
            if one {
                format!("{name} updated: {}", first.latest_version)
            } else {
                format!("{} providers updated", entries.len())
            }
        }
        ProviderUpdateState::Failed => {
            if one {
                format!("{name} {} update failed", first.latest_version)
            } else {
                format!("{} provider updates failed", entries.len())
            }
        }
        ProviderUpdateState::Outdated => {
            if one {
                outdated_update_label(name, first.current_version.is_none())
            } else if entries.iter().any(|entry| entry.current_version.is_none()) {
                format!("{} provider updates to check", entries.len())
            } else {
                format!("{} providers still need updates", entries.len())
            }
        }
    }
}

pub(crate) fn outdated_update_label(provider: &str, version_unverified: bool) -> String {
    if version_unverified {
        format!("{provider} version unverified")
    } else {
        format!("{provider} still needs an update")
    }
}

/// The summary used in the status bar icon's accessible label.
pub(crate) fn label(view: &UpdatesView) -> String {
    let state = indicator_state(view);
    let mut parts: Vec<String> = Vec::new();
    if let Some(state) = state {
        let entries: Vec<&UpdateEntry> = view
            .entries
            .iter()
            .filter(|entry| entry.state == state)
            .collect();
        parts.push(summarize(state, &entries));
        if state != ProviderUpdateState::Available {
            let available: Vec<&UpdateEntry> = view
                .entries
                .iter()
                .filter(|entry| entry.state == ProviderUpdateState::Available)
                .collect();
            if !available.is_empty() {
                parts.push(summarize(ProviderUpdateState::Available, &available));
            }
        }
    }
    let message = check_message(view);
    if !message.is_empty() {
        parts.push(message);
    }
    let summary = parts
        .into_iter()
        .filter(|part| !part.is_empty())
        .collect::<Vec<_>>()
        .join(" · ");
    format!("Provider updates, {summary}")
}

/// One CLI can serve several signed-in accounts; the impact names the targets
/// of the one-click action once each.
pub(crate) fn update_impact<'a>(providers: impl IntoIterator<Item = &'a str>) -> String {
    let mut list: Vec<&str> = Vec::new();
    for provider in providers {
        if !list.contains(&provider) {
            list.push(provider);
        }
    }
    let Some(first) = list.first() else {
        return String::new();
    };
    let names = if list.len() > 1 {
        format!(
            "{} and {}",
            list[..list.len() - 1].join(", "),
            first_or_last(&list)
        )
    } else {
        (*first).to_owned()
    };
    let finish = if list.len() > 1 {
        "their updates finish"
    } else {
        "its update finishes"
    };
    format!(
        "Running turns finish on the current version. New messages to {names} can be sent once {finish}."
    )
}

fn first_or_last<'a>(list: &[&'a str]) -> &'a str {
    list.last().copied().unwrap_or_default()
}

pub(crate) fn updating(view: &UpdatesView) -> Vec<&UpdateEntry> {
    view.entries
        .iter()
        .filter(|entry| entry.state == ProviderUpdateState::Updating)
        .collect()
}

pub(crate) fn runnable(view: &UpdatesView) -> Vec<&UpdateEntry> {
    view.entries
        .iter()
        .filter(|entry| {
            entry.state == ProviderUpdateState::Available && entry.manual_command.is_none()
        })
        .collect()
}

pub(crate) fn unresolved(view: &UpdatesView) -> Vec<&UpdateEntry> {
    view.entries
        .iter()
        .filter(|entry| {
            matches!(
                entry.state,
                ProviderUpdateState::Failed | ProviderUpdateState::Outdated
            )
        })
        .collect()
}

/// Whether a failed or still-outdated update has an installer ByteBite Code can run again.
/// Retry is offered once per provider kind, not per instance.
pub(crate) fn retry_instances(view: &UpdatesView) -> Vec<String> {
    let mut kinds: Vec<&str> = Vec::new();
    let mut instances = Vec::new();
    for entry in unresolved(view) {
        if entry.manual_command.is_some() {
            continue;
        }
        if kinds.contains(&entry.provider_kind.as_str()) {
            continue;
        }
        kinds.push(entry.provider_kind.as_str());
        instances.push(entry.instance_id.clone());
    }
    instances
}

/// The notices Dismiss puts away: the failed and still-outdated entries.
pub(crate) fn dismiss_instances(view: &UpdatesView) -> Vec<String> {
    unresolved(view)
        .into_iter()
        .map(|entry| entry.instance_id.clone())
        .collect()
}

pub(crate) fn checking(view: &UpdatesView) -> bool {
    view.check_state == Some(ProviderUpdateCheckState::Checking)
}

/// An update or check is actually running or waiting for its result.
pub(crate) fn busy(view: &UpdatesView) -> bool {
    checking(view) || !updating(view).is_empty()
}
