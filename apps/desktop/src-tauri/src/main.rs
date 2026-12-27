// A release build on Windows is a window application: without this, Windows
// opens a console window beside the app. Debug builds keep the console.
#![cfg_attr(
    all(not(debug_assertions), target_os = "windows"),
    windows_subsystem = "windows"
)]

use bytebite_code_antigravity::AntigravityProvider;
use bytebite_code_antigravity::ExecutableSearch as AntigravityExecutableSearch;
use bytebite_code_claude::ClaudeProvider;
use bytebite_code_claude::ExecutableSearch as ClaudeExecutableSearch;
use bytebite_code_codex::{CodexProvider, ExecutableSearch};
use bytebite_code_contracts::{
    ArchivedSessionPage, ArchivedSessionQuery, BackgroundTaskOutput, BackgroundTasksSnapshot,
    Command, CommandReceipt, ConnectionEvent, EditorOpenRequest, EditorOpenResult,
    HistoryFileChange, HistoryItem, HistoryItemCollection, HistoryPage, HistoryQuestionAnswer,
    HistoryQuestionSelection, HistoryReadError, HistoryReadErrorCode, HistoryRequest,
    HistoryTextChunk, HistoryTextRef, HistoryTextWindow, HistoryWindow, LocalErrorLogSnapshot,
    SessionControl, SessionFindQuery, SessionFindResults, SessionSearchQuery, SessionSearchResults,
    SettingsSnapshot, Snapshot, TurnOverview, UsageHistory, UsageHistoryQuery,
};
use bytebite_code_contracts::{
    BranchList, BranchSwitchOutcome, BranchTarget, ListWorkspaceDirectoryRequest,
    OutputDeletionPreview, ReadWorkspaceFileRequest, SessionDeletionPreview, SwitchBranchRequest,
    WorkspaceChangesSnapshot, WorkspaceCheckoutEntry, WorkspaceDirectoryPage, WorkspaceFileRead,
    WorkspaceMentionIndex, WorktreeList,
};
use bytebite_code_engine::{Engine, ErrorLog, LocalError, ProviderRegistry};
use bytebite_code_opencode::ExecutableSearch as OpenCodeExecutableSearch;
use bytebite_code_opencode::OpenCodeProvider;
use bytebite_code_provider::Provider;
use std::{
    path::PathBuf,
    sync::{Arc, OnceLock},
};
use tauri::{Manager, State, ipc::Channel};
use tokio::sync::Mutex;

/// Quit stops owned work within this limit. The longest owned cleanup is a
/// Codex stop deadline (5 s) or a Claude exit grace (3 s, then 2 s after
/// SIGTERM, GEN-298) followed by a process-tree kill (2 s). Past it the
/// app exits; startup recovery then reaps what is left, as after a crash.
/// Accepted installer work extends the wait (provider-checks spec).
const SHUTDOWN_LIMIT: std::time::Duration = std::time::Duration::from_secs(10);

mod acceptance;
mod agent_endpoint;
mod app_updates;
mod attachment_commands;
mod background_worker;
#[cfg(windows)]
mod clipboard;
#[cfg(target_os = "linux")]
#[path = "clipboard_gtk.rs"]
mod clipboard;
mod custom_scenes;
mod editor;
mod extension_sources;
mod external_link;
mod folder_window;
mod keep_awake;
mod launch_at_login;
#[cfg(feature = "measure")]
mod measurement;
mod named_provider;
mod notifications;
mod page_preview;
#[cfg(target_os = "linux")]
mod private_data;
mod provider_logs;
mod remote_access;
mod remote_download;
mod renderer_events;
mod window_appearance;
mod window_close;
#[cfg(windows)]
mod window_snap;
mod workspace_audio;

#[derive(Default)]
struct RendererConnection(Mutex<Option<tauri::async_runtime::JoinHandle<()>>>);

impl Drop for RendererConnection {
    fn drop(&mut self) {
        if let Some(task) = self.0.get_mut().take() {
            task.abort();
        }
    }
}

#[tauri::command]
async fn dispatch(
    engine: State<'_, Engine>,
    errors: State<'_, Option<ErrorLog>>,
    command: Command,
) -> Result<CommandReceipt, String> {
    #[cfg(feature = "measure")]
    bytebite_code_engine::measurement::command_received(&command);
    #[cfg(feature = "acceptance")]
    let send_message = matches!(command, Command::SendMessage { .. });
    let engine = engine.inner().clone();
    let result = match command {
        Command::DeleteSession {
            command_id,
            session_id,
            remove_worktree,
        } => Ok(engine
            .dispatch_delete(command_id, session_id, remove_worktree)
            .await),
        command => {
            background_worker::run("Command worker failed", move || engine.dispatch(command)).await
        }
    }
    .inspect_err(|_| {
        if let Some(log) = errors.inner() {
            log.record(LocalError::HostOperation);
        }
    });
    #[cfg(feature = "acceptance")]
    if send_message && result.as_ref().is_ok_and(|receipt| receipt.accepted) {
        acceptance::send_reply()?;
    }
    result
}

