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

// Codex 0.178 shortens deferred tool descriptions to 250 characters.
// Keep both the reporting instruction and each role's essentials in that prefix.
const PROGRESS: &str = "Multi-step work: list steps first in the user's language via task tool or \
    `update_progress`. Mark each done as soon as it finishes.";
const MAIN: &str = "[ByteBite Code] marks app messages. `capabilities` lists models and limits.";
const CHILD: &str =
    "Child Session. Final goes to parent. `send_message` with session_id \"parent\".";
const IMAGES: &str = "Workspace images: ![alt](path.png)";
const DETAILS: &str = "Keep one step active. Update the list immediately on changes and before your \
    final reply. Leave blocked steps open. Skip simple requests.";

/// The introduction for `session_id`'s agent.
pub(super) fn introduction(state: &State, session_id: &str) -> String {
    let delegated = state
        .sessions
        .get(session_id)
        .is_some_and(|session| session.summary.delegated_by.is_some());
    let (role, context) = if delegated {
        (
            CHILD,
            "You are working in a delegated Session in ByteBite Code.",
        )
    } else {
        (
            MAIN,
            "You are working in ByteBite Code. Its tools support Session management, messaging, delegation and provider discovery. Unread task results arrive as messages.",
        )
    };
    format!("{PROGRESS} {role} {IMAGES}\n{DETAILS} {context}")
}

impl Engine {
    /// The introduction for the caller's agent, for the endpoint's
    /// `initialize` answer; none once its credential no longer holds.
    pub async fn agent_introduction(&self, credential: &AcceptedCredential) -> Option<String> {
        self.locked(credential, |_, state, scope| {
            if state.sessions.contains_key(&scope.session_id) {
                Ok(introduction(state, &scope.session_id))
            } else {
                Err(endpoint_error())
            }
        })
        .await
        .ok()
    }
}
