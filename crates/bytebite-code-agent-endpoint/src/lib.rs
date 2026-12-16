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
use bytebite_code_contracts::agent_calls::{AgentCall, AgentCallFailure, AgentPending, AgentReply};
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
    ///
    /// The returned future is the call's whole life. The listener drops it,
    /// unpolled, as soon as the client's connection closes before the answer
    /// (a provider stopping the call because its Turn stopped) or the
    /// endpoint closes: that drop is the call's cancellation. A call that
    /// waits, such as `wait`, must therefore keep everything it holds inside
    /// the future (no detached task, no thread, no lock across an await) so
    /// that nothing outlives it.
    async fn handle(
        &self,
        caller: &Self::Caller,
        call: Option<AgentCall>,
    ) -> Result<Option<AgentReply>, AgentCallFailure>;

    /// What the caller's agent is told about where it runs, sent as the
    /// server's `instructions` when it initializes. Short: the provider
    /// keeps it in the model's context.
    async fn introduction(&self, _caller: &Self::Caller) -> Option<String> {
        None
    }

    /// What waits for the caller's agent besides the reply it asked for,
    /// added to a tool's reply as `pending`; none when nothing does.
    async fn pending(&self, _caller: &Self::Caller) -> Option<AgentPending> {
        None
    }
}
