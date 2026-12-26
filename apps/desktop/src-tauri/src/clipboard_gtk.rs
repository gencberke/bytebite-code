//! GTK owns the selection on the main thread. Using the native clipboard also
//! permits copy commands after asynchronous reads, outside a browser gesture.
#[tauri::command]
pub(crate) async fn copy_text(window: tauri::WebviewWindow, text: String) -> Result<(), String> {
    if text.contains('\0') {
        return Err("Cannot copy text containing a null character.".into());
    }
    let (done, written) = tokio::sync::oneshot::channel();
    window
        .run_on_main_thread(move || {
            let clipboard = gtk::Clipboard::get(&gtk::gdk::SELECTION_CLIPBOARD);
            clipboard.set_text(&text);
            let _ = done.send(());
        })
        .map_err(|e| e.to_string())?;
    written
        .await
        .map_err(|_| "Cannot copy text to the clipboard.".into())
}
