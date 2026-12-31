//! A client for the Agent Client Protocol: JSON-RPC 2.0 over newline-delimited
//! stdio with an agent the app owns as a child process. It knows the protocol
//! and no agent's names, so every ACP adapter can sit on it. It also holds
//! what the ACP adapters share above the wire: prompt blocks, streamed
//! replies, tool call items, token counts and Request bookkeeping (GEN-302).

mod cancel_request;
mod connection;
mod edit_patch;
mod elicitation;
mod open_requests;
mod permission;
mod prompt_blocks;
mod prompt_usage;
pub mod request;
mod session;
mod session_update;
mod stop_control;
mod streams;
mod task_list;
pub mod tool_item;

pub use cancel_request::withdrawn_request;
pub use connection::{CallFailure, Connection, Incoming, RpcError};
pub use edit_patch::Patches;
pub use elicitation::{
    FormChoice, FormElicitation, FormField, FormFieldKind, elicitation_accepted,
    elicitation_cancelled, elicitation_declined, form_elicitation,
};
pub use open_requests::OpenRequests;
pub use permission::{
    PermissionOption, PermissionRequest, permission_cancelled, permission_request,
    permission_selected,
};
pub use prompt_blocks::prompt_blocks;
pub use prompt_usage::{PromptTokens, context_usage};
pub use session::{Agent, ConfigOption, ConfigValue, HttpMcpServer, PromptWrite, Session};
pub use session_update::{
    AvailableCommand, PlanEntry, SessionUpdate, ToolCall, ToolCalls, session_update, update_content,
};
pub use stop_control::stopped;
pub use streams::Streams;
pub use task_list::task_list;
