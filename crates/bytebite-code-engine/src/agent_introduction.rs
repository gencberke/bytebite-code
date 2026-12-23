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
// Keep reporting, child naming and each role's essentials in that prefix.
const PROGRESS: &str =
    "Multi-step: task tool/`update_progress` first, each done as soon as it finishes.";
const NAMING: &str = "User's language: steps, 2-4 word subagent task names.";
const MAIN: &str = "[ByteBite Code]=app. `capabilities`: models/limits.";
const CHILD: &str =
    "Child Session. Final goes to parent. `send_message` with session_id \"parent\".";
const IMAGES: &str = "![alt](path.png)";
const VISUALS: &str = " mermaid/math/visual fences only if clearer.";
// Keep the optional format in the main Session introduction, never in every prompt or tool result.
const FORMAT: &str = " Prefer text or a table. Only when changing inputs or views aids understanding, \
    use one small `visual` fence with HTML: p, strong, details/summary, section data-tab, \
    label with input type=range name/min/max/value, output or meter data-expr (names, + - * /, min, max). \
    No JS, CSS or URLs. No decorative or duplicate visuals.";
// The desktop host opens linked pages only where its webview isolates them (visual-replies spec).
const PAGES: &str = " For a mockup or full page, link one self-contained workspace .html (under 1 MB, no network) \
    alone in a paragraph; it runs in the chat.";
const HONEST: &str = " Say when the chat cannot show something and embed a screenshot you have.";
const DETAILS: &str = "List steps before starting. Keep one step active. Update the list immediately on \
    changes and before your final reply. Leave blocked steps open. Skip simple requests. \
    Name each subagent by subject and purpose (e.g. claude_quota_audit). Use the task_name, \
    title or description field its tool supports.";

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
            "You are working in ByteBite Code. Its tools support Session management, messaging, delegation and provider discovery. App messages start with [ByteBite Code]. Unread task results arrive as messages.",
        )
    };
    let (hint, format, pages) = if delegated {
        ("", "", String::new())
    } else {
        let pages = if state.page_previews { PAGES } else { "" };
        (VISUALS, FORMAT, format!("{pages}{HONEST}"))
    };
    format!("{PROGRESS} {NAMING} {role} {IMAGES}{hint}\n{DETAILS} {context}{format}{pages}")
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
