//! What an agent is told about where it runs (the owner's idea of
//! 2026-12-08): the app, its role there and how a delegated task's result
//! travels, in a few sentences, since every Session pays for them once in
//! its context. It reaches the model as the `instructions` of the agent
//! endpoint's `initialize` answer (read by Claude Code, Codex and OpenCode,
//! verified live) and, for a provider that does not read those, with the
//! launch's endpoint grant.
use super::agent_calls::endpoint_error;
use super::agent_credentials::AcceptedCredential;
use super::{Engine, State};

/// A Session the user directs.
const MAIN: &str = "You are working inside ByteBite Code. Its tools support Session management, \
    messaging and task delegation. `capabilities` lists available providers, models and limits. \
    Unread task results arrive as messages. Messages prefixed [ByteBite Code] come from the app.";

/// A Session started for a delegated task.
const CHILD: &str = "You are working in a child Session in ByteBite Code. \
    For delegated tasks, your final reply is the result returned to the parent agent. \
    `send_message` with session_id \"parent\" sends a separate message to that agent.";

/// The introduction for `session_id`'s agent.
pub(super) fn introduction(state: &State, session_id: &str) -> &'static str {
    let delegated = state
        .sessions
        .get(session_id)
        .is_some_and(|session| session.summary.delegated_by.is_some());
    if delegated { CHILD } else { MAIN }
}

impl Engine {
    /// The introduction for the caller's agent, for the endpoint's
    /// `initialize` answer; none once its credential no longer holds.
    pub async fn agent_introduction(&self, credential: &AcceptedCredential) -> Option<String> {
        self.locked(credential, |_, state, scope| {
            if state.sessions.contains_key(&scope.session_id) {
                Ok(introduction(state, &scope.session_id).to_string())
            } else {
                Err(endpoint_error())
            }
        })
        .await
        .ok()
    }
}
