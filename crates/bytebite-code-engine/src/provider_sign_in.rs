use super::{Effect, Engine, SETUP_JOB_GRACE, State, StoreRuntimeRegistry};
use bytebite_code_contracts::{CommandReceipt, EntityUpdate, ProviderSignIn};
use bytebite_code_provider::{RuntimeRegistry, sign_in::SignInRequest};
use std::sync::Arc;
use tokio::sync::oneshot;

// A cancelled CLI can finish cleanup on a blocking thread. Wait for the last
// holder of its registry before deciding whether the profile is safe to edit.
struct SignInRegistry {
    store: Arc<StoreRuntimeRegistry>,
    _released: oneshot::Sender<()>,
}

impl RuntimeRegistry for SignInRegistry {
    fn store(&self, id: &str, token: &str) -> Result<(), String> {
        self.store.store(id, token)
    }

    fn remove(&self, id: &str) -> Result<(), String> {
        self.store.remove(id)
    }

    fn authorize_start(&self, start: &mut dyn FnMut() -> Result<(), String>) -> Result<(), String> {
        self.store.authorize_start(start)
    }
}

async fn supervise_sign_in(
    sign_in: impl Future<Output = Result<(), String>>,
    cancelled: oneshot::Receiver<()>,
    cancel_provider: oneshot::Sender<()>,
) -> Result<(), String> {
    tokio::pin!(sign_in);
    // Keep the CLI in this task so aborting it at Quit also drops its owned job.
    let guarded = std::future::poll_fn(|cx| {
        std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| sign_in.as_mut().poll(cx)))
            .unwrap_or_else(|_| {
                std::task::Poll::Ready(Err("Sign-in stopped unexpectedly. Try again.".into()))
            })
    });
    tokio::pin!(guarded);
    tokio::select! {
        result = &mut guarded => result,
        _ = cancelled => {
            let _ = cancel_provider.send(());
            tokio::time::timeout(SETUP_JOB_GRACE, guarded)
                .await
                .unwrap_or_else(|_| Err("Sign-in cancelled.".into()))
        }
    }
}

/// Keep the instance occupied until its CLI has finished cleanup, even after Cancel.
pub(super) struct SignInRun {
    cancel: Option<oneshot::Sender<()>>,
    job: tokio::task::JoinHandle<()>,
}

impl SignInRun {
    pub(super) fn cancel(&mut self) {
        if let Some(cancel) = self.cancel.take() {
            let _ = cancel.send(());
        }
    }

    pub(super) fn stop(mut self) -> tokio::task::JoinHandle<()> {
        self.cancel();
        self.job
    }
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
        if let Some(run) = state.sign_ins.get_mut(instance) {
            run.cancel();
        }
        receipt.accepted = true;
    }

    pub(super) fn run_sign_in(&self, state: &mut State, instance: String, email: Option<String>) {
        // Accepting the sign-in checked the profile folder, read outside the lock.
        let Some(provider) = state.providers.adapter(&instance) else {
            self.finish_sign_in(
                state,
                &instance,
                Err("The provider configuration directory no longer exists or has changed".into()),
            );
            return;
        };
        let (cancel, cancelled) = oneshot::channel();
        let weak = Arc::downgrade(&self.0);
        let store = Arc::new(StoreRuntimeRegistry::new(weak.clone(), instance.clone()));
        let (release, released) = oneshot::channel();
        let registry = Arc::new(SignInRegistry {
            store: store.clone(),
            _released: release,
        });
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
                .is_none_or(|s| s.cancel.is_none())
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
        let key = instance.clone();
        let job = tokio::spawn(async move {
            let (cancel_provider, provider_cancelled) = oneshot::channel();
            let sign_in = async move {
                provider
                    .sign_in(SignInRequest {
                        email,
                        registry: Some(registry),
                        on_url,
                        cancel: provider_cancelled,
                    })
                    .await
            };
            let result = supervise_sign_in(sign_in, cancelled, cancel_provider).await;
            let _ = released.await;
            let cleaned = store
                .pending
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .is_empty();
            // A failed cleanup publishes its recovery error outside the state lock.
            drop(store);
            let Some(inner) = weak.upgrade() else {
                return;
            };
            let engine = Self(inner);
            let Ok(mut state) = engine.0.lock_state() else {
                return;
            };
            if cleaned {
                engine.finish_sign_in(&mut state, &instance, result);
            } else if !state.closing
                && !Self::storage_failed(&state)
                && let Some(mut check) = state.provider_checks.get(&instance).cloned()
            {
                // Keep the profile occupied until startup recovers the recorded job.
                check.sign_in = Some(ProviderSignIn {
                    running: false,
                    url: None,
                    error: Some(
                        "Sign-in cleanup failed. Restart the application to retry cleanup.".into(),
                    ),
                });
                engine.publish(&mut state, EntityUpdate::ProviderCheckChanged { check });
            }
        });
        state.sign_ins.insert(
            key,
            SignInRun {
                cancel: Some(cancel),
                job,
            },
        );
    }

    fn finish_sign_in(&self, state: &mut State, instance: &str, result: Result<(), String>) {
        if state.closing || Self::storage_failed(state) {
            return;
        }
        let cancelled = state
            .sign_ins
            .remove(instance)
            .is_some_and(|run| run.cancel.is_none());
        let Some(mut check) = state.provider_checks.get(instance).cloned() else {
            return;
        };
        check.sign_in = result
            .as_ref()
            .err()
            .filter(|_| !cancelled)
            .map(|error| ProviderSignIn {
                running: false,
                url: None,
                error: Some(error.clone()),
            });
        self.publish(state, EntityUpdate::ProviderCheckChanged { check });
        if result.is_ok() && !cancelled {
            self.start_unchecked_instance(state, instance.to_owned());
        }
    }
}
