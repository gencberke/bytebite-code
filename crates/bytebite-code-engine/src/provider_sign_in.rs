use super::{Effect, Engine, State, StoreRuntimeRegistry};
use bytebite_code_contracts::{CommandReceipt, EntityUpdate, ProviderSignIn};
use bytebite_code_provider::{RuntimeRegistry, sign_in::SignInRequest};
use std::sync::Arc;
use tokio::sync::oneshot;

/// A running sign-in: its run number, so a late finish cannot clear a newer run, and its cancel.
pub(super) struct SignInRun {
    run: u64,
    cancel: oneshot::Sender<()>,
}

/// Signing an instance in with the provider's own CLI (GEN-223). The sign-in shows on the
/// instance's check while it runs or after it failed; a finished one rechecks the instance,
/// which confirms the account. Only one sign-in runs per instance.
impl Engine {
    pub(super) fn accept_sign_in(
        &self,
        state: &State,
        receipt: &mut CommandReceipt,
        changes: &mut Vec<EntityUpdate>,
        instance: String,
        email: Option<String>,
        reads: &super::folder_reads::FolderReads,
    ) -> Option<Effect> {
        let refusal = if let Some(error) = &state.runtime_recovery_error {
            Some(error.to_string())
        } else if !state.provider_checks.contains_key(&instance) {
            Some("Provider instance not found".into())
        } else if state
            .providers
            .checked(&instance, |home| reads.home_unchanged(home))
            .is_none()
        {
            Some("The provider configuration directory no longer exists or has changed".into())
        } else if state.sign_ins.contains_key(&instance) {
            Some("A sign-in is already running for this provider".into())
        } else if state.provider_is_updating(&instance) {
            Some("Wait for the provider update to finish before signing in.".into())
        } else {
            None
        };
        if let Some(error) = refusal {
            receipt.error = Some(error);
            return None;
        }
        let mut check = state.provider_checks.get(&instance)?.clone();
        check.sign_in = Some(ProviderSignIn {
            running: true,
            url: None,
            error: None,
        });
        changes.push(EntityUpdate::ProviderCheckChanged { check });
        receipt.accepted = true;
        Some(Effect::SignIn {
            provider_instance: instance,
            email,
        })
    }

    /// Stops a running sign-in; one that already ended is left as it is.
    pub(super) fn cancel_sign_in(
        &self,
        state: &mut State,
        receipt: &mut CommandReceipt,
        instance: &str,
    ) {
        if let Some(run) = state.sign_ins.remove(instance) {
            let _ = run.cancel.send(());
        }
        receipt.accepted = true;
    }

    pub(super) fn run_sign_in(&self, state: &mut State, instance: String, email: Option<String>) {
        // Accepting the sign-in checked the profile folder, read outside the lock.
        let Some(provider) = state.providers.adapter(&instance) else {
            self.finish_sign_in(
                state,
                &instance,
                None,
                Err("The provider configuration directory no longer exists or has changed".into()),
            );
            return;
        };
        state.sign_in_runs += 1;
        let run = state.sign_in_runs;
        let (cancel, cancelled) = oneshot::channel();
        state
            .sign_ins
            .insert(instance.clone(), SignInRun { run, cancel });
        let weak = Arc::downgrade(&self.0);
        let registry: Arc<dyn RuntimeRegistry> =
            Arc::new(StoreRuntimeRegistry::new(weak.clone(), instance.clone()));
        let url_engine = weak.clone();
        let url_instance = instance.clone();
        let on_url = Box::new(move |url: String| {
            let Some(inner) = url_engine.upgrade() else {
                return;
            };
            let engine = Self(inner);
            let Ok(mut state) = engine.0.lock_state() else {
                return;
            };
            if state
                .sign_ins
                .get(&url_instance)
                .is_none_or(|s| s.run != run)
            {
                return;
            }
            let Some(mut check) = state.provider_checks.get(&url_instance).cloned() else {
                return;
            };
            if let Some(sign_in) = check.sign_in.as_mut().filter(|s| s.url.is_none()) {
                sign_in.url = Some(url);
                engine.publish(&mut state, EntityUpdate::ProviderCheckChanged { check });
            }
        });
        tokio::spawn(async move {
            let result = provider
                .sign_in(SignInRequest {
                    email,
                    registry: Some(registry),
                    on_url,
                    cancel: cancelled,
                })
                .await;
            let Some(inner) = weak.upgrade() else {
                return;
            };
            let engine = Self(inner);
            let Ok(mut state) = engine.0.lock_state() else {
                return;
            };
            engine.finish_sign_in(&mut state, &instance, Some(run), result);
        });
    }

    fn finish_sign_in(
        &self,
        state: &mut State,
        instance: &str,
        run: Option<u64>,
        result: Result<(), String>,
    ) {
        if state.closing || Self::storage_failed(state) {
            return;
        }
        // Cancel removed the run, a newer run replaced it, or this is the run that ended.
        let current = state.sign_ins.get(instance).map(|s| s.run);
        if run.is_some() && current != run {
            if current.is_none()
                && let Some(mut check) = state.provider_checks.get(instance).cloned()
                && check.sign_in.take().is_some()
            {
                self.publish(state, EntityUpdate::ProviderCheckChanged { check });
            }
            return;
        }
        state.sign_ins.remove(instance);
        let Some(mut check) = state.provider_checks.get(instance).cloned() else {
            return;
        };
        check.sign_in = result.as_ref().err().map(|error| ProviderSignIn {
            running: false,
            url: None,
            error: Some(error.clone()),
        });
        self.publish(state, EntityUpdate::ProviderCheckChanged { check });
        if result.is_ok() {
            self.inspect_instance(state, instance.to_owned(), None, None, None, None);
        }
    }
}
