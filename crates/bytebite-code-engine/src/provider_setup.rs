use super::{Effect, Engine, SETUP_JOB_GRACE, State, StoreRuntimeRegistry};
use bytebite_code_contracts::{
    CommandReceipt, EntityUpdate, ProviderCheckFailure, ProviderInstall, ProviderSignIn,
};
use bytebite_code_provider::{RuntimeRegistry, sign_in::SignInRequest};
use std::sync::Arc;
use tokio::sync::oneshot;

// A cancelled CLI can finish cleanup on a blocking thread. Wait for the last
// holder of its registry before deciding whether the profile is safe to edit.
struct SetupRegistry {
    store: Arc<StoreRuntimeRegistry>,
    _released: oneshot::Sender<()>,
}

impl RuntimeRegistry for SetupRegistry {
    fn store(&self, id: &str, token: &str) -> Result<(), String> {
        self.store.store(id, token)
    }

    fn remove(&self, id: &str) -> Result<(), String> {
        self.store.remove(id)
    }

    fn authorize_start(&self, start: &mut dyn FnMut() -> Result<(), String>) -> Result<(), String> {
        // Serialize Cancel with the final permission to start a process. An
        // installer may already have been resolved while waiting for this lock.
        let inner = self
            .store
            .inner
            .upgrade()
            .ok_or("Application is no longer available")?;
        let state = inner.lock_state()?;
        if state
            .setup_jobs
            .get(&self.store.provider_instance)
            .is_none_or(|run| run.cancel.is_none())
        {
            return Err("Provider setup cancelled.".into());
        }
        self.store.require_start(&state)?;
        start()
    }
}

pub(super) enum Setup {
    Install,
    SignIn(Option<String>),
}

impl State {
    pub(super) fn installing(&self, instance: &str) -> bool {
        self.setup_jobs
            .get(instance)
            .is_some_and(|run| run.installing)
    }

    pub(super) fn kind_installing(&self, kind: &str) -> bool {
        self.setup_jobs.iter().any(|(id, run)| {
            run.installing
                && self
                    .provider_checks
                    .get(id)
                    .is_some_and(|check| check.provider == kind)
        })
    }
}

async fn supervise_setup(
    setup: impl Future<Output = Result<(), String>>,
    cancelled: oneshot::Receiver<()>,
    cancel_provider: oneshot::Sender<()>,
) -> Result<(), String> {
    tokio::pin!(setup);
    // Keep the CLI in this task so aborting it at Quit also drops its owned job.
    let guarded = std::future::poll_fn(|cx| {
        std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| setup.as_mut().poll(cx)))
            .unwrap_or_else(|_| {
                std::task::Poll::Ready(
                    Err("Provider setup stopped unexpectedly. Try again.".into()),
                )
            })
    });
    tokio::pin!(guarded);
    tokio::select! {
        result = &mut guarded => result,
        _ = cancelled => {
            let _ = cancel_provider.send(());
            tokio::time::timeout(SETUP_JOB_GRACE, guarded)
                .await
                .unwrap_or_else(|_| Err("Provider setup cancelled.".into()))
        }
    }
}

/// Keep the instance occupied until its CLI has finished cleanup, even after Cancel.
pub(super) struct SetupRun {
    installing: bool,
    cancel: Option<oneshot::Sender<()>>,
    job: tokio::task::JoinHandle<()>,
}

impl SetupRun {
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

/// Both setup actions own their CLI until cleanup, then recheck the instance.
impl Engine {
    pub(super) fn accept_setup(
        &self,
        state: &State,
        receipt: &mut CommandReceipt,
        changes: &mut Vec<EntityUpdate>,
        instance: String,
        action: Setup,
        reads: &super::folder_reads::FolderReads,
    ) -> Option<Effect> {
        let installing = matches!(action, Setup::Install);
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
        } else if state.kind_installing(&state.provider_checks[&instance].provider) {
            Some("An installation is already running for this provider.".into())
        } else if installing
            && (state.provider_checks[&instance].checking
                || state.provider_checks[&instance].failure != Some(ProviderCheckFailure::Missing)
                || state
                    .providers
                    .active_profiles
                    .iter()
                    .any(|p| p.provider_instance == instance && p.executable_path.is_some()))
        {
            Some("Install is available only for a missing, automatically located provider.".into())
        } else if state.setup_jobs.contains_key(&instance) {
            Some("A sign-in is already running for this provider".into())
        } else if state.provider_is_updating(&instance) {
            Some("Wait for the provider update to finish before continuing setup.".into())
        } else {
            None
        };
        if let Some(error) = refusal {
            receipt.error = Some(error);
            return None;
        }
        let mut check = state.provider_checks.get(&instance)?.clone();
        check.install = installing.then_some(ProviderInstall {
            running: true,
            error: None,
        });
        check.sign_in = (!installing).then_some(ProviderSignIn {
            running: true,
            url: None,
            error: None,
        });
        changes.push(EntityUpdate::ProviderCheckChanged { check });
        receipt.accepted = true;
        Some(Effect::Setup {
            provider_instance: instance,
            action,
        })
    }

