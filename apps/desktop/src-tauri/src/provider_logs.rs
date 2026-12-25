//! The renderer can reveal only the engine's fixed, validated diagnostic directory.
use bytebite_code_engine::Engine;
use tauri::State;

#[tauri::command]
pub(crate) async fn open_provider_logs(engine: State<'_, Engine>) -> Result<(), String> {
    let engine = engine.inner().clone();
    let folder = crate::background_worker::run("Provider logs are unavailable.", move || {
        engine.provider_log_directory()
    })
    .await??;
    crate::folder_window::open(folder).await
}
