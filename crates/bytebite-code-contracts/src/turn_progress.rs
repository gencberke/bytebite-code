use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use ts_rs::TS;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub enum TaskStatus {
    Pending,
    InProgress,
    Completed,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct TurnTask {
    pub id: String,
    pub text: String,
    pub status: TaskStatus,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct TurnTasks {
    pub explanation: Option<String>,
    pub steps: Vec<TurnTask>,
}

impl TurnTasks {
    pub const MAX_STEPS: usize = 64;

    /// Keep provider task snapshots within the bounded Turn history header.
    pub fn is_valid(&self) -> bool {
        let mut ids = HashSet::new();
        self.steps.len() <= Self::MAX_STEPS
            && self
                .explanation
                .as_ref()
                .is_none_or(|text| text.len() <= 1024)
            && self.steps.iter().all(|step| {
                !step.id.trim().is_empty()
                    && step.id.len() <= 80
                    && ids.insert(&step.id)
                    && !step.text.trim().is_empty()
                    && step.text.len() <= 512
            })
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct TokenCounts {
    pub input_tokens: Option<u32>,
    pub output_tokens: Option<u32>,
    pub cached_input_tokens: Option<u32>,
    pub cache_creation_input_tokens: Option<u32>,
    pub reasoning_output_tokens: Option<u32>,
}

impl TokenCounts {
    pub fn is_valid(&self) -> bool {
        *self != Self::default()
            && self.input_tokens.is_none_or(|input| {
                self.cached_input_tokens.unwrap_or(0) <= input
                    && self.cache_creation_input_tokens.unwrap_or(0) <= input
            })
            && self
                .output_tokens
                .is_none_or(|output| self.reasoning_output_tokens.unwrap_or(0) <= output)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub enum TurnUsageSource {
    CodexThreadCounters,
    ClaudeResult,
    ClaudeAssistantReports,
    AntigravityPromptResult,
    OpenCodePromptResult,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub enum TurnUsageCoverage {
    Partial,
    Complete,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub enum TurnUsageScope {
    MainAgent,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct TurnUsage {
    pub counts: TokenCounts,
    pub source: TurnUsageSource,
    pub coverage: TurnUsageCoverage,
    pub scope: TurnUsageScope,
}

impl TurnUsage {
    pub fn is_valid(&self) -> bool {
        self.counts.is_valid()
            && (self.coverage == TurnUsageCoverage::Partial
                || (self.counts.input_tokens.is_some() && self.counts.output_tokens.is_some()))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct TurnContextUsage {
    pub used_tokens: u32,
    pub max_tokens: Option<u32>,
    /// How long the provider keeps this context in its prompt cache after the
    /// Turn's last request, when it reports that (Claude Code).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub prompt_cache_minutes: Option<u32>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct TurnProgress {
    pub tasks: Option<TurnTasks>,
    pub usage: Option<TurnUsage>,
    pub context: Option<TurnContextUsage>,
}

impl TurnProgress {
    pub fn is_valid(&self) -> bool {
        self.tasks.as_ref().is_none_or(TurnTasks::is_valid)
            && self.usage.as_ref().is_none_or(TurnUsage::is_valid)
            && self
                .context
                .is_none_or(|context| context.max_tokens != Some(0))
    }
}
