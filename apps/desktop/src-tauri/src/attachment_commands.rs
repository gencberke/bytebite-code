use sphyrna_contracts::{MessageAttachment, MessageAttachmentContent, MessageAttachmentInput};
use sphyrna_engine::Engine;
use std::{
    collections::VecDeque,
    fs::{File, OpenOptions},
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
};
use tauri::{AppHandle, Emitter, Manager, State, WebviewEvent};
use tauri_plugin_dialog::DialogExt;

struct SelectedFile {
    path: String,
    file: Result<File, String>,
}

pub struct AttachmentSelections {
    files: Mutex<VecDeque<SelectedFile>>,
    preparation: Arc<tokio::sync::Semaphore>,
}

impl Default for AttachmentSelections {
    fn default() -> Self {
        Self {
            files: Mutex::default(),
            preparation: Arc::new(tokio::sync::Semaphore::new(1)),
        }
    }
}

impl AttachmentSelections {
    fn grant(&self, paths: impl IntoIterator<Item = PathBuf>) -> Vec<String> {
        let selected: Vec<_> = paths
            .into_iter()
            .filter(|path| path.is_absolute())
            .filter_map(|path| path.into_os_string().into_string().ok())
            .take(32)
            .map(|path| SelectedFile {
                file: open_selection(Path::new(&path)),
                path,
            })
            .collect();
        let paths = selected.iter().map(|file| file.path.clone()).collect();
        let mut files = self.files.lock().unwrap();
        for file in selected {
            if let Some(index) = files.iter().position(|existing| existing.path == file.path) {
                files.remove(index);
            }
            files.push_back(file);
        }
        while files.len() > 64 {
            files.pop_front();
        }
        paths
    }

    fn take(&self, path: &str) -> Result<File, String> {
        let mut files = self.files.lock().unwrap();
        let index = files
            .iter()
            .position(|file| file.path == path)
            .ok_or("Select or drop this attachment again before preparing it.")?;
        files.remove(index).expect("selected file exists").file
    }
}

pub fn on_webview_event(webview: &tauri::Webview, event: &WebviewEvent) {
    if webview.label() == "main"
        && let WebviewEvent::DragDrop(tauri::DragDropEvent::Drop { paths, .. }) = event
    {
        let webview = webview.clone();
        let paths = paths.clone();
        tauri::async_runtime::spawn_blocking(move || {
            let paths = webview.state::<AttachmentSelections>().grant(paths);
            let _ = webview.emit("message-attachment-drop", paths);
        });
    }
}

#[tauri::command]
pub async fn pick_attachment_files(app: AppHandle) -> Result<Vec<String>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let paths = app
            .dialog()
            .file()
            .blocking_pick_files()
            .unwrap_or_default()
            .into_iter()
            .filter_map(|path| path.into_path().ok());
        app.state::<AttachmentSelections>().grant(paths)
    })
    .await
    .map_err(|error| error.to_string())
}

fn open_selection(path: &Path) -> Result<File, String> {
    let mut options = OpenOptions::new();
    options.read(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK);
    }
    options
        .open(path)
        .map_err(|_| "The selected attachment could not be opened.".into())
}

#[tauri::command]
pub async fn prepare_message_attachment(
    engine: State<'_, Engine>,
    selections: State<'_, AttachmentSelections>,
    draft_session_id: Option<String>,
    input: MessageAttachmentInput,
) -> Result<MessageAttachment, String> {
    let file = match &input {
        MessageAttachmentInput::SelectedPath { path } => Some(selections.take(path)?),
        MessageAttachmentInput::Bytes { .. } => None,
    };
    let permit = selections
        .preparation
        .clone()
        .acquire_owned()
        .await
        .map_err(|err| err.to_string())?;
    let engine = engine.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        let _permit = permit;
        let session = draft_session_id.as_deref();
        match input {
            MessageAttachmentInput::SelectedPath { path } => {
                let path = Path::new(&path);
                let name = path
                    .file_name()
                    .and_then(|name| name.to_str())
                    .ok_or("Invalid attachment name.")?;
                engine.prepare_message_attachment_file(
                    session,
                    name,
                    file.expect("selected file handle"),
                )
            }
            MessageAttachmentInput::Bytes { name, data_base64 } => {
                engine.prepare_message_attachment_bytes(session, &name, &data_base64)
            }
        }
    })
    .await
    .map_err(|error| error.to_string())?
}

#[tauri::command]
pub async fn remove_draft_attachment(
    engine: State<'_, Engine>,
    draft_session_id: Option<String>,
    attachment_id: String,
) -> Result<(), String> {
    let engine = engine.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        engine.remove_draft_attachment(draft_session_id.as_deref(), &attachment_id)
    })
    .await
    .map_err(|error| error.to_string())?
}

#[tauri::command]
pub async fn read_draft_attachment(
    engine: State<'_, Engine>,
    draft_session_id: Option<String>,
    attachment_id: String,
) -> Result<MessageAttachmentContent, String> {
    let engine = engine.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        engine.read_draft_attachment(draft_session_id.as_deref(), &attachment_id)
    })
    .await
    .map_err(|error| error.to_string())?
}

#[tauri::command]
pub async fn read_message_attachment(
    engine: State<'_, Engine>,
    session_id: String,
    item_id: String,
    attachment_id: String,
) -> Result<MessageAttachmentContent, String> {
    let engine = engine.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        engine.read_message_attachment(&session_id, &item_id, &attachment_id)
    })
    .await
    .map_err(|error| error.to_string())?
}

#[tauri::command]
pub async fn read_queued_attachment(
    engine: State<'_, Engine>,
    session_id: String,
    queued_message_id: String,
    attachment_id: String,
) -> Result<MessageAttachmentContent, String> {
    let engine = engine.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        engine.read_queued_attachment(&session_id, &queued_message_id, &attachment_id)
    })
    .await
    .map_err(|error| error.to_string())?
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_exact_explicit_selections_can_be_opened_once() {
        let selections = AttachmentSelections::default();
        let actual = std::env::current_exe().unwrap();
        let selected = actual.to_str().unwrap();
        assert!(selections.take(selected).is_err());
        let values = selections.grant([actual.clone(), PathBuf::from("relative")]);
        assert_eq!(values, [selected]);
        assert!(selections.take(&format!("{selected}/../other")).is_err());
        assert!(selections.take(selected).is_ok());
        assert!(selections.take(selected).is_err());
    }
}
