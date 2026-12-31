//! Desktop host operations shared by GPUI and Tauri. No window, Session
//! or profile ownership. The caller decides when to ask for these actions.
pub mod extension_sources;
pub mod external_link;
pub mod folder_window;