#[tauri::command]
async fn open_editor(
    engine: State<'_, Engine>,
    errors: State<'_, Option<ErrorLog>>,
    request: EditorOpenRequest,
) -> Result<EditorOpenResult, String> {
    let engine = engine.inner().clone();
    let result = async {
        let search_path = bytebite_code_runtime::provider_path().await;
        let launch = background_worker::run("Editor launch preparation failed", move || {
            editor::prepare(&engine, &request, search_path)
        })
        .await??;
        launch.run().await
    }
    .await;
    if result.is_err()
        && let Some(log) = errors.inner()
    {
        log.record(LocalError::EditorOpen);
    }
    result
}

#[tauri::command]
async fn read_workspace_mentions(
    engine: State<'_, Engine>,
    session_id: Option<String>,
    workspace: String,
) -> Result<Option<WorkspaceMentionIndex>, String> {
    Ok(engine.read_workspace_mentions(session_id, workspace).await)
}

#[tauri::command]
async fn read_workspace_directory(
    engine: State<'_, Engine>,
    request: ListWorkspaceDirectoryRequest,
) -> Result<WorkspaceDirectoryPage, String> {
    Ok(engine.read_workspace_directory(request).await)
}

#[tauri::command]
async fn read_workspace_file(
    engine: State<'_, Engine>,
    request: ReadWorkspaceFileRequest,
) -> Result<WorkspaceFileRead, String> {
    Ok(engine.read_workspace_file(request).await)
}

/// Document bytes travel directly to the requesting viewer, never through JSON.
#[tauri::command]
async fn read_document_range(
    engine: State<'_, Engine>,
    session_id: String,
    path: String,
    revision: String,
    start: u64,
    limit: usize,
) -> Result<tauri::ipc::Response, String> {
    let ext = std::path::Path::new(&path)
        .extension()
        .and_then(|s| s.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase();
    if !matches!(ext.as_str(), "pdf" | "xlsx" | "docx" | "pptx") || limit > 1024 * 1024 {
        return Err("Unsupported document request".into());
    }
    let (bytes, _) = engine
        .read_workspace_file_range(session_id, path, start, limit, Some(revision))
        .await
        .map_err(|_| "Document changed or became unavailable".to_string())?;
    Ok(tauri::ipc::Response::new(bytes))
}

#[tauri::command]
async fn read_workspace_changes(
    engine: State<'_, Engine>,
    errors: State<'_, Option<ErrorLog>>,
    session_id: String,
    counts_only: Option<bool>,
) -> Result<WorkspaceChangesSnapshot, String> {
    // Admitted here, so waiting for a worker thread counts against the limit.
    // A worker that outlives this wait keeps its own deadline and read guard.
    let deadline = std::time::Instant::now() + Engine::WORKSPACE_CHANGES_LIMIT;
    let engine = engine.inner().clone();
    let read = background_worker::run("Workspace Changes reader failed", move || {
        engine.read_workspace_changes_until(&session_id, deadline, counts_only.unwrap_or(false))
    });
    let result = match tokio::time::timeout_at(deadline.into(), read).await {
        Ok(result) => result.and_then(|result| result),
        Err(_) => Err(Engine::WORKSPACE_CHANGES_TIMED_OUT.to_owned()),
    };
    if result.is_err()
        && let Some(log) = errors.inner()
    {
        log.record(LocalError::WorkspaceChanges);
    }
    result
}

#[tauri::command]
async fn read_branches(
    engine: State<'_, Engine>,
    target: BranchTarget,
) -> Result<BranchList, String> {
    let engine = engine.inner().clone();
    background_worker::run("Branch reader failed", move || engine.read_branches(target)).await?
}

/// A composer shows this instance and folder's slash menu catalog; it arrives
/// as an update once read.
#[tauri::command]
async fn read_command_catalog(
    engine: State<'_, Engine>,
    provider_instance: String,
    workspace: String,
    force: bool,
) -> Result<(), String> {
    let engine = engine.inner().clone();
    background_worker::run("Catalog reader failed", move || {
        engine.read_command_catalog(provider_instance, workspace, force)
    })
    .await?
}

/// The branch of each active Session's workspace, for the activity cards.
#[tauri::command]
async fn read_session_checkouts(
    engine: State<'_, Engine>,
) -> Result<Vec<WorkspaceCheckoutEntry>, String> {
    let engine = engine.inner().clone();
    background_worker::run("Checkout reader failed", move || {
        engine.read_session_checkouts()
    })
    .await?
}

/// The draft repository's linked worktrees for the workspace picker (GEN-74).
#[tauri::command]
async fn read_worktrees(engine: State<'_, Engine>) -> Result<WorktreeList, String> {
    let engine = engine.inner().clone();
    background_worker::run("Worktree reader failed", move || engine.read_worktrees()).await?
}

/// What deleting a Session would affect beyond its history (GEN-74).
#[tauri::command]
async fn preview_session_deletion(
    engine: State<'_, Engine>,
    session_id: String,
) -> Result<SessionDeletionPreview, String> {
    let engine = engine.inner().clone();
    background_worker::run("Deletion preview failed", move || {
        engine.preview_session_deletion(session_id)
    })
    .await?
}

#[tauri::command]
async fn switch_branch(
    engine: State<'_, Engine>,
    request: SwitchBranchRequest,
) -> Result<BranchSwitchOutcome, String> {
    let engine = engine.inner().clone();
    background_worker::run("Branch switch failed", move || {
        engine.switch_branch(request)
    })
    .await?
}

#[tauri::command]
async fn dashboard_request(
    engine: State<'_, Engine>,
    query: bytebite_code_contracts::DashboardQuery,
) -> Result<bytebite_code_contracts::DashboardReply, String> {
    engine.dashboard_request(query).await
}

#[tauri::command]
fn cancel_dashboard_request(engine: State<'_, Engine>, request_id: String) -> Result<(), String> {
    engine.cancel_dashboard_request(&request_id)
}

#[tauri::command]
async fn read_usage_history(
    engine: State<'_, Engine>,
    query: UsageHistoryQuery,
) -> Result<UsageHistory, String> {
    let engine = engine.inner().clone();
    background_worker::run("Usage history reader failed", move || {
        engine.read_usage_history(query)
    })
    .await?
}

#[tauri::command]
async fn read_local_error_log(
    errors: State<'_, Option<ErrorLog>>,
) -> Result<LocalErrorLogSnapshot, String> {
    let log = errors.inner().clone().ok_or(
        "The local error log could not start. Check application data access and relaunch.",
    )?;
    background_worker::run(
        "The local error log reader stopped. Try again.",
        move || log.read(),
    )
    .await?
}

async fn history_worker<T: Send + 'static>(
    session_id: String,
    read: impl FnOnce() -> Result<T, HistoryReadError> + Send + 'static,
) -> Result<T, HistoryReadError> {
    background_worker::run("History read worker failed", read)
        .await
        .map_err(|message| HistoryReadError {
            code: HistoryReadErrorCode::StorageUnavailable,
            message,
            session_id,
            entity_id: None,
        })?
}

