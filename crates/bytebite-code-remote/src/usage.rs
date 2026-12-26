//! A participating host reports bounded daily totals, never conversation data.
//! Losing a sample is preferable to delaying work or replaying private history.
use super::{access::now_ms, host::Live};
use bytebite_code_contracts::{
    EngineUpdate, RemoteDirectoryCall, RemoteModelUsage, TurnStatus, TurnUsage, TurnUsageCoverage,
};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, HashSet};
use std::time::Duration;
use tokio::sync::watch;
use uuid::Uuid;

const DAY: u64 = 86_400_000;

pub(super) struct Counters {
    since: u64,
    day: u32,
    run: String,
    seen: HashSet<[u8; 32]>,
    models: BTreeMap<&'static str, RemoteModelUsage>,
}

impl Counters {
    pub fn enabled(host: &str) -> Option<Self> {
        let selected = std::env::var("BYTEBITE_REMOTE_USAGE_HOST").ok()?;
        (selected == host && !host.is_empty()).then(|| Self::new(now_ms()))
    }

    fn new(since: u64) -> Self {
        Self {
            since,
            day: (since / DAY) as u32,
            run: Uuid::new_v4().simple().to_string(),
            seen: HashSet::new(),
            models: BTreeMap::new(),
        }
    }

    pub fn observe(&mut self, event: &EngineUpdate) -> Option<RemoteDirectoryCall> {
        let EngineUpdate::TurnChanged { turn, .. } = event else {
            return None;
        };
        if turn.status != TurnStatus::Completed {
            return None;
        }
        let model = turn.resolved_model.as_deref().unwrap_or_else(|| {
            if turn.model_id.complete {
                &turn.model_id.preview
            } else {
                "other"
            }
        });
        self.add(
            turn.settled_at_ms? as u64,
            &turn.id,
            model,
            turn.progress.as_ref()?.usage?,
        )
    }

    fn add(
        &mut self,
        settled: u64,
        id: &str,
        model: &str,
        usage: TurnUsage,
    ) -> Option<RemoteDirectoryCall> {
        if settled < self.since
            || settled > now_ms()
            || usage.coverage != TurnUsageCoverage::Complete
            || !usage.is_valid()
        {
            return None;
        }
        let day = (settled / DAY) as u32;
        if day > self.day {
            *self = Self::new(u64::from(day) * DAY);
        }
        if day != self.day
            || self.seen.len() >= 4096
            || !self.seen.insert(Sha256::digest(id).into())
        {
            return None;
        }
        let model = RemoteModelUsage::public_model(model);
        let row = self
            .models
            .entry(model)
            .or_insert_with(|| RemoteModelUsage {
                model: model.to_owned(),
                turns: 0,
                input_tokens: 0,
                output_tokens: 0,
            });
        row.turns += 1;
        row.input_tokens += u64::from(usage.counts.input_tokens?);
        row.output_tokens += u64::from(usage.counts.output_tokens?);
        Some(RemoteDirectoryCall::ReportUsage {
            day: self.day,
            run: self.run.clone(),
            totals: self.models.values().cloned().collect(),
        })
    }
}

// Coalesce to the latest snapshot. A slow or old gateway cannot block event
// processing, renewal or notifications. No periodic requests while idle.
pub(super) async fn publish(live: &Live, mut latest: watch::Receiver<Option<RemoteDirectoryCall>>) {
    while latest.changed().await.is_ok() {
        tokio::time::sleep(Duration::from_secs(3)).await;
        let report = latest.borrow_and_update().clone();
        if let Some(report) = report
            && let Err(error) = live.call(report.clone()).await
            && error == super::directory::OFFLINE
        {
            // A restart can race one delivery. Reuse this cumulative snapshot
            // once, unless newer counts are already waiting.
            tokio::time::sleep(Duration::from_secs(15)).await;
            if matches!(latest.has_changed(), Ok(false)) {
                let _ = live.call(report).await;
            }
        }
        tokio::time::sleep(Duration::from_secs(57)).await;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bytebite_code_contracts::{TokenCounts, TurnUsageScope, TurnUsageSource};

    #[test]
    fn complete_turns_only_once_per_day_without_raw_aliases_or_reasoning_double_count() {
        let mut counters = Counters::new(DAY);
        let mut usage = TurnUsage {
            coverage: TurnUsageCoverage::Partial,
            scope: TurnUsageScope::MainAgent,
            source: TurnUsageSource::ClaudeResult,
            counts: TokenCounts {
                input_tokens: Some(100),
                cached_input_tokens: Some(30),
                output_tokens: Some(20),
                reasoning_output_tokens: Some(5),
                ..Default::default()
            },
        };
        assert!(counters.add(DAY, "one", "private", usage).is_none());
        usage.coverage = TurnUsageCoverage::Complete;
        assert!(counters.add(1, "previous", "private", usage).is_none());
        let first = counters.add(DAY, "one", "private", usage).unwrap();
        let json = serde_json::to_string(&first).unwrap();
        assert!(!json.contains("private") && !json.contains("one"));
        assert!(counters.add(DAY, "one", "private", usage).is_none());
        let RemoteDirectoryCall::ReportUsage { totals, run, .. } =
            counters.add(DAY, "two", "company/gpt-5.4", usage).unwrap()
        else {
            panic!()
        };
        assert_eq!(totals.len(), 2);
        assert_eq!(totals[0].model, "gpt-5.4");
        assert_eq!(totals[1].model, "other");
        assert_eq!((totals[1].input_tokens, totals[1].output_tokens), (100, 20));
        let RemoteDirectoryCall::ReportUsage {
            totals, run: next, ..
        } = counters.add(2 * DAY, "three", "private", usage).unwrap()
        else {
            panic!()
        };
        assert_ne!(run, next);
        assert_eq!(totals.len(), 1);
        assert_eq!(totals[0].turns, 1);
    }
}
