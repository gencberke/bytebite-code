use super::command_decision::{Decision, Refused};
use super::{Effect, Engine, State};
use bytebite_code_contracts::{EntityUpdate, PROVIDER_REMOVED_REASON as REMOVED_REASON};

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
        instance: String,
    ) -> Result<Decision, Refused> {
        if !state.providers.is_built_in(&instance) {
            return Err("Provider not found".into());
        }
        if state.setup_jobs.contains_key(&instance) {
            return Err(
                "Finish or cancel installation or sign-in before removing this provider.".into(),
            );
        }
        if state.provider_is_updating(&instance) {
            return Err(
                "Wait for the provider update to finish before removing this provider.".into(),
            );
        }
        if state.providers.is_removed(&instance) {
            return Ok(Decision::default());
        }
        let mut changes = vec![EntityUpdate::RemovedProvidersChanged {
            removed: state.providers.removed_with(&instance, true),
        }];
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
        Ok(Decision {
            changes,
            effect: Some(Effect::RefreshProviderProfile {
                previous: Some(instance),
                current: None,
                launch_changed: true,
            }),
            ..Default::default()
        })
    }

    /// Clears exactly the reason removal set, so a Session blocked for another one keeps it.
    /// Queued messages stay paused: only the user resumes them.
    pub(super) fn restore_provider(
        &self,
        state: &State,
        instance: String,
    ) -> Result<Decision, Refused> {
        if !state.providers.is_built_in(&instance) {
            return Err("Provider not found".into());
        }
        let Some(removed) = state
            .providers
            .removed_providers()
            .into_iter()
            .find(|entry| entry.provider_instance == instance)
        else {
            return Ok(Decision::default());
        };
        // Another account of this provider is updating the CLI both run.
        if state.kind_is_updating(&removed.provider) {
            return Err(
                "Wait for the provider update to finish before adding this provider.".into(),
            );
        }
        let mut changes = vec![EntityUpdate::RemovedProvidersChanged {
            removed: state.providers.removed_with(&instance, false),
        }];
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
        Ok(Decision {
            changes,
            effect: Some(Effect::RefreshProviderProfile {
                previous: None,
                current: Some(instance),
                launch_changed: false,
            }),
            ..Default::default()
        })
    }
}
