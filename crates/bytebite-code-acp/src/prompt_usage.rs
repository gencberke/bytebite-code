//! Tokens as ACP agents report them: a prompt's counts and the context window.
use bytebite_code_contracts::{
    TokenCounts, TurnContextUsage, TurnUsage, TurnUsageCoverage, TurnUsageScope, TurnUsageSource,
};
use bytebite_code_provider::protocol::ProviderEvent;
use serde_json::Value;

/// A prompt result's `usage` as reported. Which counts already hold which
/// others differs by agent.
pub struct PromptTokens {
    pub input: u32,
    pub output: u32,
    pub cached_read: Option<u32>,
    pub cached_write: Option<u32>,
    pub thought: Option<u32>,
    total: Option<u32>,
}

impl PromptTokens {
    /// `None` when a count is missing, negative, overflowing or no number.
    pub fn read(usage: &Value) -> Option<Self> {
        let count = |name: &str| u32::try_from(usage[name].as_u64()?).ok();
        let optional = |name: &str| {
            if usage[name].is_null() {
                Some(None)
            } else {
                count(name).map(Some)
            }
        };
        Some(Self {
            input: count("inputTokens")?,
            output: count("outputTokens")?,
            cached_read: optional("cachedReadTokens")?,
            cached_write: optional("cachedWriteTokens")?,
            thought: optional("thoughtTokens")?,
            total: optional("totalTokens")?,
        })
    }

    /// These counts as Turn usage, with `input` and `output` counting every
    /// part inside them. `None` when they miss the total the agent reported.
    pub fn turn_usage(
        &self,
        input: u32,
        output: u32,
        source: TurnUsageSource,
    ) -> Option<TurnUsage> {
        if self
            .total
            .is_some_and(|total| input.checked_add(output) != Some(total))
        {
            return None;
        }
        let usage = TurnUsage {
            counts: TokenCounts {
                input_tokens: Some(input),
                output_tokens: Some(output),
                cached_input_tokens: self.cached_read,
                cache_creation_input_tokens: self.cached_write,
                reasoning_output_tokens: self.thought,
            },
            source,
            coverage: TurnUsageCoverage::Complete,
            scope: TurnUsageScope::MainAgent,
        };
        usage.is_valid().then_some(usage)
    }
}

/// The context window after a `usage_update`.
pub fn context_usage(used: u64, size: u64) -> ProviderEvent {
    let tokens = |count: u64| count.min(u32::MAX as u64) as u32;
    ProviderEvent::UsageUpdated {
        usage: None,
        context: Some(TurnContextUsage {
            used_tokens: tokens(used),
            max_tokens: Some(tokens(size)),
            prompt_cache_minutes: None,
        }),
    }
}
