//! Resource usage (resource-usage-and-keep-awake spec, GEN-44): CPU and memory of the
//! app and of every provider process it started, overall and per runtime, sampled only
//! while the status bar's readout is watched.
//!
//! Every owned launchd job is recorded through the runtime registry with its kernel
//! coalition and the work it serves: a Session's own runtime, an instance's shared
//! runtime, or anything else (checks, titles, slash-menu reads), which counts in the
//! total only. A sample takes the engine lock briefly to copy that plan, reads the
//! processes on a blocking thread with no lock held, then publishes under the lock.

use super::{Engine, Inner, State, now};
use bytebite_code_contracts::{
    CommandReceipt, EngineUpdate, ResourceCoverage, ResourceFigures, ResourceRowSession,
    ResourceUsageRow, ResourceUsageSample,
};
use bytebite_code_runtime::process_usage::{
    self, AppProcesses, PowerState, ProcessPass, ProcessReading,
};
use std::{
    collections::{HashMap, HashSet},
    sync::{Arc, Weak},
    time::{Duration, Instant},
};
use tokio::task::JoinHandle;

/// A longer CPU interval, such as across sleep, is discarded and starts a new baseline.
const LONGEST_CPU_INTERVAL: Duration = Duration::from_secs(30);

/// How often a watched readout samples, as T3 Code paces its monitor.
pub(super) fn interval(power: PowerState) -> Duration {
    match power {
        PowerState::Plugged => Duration::from_secs(1),
        PowerState::Battery => Duration::from_secs(5),
        PowerState::Constrained => Duration::from_secs(15),
    }
}

/// The work an owned launchd job serves.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) enum JobOwner {
    /// Provider checks, titles, slash-menu reads: the total only.
    #[default]
    App,
    /// A Session's own runtime.
    Session(String),
    /// A provider instance's runtime that its Sessions share.
    SharedRuntime(String),
}

#[derive(Default)]
pub(super) struct ResourceUsage {
    watched: bool,
    generation: u32,
    sampler: Option<JoinHandle<()>>,
    /// Owned jobs by their registry id, once their coalition is known.
    jobs: HashMap<String, (u64, JobOwner)>,
    /// A fixed interval in place of the power-paced one; only tests set it.
    pace: Option<Duration>,
}

impl ResourceUsage {
    /// A job's record was written; it names its coalition once its root started.
    pub(super) fn record_job(&mut self, id: &str, coalition: Option<u64>, owner: &JobOwner) {
        if let Some(coalition) = coalition {
            self.jobs.insert(id.to_owned(), (coalition, owner.clone()));
        }
    }

    pub(super) fn forget_job(&mut self, id: &str) {
        self.jobs.remove(id);
    }

    /// Nothing samples any more: history stopped or the app is closing.
    pub(super) fn stop(&mut self) {
        self.watched = false;
        if let Some(sampler) = self.sampler.take() {
            sampler.abort();
        }
    }
}

/// One row before its figures: who it is for.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct RowPlan {
    pub(super) provider_instance: String,
    pub(super) provider: String,
    pub(super) shared: bool,
    pub(super) sessions: Vec<ResourceRowSession>,
    pub(super) coalitions: Vec<u64>,
}

/// What one sample reads, copied under the lock.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Plan {
    pub(super) pace: Option<Duration>,
    pub(super) app: AppProcesses,
    /// Every owned coalition, the app's own included when it owns it.
    pub(super) coalitions: HashSet<u64>,
    pub(super) rows: Vec<RowPlan>,
}