#[tauri::command]
async fn read_session_control(
    engine: State<'_, Engine>,
    session_id: String,
) -> Result<SessionControl, HistoryReadError> {
    let engine = engine.inner().clone();
    let session = session_id.clone();
    history_worker(session_id, move || engine.read_session_control(&session)).await
}
#[tauri::command]
async fn read_background_tasks(
    engine: State<'_, Engine>,
    session_id: String,
    item_id: Option<String>,
    task_id: Option<String>,
) -> Result<BackgroundTasksSnapshot, HistoryReadError> {
    let engine = engine.inner().clone();
    history_worker(session_id.clone(), move || match (task_id, item_id) {
        (Some(task), _) => engine.read_background_tasks_for_task(&session_id, &task),
        (None, Some(item)) => engine.read_background_tasks_for_item(&session_id, &item),
        (None, None) => engine.read_background_tasks(&session_id),
    })
    .await
}

#[tauri::command]
async fn read_background_task_output(
    engine: State<'_, Engine>,
    session_id: String,
    task_id: String,
) -> Result<BackgroundTaskOutput, HistoryReadError> {
    let engine = engine.inner().clone();
    history_worker(session_id.clone(), move || {
        engine.read_background_task_output(&session_id, &task_id)
    })
    .await
}

#[tauri::command]
async fn read_session_history(
    engine: State<'_, Engine>,
    session_id: String,
    window: HistoryWindow,
) -> Result<HistoryPage<TurnOverview>, HistoryReadError> {
    let engine = engine.inner().clone();
    let session = session_id.clone();
    history_worker(session_id, move || {
        engine.read_session_history(&session, window)
    })
    .await
}
#[tauri::command]
async fn read_turn_items(
    engine: State<'_, Engine>,
    session_id: String,
    turn_id: String,
    collection: HistoryItemCollection,
    window: HistoryWindow,
) -> Result<HistoryPage<HistoryItem>, HistoryReadError> {
    let engine = engine.inner().clone();
    let session = session_id.clone();
    history_worker(session_id, move || {
        engine.read_turn_items(&session, &turn_id, collection, window)
    })
    .await
}
/// A Session's provider subagents across its Turns (GEN-68, GEN-308).
#[tauri::command]
async fn read_session_subagents(
    engine: State<'_, Engine>,
    session_id: String,
    window: HistoryWindow,
    list: Option<bool>,
) -> Result<HistoryPage<HistoryItem>, HistoryReadError> {
    let engine = engine.inner().clone();
    let session = session_id.clone();
    history_worker(session_id, move || {
        if list.unwrap_or_default() {
            engine.read_session_subagent_list(&session, window)
        } else {
            engine.read_session_subagents(&session, window)
        }
    })
    .await
}
/// One subagent's own Items (GEN-68, GEN-308).
#[tauri::command]
async fn read_subagent_activity(
    engine: State<'_, Engine>,
    session_id: String,
    child_item_id: String,
    window: HistoryWindow,
) -> Result<HistoryPage<HistoryItem>, HistoryReadError> {
    let engine = engine.inner().clone();
    let session = session_id.clone();
    history_worker(session_id, move || {
        engine.read_subagent_activity(&session, &child_item_id, window)
    })
    .await
}
#[tauri::command]
async fn read_turn_requests(
    engine: State<'_, Engine>,
    session_id: String,
    turn_id: String,
    window: HistoryWindow,
) -> Result<HistoryPage<HistoryRequest>, HistoryReadError> {
    let engine = engine.inner().clone();
    let session = session_id.clone();
    history_worker(session_id, move || {
        engine.read_turn_requests(&session, &turn_id, window)
    })
    .await
}
#[tauri::command]
async fn read_request_questions(
    engine: State<'_, Engine>,
    session_id: String,
    request_id: String,
    window: HistoryWindow,
) -> Result<HistoryPage<HistoryQuestionAnswer>, HistoryReadError> {
    let engine = engine.inner().clone();
    let session = session_id.clone();
    history_worker(session_id, move || {
        engine.read_request_questions(&session, &request_id, window)
    })
    .await
}
#[tauri::command]
async fn read_question_selections(
    engine: State<'_, Engine>,
    session_id: String,
    request_id: String,
    question_id: String,
    window: HistoryWindow,
) -> Result<HistoryPage<HistoryQuestionSelection>, HistoryReadError> {
    let engine = engine.inner().clone();
    let session = session_id.clone();
    history_worker(session_id, move || {
        engine.read_question_selections(&session, &request_id, &question_id, window)
    })
    .await
}
#[tauri::command]
async fn read_item_changes(
    engine: State<'_, Engine>,
    session_id: String,
    item_id: String,
    window: HistoryWindow,
) -> Result<HistoryPage<HistoryFileChange>, HistoryReadError> {
    let engine = engine.inner().clone();
    let session = session_id.clone();
    history_worker(session_id, move || {
        engine.read_item_changes(&session, &item_id, window)
    })
    .await
}
#[tauri::command]
async fn read_history_text(
    engine: State<'_, Engine>,
    session_id: String,
    text_ref: HistoryTextRef,
    window: HistoryTextWindow,
) -> Result<HistoryTextChunk, HistoryReadError> {
    let engine = engine.inner().clone();
    let session = session_id.clone();
    history_worker(session_id, move || {
        engine.read_history_text(&session, text_ref, window)
    })
    .await
}

