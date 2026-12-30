//! The desktop client owns the local engine connection, durable edits and
//! command admission. Presentation receives actions and bounded results.
pub mod activity;
pub mod answers;
pub mod app_updates;
pub mod branches;
pub mod connection;
pub mod delivery;
pub mod device_preferences;
pub mod dispatch;
mod drafts;
pub mod history;
pub mod host;
pub mod local_settings;
pub mod page_recovery;
pub mod platform;
pub mod remote;
pub mod remote_access;
pub mod retention;
pub mod session_preview;
pub mod workspace;
pub mod workspace_access;
