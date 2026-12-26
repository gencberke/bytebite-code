//! Provider plan usage limits: bounded reads after a successful provider
//! check, on request and on a refresh interval while something shows them,
//! merged with the partial updates a running Turn reports. Nothing is saved.
use super::provider_checks::CheckDirectory;
use super::{Engine, State, StoreRuntimeRegistry, now};
use bytebite_code_contracts::{
    CommandReceipt, EngineUpdate, ProviderUsageLimits, UsageLimitsReport, UsageLimitsUnavailable,
    UsageWindow, UsageWindowKind,
};
use bytebite_code_provider::diagnostics::{LimitSource, Operation, Phase};
use bytebite_code_provider::{Provider, RuntimeRegistry};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::Arc;
use std::time::Duration;
use tokio::task::JoinHandle;

/// T3 Code's default provider refresh interval.
const REFRESH_INTERVAL: Duration = Duration::from_secs(5 * 60);

const OPEN_REUSE: Duration = Duration::from_secs(60);

struct UsageRead {
    /// Only a complete, successful read certifies freshness. Partial Turn
    /// updates can advance the display timestamp independently.
    confirmed: Option<(tokio::time::Instant, f64)>,
    job: JoinHandle<()>,
    /// Window IDs updated by a running Turn while this read was in flight.
    /// Their newer streamed values win, while untouched windows from the full
    /// read (such as model-scoped limits absent from streams) still apply.
    turn_updated_windows: HashSet<String>,
    turn_updated_plan: bool,
}

fn limit_source(operation: Operation) -> LimitSource {
    match operation {
        Operation::LimitsCheck => LimitSource::Check,
        Operation::LimitsOpen => LimitSource::Open,
        Operation::LimitsManual => LimitSource::Manual,
        Operation::LimitsInterval => LimitSource::Interval,
        _ => LimitSource::Manual,
    }
}

#[derive(Default)]
pub(super) struct UsageLimits {
    entries: BTreeMap<String, ProviderUsageLimits>,
    reads: HashMap<String, UsageRead>,
    finishing: Vec<JoinHandle<()>>,
    generations: HashMap<String, u64>,
    /// Something shows the limits, so the interval refresh runs (T3 Code
    /// refreshes providers only while a foreground client watches them).
    watched: bool,
    poll: Option<JoinHandle<()>>,
}

impl UsageLimits {
    pub(super) fn snapshot(&self) -> Vec<ProviderUsageLimits> {
        self.entries.values().cloned().collect()
    }

    fn cancel(&mut self, instance: &str) {
        *self.generations.entry(instance.to_owned()).or_default() += 1;
        if let Some(UsageRead { job, .. }) = self.reads.remove(instance) {
            job.abort();
            self.finishing.retain(|job| !job.is_finished());
            self.finishing.push(job);
        }
    }

    /// Stop every read and the interval after history can no longer be written.
    pub(super) fn stop(&mut self) {
        for instance in self.reads.keys().cloned().collect::<Vec<_>>() {
            self.cancel(&instance);
        }
        if let Some(poll) = self.poll.take() {
            poll.abort();
        }
    }

    /// Abort all work for shutdown and hand back the jobs to await.
    pub(super) fn take_jobs(&mut self) -> Vec<JoinHandle<()>> {
        self.stop();
        std::mem::take(&mut self.finishing)
    }
}

fn kind_order(kind: UsageWindowKind) -> u8 {
    match kind {
        UsageWindowKind::Session => 0,
        UsageWindowKind::Weekly => 1,
        UsageWindowKind::Monthly => 2,
        UsageWindowKind::Other => 3,
    }
}

fn sort_windows(windows: &mut [UsageWindow]) {
    windows.sort_by(|a, b| {
        kind_order(a.kind)
            .cmp(&kind_order(b.kind))
            .then_with(|| a.id.cmp(&b.id))
    });
}