    pub(super) fn cancel_setup(
        &self,
        state: &mut State,
        receipt: &mut CommandReceipt,
        instance: &str,
        installing: bool,
    ) {
        if let Some(run) = state
            .setup_jobs
            .get_mut(instance)
            .filter(|run| run.installing == installing)
        {
            run.cancel();
        }
        receipt.accepted = true;
    }

    pub(super) fn run_setup(&self, state: &mut State, instance: String, action: Setup) {
        let installing = matches!(action, Setup::Install);
        let Some(provider) = state.providers.adapter(&instance) else {
            self.finish_setup(
                state,
                installing,
                &instance,
                Err("The provider configuration directory no longer exists or has changed".into()),
            );
            return;
        };
        let (cancel, cancelled) = oneshot::channel();
        let weak = Arc::downgrade(&self.0);
        let store = Arc::new(StoreRuntimeRegistry::new(weak.clone(), instance.clone()));
        let (release, released) = oneshot::channel();
        let registry = Arc::new(SetupRegistry {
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
                .setup_jobs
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
            let setup = async move {
                let Setup::SignIn(email) = action else {
                    return provider.install(registry, provider_cancelled).await;
                };
                provider
                    .sign_in(SignInRequest {
                        email,
                        registry: Some(registry),
                        on_url,
                        cancel: provider_cancelled,
                    })
                    .await
            };
            let result = supervise_setup(setup, cancelled, cancel_provider).await;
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
                engine.finish_setup(&mut state, installing, &instance, result);
            } else if !state.closing
                && !Self::storage_failed(&state)
                && let Some(mut check) = state.provider_checks.get(&instance).cloned()
            {
                // Keep the profile occupied until startup recovers the recorded job.
                if installing {
                    check.install = Some(ProviderInstall {running:false, error:Some("Installation cleanup failed. Restart the application to retry cleanup.".into())});
                } else {
                    check.sign_in = Some(ProviderSignIn {
                        running: false,
                        url: None,
                        error: Some(
                            "Sign-in cleanup failed. Restart the application to retry cleanup."
                                .into(),
                        ),
                    });
                }
                engine.publish(&mut state, EntityUpdate::ProviderCheckChanged { check });
            }
        });
        state.setup_jobs.insert(
            key,
            SetupRun {
                installing,
                cancel: Some(cancel),
                job,
            },
        );
    }

    fn finish_setup(
        &self,
        state: &mut State,
        installing: bool,
        instance: &str,
        result: Result<(), String>,
    ) {
        if state.closing || Self::storage_failed(state) {
            return;
        }
        let cancelled = state
            .setup_jobs
            .remove(instance)
            .is_some_and(|run| run.cancel.is_none());
        let Some(mut check) = state.provider_checks.get(instance).cloned() else {
            return;
        };
        if installing {
            check.install =
                result
                    .as_ref()
                    .err()
                    .filter(|_| !cancelled)
                    .map(|error| ProviderInstall {
                        running: false,
                        error: Some(error.clone()),
                    });
        } else {
            check.sign_in =
                result
                    .as_ref()
                    .err()
                    .filter(|_| !cancelled)
                    .map(|error| ProviderSignIn {
                        running: false,
                        url: None,
                        error: Some(error.clone()),
                    });
        }
        let kind = check.provider.clone();
        self.publish(state, EntityUpdate::ProviderCheckChanged { check });
        if installing && (result.is_ok() || cancelled) {
            let affected: Vec<_> = state
                .provider_checks
                .values()
                .filter(|c| {
                    c.provider_instance == instance
                        || (c.provider == kind && c.failure == Some(ProviderCheckFailure::Missing))
                })
                .map(|c| c.provider_instance.clone())
                .collect();
            for id in affected {
                self.start_unchecked_instance(state, id);
            }
        } else if result.is_ok() && !cancelled {
            self.start_unchecked_instance(state, instance.to_owned());
        }
    }
}
