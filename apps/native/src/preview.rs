//! A linked page owns a child view only while the conversation needs the card.
//! No preview process, shared browser context or provider is started at app launch.

use bytebite_code_contracts::WorkspaceFileContent;
use bytebite_code_native_client::workspace_access::LocalWorkspace;
use std::path::Path;

#[cfg(target_os = "macos")]
mod macos;
#[cfg(target_os = "macos")]
mod protocol;

#[cfg(target_os = "macos")]
pub(crate) use macos::PageHost;
#[cfg(not(any(target_os = "macos", target_os = "windows", target_os = "linux")))]
pub(crate) use unavailable::PageHost;

#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "linux")]
pub(crate) use linux::PageHost;
#[cfg(target_os = "windows")]
mod windows;
#[cfg(target_os = "windows")]
pub(crate) use windows::PageHost;
#[cfg(all(test, target_os = "macos"))]
#[path = "preview/windows/protocol.rs"]
mod windows_protocol;

pub(crate) const SUPPORTED: bool = cfg!(any(
    target_os = "macos",
    target_os = "windows",
    target_os = "linux"
));

/// Hide every live Linux preview worker when the host window is hidden or
/// minimized. A visible draw afterwards sends `Size` and shows it again.
#[cfg(target_os = "linux")]
#[allow(dead_code)]
pub(crate) fn pause_all() {
    linux::pause_all();
}

impl PageHost {
    #[cfg(not(target_os = "windows"))]
    pub(crate) fn open(
        cx: &mut gpui::AsyncWindowContext,
        failure: Option<async_channel::Sender<()>>,
        on_escape: impl Fn() + 'static,
    ) -> Result<Self, String> {
        cx.update(|window, cx| Self::new(window, cx, failure, on_escape))
            .map_err(|_| "Page window closed.".to_owned())?
    }

    #[cfg(not(any(target_os = "macos", target_os = "windows", target_os = "linux")))]
    pub(crate) fn isolated(&self) -> Result<bool, String> {
        Ok(SUPPORTED)
    }
    #[cfg(not(any(target_os = "windows", target_os = "linux")))]
    pub(crate) fn hide(&self) {}
}

pub(crate) async fn read_page(
    engine: &LocalWorkspace,
    session_id: String,
    path: String,
) -> Result<String, String> {
    if !SUPPORTED
        || !Path::new(&path)
            .extension()
            .is_some_and(|ext| ext.eq_ignore_ascii_case("html") || ext.eq_ignore_ascii_case("htm"))
    {
        return Err("This file cannot be previewed.".into());
    }
    engine
        .read_workspace_file_complete(session_id, path)
        .await
        .map_err(|error| {
            match error {
                WorkspaceFileContent::TextWindow { .. } => "Page exceeds 1 MiB or 20,000 lines.",
                WorkspaceFileContent::Missing => "Page not found.",
                WorkspaceFileContent::TimedOut => "Reading this page timed out.",
                WorkspaceFileContent::WorkspaceUnavailable => "Workspace unavailable.",
                WorkspaceFileContent::UnsupportedEncoding | WorkspaceFileContent::Binary => {
                    "This page is not UTF-8 text."
                }
                _ => "Could not read this workspace page.",
            }
            .into()
        })
}

#[cfg(not(any(target_os = "macos", target_os = "windows", target_os = "linux")))]
mod unavailable {
    use gpui::{AnyElement, App, Window};

    pub(crate) enum PageHost {}

    impl PageHost {
        pub(crate) fn new(
            _: &mut Window,
            _: &mut App,
            _: Option<async_channel::Sender<()>>,
            _: impl Fn() + 'static,
        ) -> Result<Self, String> {
            Err("Page isolation is unavailable on this platform.".into())
        }

        pub(crate) fn watch_video(&mut self, _: bytebite_code_native::media::VideoPlayback) {}
        pub(crate) fn pause_video(&self) {}
        pub(crate) fn show(&mut self, _: String) -> Result<(), String> {
            match *self {}
        }

        pub(crate) fn element(&self) -> AnyElement {
            match *self {}
        }

        pub(crate) fn loaded(&self) -> Result<bool, String> {
            match *self {}
        }
    }
}
