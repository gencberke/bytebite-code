//! Process ownership for providers that share one launch across Sessions.

use super::provider_runtime::LaunchIdentity;
use super::{Engine, Inner, State};
use bytebite_code_contracts::EntityUpdate;
use bytebite_code_provider::{
    Provider, RuntimeGeneration, RuntimeLaunch,
    execution::{SharedProviderRuntime, SharedRuntimeLaunch},
};
use std::sync::{Arc, Weak};
use tokio::{
    sync::{Notify, oneshot, watch},
    task::JoinHandle,
    time::{Instant, sleep_until},
};

#[derive(Clone)]
enum Status {
    Opening,
    Ready(Arc<dyn SharedProviderRuntime>),
    Ended(String),
}

pub(super) struct SharedRuntime {
    generation: RuntimeGeneration,
    identity: LaunchIdentity,
    status: watch::Receiver<Status>,
    changed: Arc<Notify>,
    finished: watch::Receiver<bool>,
    shutdown: Option<oneshot::Sender<()>>,
    task: Option<JoinHandle<()>>,
    attachments: usize,
    empty_since: Option<Instant>,
    stale: bool,
}

impl SharedRuntime {
    fn host_exited(&self) -> bool {
        match &*self.status.borrow() {
            Status::Opening => false,
            Status::Ready(host) => host.is_closed(),
            Status::Ended(_) => true,
        }
    }

    fn request_close(&mut self) {
        if let Some(shutdown) = self.shutdown.take() {
            let _ = shutdown.send(());
        }
    }
}

impl Drop for SharedRuntime {
    fn drop(&mut self) {
        self.request_close();
    }
}

impl State {
    pub(super) fn stale_shared_runtimes(&mut self, matches: &impl Fn(&str, Option<&str>) -> bool) {
        for (instance, runtime) in &mut self.shared_runtimes {
            if matches(instance, runtime.identity.version.as_deref()) {
                runtime.stale = true;
                if runtime.attachments == 0 {
                    runtime.request_close();
                }
            }
        }
    }

    pub(super) fn close_shared_runtimes(&mut self) -> Vec<JoinHandle<()>> {
        self.stop_shared_runtimes();
        self.shared_runtimes
            .values_mut()
            .filter_map(|runtime| runtime.task.take())
            .collect()
    }

    pub(super) fn stop_shared_runtimes(&mut self) {
        for runtime in self.shared_runtimes.values_mut() {
            runtime.request_close();
        }
    }
}

/// A reservation lasts through attachment cleanup, even if opening is cancelled.
pub(super) struct SharedLease {
    engine: Weak<Inner>,
    instance: String,
    session: String,
    generation: RuntimeGeneration,
    released: bool,
}

impl SharedLease {
    pub(super) fn host_exited(&self, state: &State) -> bool {
        state
            .shared_runtimes
            .get(&self.instance)
            .is_none_or(|runtime| runtime.generation != self.generation || runtime.host_exited())
    }

    pub(super) async fn release(mut self) {
        if let Some(finished) = self.release_slot() {
            wait_finished(finished).await;
        }
    }

    fn release_slot(&mut self) -> Option<watch::Receiver<bool>> {
        if self.released {
            return None;
        }
        self.released = true;
        let inner = self.engine.upgrade()?;
        let mut state = inner.lock_state().ok()?;
        let deleting = state.deleting_sessions.contains(&self.session);
        let runtime = state.shared_runtimes.get_mut(&self.instance)?;
        if runtime.generation != self.generation {
            return None;
        }
        runtime.attachments -= 1;
        if runtime.attachments != 0 {
            return None;
        }
        runtime.empty_since = Some(Instant::now());
        if deleting || runtime.stale {
            runtime.request_close();
            return Some(runtime.finished.clone());
        }
        runtime.changed.notify_one();
        None
    }
}

impl Drop for SharedLease {
    fn drop(&mut self) {
        self.release_slot();
    }
}

pub(super) async fn acquire(
    engine: &Weak<Inner>,
    session: &str,
    launch: &RuntimeLaunch,
    identity: &LaunchIdentity,
    provider: &Arc<dyn Provider>,
) -> Result<(SharedLease, Arc<dyn SharedProviderRuntime>), String> {
    let instance = &launch.provider_instance;
    let identity = identity.shared_process();
    loop {
        let (lease, mut status) = {
            let inner = engine.upgrade().ok_or("Application is unavailable")?;
            let mut state = inner.lock_state()?;
            if state.closing || Engine::storage_failed(&state) {
                return Err("Provider work can no longer start".into());
            }
            if let Some(error) = &state.runtime_recovery_error {
                return Err(error.to_string());
            }
            if !state.runtime(session).is_some_and(|runtime| {
                runtime.generation == launch.generation
                    && runtime.shutdown.is_some()
                    && runtime
                        .attachment
                        .as_ref()
                        .is_some_and(|attachment| !attachment.stale)
            }) {
                return Err(
                    "The provider changed before this turn could start. Send the message again."
                        .into(),
                );
            }
            if let Some(previous) = state.shared_runtimes.get(instance)
                && previous.identity != identity
                && !previous.stale
            {
                let old = previous.identity.clone();
                Engine(inner.clone()).mark_stale_attachments(&mut state, false, |id, attached| {
                    id == instance && attached.is_some_and(|key| key.shared_process() == old)
                });
            }
            let runtime = state
                .shared_runtimes
                .entry(instance.clone())
                .or_insert_with(|| {
                    start(engine.clone(), launch, identity.clone(), provider.clone())
                });
            if runtime.identity != identity {
                runtime.stale = true;
                if runtime.attachments == 0 {
                    runtime.request_close();
                }
            }
            // The exit monitor may still be waiting to take the engine lock.
            if runtime.host_exited() {
                runtime.request_close();
            }
            if runtime.stale || runtime.shutdown.is_none() {
                (Err(runtime.finished.clone()), runtime.status.clone())
            } else {
                runtime.attachments += 1;
                runtime.empty_since = None;
                runtime.changed.notify_one();
                (
                    Ok(SharedLease {
                        engine: engine.clone(),
                        instance: instance.clone(),
                        session: session.into(),
                        generation: runtime.generation,
                        released: false,
                    }),
                    runtime.status.clone(),
                )
            }
        };
        let lease = match lease {
            Ok(lease) => lease,
            Err(finished) => {
                wait_finished(finished).await;
                continue;
            }
        };
        loop {
            let current = status.borrow_and_update().clone();
            match current {
                Status::Opening => status
                    .changed()
                    .await
                    .map_err(|_| "Provider launch stopped unexpectedly")?,
                Status::Ready(host) => return Ok((lease, host)),
                Status::Ended(error) => return Err(error),
            }
        }
    }
}

