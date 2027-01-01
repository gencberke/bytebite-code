//! In-process desktop state and native presentation shared by the application
//! and the isolated acceptance driver. The engine remains authoritative.
use bytebite_code_desktop_platform::external_link as browser;
pub use bytebite_code_native_client::{
    answers, app_updates, connection, delivery, dispatch, history, host, remote, workspace_access,
};

pub mod activity;
pub mod appearance;
pub mod archive;
pub mod message;
pub mod motion;
pub mod render_process;
pub mod scene;
pub mod submissions;
pub mod theme;

pub mod awake;
pub mod checkout;
pub mod clipboard;
pub mod commands;
pub mod extensions;
pub mod external;
pub mod inspector;
pub mod links;
pub mod media;
pub mod notices;
pub mod notifications;
pub mod peer;
pub mod preferences;
pub mod provider_mark;
pub mod reading;
pub mod search;
pub mod terminal;
pub mod tool_run;
pub mod tooltip;
pub mod usage;
pub mod window_frame;
