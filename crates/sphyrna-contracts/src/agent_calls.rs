//! What an agent asks the app through the agent endpoint and what it gets
//! back (GEN-300). These travel to agents as MCP tool results, never to the
//! UI, so they are not generated into TypeScript.
use crate::InteractionMode;
use serde::{Deserialize, Serialize};

/// The longest a `wait` call holds before returning, so it ends inside Claude
/// Code's 60-second tool limit.
pub const AGENT_WAIT_MAX_SECONDS: u32 = 50;

/// How many models `capabilities` lists per provider instance before it only
/// counts the rest.
pub const AGENT_LISTED_MODELS: usize = 8;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "tool", rename_all = "snake_case")]
pub enum AgentCall {
    Capabilities,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum AgentReply {
    Capabilities(AgentCapabilities),
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct AgentCapabilities {
    pub caller: AgentCaller,
    pub providers: Vec<AgentProvider>,
    pub wait_max_seconds: u32,
}

/// The calling Session as the app knows it from the credential, never from
/// anything the agent says.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct AgentCaller {
    pub session_id: String,
    pub provider_instance: String,
    pub provider: String,
    pub model: Option<String>,
    pub effort: Option<String>,
    pub runtime_mode: Option<String>,
    pub interaction_mode: Option<InteractionMode>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct AgentProvider {
    pub provider_instance: String,
    pub provider: String,
    pub available: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub unavailable_reason: Option<String>,
    pub models: Vec<AgentModel>,
    pub omitted_models: usize,
    pub runtime_modes: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct AgentModel {
    pub id: String,
    pub label: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AgentErrorCode {
    InvalidRequest,
    EndpointError,
}

/// A refusal the model reads and acts on, returned as an MCP tool error.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct AgentCallError {
    pub code: AgentErrorCode,
    pub message: String,
    pub retryable: bool,
}

/// Why a call was not answered. A credential failure is a transport answer
/// (`401`) that tells the caller nothing more; anything else is a tool error.
#[derive(Clone, Debug, PartialEq)]
pub enum AgentCallFailure {
    InvalidCredential,
    Refused(AgentCallError),
}