/// Merge a partial update by window id. A window that omits its reset time
/// or duration keeps the one already known (T3 Code's `applyUsageLimitsUpdate`),
/// unless that reset time has already passed: the update describes a new window.
fn merge_windows(current: &mut Vec<UsageWindow>, update: Vec<UsageWindow>, now_ms: f64) {
    for mut window in update {
        match current.iter_mut().find(|known| known.id == window.id) {
            Some(known) => {
                window.resets_at_ms = window
                    .resets_at_ms
                    .or(known.resets_at_ms.filter(|resets| *resets > now_ms));
                window.window_duration_mins =
                    window.window_duration_mins.or(known.window_duration_mins);
                *known = window;
            }
            None => current.push(window),
        }
    }
    sort_windows(current);
}

impl State {
    /// The provider of an instance whose check succeeded and whose adapter
    /// reads usage limits; none while the instance updates or the app closes.
    fn usage_reader(&self, instance: &str) -> Option<(Arc<dyn Provider>, String)> {
        if self.closing || self.runtime_recovery_error.is_some() {
            return None;
        }
        let check = self.provider_checks.get(instance)?;
        let ready = !check.checking
            && check.error.is_none()
            && check
                .availability
                .as_ref()
                .is_some_and(|availability| availability.compatibility.refusal().is_none());
        // The job checks the profile folder, off the engine lock.
        let provider = self.providers.adapter(instance)?;
        (ready && provider.reads_usage_limits() && !self.provider_is_updating(instance))
            .then(|| (provider, check.provider.clone()))
    }
}

impl Engine {
    fn publish_usage_limits(&self, state: &mut State, limits: ProviderUsageLimits) {
        if state.usage.entries.get(&limits.provider_instance) == Some(&limits) {
            return;
        }
        state
            .usage
            .entries
            .insert(limits.provider_instance.clone(), limits.clone());
        self.publish_projection(state, EngineUpdate::UsageLimitsChanged { limits });
    }