async fn wait_finished(mut finished: watch::Receiver<bool>) {
    while !*finished.borrow_and_update() && finished.changed().await.is_ok() {}
}

fn start(
    engine: Weak<Inner>,
    attachment: &RuntimeLaunch,
    identity: LaunchIdentity,
    provider: Arc<dyn Provider>,
) -> SharedRuntime {
    let generation = RuntimeGeneration::next();
    let instance = attachment.provider_instance.clone();
    let launch = SharedRuntimeLaunch {
        provider_instance: instance.clone(),
        generation,
        startup_directory: attachment.workspace.clone(),
        // Its jobs are the instance's shared runtime in the resource readout (GEN-44).
        runtime_registry: attachment.runtime_registry.as_ref().map(|_| {
            Arc::new(
                super::StoreRuntimeRegistry::new(engine.clone(), instance.clone()).serving(
                    super::resource_usage::JobOwner::SharedRuntime(instance.clone()),
                ),
            ) as Arc<dyn bytebite_code_provider::RuntimeRegistry>
        }),
    };
    let (status, current) = watch::channel(Status::Opening);
    let (shutdown, close) = oneshot::channel();
    let (complete, finished) = watch::channel(false);
    let changed = Arc::new(Notify::new());
    let worker_changed = changed.clone();
    let task = tokio::spawn(async move {
        let monitor_engine = engine.clone();
        let monitor_instance = instance.clone();
        let result = tokio::spawn(async move {
            let host = match provider.open_shared_runtime(launch).await {
                Ok(host) => host,
                Err(error) => {
                    status.send_replace(Status::Ended(error));
                    return Ok(());
                }
            };
            status.send_replace(Status::Ready(host.clone()));
            tokio::select! {
                biased;
                _ = close => {},
                () = host.wait_for_exit() => {},
                () = idle_expiry(&monitor_engine, &monitor_instance, generation, &worker_changed) => {},
            }
            if let Some(inner) = monitor_engine.upgrade()
                && let Ok(mut state) = inner.lock_state()
                && let Some(runtime) = state.shared_runtimes.get_mut(&monitor_instance)
                && runtime.generation == generation
            {
                runtime.request_close();
            }
            status.send_replace(Status::Ended("The provider runtime closed".into()));
            host.close().await
        }).await;
        if let Some(inner) = engine.upgrade()
            && let Ok(mut state) = inner.lock_state()
            && state
                .shared_runtimes
                .get(&instance)
                .is_some_and(|runtime| runtime.generation == generation)
        {
            if !matches!(result, Ok(Ok(()))) && state.runtime_recovery_error.is_none() {
                Engine(inner.clone()).publish(&mut state, EntityUpdate::RuntimeRecoveryChanged {
                    error: Some("Provider work could not be cleaned up. Restart the application to retry cleanup.".into()),
                });
            }
            let mut runtime = state
                .shared_runtimes
                .remove(&instance)
                .expect("generation checked");
            state.finishing_runtimes.retain(|task| !task.is_finished());
            state.finishing_runtimes.extend(runtime.task.take());
        }
        complete.send_replace(true);
    });
    SharedRuntime {
        generation,
        identity,
        status: current,
        changed,
        finished,
        shutdown: Some(shutdown),
        task: Some(task),
        attachments: 0,
        empty_since: None,
        stale: false,
    }
}

async fn idle_expiry(
    engine: &Weak<Inner>,
    instance: &str,
    generation: RuntimeGeneration,
    changed: &Notify,
) {
    loop {
        let deadline = {
            let Some(inner) = engine.upgrade() else {
                return;
            };
            let Ok(mut state) = inner.lock_state() else {
                return;
            };
            let Some(runtime) = state
                .shared_runtimes
                .get_mut(instance)
                .filter(|runtime| runtime.generation == generation)
            else {
                return;
            };
            let deadline = runtime
                .empty_since
                .map(|at| at + super::provider_runtime::QUIET_LIMIT);
            if deadline.is_some_and(|at| at <= Instant::now()) {
                runtime.request_close();
                return;
            }
            deadline
        };
        if let Some(deadline) = deadline {
            tokio::select! {
                _ = changed.notified() => {},
                _ = sleep_until(deadline) => {},
            }
        } else {
            changed.notified().await;
        }
    }
}
