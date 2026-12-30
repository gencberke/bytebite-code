//! In-process desktop state and native presentation shared by the application
//! and the isolated acceptance driver. The engine remains authoritative.
pub use bytebite_code_native_client::{
    answers, app_updates, connection, delivery, dispatch, history, host, remote, workspace_access,
};
use reqwest::Url;

pub mod activity;
pub mod archive;
#[path = "../../desktop/src-tauri/src/external_link.rs"]
mod browser;
pub mod message;
pub mod render_process;
pub mod scene;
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
pub mod notifications;
pub mod peer;
pub mod preferences;
pub mod provider_mark;
pub mod reading;
pub mod search;
pub mod terminal;
pub mod usage;
