//! In-process desktop state and native presentation shared by the application
//! and the isolated acceptance driver. The engine remains authoritative.
use reqwest::Url;

pub mod activity;
pub mod app_updates;
#[path = "../../desktop/src-tauri/src/external_link.rs"]
mod browser;
pub mod connection;
pub mod drafts;
pub mod history;
pub mod host;
pub mod message;
pub mod remote;
pub mod render_process;
pub mod scene;
pub mod theme;

pub mod answers;
pub mod awake;
pub mod checkout;
pub mod clipboard;
pub mod commands;
pub mod dispatch;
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