#[tauri::command]
async fn read_settings(engine: State<'_, Engine>) -> Result<SettingsSnapshot, String> {
    let engine = engine.inner().clone();
    background_worker::run("Settings reader failed", move || engine.read_settings()).await?
}

#[tauri::command]
async fn extension_inventory(
    engine: State<'_, Engine>,
) -> Result<bytebite_code_contracts::ExtensionInventory, String> {
    let engine = engine.inner().clone();
    background_worker::run("Extension inventory failed", move || {
        engine.extension_inventory()
    })
    .await?
}

// A close can reach IPC before its list request. Retain a bounded set of
// recent cancellations, each scoped to a single read and never to a mutation.
struct CancelledPluginReads(tokio::sync::watch::Sender<std::collections::VecDeque<uuid::Uuid>>);

#[tauri::command]
fn cancel_plugin_read(
    reads: State<'_, CancelledPluginReads>,
    read_id: String,
) -> Result<(), String> {
    let id = uuid::Uuid::parse_str(&read_id).map_err(|_| "Invalid catalog read.")?;
    reads.0.send_modify(|recent| {
        recent.push_front(id);
        recent.truncate(16);
    });
    Ok(())
}

#[tauri::command]
async fn plugin_marketplace(
    engine: State<'_, Engine>,
    reads: State<'_, CancelledPluginReads>,
    request: bytebite_code_contracts::MarketplaceRequest,
    read_id: Option<String>,
) -> Result<Vec<bytebite_code_contracts::MarketPlugin>, String> {
    let engine = engine.inner().clone();
    let Some(read_id) = read_id.filter(|_| request.change.is_none()) else {
        return engine.plugin_marketplace(request).await;
    };
    let id = uuid::Uuid::parse_str(&read_id).map_err(|_| "Invalid catalog read.")?;
    let mut cancelled = reads.0.subscribe();
    tokio::select! {
        biased;
        _ = cancelled.wait_for(|recent| recent.contains(&id)) => Err("Catalog read cancelled.".into()),
        result = engine.plugin_marketplace(request) => result,
    }
}

