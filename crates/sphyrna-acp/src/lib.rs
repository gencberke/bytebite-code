//! A client for the Agent Client Protocol: JSON-RPC 2.0 over newline-delimited
//! stdio with an agent the app owns as a child process. It knows the protocol
//! and no agent's names, so every ACP adapter can sit on it.

mod cancel_request;
mod connection;
mod elicitation;
mod permission;
mod session;
mod session_update;

pub use cancel_request::withdrawn_request;
pub use connection::{CallFailure, Connection, Incoming, RpcError};
pub use elicitation::{
    FormChoice, FormElicitation, FormField, FormFieldKind, elicitation_accepted,
    elicitation_cancelled, elicitation_declined, form_elicitation,
};
pub use permission::{
    PermissionOption, PermissionRequest, permission_cancelled, permission_request,
    permission_selected,
};
pub use session::{Agent, ConfigOption, ConfigValue, HttpMcpServer, PromptWrite, Session};
pub use session_update::{
    AvailableCommand, PlanEntry, SessionUpdate, ToolCall, ToolCalls, session_update,
};
