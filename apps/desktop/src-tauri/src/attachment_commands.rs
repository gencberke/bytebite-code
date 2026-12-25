use crate::background_worker;
use bytebite_code_contracts::{
    MessageAttachment, MessageAttachmentContent, MessageAttachmentInput,
};
use bytebite_code_engine::Engine;
use std::{
    collections::VecDeque,
    fs::{File, OpenOptions},
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex,
        atomic::{AtomicU64, Ordering},
    },
};
use tauri::{AppHandle, Emitter, Manager, State, Window, WindowEvent};
use tauri_plugin_dialog::DialogExt;

struct SelectedFile {
    path: String,
    file: Result<File, String>,
}

pub struct AttachmentSelections {
    files: Mutex<VecDeque<SelectedFile>>,
    drag: Mutex<Option<u64>>,
    next_drag: AtomicU64,
    preparation: Arc<tokio::sync::Semaphore>,
}

impl Default for AttachmentSelections {
    fn default() -> Self {
        Self {
            files: Mutex::default(),
            drag: Mutex::default(),
            next_drag: AtomicU64::new(1),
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
            .take(100)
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
        while files.len() > 256 {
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

/// An enter event captures the renderer's current draft before asynchronous file grants finish.
#[derive(Clone, serde::Serialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
enum AttachmentDrag {
    Enter { id: u64 },
    Leave { id: u64 },
    Drop { id: u64, paths: Vec<String> },
}

const ATTACHMENT_DRAG_EVENT: &str = "message-attachment-drop";

pub fn on_window_event(window: &Window, event: &WindowEvent) {
    if window.label() != "main" {
        return;
    }
    // Tauri delivers drag and drop from the main WebviewWindow as window events.
    let WindowEvent::DragDrop(event) = event else {
        return;
    };
    let selections = window.state::<AttachmentSelections>();
    match event {
        tauri::DragDropEvent::Enter { .. } => {
            let id = selections.next_drag.fetch_add(1, Ordering::Relaxed);
            *selections.drag.lock().unwrap() = Some(id);
            let _ = window.emit(ATTACHMENT_DRAG_EVENT, AttachmentDrag::Enter { id });
        }
        tauri::DragDropEvent::Leave => {
            if let Some(id) = selections.drag.lock().unwrap().take() {
                let _ = window.emit(ATTACHMENT_DRAG_EVENT, AttachmentDrag::Leave { id });
            }
        }
        tauri::DragDropEvent::Drop { paths, .. } => {
            let Some(id) = selections.drag.lock().unwrap().take() else {
                return;
            };
            let window = window.clone();
            let paths = paths.clone();
            tauri::async_runtime::spawn_blocking(move || {
                let paths = window.state::<AttachmentSelections>().grant(paths);
                let _ = window.emit(ATTACHMENT_DRAG_EVENT, AttachmentDrag::Drop { id, paths });
            });
        }
        _ => {}
    }
}

#[tauri::command]
pub async fn pick_attachment_files(app: AppHandle) -> Result<Vec<String>, String> {
    background_worker::run("Attachment picker failed", move || {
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
}

fn open_selection(path: &Path) -> Result<File, String> {
    let mut options = OpenOptions::new();
    options.read(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.custom_flags(libc::O_NONBLOCK);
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
        MessageAttachmentInput::Bytes { .. } | MessageAttachmentInput::SavedMessage { .. } => None,
    };
    let permit = selections
        .preparation
        .clone()
        .acquire_owned()
        .await
        .map_err(|err| err.to_string())?;
    let engine = engine.inner().clone();
    background_worker::run("Attachment preparation failed", move || {
        let _permit = permit;
        let session = draft_session_id.as_deref();
        match input {
            MessageAttachmentInput::SavedMessage {
                item_id,
                attachment_id,
            } => engine.prepare_saved_attachment(
                session.ok_or("Missing session")?,
                &item_id,
                &attachment_id,
            ),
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
    .await?
}

#[tauri::command]
pub async fn remove_draft_attachment(
    engine: State<'_, Engine>,
    draft_session_id: Option<String>,
    attachment_id: String,
) -> Result<(), String> {
    let engine = engine.inner().clone();
    background_worker::run("Attachment removal failed", move || {
        engine.remove_draft_attachment(draft_session_id.as_deref(), &attachment_id)
    })
    .await?
}

#[tauri::command]
pub async fn read_draft_attachment(
    engine: State<'_, Engine>,
    draft_session_id: Option<String>,
    attachment_id: String,
) -> Result<MessageAttachmentContent, String> {
    let engine = engine.inner().clone();
    background_worker::run("Attachment reader failed", move || {
        engine.read_draft_attachment(draft_session_id.as_deref(), &attachment_id)
    })
    .await?
}

#[tauri::command]
pub async fn session_attachments(
    engine: State<'_, Engine>,
    session_id: String,
    offset: u32,
) -> Result<bytebite_code_contracts::SessionAttachmentPage, String> {
    let engine = engine.inner().clone();
    background_worker::run("Attachment reader failed", move || {
        engine.session_attachments(&session_id, offset)
    })
    .await?
}

#[tauri::command]
pub async fn read_message_attachment(
    engine: State<'_, Engine>,
    session_id: String,
    item_id: String,
    attachment_id: String,
) -> Result<MessageAttachmentContent, String> {
    let engine = engine.inner().clone();
    background_worker::run("Attachment reader failed", move || {
        engine.read_message_attachment(&session_id, &item_id, &attachment_id)
    })
    .await?
}

#[tauri::command]
pub async fn read_queued_attachment(
    engine: State<'_, Engine>,
    session_id: String,
    queued_message_id: String,
    attachment_id: String,
) -> Result<MessageAttachmentContent, String> {
    let engine = engine.inner().clone();
    background_worker::run("Attachment reader failed", move || {
        engine.read_queued_attachment(&session_id, &queued_message_id, &attachment_id)
    })
    .await?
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