/// Cancelled like a catalog read. Dropping the call stops the harness command.
#[tauri::command]
async fn sign_in_to_server(
    engine: State<'_, Engine>,
    reads: State<'_, CancelledPluginReads>,
    request: bytebite_code_contracts::ServerSignIn,
    read_id: String,
) -> Result<(), String> {
    let engine = engine.inner().clone();
    let id = uuid::Uuid::parse_str(&read_id).map_err(|_| "Invalid sign-in.")?;
    let mut cancelled = reads.0.subscribe();
    tokio::select! {
        biased;
        _ = cancelled.wait_for(|recent| recent.contains(&id)) => Err("Sign-in cancelled.".into()),
        result = engine.sign_in_to_server(request) => result,
    }
}

#[tauri::command]
fn resolve_extension_proposal(
    engine: State<'_, Engine>,
    session_id: String,
    proposal_id: String,
    accepted: bool,
) -> Result<(), String> {
    engine.resolve_extension_proposal(&session_id, &proposal_id, accepted)
}

#[tauri::command]
async fn change_extension(
    engine: State<'_, Engine>,
    change: bytebite_code_contracts::ExtensionChange,
) -> Result<(), String> {
    let engine = engine.inner().clone();
    engine.apply_extension(change).await
}

#[tauri::command]
async fn preview_external_sessions(
    engine: State<'_, Engine>,
    project_id: String,
    instance: String,
) -> Result<bytebite_code_contracts::ExternalSessions, String> {
    let engine = engine.inner().clone();
    background_worker::run("History preview failed", move || {
        engine.preview_external_sessions(&project_id, &instance)
    })
    .await?
}

#[tauri::command]
async fn refresh_external_session(
    engine: State<'_, Engine>,
    session_id: String,
) -> Result<u32, String> {
    let engine = engine.inner().clone();
    background_worker::run("History refresh failed", move || {
        engine.refresh_external_session(&session_id)
    })
    .await?
}

#[tauri::command]
async fn import_external_session(
    engine: State<'_, Engine>,
    project_id: String,
    instance: String,
    revision: String,
) -> Result<String, String> {
    let engine = engine.inner().clone();
    background_worker::run("History import failed", move || {
        engine.import_external_session(&project_id, &instance, &revision)
    })
    .await?
}

#[tauri::command]
async fn search_sessions(
    engine: State<'_, Engine>,
    query: SessionSearchQuery,
    titles_only: Option<bool>,
) -> Result<SessionSearchResults, String> {
    let engine = engine.inner().clone();
    background_worker::run("Session search failed", move || {
        if titles_only.unwrap_or(false) {
            engine.search_session_titles(query)
        } else {
            engine.search_sessions(query)
        }
    })
    .await?
}

#[tauri::command]
async fn find_in_session(
    engine: State<'_, Engine>,
    query: SessionFindQuery,
) -> Result<SessionFindResults, String> {
    let engine = engine.inner().clone();
    background_worker::run("Session find failed", move || engine.find_in_session(query)).await?
}

#[tauri::command]
async fn preview_output_deletion(
    engine: State<'_, Engine>,
    days: u32,
) -> Result<OutputDeletionPreview, String> {
    let engine = engine.inner().clone();
    background_worker::run("Output preview failed", move || {
        engine.preview_output_deletion(days)
    })
    .await?
}

/// Archived Sessions, newest archived first, one page at a time.
#[tauri::command]
async fn read_archived_sessions(
    engine: State<'_, Engine>,
    query: ArchivedSessionQuery,
) -> Result<ArchivedSessionPage, String> {
    let engine = engine.inner().clone();
    background_worker::run("Archived Session reader failed", move || {
        engine.read_archived_sessions(query)
    })
    .await?
}

#[tauri::command]
async fn connect(
    engine: State<'_, Engine>,
    connection: State<'_, RendererConnection>,
    on_event: Channel<ConnectionEvent>,
) -> Result<Snapshot, String> {
    // Keep subscription creation and forwarding replacement ordered across async calls.
    let mut forwarding = connection.0.lock().await;
    let engine = engine.inner().clone();
    let subscription =
        background_worker::run("Connection worker failed", move || engine.subscribe()).await?;
    let task = tauri::async_runtime::spawn(renderer_events::forward(
        subscription.events,
        move |event| on_event.send(event).is_ok(),
    ));
    if let Some(previous) = forwarding.replace(task) {
        previous.abort();
    }
    #[cfg(feature = "measure")]
    measurement::renderer_connected();
    Ok(subscription.snapshot)
}

#[cfg(target_os = "macos")]
const QUIT_MENU_ITEM: &str = "quit-bytebite-code";

