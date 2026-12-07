//! The agent endpoint (GEN-300): one MCP server over HTTP on the loopback
//! interface that every provider's agent calls. It checks the request's
//! shape, takes the bearer credential and hands it, with the call, to an
//! [`AgentCallHandler`]; it knows nothing about Sessions. The behavior is in
//! `docs/specs/session-delegation.md#agent-endpoint`.
mod listener;
mod mcp_protocol;
mod request_checks;

pub use listener::{AgentEndpoint, EndpointLimits};

use async_trait::async_trait;
use sphyrna_contracts::agent_calls::{AgentCall, AgentCallFailure, AgentReply};
use std::net::SocketAddr;

/// Where credentials are accepted and calls answered.
#[async_trait]
pub trait AgentCallHandler: Send + Sync + 'static {
    /// Who an accepted credential speaks for, carried from the gate to the
    /// answer of the same request.
    type Caller: Send + Sync + 'static;

    /// The gate, once per request and before any of its body is read: the
    /// credential's whole acceptance, including where its connection comes
    /// from. `None` is the same `401` for every reason. Blocking work belongs
    /// off the async runtime's worker threads.
    async fn accept(&self, token: &str, client: SocketAddr) -> Option<Self::Caller>;

    /// The answer, for every accepted request that carries an id: with `None`
    /// for the protocol's own requests, which need only the credential still
    /// live, and with the call for a tool.
    async fn handle(
        &self,
        caller: &Self::Caller,
        call: Option<AgentCall>,
    ) -> Result<Option<AgentReply>, AgentCallFailure>;
}