impl State {
    fn resource_plan(&self, app: AppProcesses) -> Plan {
        let mut coalitions: HashSet<u64> = HashSet::new();
        if let AppProcesses::Coalition(coalition) = app {
            coalitions.insert(coalition);
        }
        let mut sessions: HashMap<&str, Vec<u64>> = HashMap::new();
        let mut shared: HashMap<&str, (Vec<u64>, Vec<ResourceRowSession>)> = HashMap::new();
        for (coalition, owner) in self.resource_usage.jobs.values() {
            coalitions.insert(*coalition);
            match owner {
                JobOwner::Session(id) if self.sessions.contains_key(id) => {
                    sessions.entry(id).or_default().push(*coalition)
                }
                JobOwner::SharedRuntime(instance) => {
                    shared.entry(instance).or_default().0.push(*coalition)
                }
                _ => {}
            }
        }
        let title = |id: &str| ResourceRowSession {
            session_id: id.to_owned(),
            title: self.sessions[id].summary.title.clone(),
        };
        // One pass under the engine lock, regardless of the number of shared runtimes.
        // Both individual rows and the Sessions attached to each runtime keep sidebar order.
        let mut rows = Vec::with_capacity(sessions.len() + shared.len());
        for id in &self.order {
            if sessions.is_empty() && shared.is_empty() {
                break;
            }
            let Some(session) = self.sessions.get(id) else {
                continue;
            };
            if let Some(coalitions) = sessions.remove(id.as_str()) {
                rows.push(RowPlan {
                    provider_instance: session.summary.provider_instance.clone(),
                    provider: session.summary.provider.clone(),
                    shared: false,
                    sessions: vec![title(id)],
                    coalitions,
                });
            }
            if !shared.is_empty()
                && let Some(runtime) = self.runtime(id)
                && runtime.attachment.is_some()
                && let Some((_, attached)) = shared.get_mut(runtime.provider_instance.as_str())
            {
                attached.push(title(id));
            }
        }
        let mut instances: Vec<_> = shared.into_iter().collect();
        instances.sort_unstable_by_key(|(instance, _)| *instance);
        for (instance, (coalitions, attached)) in instances {
            let provider = attached
                .first()
                .map(|session| self.sessions[&session.session_id].summary.provider.clone())
                .or_else(|| {
                    self.provider_checks
                        .get(instance)
                        .map(|check| check.provider.clone())
                })
                .unwrap_or_default();
            rows.push(RowPlan {
                provider_instance: instance.to_owned(),
                provider,
                shared: true,
                sessions: attached,
                coalitions,
            });
        }
        Plan {
            pace: self.resource_usage.pace,
            app,
            coalitions,
            rows,
        }
    }
}

/// Each process's CPU time at its last reading, by its identity, so a reused PID
/// starts again.
#[derive(Default)]
pub(super) struct Baselines(HashMap<(u32, u64, u32), (u64, Instant)>);

/// Figures of some readings: CPU sums the processes with a baseline and is absent
/// when none has one.
fn figures<'a>(
    readings: impl Iterator<Item = &'a (ProcessReading, Option<f64>)>,
) -> ResourceFigures {
    let mut cpu = None::<f64>;
    let mut memory = 0.0;
    for (reading, percent) in readings {
        memory += reading.footprint as f64;
        if let Some(percent) = percent {
            *cpu.get_or_insert(0.0) += percent;
        }
    }
    ResourceFigures {
        cpu_percent: cpu,
        memory_bytes: memory,
    }
}

/// One sample from one pass. Pure apart from the baselines it replaces.
pub(super) fn sample(
    plan: &Plan,
    pass: std::io::Result<ProcessPass>,
    baselines: &mut Baselines,
    at: Instant,
    generation: u32,
    sequence: u32,
    sampled_at_ms: f64,
) -> ResourceUsageSample {
    let window_counted = matches!(plan.app, AppProcesses::Coalition(_));
    let pass = match pass {
        Ok(pass) => pass,
        Err(error) => {
            return ResourceUsageSample {
                generation,
                sequence,
                sampled_at_ms,
                total: None,
                rows: vec![],
                coverage: ResourceCoverage::Complete,
                window_counted,
                error: Some(format!("The process list could not be read: {error}")),
            };
        }
    };
    let mut next = HashMap::with_capacity(pass.readings.len());
    let measured: Vec<(ProcessReading, Option<f64>)> = pass
        .readings
        .into_iter()
        .map(|reading| {
            let key = (reading.pid, reading.unique_id, reading.pid_version);
            let percent = baselines.0.get(&key).and_then(|(cpu_ns, then)| {
                let elapsed = at.checked_duration_since(*then)?;
                (elapsed > Duration::ZERO && elapsed <= LONGEST_CPU_INTERVAL).then(|| {
                    reading.cpu_ns.saturating_sub(*cpu_ns) as f64 / elapsed.as_nanos() as f64
                        * 100.0
                })
            });
            next.insert(key, (reading.cpu_ns, at));
            (reading, percent)
        })
        .collect();
    baselines.0 = next;
    let rows = plan
        .rows
        .iter()
        .map(|row| ResourceUsageRow {
            provider_instance: row.provider_instance.clone(),
            provider: row.provider.clone(),
            shared: row.shared,
            sessions: row.sessions.clone(),
            figures: figures(
                measured
                    .iter()
                    .filter(|(reading, _)| row.coalitions.contains(&reading.coalition)),
            ),
        })
        .collect();
    ResourceUsageSample {
        generation,
        sequence,
        sampled_at_ms,
        total: Some(figures(measured.iter())),
        rows,
        coverage: match pass.unread {
            0 => ResourceCoverage::Complete,
            unread => ResourceCoverage::Partial { unread },
        },
        window_counted,
        error: None,
    }
}

