//! The agent endpoint (GEN-300): one MCP server over HTTP on the loopback
//! interface that every provider's agent calls. It checks the request's
//! shape, takes the bearer credential and hands it, with the call, to an
//! [`AgentCallHandler`]; it knows nothing about Sessions. The behavior is in
//! `docs/specs/session-delegation.md#agent-endpoint`.
mod listener;
mod mcp_protocol;
mod request_checks;

pub use listener::AgentEndpoint;

use async_trait::async_trait;
use sphyrna_contracts::agent_calls::{AgentCall, AgentCallFailure, AgentReply};
use std::net::SocketAddr;

/// Where credentials are accepted and calls answered. The endpoint calls it
/// once per request: with `None` for the protocol's own requests, which only
/// need the credential accepted, and with the call for a tool.
#[async_trait]
pub trait AgentCallHandler: Send + Sync + 'static {
    async fn handle(
        &self,
        token: &str,
        client: SocketAddr,
        call: Option<AgentCall>,
    ) -> Result<Option<AgentReply>, AgentCallFailure>;
}