    /// Start a read for one instance unless one is already running. The interval
    /// skips unsupported accounts. Checks and a requested OpenCode refresh
    /// can discover an account change.
    pub(super) fn read_usage_limits(
        &self,
        state: &mut State,
        instance: &str,
        operation: Operation,
    ) {
        if Self::storage_failed(state) {
            return;
        }
        let Some((provider, kind)) = state.usage_reader(instance) else {
            return;
        };
        let known = state.usage.entries.get(instance);
        let retry_unsupported = matches!(operation, Operation::LimitsCheck)
            || (!matches!(operation, Operation::LimitsInterval)
                && provider.retries_unsupported_usage());
        if !retry_unsupported
            && known.is_some_and(|limits| {
                limits.unavailable == Some(UsageLimitsUnavailable::Unsupported)
            })
        {
            return;
        }
        if let Some(read) = state.usage.reads.get(instance) {
            if !read.job.is_finished() && known.is_some_and(|limits| limits.reading) {
                self.activity(&kind, operation, Phase::Joined);
                return;
            }
            if matches!(operation, Operation::LimitsOpen)
                && let Some((instant, wall)) = read.confirmed
                && instant.elapsed() < OPEN_REUSE
            {
                let time = now();
                if (0.0..OPEN_REUSE.as_millis() as f64).contains(&(time - wall))
                    && known.is_some_and(|limits| {
                        !matches!(
                            limits.unavailable,
                            Some(UsageLimitsUnavailable::ReadFailed { .. })
                        ) && !limits
                            .windows
                            .iter()
                            .any(|w| w.resets_at_ms.is_some_and(|reset| reset <= time))
                    })
                {
                    self.activity(&kind, operation, Phase::Reused);
                    return;
                }
            }
        }
        let known = known.cloned();
        let activity = self.activity(&kind, operation, Phase::Started);
        let generation = state
            .usage
            .generations
            .entry(instance.to_owned())
            .or_default();
        *generation += 1;
        let generation = *generation;
        let first = known.is_none();
        let folder = state.providers.profile_folder(instance);
        let mut limits = known.unwrap_or(ProviderUsageLimits {
            provider_instance: instance.to_owned(),
            provider: kind.clone(),
            reading: false,
            checked_at_ms: None,
            plan: None,
            windows: Vec::new(),
            unavailable: None,
        });
        limits.provider = kind;
        limits.reading = true;
        let placeholder = first.then(|| limits.clone());
        self.publish_usage_limits(state, limits);
        let weak = Arc::downgrade(&self.0);
        let registry: Arc<dyn RuntimeRegistry> =
            Arc::new(StoreRuntimeRegistry::new(weak.clone(), instance.to_owned()));
        let job_instance = instance.to_owned();
        let job = tokio::spawn(async move {
            // A changed profile folder reads nothing.
            let result = if folder.unchanged().await {
                Some(
                    match CheckDirectory::resolve(provider.clone(), None).await {
                        Ok(directory) => {
                            if let Some(activity) = &activity {
                                activity.record(Phase::Attempted);
                            }
                            let result = provider
                                .read_usage_limits(directory.path.clone(), Some(registry))
                                .await;
                            // Removed only after the read has released its runtime.
                            directory.release().await;
                            result
                        }
                        Err(error) => Err(error),
                    },
                )
            } else {
                None
            };
            let Some(inner) = weak.upgrade() else {
                return;
            };
            let engine = Self(inner);
            let Ok(mut state) = engine.0.lock_state() else {
                return;
            };
            if state.closing
                || Self::storage_failed(&state)
                || state.usage.generations.get(&job_instance) != Some(&generation)
            {
                return;
            }
            let (turn_updated_windows, turn_updated_plan) = state
                .usage
                .reads
                .get(&job_instance)
                .map(|read| (read.turn_updated_windows.clone(), read.turn_updated_plan))
                .unwrap_or_default();
            let superseded_by_turn = !turn_updated_windows.is_empty() || turn_updated_plan;
            match result {
                Some(Err(_)) if superseded_by_turn => {
                    engine.skip_usage_read(&mut state, &job_instance, placeholder)
                }
                Some(result) => {
                    if let Some(activity) = &activity {
                        activity.record(if result.is_ok() {
                            Phase::Succeeded
                        } else {
                            Phase::Failed
                        });
                    }
                    engine.settle_usage_read(
                        &mut state,
                        &job_instance,
                        result,
                        limit_source(operation),
                        &turn_updated_windows,
                        turn_updated_plan,
                    )
                }
                None => engine.skip_usage_read(&mut state, &job_instance, placeholder),
            }
        });
        state.usage.reads.insert(
            instance.to_owned(),
            UsageRead {
                confirmed: None,
                job,
                turn_updated_windows: HashSet::new(),
                turn_updated_plan: false,
            },
        );
        self.start_usage_refresh(state);
    }

    fn settle_usage_read(
        &self,
        state: &mut State,
        instance: &str,
        result: Result<UsageLimitsReport, String>,
        source: LimitSource,
        turn_updated_windows: &HashSet<String>,
        turn_updated_plan: bool,
    ) {
        let Some(mut limits) = state.usage.entries.get(instance).cloned() else {
            return;
        };
        limits.reading = false;
        match result {
            Ok(mut report) => {
                sort_windows(&mut report.windows);
                self.record_limit_readings(&limits.provider, source, &report.windows);
                let checked = now();
                if turn_updated_windows.is_empty() && !turn_updated_plan {
                    limits.plan = report.plan;
                    limits.windows = report.windows;
                    limits.unavailable = report.unavailable;
                    limits.checked_at_ms = Some(checked);
                    if !matches!(
                        limits.unavailable,
                        Some(UsageLimitsUnavailable::ReadFailed { .. })
                    ) && let Some(read) = state.usage.reads.get_mut(instance)
                    {
                        read.confirmed = Some((tokio::time::Instant::now(), checked));
                    }
                } else if report.unavailable.is_none() {
                    let merged_plan = if !turn_updated_plan && report.plan.is_some() {
                        report.plan
                    } else {
                        limits.plan.clone()
                    };
                    // Overlay newer Turn values on the full read, retaining missing reset times.
                    let streamed = limits
                        .windows
                        .iter()
                        .filter(|w| turn_updated_windows.contains(&w.id))
                        .cloned()
                        .collect();
                    merge_windows(&mut report.windows, streamed, checked);
                    let changed = merged_plan != limits.plan
                        || report.windows != limits.windows
                        || limits.unavailable.is_some();
                    if changed {
                        limits.plan = merged_plan;
                        limits.windows = report.windows;
                        limits.unavailable = None;
                        limits.checked_at_ms = Some(checked);
                    }
                    if let Some(read) = state.usage.reads.get_mut(instance) {
                        let confirmed_at = limits.checked_at_ms.unwrap_or(checked);
                        read.confirmed = Some((tokio::time::Instant::now(), confirmed_at));
                    }
                }
            }
            // A failed read keeps the last windows and when they were confirmed.
            Err(message) => {
                limits.unavailable = Some(UsageLimitsUnavailable::ReadFailed { message });
            }
        }
        self.publish_usage_limits(state, limits);
    }