#[cfg(target_os = "macos")]
fn application_menu(app: &tauri::AppHandle) -> tauri::Result<tauri::menu::Menu<tauri::Wry>> {
    use tauri::menu::{Menu, MenuItem};

    let menu = Menu::default(app)?;
    // Tauri's default macOS menu starts with the application submenu, ending in Quit.
    // AppKit's built-in terminate action bypasses the awaited ExitRequested handler.
    let items = menu.items()?;
    let application = items
        .first()
        .and_then(|item| item.as_submenu())
        .ok_or_else(|| std::io::Error::other("missing macOS application menu"))?;
    let application_items = application.items()?;
    let default_quit = application_items
        .last()
        .and_then(|item| item.as_predefined_menuitem())
        .ok_or_else(|| std::io::Error::other("missing macOS Quit menu item"))?;
    application.remove(default_quit)?;
    application.append(&MenuItem::with_id(
        app,
        QUIT_MENU_ITEM,
        format!("Quit {}", app.package_info().name),
        true,
        Some("Cmd+Q"),
    )?)?;
    Ok(menu)
}

fn main() {
    // SAFETY: first in main, so no other thread exists yet.
    #[cfg(target_os = "linux")]
    unsafe {
        bytebite_code_runtime::limit_memory_arenas()
    };
    #[cfg(feature = "measure")]
    measurement::host_started();
    #[cfg(not(target_os = "linux"))]
    if !acceptance::ENABLED {
        bytebite_code_runtime::prepare_provider_path();
    }
    acceptance::install_panic_hook();
    // An empty initial workspace selects a managed Session under app-local data.
    let workspace = PathBuf::new();
    let (provider, providers, workspace) = acceptance::providers(&workspace).unwrap_or_else(|| {
        let provider: Arc<dyn Provider> =
            Arc::new(CodexProvider::installed(ExecutableSearch::environment()));
        // Legacy Sessions and runtime records keep their original Codex identity.
        let mut providers =
            ProviderRegistry::new("default", provider.clone()).expect("default provider");
        providers
            .register(
                "claude",
                Arc::new(ClaudeProvider::installed(
                    ClaudeExecutableSearch::environment(),
                )),
            )
            .expect("Claude provider");
        providers
            .register(
                "antigravity",
                Arc::new(AntigravityProvider::installed(
                    AntigravityExecutableSearch::environment(),
                )),
            )
            .expect("Antigravity provider");
        providers
            .register(
                "opencode",
                Arc::new(OpenCodeProvider::installed(
                    OpenCodeExecutableSearch::environment(),
                )),
            )
            .expect("OpenCode provider");
        (provider, providers, workspace)
    });
    let providers = providers.with_named_provider_factory(named_provider::create);
    let startup_errors = Arc::new(OnceLock::<ErrorLog>::new());
    let setup_errors = startup_errors.clone();
    let context = acceptance::configure_context(tauri::generate_context!());
    // Restore the native frame before showing the main window.
    // A deliberately hidden acceptance window stays hidden.
    #[cfg(any(target_os = "macos", windows, target_os = "linux"))]
    let (context, show_main) = {
        let mut context = context;
        let show = context
            .config_mut()
            .app
            .windows
            .iter_mut()
            .find(|window| window.label == "main")
            .is_some_and(|window| std::mem::take(&mut window.visible));
        (context, show)
    };
    // Test scenario selection and gates are deliberately unavailable to ordinary builds.
    let builder = tauri::Builder::default();
    // Registered before every other plugin, so a second launch ends before it opens anything.
    #[cfg(any(windows, target_os = "linux"))]
    let builder = window_close::hand_second_launch_to_first(builder);
    let builder = if context.config().plugins.0.contains_key("updater") {
        builder.plugin(tauri_plugin_updater::Builder::new().build())
    } else {
        builder
    };
    let builder = workspace_audio::register(page_preview::register(builder))
        .manage(page_preview::PagePreviews::default())
        .manage(app_updates::AppUpdates::default())
        .plugin(tauri_plugin_dialog::init())
        .manage(attachment_commands::AttachmentSelections::default())
        .manage(window_close::Lifetime::default())
        .on_window_event(|window, event| {
            attachment_commands::on_window_event(window, event);
            #[cfg(any(windows, target_os = "linux"))]
            if window.label() == "main"
                && matches!(event, tauri::WindowEvent::CloseRequested { .. })
            {
                window_appearance::save_frame(window.app_handle());
            }
            window_close::on_window_event(window, event);
            notifications::on_window_event(window, event);
            if window.label() == "main"
                && matches!(event, tauri::WindowEvent::Focused(true))
                && let Some(engine) = window.app_handle().try_state::<Engine>()
            {
                let engine = engine.inner().clone();
                tauri::async_runtime::spawn(async move {
                    engine.check_provider_updates_on_focus().await;
                });
            }
        })
        .setup(move |app| {
            // Linux's login shell belongs only to the instance that won the
            // D-Bus name. Provider discovery starts after this setup step.
            #[cfg(target_os = "linux")]
            if !acceptance::ENABLED {
                bytebite_code_runtime::prepare_provider_path();
            }
            #[cfg(target_os = "linux")]
            let directory = match acceptance::data_directory() {
                Some(store) => store.and_then(private_data::acceptance),
                None => private_data::application(app.handle()),
            };
            #[cfg(not(target_os = "linux"))]
            let directory = acceptance::data_directory()
                .unwrap_or_else(|| app.path().app_local_data_dir().map_err(|e| e.to_string()));
            let errors = directory
                .as_deref()
                .ok()
                .and_then(|path| ErrorLog::start(path).ok());
            if let Some(log) = &errors {
                let _ = setup_errors.set(log.clone());
            }
            #[cfg(any(windows, target_os = "linux"))]
            if let Ok(folder) = &directory {
                app.manage(window_appearance::FrameStore::new(folder));
            }
            app.manage(custom_scenes::SceneFolder(
                directory.as_ref().ok().map(|data| data.join("scenes")),
            ));
            let remote_folder = directory.as_ref().ok().cloned();
            let engine = match directory {
                Ok(directory) => Engine::open_with_managed_workspaces_and_errors(
                    workspace.clone(),
                    providers.clone(),
                    directory,
                    errors.clone(),
                ),
                Err(error) => Engine::unavailable(
                    workspace.clone(),
                    provider.clone(),
                    "Application local data directory".into(),
                    error,
                ),
            };
            // Bound before provider checks or any message can open an attachment.
            app.manage(agent_endpoint::AgentEndpointHost::start(
                &engine,
                errors.as_ref(),
            ));
            let remote = bytebite_code_remote::RemoteHost::new(
                engine.clone(),
                remote_folder
                    .as_deref()
                    .filter(|_| engine.read_settings().is_ok()),
            );
            if let Some(directory) = remote_folder
                .as_deref()
                .filter(|_| engine.read_settings().is_ok())
            {
                app.manage(bytebite_code_remote::RemoteClient::new(directory));
            }
            app.manage(remote.clone());
            tauri::async_runtime::spawn(async move {
                remote.restore().await;
            });
            let checks_engine = engine.clone();
            app.manage(keep_awake::KeepAwakeHost::start(
                engine.clone(),
                app.handle().clone(),
            ));
            if let Some(window) = app.get_webview_window("main") {
                #[cfg(any(target_os = "macos", windows, target_os = "linux"))]
                if show_main {
                    window_appearance::show_restored(&window)?;
                }
                #[cfg(windows)]
                window_appearance::follow_minimize(&window);
                #[cfg(target_os = "macos")]
                page_preview::seal(&window, engine.clone());
                window_appearance::follow(engine.clone(), window);
            }
            app.manage(engine);
            app.manage(errors);
            tauri::async_runtime::spawn(async move {
                checks_engine.start_provider_checks();
            });
            #[cfg(target_os = "macos")]
            window_close::route_terminate_to_quit(app.handle());
            // macOS's center gets its click delegate while the app finishes launching; clicks
            // need the app handle before the delegate exists.
            notifications::report_clicks_to(app.handle());
            app.manage(notifications::Notifications::for_this_build(app.handle()));
            acceptance::record_host_started();
            Ok(())
        })
        .manage(CancelledPluginReads(
            tokio::sync::watch::channel(Default::default()).0,
        ))
        .manage(RendererConnection::default())
        .invoke_handler(remote_access::local_only(tauri::generate_handler![
            remote_access::remote_host,
            remote_access::remote_client,
            remote_download::save_remote_download,
            app_updates::check_app_update,
            app_updates::install_app_update,
            attachment_commands::pick_attachment_files,
            attachment_commands::take_dropped_attachment,
            attachment_commands::prepare_message_attachment,
            attachment_commands::remove_draft_attachment,
            attachment_commands::read_draft_attachment,
            attachment_commands::session_attachments,
            attachment_commands::read_message_attachment,
            attachment_commands::read_queued_attachment,
            dispatch,
            read_branches,
            read_command_catalog,
            read_session_checkouts,
            read_worktrees,
            preview_session_deletion,
            switch_branch,
            read_workspace_changes,
            read_workspace_mentions,
            read_workspace_directory,
            read_workspace_file,
            read_document_range,
            #[cfg(windows)]
            page_preview::page_preview_ready,
            page_preview::open_page_preview,
            read_session_control,
            read_session_history,
            read_background_tasks,
            read_background_task_output,
            read_turn_items,
            read_session_subagents,
            read_subagent_activity,
            read_turn_requests,
            read_request_questions,
            read_question_selections,
            read_item_changes,
            read_history_text,
            read_settings,
            extension_inventory,
            plugin_marketplace,
            cancel_plugin_read,
            change_extension,
            sign_in_to_server,
            resolve_extension_proposal,
            extension_sources::search_server_registry,
            extension_sources::find_repository_skills,
            extension_sources::add_repository_skill,
            extension_sources::add_skill_folder,
            preview_external_sessions,
            import_external_session,
            refresh_external_session,
            search_sessions,
            find_in_session,
            preview_output_deletion,
            read_archived_sessions,
            read_local_error_log,
            provider_logs::open_provider_logs,
            custom_scenes::read_custom_scenes,
            custom_scenes::open_scenes_folder,
            dashboard_request,
            cancel_dashboard_request,
            read_usage_history,
            open_editor,
            #[cfg(any(windows, target_os = "linux"))]
            clipboard::copy_text,
            #[cfg(target_os = "linux")]
            window_appearance::wayland_blur::window_blurs_backdrop,
            #[cfg(windows)]
            window_snap::set_maximize_target,
            external_link::open_external_link,
            launch_at_login::read_launch_at_login,
            launch_at_login::set_launch_at_login,
            keep_awake::read_keep_awake,
            connect,
            window_close::confirm_window_close,
            notifications::notification_permission,
            notifications::request_notification_permission,
            notifications::deliver_notification,
            notifications::remove_notifications,
            notifications::take_notification_click,
            #[cfg(feature = "acceptance")]
            acceptance::quit_app,
            #[cfg(feature = "acceptance")]
            acceptance::click_notification,
            #[cfg(feature = "measure")]
            measurement::measure_take
        ]));
    #[cfg(target_os = "macos")]
    let builder = builder.menu(application_menu).on_menu_event(|app, event| {
        if event.id().as_ref() == QUIT_MENU_ITEM {
            acceptance::record_quit_menu();
            app_updates::exit_transition(app, window_close::Lifetime::exit_confirmed);
            app.exit(0);
        }
    });
    let builder = acceptance::configure_builder(builder);
    let app = builder
        .build(context)
        .inspect_err(|_| {
            if let Some(log) = startup_errors.get() {
                log.record(LocalError::HostStartup);
                let _ = log.flush();
            }
        })
        .expect("build ByteBite Code");
    // On Linux Tauri creates WebKit's app-local data directory before
    // calling setup. Secure it before the first webview can write there.
    #[cfg(target_os = "linux")]
    if let Err(error) = private_data::application(app.handle()) {
        eprintln!("Cannot start ByteBite Code. {error}");
        std::process::exit(1);
    }
    app.run(move |app, event| match event {
        tauri::RunEvent::ExitRequested { api, .. } => {
            let step = app_updates::exit_transition(app, window_close::Lifetime::exit_requested);
            if step == window_close::ExitStep::Exit {
                return;
            }
            api.prevent_exit();
            if step == window_close::ExitStep::Start {
                #[cfg(any(windows, target_os = "linux"))]
                window_appearance::save_frame(app);
                let app = app.clone();
                // Close remote admission and remote-owned resources before
                // stopping the engine. It can no longer accept new work.
                if let Some(host) = app.try_state::<bytebite_code_remote::RemoteHost>() {
                    host.shutdown();
                }
                // No sleep assertion outlives the app (Keep awake, GEN-44).
                if let Some(keep_awake) = app.try_state::<keep_awake::KeepAwakeHost>() {
                    keep_awake.end();
                }
                // Quit begins: agents lose the endpoint at once, as the engine
                // revokes every credential in `shutdown_within`.
                if let Some(endpoint) = app.try_state::<agent_endpoint::AgentEndpointHost>() {
                    endpoint.close();
                }
                let shutdown = app.state::<Engine>().shutdown_within(SHUTDOWN_LIMIT);
                let errors = app.state::<Option<ErrorLog>>().inner().clone();
                tauri::async_runtime::spawn(async move {
                    let clean = shutdown.await;
                    if !clean && let Some(log) = &errors {
                        log.record(LocalError::HostOperation);
                    }
                    // Retire notifications whose click routing belongs to this process.
                    #[cfg(any(windows, target_os = "linux"))]
                    {
                        let host = app.clone();
                        let _ = tauri::async_runtime::spawn_blocking(move || {
                            host.state::<notifications::Notifications>().remove(None);
                        })
                        .await;
                    }
                    #[cfg(feature = "measure")]
                    let _ = tauri::async_runtime::spawn_blocking(
                        bytebite_code_engine::measurement::finish,
                    )
                    .await;
                    if let Some(log) = errors {
                        let _ = tauri::async_runtime::spawn_blocking(move || log.flush()).await;
                    }
                    let engine = app.state::<Engine>().inner().clone();
                    let _ =
                        tauri::async_runtime::spawn_blocking(move || engine.flush_provider_log())
                            .await;
                    app_updates::finish(&app, clean).await;
                    app.state::<window_close::Lifetime>().cleaned_up();
                    app.exit(0);
                });
            }
        }
        #[cfg(target_os = "macos")]
        tauri::RunEvent::Reopen { .. } => window_close::reopen(app),
        _ => {}
    });
}
