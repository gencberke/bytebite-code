use bytebite_code_contracts::{
    TaskStatus, TokenCounts, TurnContextUsage, TurnTask, TurnTasks, TurnUsage, TurnUsageCoverage,
    TurnUsageScope, TurnUsageSource,
};
use bytebite_code_provider::protocol::ProviderEvent;
use serde_json::Value;

pub fn tasks(params: &Value) -> Option<TurnTasks> {
    let steps = params["plan"].as_array()?;
    if steps.len() > TurnTasks::MAX_STEPS {
        return None;
    }
    let steps = steps
        .iter()
        .enumerate()
        .map(|(index, step)| {
            let status = match step["status"].as_str()? {
                "pending" => TaskStatus::Pending,
                "inProgress" => TaskStatus::InProgress,
                "completed" => TaskStatus::Completed,
                _ => return None,
            };
            Some(TurnTask {
                id: format!("step-{}", index + 1),
                text: step["step"].as_str()?.into(),
                status,
            })
        })
        .collect::<Option<Vec<_>>>()?;
    let tasks = TurnTasks {
        explanation: params["explanation"].as_str().map(str::to_owned),
        steps,
    };
    tasks.is_valid().then_some(tasks)
}

fn count(value: &Value) -> Option<u32> {
    value.as_u64()?.try_into().ok()
}

fn counts(value: &Value) -> Option<TokenCounts> {
    let counts = TokenCounts {
        input_tokens: count(&value["inputTokens"]),
        output_tokens: count(&value["outputTokens"]),
        cached_input_tokens: count(&value["cachedInputTokens"]),
        cache_creation_input_tokens: count(&value["cacheWriteInputTokens"]),
        reasoning_output_tokens: count(&value["reasoningOutputTokens"]),
    };
    counts.is_valid().then_some(counts)
}

fn totals(value: &Value) -> Option<TokenCounts> {
    let counts = counts(value)?;
    counts.input_tokens?;
    counts.output_tokens?;
    Some(counts)
}

/// Do not subtract unlike or absent counters. A missing subset stays unknown.
fn difference(current: TokenCounts, base: TokenCounts) -> Option<TokenCounts> {
    let delta = |after: Option<u32>, before: Option<u32>| after?.checked_sub(before?);
    let counts = TokenCounts {
        input_tokens: Some(delta(current.input_tokens, base.input_tokens)?),
        output_tokens: Some(delta(current.output_tokens, base.output_tokens)?),
        cached_input_tokens: delta(current.cached_input_tokens, base.cached_input_tokens),
        cache_creation_input_tokens: delta(
            current.cache_creation_input_tokens,
            base.cache_creation_input_tokens,
        ),
        reasoning_output_tokens: delta(
            current.reasoning_output_tokens,
            base.reasoning_output_tokens,
        ),
    };
    Some(TokenCounts {
        cached_input_tokens: counts
            .cached_input_tokens
            .filter(|subset| Some(*subset) <= counts.input_tokens),
        cache_creation_input_tokens: counts
            .cache_creation_input_tokens
            .filter(|subset| Some(*subset) <= counts.input_tokens),
        reasoning_output_tokens: counts
            .reasoning_output_tokens
            .filter(|subset| Some(*subset) <= counts.output_tokens),
        ..counts
    })
}

pub struct Usage {
    predecessor: Option<String>,
    baseline: Option<TokenCounts>,
    last_total: Option<TokenCounts>,
    latest: Option<TokenCounts>,
    started: bool,
    complete: bool,
    latest_total_valid: bool,
}

impl Usage {
    pub fn new(fresh: bool, predecessor: Option<String>) -> Self {
        Self {
            predecessor,
            baseline: fresh.then_some(TokenCounts {
                input_tokens: Some(0),
                output_tokens: Some(0),
                cached_input_tokens: Some(0),
                cache_creation_input_tokens: Some(0),
                reasoning_output_tokens: Some(0),
            }),
            last_total: None,
            latest: None,
            started: false,
            complete: fresh,
            latest_total_valid: false,
        }
    }