impl Engine {
    /// The readout shows, or nothing shows it any more. Watching starts a generation and
    /// samples at once; unwatching stops the sampler, so nothing reads in between.
    pub(super) fn watch_resource_usage(
        &self,
        state: &mut State,
        receipt: &mut CommandReceipt,
        watching: bool,
    ) {
        receipt.accepted = true;
        let sampling = state
            .resource_usage
            .sampler
            .as_ref()
            .is_some_and(|sampler| !sampler.is_finished());
        if watching && sampling {
            return;
        }
        state.resource_usage.stop();
        if !watching || state.closing {
            return;
        }
        state.resource_usage.watched = true;
        state.resource_usage.generation = state.resource_usage.generation.wrapping_add(1);
        let generation = state.resource_usage.generation;
        state.resource_usage.sampler =
            Some(tokio::spawn(sampler(Arc::downgrade(&self.0), generation)));
    }
}

/// The plan of the current generation, or `None` once it is over.
fn current_plan(engine: &Weak<Inner>, generation: u32, app: AppProcesses) -> Option<Plan> {
    let inner = engine.upgrade()?;
    let state = inner.lock_state().ok()?;
    (state.resource_usage.watched
        && state.resource_usage.generation == generation
        && !state.closing)
        .then(|| state.resource_plan(app))
}

async fn sampler(engine: Weak<Inner>, generation: u32) {
    let mut baselines = Baselines::default();
    let mut sequence = 0u32;
    // Which processes are the app's own does not change while it runs.
    let Ok(app) = tokio::task::spawn_blocking(process_usage::app_processes).await else {
        return;
    };
    loop {
        let Some(plan) = current_plan(&engine, generation, app) else {
            return;
        };
        // The process table is read on a blocking thread, never on an async worker.
        let Ok((plan, pass, at, power)) = tokio::task::spawn_blocking(move || {
            let extra = match plan.app {
                AppProcesses::Process(pid) => Some(pid),
                AppProcesses::Coalition(_) => None,
            };
            let pass = process_usage::read_owned(&plan.coalitions, extra);
            let at = Instant::now();
            (plan, pass, at, process_usage::power_state())
        })
        .await
        else {
            return;
        };
        sequence = sequence.wrapping_add(1);
        let sample = sample(&plan, pass, &mut baselines, at, generation, sequence, now());
        {
            let Some(inner) = engine.upgrade() else {
                return;
            };
            let Ok(mut state) = inner.lock_state() else {
                return;
            };
            if !state.resource_usage.watched
                || state.resource_usage.generation != generation
                || state.closing
            {
                return;
            }
            Engine(inner.clone()).publish_projection(
                &mut state,
                EngineUpdate::ResourceUsageChanged {
                    sample: Box::new(sample),
                },
            );
        }
        tokio::time::sleep(plan.pace.unwrap_or_else(|| interval(power))).await;
    }
}

#[cfg(test)]
#[path = "resource_usage_tests.rs"]
mod tests;
