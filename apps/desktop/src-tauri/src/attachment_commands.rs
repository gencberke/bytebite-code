use crate::background_worker;
use bytebite_code_contracts::{
    MessageAttachment, MessageAttachmentContent, MessageAttachmentInput,
};
use bytebite_code_engine::Engine;
use std::{
    collections::VecDeque,
    fs::{File, OpenOptions},
    io::Read,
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
    drop_key: Option<(u64, usize)>,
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
        self.grant_files(paths, None)
    }

    fn grant_drop(&self, id: u64, paths: impl IntoIterator<Item = PathBuf>) -> Vec<String> {
        self.grant_files(paths, Some(id))
    }

    fn grant_files(
        &self,
        paths: impl IntoIterator<Item = PathBuf>,
        drag: Option<u64>,
    ) -> Vec<String> {
        let selected: Vec<_> = paths
            .into_iter()
            .filter(|path| path.is_absolute())
            .filter_map(|path| path.into_os_string().into_string().ok())
            .take(100)
            .enumerate()
            .map(|(index, path)| SelectedFile {
                file: open_selection(Path::new(&path)),
                drop_key: drag.map(|id| (id, index)),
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
        self.claim(|file| file.path == path)
    }

    fn take_drop(&self, id: u64, index: usize) -> Result<File, String> {
        self.claim(|file| file.drop_key == Some((id, index)))
    }

    fn claim(&self, matches: impl Fn(&SelectedFile) -> bool) -> Result<File, String> {
        let mut files = self.files.lock().unwrap();
        let index = files
            .iter()
            .position(matches)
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
                let paths = window.state::<AttachmentSelections>().grant_drop(id, paths);
                let _ = window.emit(ATTACHMENT_DRAG_EVENT, AttachmentDrag::Drop { id, paths });
            });
        }
        _ => {}
    }
}

/// A remote draft lives in the main WebView. Consume the same open handle
/// the local composer would claim, without accepting or reopening a path.
#[tauri::command]
pub async fn take_dropped_attachment(
    window: tauri::WebviewWindow,
    selections: State<'_, AttachmentSelections>,
    drag_id: u64,
    index: usize,
    remaining_bytes: usize,
) -> Result<tauri::ipc::Response, String> {
    if window.label() != "main" {
        return Err("Drop files in the main window.".into());
    }
    let file = selections.take_drop(drag_id, index)?;
    let permit = selections
        .preparation
        .clone()
        .acquire_owned()
        .await
        .map_err(|err| err.to_string())?;
    let bytes = background_worker::run("Attachment preparation failed", move || {
        let _permit = permit;
        read_drop(file, remaining_bytes)
    })
    .await??;
    Ok(tauri::ipc::Response::new(bytes))
}

fn read_drop(file: File, remaining_bytes: usize) -> Result<Vec<u8>, String> {
    const UNREADABLE: &str = "The dropped file could not be read.";
    let before = file.metadata().map_err(|_| UNREADABLE)?;
    if !before.is_file() || !(1..=50 * 1024 * 1024).contains(&before.len()) {
        return Err("Choose a non-empty regular file up to 50 MiB.".into());
    }
    if before.len() > remaining_bytes as u64 {
        return Err("A message can contain up to 80 MiB of attachments.".into());
    }
    let mut bytes = Vec::with_capacity(before.len() as usize);
    (&file)
        .take(before.len() + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| UNREADABLE)?;
    let after = file.metadata().map_err(|_| UNREADABLE)?;
    if bytes.len() as u64 != before.len()
        || before.len() != after.len()
        || before.modified().ok() != after.modified().ok()
    {
        return Err("The file changed during preparation. Drop it again.".into());
    }
    Ok(bytes)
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

    #[test]
    fn a_drop_can_only_be_taken_once_by_its_own_gesture_and_index() {
        let selections = AttachmentSelections::default();
        let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("Cargo.toml");
        let name = path.to_str().unwrap();
        selections.grant([path.clone()]);
        assert!(selections.take_drop(4, 0).is_err());
        assert!(selections.take(name).is_ok());
        selections.grant_drop(4, [path.clone()]);
        assert!(selections.take_drop(5, 0).is_err());
        assert!(selections.take_drop(4, 1).is_err());
        let file = selections.take_drop(4, 0).unwrap();
        let bytes = include_bytes!("../Cargo.toml");
        assert_eq!(read_drop(file, bytes.len()).unwrap(), bytes.as_slice());
        assert!(selections.take_drop(4, 0).is_err());
        assert!(selections.take(name).is_err());
        selections.grant_drop(5, [path.clone()]);
        let file = selections.take_drop(5, 0).unwrap();
        assert!(read_drop(file, bytes.len() - 1).is_err());
        assert!(selections.take_drop(5, 0).is_err());
        selections.grant_drop(6, [path.clone()]);
        assert!(selections.take(name).is_ok());
        assert!(selections.take_drop(6, 0).is_err());
    }
}
