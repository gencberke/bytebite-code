//! Provider instances resolved from a snapshot, as `real-source/provider-source.ts`
//! builds them from checks and added profiles. The status bar's Usage and Provider
//! updates popovers both start from this list.

use std::collections::{BTreeSet, HashMap};

use bytebite_code_contracts::{
    ProviderCheck, ProviderCheckFailure, ProviderCompatibility, ProviderDriver, ProviderProfile,
    Snapshot,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum InstanceStatus {
    Unchecked,
    Checking,
    Ready,
    Missing,
    SignedOut,
    Incompatible,
    Unsupported,
    Failed,
}

#[derive(Clone, Debug)]
pub(crate) struct Instance {
    pub id: String,
    /// The profile's display name, or "Default" for an unnamed instance.
    pub name: String,
    /// The provider kind, e.g. "Codex" or "Claude".
    pub provider: String,
    pub status: InstanceStatus,
}

/// Registered instances from the engine's checks and profiles, ordered by ID.
pub(crate) fn instances(snapshot: &Snapshot) -> Vec<Instance> {
    let profiles: HashMap<&str, &ProviderProfile> = snapshot
        .provider_profiles
        .iter()
        .map(|profile| (profile.provider_instance.as_str(), profile))
        .collect();
    let checks: HashMap<&str, &ProviderCheck> = snapshot
        .provider_checks
        .iter()
        .map(|check| (check.provider_instance.as_str(), check))
        .collect();
    let mut ids: BTreeSet<&str> = BTreeSet::new();
    ids.extend(checks.keys().copied());
    ids.extend(profiles.keys().copied());

    ids.into_iter()
        .filter_map(|id| {
            let profile = profiles.get(id).copied();
            let check = checks.get(id).copied();
            let provider = match profile {
                Some(profile) => Some(match profile.driver {
                    ProviderDriver::Codex => "Codex",
                    ProviderDriver::Claude => "Claude",
                }),
                None => check
                    .map(|check| check.provider.as_str())
                    .filter(|provider| is_driver(provider)),
            }?;
            let name = profile
                .map(|profile| profile.display_name.clone())
                .unwrap_or_else(|| "Default".into());
            Some(Instance {
                id: id.to_owned(),
                name,
                provider: provider.to_owned(),
                status: status_of(check),
            })
        })
        .collect()
}

fn is_driver(provider: &str) -> bool {
    matches!(provider, "Codex" | "Claude" | "Antigravity" | "OpenCode")
}

/// `instance()` in `real-source/provider-source.ts`: checking, a broken
/// release, a failed check, an unsupported CLI, ready, or not yet checked.
fn status_of(check: Option<&ProviderCheck>) -> InstanceStatus {
    let compatibility = check
        .and_then(|check| check.availability.as_ref())
        .map(|availability| &availability.compatibility);
    if check.is_some_and(|check| check.checking) {
        return InstanceStatus::Checking;
    }
    if matches!(compatibility, Some(ProviderCompatibility::Broken { .. })) {
        return InstanceStatus::Incompatible;
    }
    if let Some(check) = check.filter(|check| check.error.is_some()) {
        return match check.failure {
            Some(ProviderCheckFailure::SignedOut) => InstanceStatus::SignedOut,
            Some(ProviderCheckFailure::Missing) => InstanceStatus::Missing,
            _ => InstanceStatus::Failed,
        };
    }
    if matches!(
        compatibility,
        Some(ProviderCompatibility::Unsupported { .. })
    ) {
        return InstanceStatus::Unsupported;
    }
    if check.is_some_and(|check| check.availability.is_some()) {
        return InstanceStatus::Ready;
    }
    InstanceStatus::Unchecked
}

/// The status bar names Claude's CLI "Claude Code".
pub(crate) fn display_name(provider: &str) -> String {
    if provider == "Claude" {
        "Claude Code".into()
    } else {
        provider.to_owned()
    }
}

/// A compact text stand-in for the provider mark asset.
pub(crate) fn initials(provider: &str) -> String {
    match provider {
        "Codex" => "Cx".into(),
        "Claude" | "Claude Code" => "Cl".into(),
        "Antigravity" => "Ag".into(),
        "OpenCode" => "Oc".into(),
        other => other
            .chars()
            .next()
            .map(|first| first.to_uppercase().collect())
            .unwrap_or_default(),
    }
}
