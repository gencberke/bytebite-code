use super::{Effect, Engine, State};
use bytebite_code_contracts::{
    CommandReceipt, EntityUpdate, PROVIDER_REMOVED_REASON as REMOVED_REASON,
};

/// The settings row that names the removed built-in instances. Like the named
/// profiles' row, only provider commands read and write it.
pub(super) const SETTING_KEY: &str = "bytebite-code.removedProviders";

/// A row this build cannot read shows every provider rather than hide one.
pub(super) fn decode(value: serde_json::Value) -> Vec<String> {
    serde_json::from_value(value).unwrap_or_default()
}

/// Removing and restoring a built-in provider (GEN-352). Its CLI, sign-in and
/// configuration directory belong to the user and are never touched.
impl Engine {
    pub(super) fn remove_provider(
        &self,
        state: &State,
        receipt: &mut CommandReceipt,
        changes: &mut Vec<EntityUpdate>,
        instance: String,
    ) -> Option<Effect> {
        let refusal = if !state.providers.is_built_in(&instance) {
            Some("Provider not found")
        } else if state.setup_jobs.contains_key(&instance) {
            Some("Finish or cancel installation or sign-in before removing this provider.")
        } else if state.provider_is_updating(&instance) {
            Some("Wait for the provider update to finish before removing this provider.")
        } else {
            None
        };
        if let Some(error) = refusal {
            receipt.error = Some(error.into());
            return None;
        }
        receipt.accepted = true;
        if state.providers.is_removed(&instance) {
            return None;
        }
        changes.push(EntityUpdate::RemovedProvidersChanged {
            removed: state.providers.removed_with(&instance, true),
        });
        for session in state
            .sessions
            .values()
            .filter(|session| session.summary.provider_instance == instance)
        {
            let mut summary = session.summary.clone();
            summary
                .continuation_unavailable_reason
                .get_or_insert_with(|| REMOVED_REASON.into());
            summary.queue = bytebite_code_queue::hold_waiting(&summary.queue, REMOVED_REASON);
            changes.push(EntityUpdate::SessionChanged { session: summary });
        }
        Some(Effect::RefreshProviderProfile {
            previous: Some(instance),
            current: None,
            launch_changed: true,
        })
    }

    /// Clears exactly the reason removal set, so a Session blocked for another one keeps it.
    /// Queued messages stay paused: only the user resumes them.
    pub(super) fn restore_provider(
        &self,
        state: &State,
        receipt: &mut CommandReceipt,
        changes: &mut Vec<EntityUpdate>,
        instance: String,
    ) -> Option<Effect> {
        if !state.providers.is_built_in(&instance) {
            receipt.error = Some("Provider not found".into());
            return None;
        }
        let Some(removed) = state
            .providers
            .removed_providers()
            .into_iter()
            .find(|entry| entry.provider_instance == instance)
        else {
            receipt.accepted = true;
            return None;
        };
        // Another account of this provider is updating the CLI both run.
        if state.kind_is_updating(&removed.provider) {
            receipt.error =
                Some("Wait for the provider update to finish before adding this provider.".into());
            return None;
        }
        receipt.accepted = true;
        changes.push(EntityUpdate::RemovedProvidersChanged {
            removed: state.providers.removed_with(&instance, false),
        });
        for session in state.sessions.values().filter(|session| {
            session.summary.provider_instance == instance
                && (session.summary.continuation_unavailable_reason.as_deref()
                    == Some(REMOVED_REASON)
                    || session.summary.queue.pause_reason.as_deref() == Some(REMOVED_REASON))
        }) {
            let mut summary = session.summary.clone();
            if summary.continuation_unavailable_reason.as_deref() == Some(REMOVED_REASON) {
                summary.continuation_unavailable_reason = None;
            }
            if summary.queue.pause_reason.as_deref() == Some(REMOVED_REASON) {
                summary.queue.pause_reason = None;
            }
            changes.push(EntityUpdate::SessionChanged { session: summary });
        }
        Some(Effect::RefreshProviderProfile {
            previous: None,
            current: Some(instance),
            launch_changed: false,
        })
    }
}