    /// A read that read nothing stops reading and keeps what a running Turn
    /// reported meanwhile; an entry it only added for itself goes again.
    fn skip_usage_read(
        &self,
        state: &mut State,
        instance: &str,
        placeholder: Option<ProviderUsageLimits>,
    ) {
        let Some(mut limits) = state.usage.entries.get(instance).cloned() else {
            return;
        };
        if placeholder.as_ref() == Some(&limits) {
            state.usage.entries.remove(instance);
            self.publish_projection(
                state,
                EngineUpdate::UsageLimitsRemoved {
                    provider_instance: instance.to_owned(),
                },
            );
            return;
        }
        limits.reading = false;
        self.publish_usage_limits(state, limits);
    }

    /// A partial update reported during a Turn of this instance.
    pub(super) fn apply_usage_update(
        &self,
        state: &mut State,
        instance: &str,
        plan: Option<String>,
        windows: Vec<UsageWindow>,
    ) {
        let Some(kind) = state
            .provider_checks
            .get(instance)
            .map(|check| check.provider.clone())
        else {
            return;
        };
        let mut limits =
            state
                .usage
                .entries
                .get(instance)
                .cloned()
                .unwrap_or(ProviderUsageLimits {
                    provider_instance: instance.to_owned(),
                    provider: kind,
                    reading: false,
                    checked_at_ms: None,
                    plan: None,
                    windows: Vec::new(),
                    unavailable: None,
                });
        if limits.unavailable == Some(UsageLimitsUnavailable::Unsupported) {
            return;
        }
        // A Turn can confirm the current values without changing them.
        // That confirmation still outranks an earlier read, even in the
        // same millisecond. Empty updates carry no information.
        if plan.is_none() && windows.is_empty() {
            return;
        }
        self.record_limit_readings(&limits.provider, LimitSource::Stream, &windows);
        if let Some(read) = state.usage.reads.get_mut(instance) {
            if plan.is_some() {
                read.turn_updated_plan = true;
            }
            for window in &windows {
                read.turn_updated_windows.insert(window.id.clone());
            }
        }
        // Only a complete update can certify all the balances retained
        // through a failed read. Merge useful partial numbers, keeping the
        // warning and the last complete reading's time for this account.
        let still_stale = matches!(
            limits.unavailable,
            Some(UsageLimitsUnavailable::ReadFailed { .. })
        ) && (windows.is_empty()
            || !limits
                .windows
                .iter()
                .all(|prior| windows.iter().any(|new| new.id == prior.id)));
        let before = (limits.plan.clone(), limits.windows.clone());
        if plan.is_some() {
            limits.plan = plan;
        }
        merge_windows(&mut limits.windows, windows, now());
        if (still_stale || limits.unavailable.is_none())
            && (limits.plan.clone(), limits.windows.clone()) == before
        {
            return;
        }
        if !still_stale {
            limits.unavailable = None;
            limits.checked_at_ms = Some(now());
        }
        self.publish_usage_limits(state, limits);
    }