    pub fn with_baseline(mut self, baseline: Option<TokenCounts>) -> Self {
        if let Some(baseline) = baseline {
            self.baseline = Some(baseline);
            self.complete = true;
        }
        self
    }

    pub fn last_total(&self) -> Option<TokenCounts> {
        self.latest_total_valid.then_some(self.last_total).flatten()
    }

    pub fn preceding(&mut self, turn_id: &str, value: &Value) {
        if !self.started
            && self.predecessor.as_deref() == Some(turn_id)
            && let Some(total) = totals(&value["total"])
            && self
                .baseline
                .is_none_or(|base| difference(total, base).is_some())
        {
            self.baseline = Some(total);
            self.complete = true;
        }
    }

    pub fn current(&mut self, value: &Value) -> ProviderEvent {
        self.started = true;
        let latest_response = counts(&value["last"]);
        let total = totals(&value["total"]);
        self.latest_total_valid = total.is_some();
        if let Some(total) = total {
            if self
                .last_total
                .or(self.baseline)
                .is_some_and(|last| difference(total, last).is_none())
            {
                // The thread counter restarted or regressed. The old offset can no longer
                // identify this Turn, so start a partial segment without adding it twice.
                self.baseline = None;
                self.latest = None;
                self.complete = false;
            }
            if let Some(base) = self.baseline {
                self.latest = difference(total, base);
            } else {
                // No predecessor: only the latest response is known to belong to this Turn.
                self.latest = latest_response;
                self.baseline = latest_response
                    .and_then(|last| difference(total, last))
                    .or(Some(total));
            }
            self.last_total = Some(total);
        } else if self.last_total.is_none() {
            // Repeated response snapshots with no sequence or total are never additive.
            self.latest = latest_response.or(self.latest);
        }
        ProviderEvent::UsageUpdated {
            usage: self.report(TurnUsageCoverage::Partial),
            context: count(&value["last"]["totalTokens"]).map(|used_tokens| TurnContextUsage {
                used_tokens,
                max_tokens: count(&value["modelContextWindow"]).filter(|limit| *limit > 0),
                prompt_cache_minutes: None,
            }),
        }
    }

    pub fn final_usage(&self) -> Option<TurnUsage> {
        (self.complete && self.latest_total_valid)
            .then(|| self.report(TurnUsageCoverage::Complete))
            .flatten()
    }

    fn report(&self, coverage: TurnUsageCoverage) -> Option<TurnUsage> {
        let usage = TurnUsage {
            counts: self.latest?,
            coverage,
            source: TurnUsageSource::CodexThreadCounters,
            scope: TurnUsageScope::MainAgent,
        };
        usage.is_valid().then_some(usage)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn missing_predecessor_and_counter_reset_keep_only_proven_usage() {
        let mut usage = Usage::new(false, None);
        let event = |usage: &mut Usage, total_input, total_output, last_input, last_output| {
            let ProviderEvent::UsageUpdated {
                usage: Some(report),
                context: Some(context),
            } = usage.current(&json!({
                "total": {"inputTokens":total_input, "outputTokens":total_output},
                "last": {"inputTokens":last_input, "outputTokens":last_output, "totalTokens":last_input+last_output}
            })) else {
                panic!("missing normalized usage report");
            };
            assert_eq!(report.coverage, TurnUsageCoverage::Partial);
            assert_eq!(context.max_tokens, None);
            report.counts
        };
        assert_eq!(event(&mut usage, 130, 24, 30, 4).input_tokens, Some(30));
        assert_eq!(event(&mut usage, 130, 24, 30, 4).input_tokens, Some(30));
        assert_eq!(event(&mut usage, 160, 31, 30, 7).output_tokens, Some(11));
        assert_eq!(event(&mut usage, 20, 1, 20, 1).input_tokens, Some(20));
        assert!(usage.final_usage().is_none());
    }
}