    /// The instance was removed or its profile changed: its limits no longer apply.
    pub(super) fn forget_usage_limits(&self, state: &mut State, instance: &str) {
        state.usage.cancel(instance);
        if state.usage.entries.remove(instance).is_some() {
            self.publish_projection(
                state,
                EngineUpdate::UsageLimitsRemoved {
                    provider_instance: instance.to_owned(),
                },
            );
        }
    }

    pub(super) fn refresh_usage_limits(
        &self,
        state: &mut State,
        receipt: &mut CommandReceipt,
        instance: Option<String>,
        operation: Operation,
    ) {
        let instances = match instance {
            Some(instance) if !state.provider_checks.contains_key(&instance) => {
                receipt.error = Some("Provider instance not found".into());
                return;
            }
            Some(instance) => vec![instance],
            None => state.provider_checks.keys().cloned().collect(),
        };
        receipt.accepted = true;
        for instance in instances {
            self.read_usage_limits(state, &instance, operation);
        }
        self.start_usage_refresh(state);
    }

    /// The UI shows the limits, or stopped showing them: the interval refresh
    /// runs only in between. Watching reads nothing by itself; the view asks
    /// for a refresh when it opens.
    pub(super) fn watch_usage_limits(
        &self,
        state: &mut State,
        receipt: &mut CommandReceipt,
        watching: bool,
    ) {
        receipt.accepted = true;
        state.usage.watched = watching;
        if watching {
            self.start_usage_refresh(state);
        } else if let Some(poll) = state.usage.poll.take() {
            poll.abort();
        }
    }

    fn start_usage_refresh(&self, state: &mut State) {
        if !state.usage.watched || state.usage.poll.is_some() || state.closing {
            return;
        }
        let weak = Arc::downgrade(&self.0);
        state.usage.poll = Some(tokio::spawn(async move {
            loop {
                tokio::time::sleep(REFRESH_INTERVAL).await;
                let Some(inner) = weak.upgrade() else { break };
                let engine = Engine(inner);
                let Ok(mut state) = engine.0.lock_state() else {
                    break;
                };
                if state.closing {
                    break;
                }
                for instance in state.usage.entries.keys().cloned().collect::<Vec<_>>() {
                    engine.read_usage_limits(&mut state, &instance, Operation::LimitsInterval);
                }
            }
        }));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn window(id: &str, used: f64, resets: Option<f64>, duration: Option<u32>) -> UsageWindow {
        UsageWindow {
            id: id.into(),
            kind: if id == "weekly" {
                UsageWindowKind::Weekly
            } else {
                UsageWindowKind::Session
            },
            scope: None,
            used_percent: used,
            resets_at_ms: resets,
            window_duration_mins: duration,
        }
    }

    #[test]
    fn a_partial_update_keeps_known_reset_times_and_adds_new_windows_in_order() {
        let mut windows = vec![window("primary", 10.0, Some(5.0), Some(300))];
        merge_windows(
            &mut windows,
            vec![
                window("weekly", 3.0, None, None),
                window("primary", 20.0, None, None),
            ],
            1.0,
        );
        assert_eq!(
            windows,
            vec![
                window("primary", 20.0, Some(5.0), Some(300)),
                window("weekly", 3.0, None, None),
            ]
        );
    }

    #[test]
    fn a_partial_update_drops_a_known_reset_time_that_has_passed() {
        let mut windows = vec![
            window("primary", 90.0, Some(5.0), Some(300)),
            window("weekly", 40.0, Some(50.0), Some(10080)),
        ];
        merge_windows(
            &mut windows,
            vec![
                window("primary", 2.0, None, None),
                window("weekly", 41.0, None, None),
            ],
            10.0,
        );
        assert_eq!(
            windows,
            vec![
                window("primary", 2.0, None, Some(300)),
                window("weekly", 41.0, Some(50.0), Some(10080)),
            ]
        );
    }
}
