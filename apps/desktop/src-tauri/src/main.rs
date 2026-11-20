use sphyrna_claude::ClaudeProvider;
#[cfg(not(feature = "acceptance"))]
use sphyrna_claude::ExecutableSearch as ClaudeExecutableSearch;
use sphyrna_codex::{CodexProvider, ExecutableSearch};
use sphyrna_contracts::WorkspaceChangesSnapshot;
use sphyrna_contracts::{
    Command, CommandReceipt, ConnectionEvent, EditorOpenRequest, EditorOpenResult,
    HistoryFileChange, HistoryItem, HistoryItemCollection, HistoryPage, HistoryQuestionAnswer,
    HistoryQuestionSelection, HistoryReadError, HistoryReadErrorCode, HistoryRequest,
    HistoryTextChunk, HistoryTextRef, HistoryTextWindow, HistoryWindow, LocalErrorLogSnapshot,
    SessionControl, SettingsSnapshot, Snapshot, TurnOverview,
};
use sphyrna_engine::{Engine, ErrorLog, LocalError, ProviderRegistry};
use sphyrna_provider::Provider;
#[cfg(feature = "acceptance")]
use sphyrna_provider_test_support::ProcessProvider;
use std::{
    path::PathBuf,
    sync::{
        Arc, OnceLock,
        atomic::{AtomicBool, Ordering},
    },
};
use tauri::{Manager, State, ipc::Channel};
use tokio::sync::Mutex;

/// Quit stops owned work within this limit. The longest owned cleanup is a
/// Codex stop deadline (5 s) followed by a process-tree kill (2 s). Past it the
/// app exits; startup recovery then reaps what is left, as after a crash.
/// Accepted installer work extends the wait (provider-checks spec).
const SHUTDOWN_LIMIT: std::time::Duration = std::time::Duration::from_secs(10);

mod attachment_commands;
mod editor;
#[cfg(feature = "measure")]
mod measurement;
mod named_provider;
mod window_appearance;

#[derive(Default)]
struct RendererConnection(Mutex<Option<tauri::async_runtime::JoinHandle<()>>>);

// Read-only process attribution for the native acceptance resource sampler.
// WKWebView has no public renderer PID getter on this SDK; validate the local
// private method signature and keep all access out of ordinary builds.
#[cfg(all(feature = "acceptance", target_os = "macos"))]
fn record_webcontent_process(webview: &tauri::Webview) {
    use std::ffi::{c_char, c_void};
    #[link(name = "objc")]
    unsafe extern "C" {
        fn sel_registerName(name: *const c_char) -> *mut c_void;
        fn object_getClass(object: *mut c_void) -> *mut c_void;
        fn class_getInstanceMethod(class: *mut c_void, selector: *mut c_void) -> *mut c_void;
        fn method_getReturnType(method: *mut c_void, output: *mut c_char, length: usize);
        fn method_getNumberOfArguments(method: *mut c_void) -> u32;
        fn objc_msgSend();
    }
    let _ = webview.with_webview(|platform| {
        let object = platform.inner();
        let mut pid = 0;
        if !object.is_null() {
            // Only call a present, no-argument signed-int getter on this exact view.
            unsafe {
                let selector = sel_registerName(c"_webProcessIdentifier".as_ptr());
                let method = class_getInstanceMethod(object_getClass(object), selector);
                if !method.is_null() {
                    let mut result = [0_i8; 8];
                    method_getReturnType(method, result.as_mut_ptr(), result.len());
                    if result[0] == b'i' as i8 && method_getNumberOfArguments(method) == 2 {
                        let getter: unsafe extern "C" fn(*mut c_void, *mut c_void) -> i32 =
                            std::mem::transmute(objc_msgSend as unsafe extern "C" fn());
                        pid = getter(object, selector);
                    }
                }
            }
        }
        if let Some(dir) = std::env::var_os("SPHYRNA_CONTROL_DIR") {
            let host = std::process::id();
            let valid = pid > 0 && pid as u32 != host;
            let _ = std::fs::write(
                PathBuf::from(dir).join("renderer-process.json"),
                format!("{{\"host\":{host},\"webContent\":{pid},\"valid\":{valid}}}"),
            );
        }
    });
}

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
    sphyrna_engine::measurement::command_received(&command);
    let engine = engine.inner().clone();
    tauri::async_runtime::spawn_blocking(move || engine.dispatch(command))
        .await
        .map_err(|error| {
            if let Some(log) = errors.inner() {
                log.record(LocalError::HostOperation);
            }
            error.to_string()
        })
}

#[tauri::command]
async fn open_editor(
    engine: State<'_, Engine>,
    errors: State<'_, Option<ErrorLog>>,
    request: EditorOpenRequest,
) -> Result<EditorOpenResult, String> {
    let engine = engine.inner().clone();
    let result = async {
        let launch =
            tauri::async_runtime::spawn_blocking(move || editor::prepare(&engine, &request))
                .await
                .map_err(|_| "Editor launch preparation failed".to_owned())??;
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
async fn read_workspace_changes(
    engine: State<'_, Engine>,
    errors: State<'_, Option<ErrorLog>>,
    session_id: String,
) -> Result<WorkspaceChangesSnapshot, String> {
    let engine = engine.inner().clone();
    let result =
        tauri::async_runtime::spawn_blocking(move || engine.read_workspace_changes(&session_id))
            .await
            .map_err(|_| "Workspace Changes reader failed".to_owned())
            .and_then(|result| result);
    if result.is_err()
        && let Some(log) = errors.inner()
    {
        log.record(LocalError::WorkspaceChanges);
    }
    result
}

#[tauri::command]
async fn read_local_error_log(
    errors: State<'_, Option<ErrorLog>>,
) -> Result<LocalErrorLogSnapshot, String> {
    let log = errors.inner().clone().ok_or(
        "The local error log could not start. Check application data access and relaunch.",
    )?;
    tauri::async_runtime::spawn_blocking(move || log.read())
        .await
        .map_err(|_| "The local error log reader stopped. Try again.".to_owned())?
}

async fn history_worker<T: Send + 'static>(
    session_id: String,
    read: impl FnOnce() -> Result<T, HistoryReadError> + Send + 'static,
) -> Result<T, HistoryReadError> {
    tauri::async_runtime::spawn_blocking(read)
        .await
        .map_err(|_| HistoryReadError {
            code: HistoryReadErrorCode::StorageUnavailable,
            message: "History read worker failed".into(),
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
    tauri::async_runtime::spawn_blocking(move || engine.read_settings())
        .await
        .map_err(|e| e.to_string())?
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
    let mut subscription = tauri::async_runtime::spawn_blocking(move || engine.subscribe())
        .await
        .map_err(|e| e.to_string())?;
    let task = tauri::async_runtime::spawn(async move {
        loop {
            // Acceptance delays the real receiver; overflowing the actual engine
            // broadcast exercises the same Lagged path as a stalled renderer.
            #[cfg(feature = "acceptance")]
            if let Some(dir) = std::env::var_os("SPHYRNA_CONTROL_DIR") {
                let dir = PathBuf::from(dir);
                let pause = dir.join("pause-renderer-events");
                if pause.exists() {
                    let _ = std::fs::write(dir.join("renderer-paused"), "paused\n");
                    while pause.exists() {
                        tokio::time::sleep(std::time::Duration::from_millis(10)).await;
                    }
                }
            }
            match subscription.events.recv().await {
                Ok(event) => {
                    if on_event
                        .send(ConnectionEvent::Update(Box::new(event)))
                        .is_err()
                    {
                        break;
                    }
                }
                Err(tokio::sync::broadcast::error::RecvError::Lagged(dropped)) => {
                    #[cfg(feature = "acceptance")]
                    if let Some(dir) = std::env::var_os("SPHYRNA_CONTROL_DIR") {
                        use std::io::Write;
                        if let Ok(mut file) = std::fs::OpenOptions::new()
                            .create(true)
                            .append(true)
                            .open(PathBuf::from(dir).join("renderer-resync.jsonl"))
                        {
                            let _ = writeln!(
                                file,
                                "{{\"kind\":\"resyncRequired\",\"dropped\":{dropped}}}"
                            );
                        }
                    }
                    #[cfg(not(feature = "acceptance"))]
                    let _ = dropped;
                    let _ = on_event.send(ConnectionEvent::ResyncRequired);
                    break;
                }
                Err(_) => break,
            }
        }
    });
    if let Some(previous) = forwarding.replace(task) {
        previous.abort();
    }
    #[cfg(feature = "measure")]
    measurement::renderer_connected();
    Ok(subscription.snapshot)
}

// Native tests can close a hidden acceptance window without sending keyboard input.
#[cfg(feature = "acceptance")]
#[tauri::command]
fn quit_app(app: tauri::AppHandle) {
    app.exit(0);
}

#[cfg(target_os = "macos")]
const QUIT_MENU_ITEM: &str = "quit-sphyrna";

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
    #[cfg(feature = "measure")]
    measurement::host_started();
    #[cfg(not(feature = "acceptance"))]
    sphyrna_runtime::prepare_provider_path();
    #[cfg(feature = "acceptance")]
    if let Some(dir) = std::env::var_os("SPHYRNA_CONTROL_DIR") {
        let default_hook = std::panic::take_hook();
        std::panic::set_hook(Box::new(move |info| {
            let _ = std::fs::write(PathBuf::from(&dir).join("host-panic.txt"), info.to_string());
            default_hook(info);
        }));
    }
    // An empty initial workspace selects a managed Session under app-local data.
    let workspace = PathBuf::new();
    #[cfg(not(feature = "acceptance"))]
    let provider: Arc<dyn Provider> =
        Arc::new(CodexProvider::installed(ExecutableSearch::environment()));
    #[cfg(feature = "acceptance")]
    let provider: Arc<dyn Provider>;
    #[cfg(feature = "acceptance")]
    let workspace = {
        if std::env::var("SPHYRNA_TEST_DRIVER").as_deref() == Ok("fake") {
            let executable = std::env::current_exe()
                .expect("app executable")
                .parent()
                .unwrap()
                .join("sphyrna-fake-provider");
            let mut fake = ProcessProvider::new(executable);
            fake.scenario = std::env::var("SPHYRNA_SCENARIO").unwrap_or_else(|_| "success".into());
            fake.control_dir = std::env::var_os("SPHYRNA_CONTROL_DIR").map(PathBuf::from);
            provider = Arc::new(fake);
        } else if std::env::var("SPHYRNA_TEST_DRIVER").as_deref() == Ok("claude") {
            let executable = std::env::var_os("SPHYRNA_CLAUDE_EXECUTABLE")
                .map(PathBuf::from)
                .expect("Claude acceptance requires an explicit scripted executable");
            provider = Arc::new(ClaudeProvider::new(executable));
        } else {
            let mut codex = if let Some(executable) = std::env::var_os("SPHYRNA_CODEX_EXECUTABLE") {
                CodexProvider::new(PathBuf::from(executable))
            } else {
                let search = std::env::var_os("SPHYRNA_CODEX_DISCOVERY_ROOT")
                    .map(PathBuf::from)
                    .map(|root| {
                        ExecutableSearch::new(
                            vec![root.join("path")],
                            Some(root.join("home")),
                            vec![root.join("system")],
                        )
                    })
                    .unwrap_or_else(ExecutableSearch::environment);
                CodexProvider::installed(search)
            };
            codex.trace_dir = std::env::var_os("SPHYRNA_CODEX_TRACE_DIR").map(PathBuf::from);
            provider = Arc::new(codex);
        }
        std::env::var_os("SPHYRNA_WORKSPACE")
            .map(PathBuf::from)
            .unwrap_or(workspace)
    };
    #[cfg(not(feature = "acceptance"))]
    let providers = {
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
    };
    #[cfg(feature = "acceptance")]
    let providers = {
        let primary = if std::env::var("SPHYRNA_TEST_DRIVER").as_deref() == Ok("claude") {
            "claude"
        } else {
            "default"
        };
        let mut providers =
            ProviderRegistry::new(primary, provider.clone()).expect("acceptance provider");
        // Opt-in dual-provider acceptance follows the ordinary registry and picker.
        if primary != "claude"
            && let Some(executable) = std::env::var_os("SPHYRNA_CLAUDE_EXECUTABLE")
        {
            providers
                .register(
                    "claude",
                    Arc::new(ClaudeProvider::new(PathBuf::from(executable))),
                )
                .expect("Claude acceptance provider");
        }
        providers
    };
    let providers = providers.with_named_provider_factory(named_provider::create);
    let startup_errors = Arc::new(OnceLock::<ErrorLog>::new());
    let setup_errors = startup_errors.clone();
    // Test scenario selection and gates are deliberately unavailable to ordinary builds.
    let builder = tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .manage(attachment_commands::AttachmentSelections::default())
        .on_window_event(attachment_commands::on_window_event)
        .setup(move |app| {
            #[cfg(not(feature = "acceptance"))]
            let directory = app.path().app_local_data_dir().map_err(|e| e.to_string());
            #[cfg(feature = "acceptance")]
            let directory = std::env::var_os("SPHYRNA_DATA_DIR")
                .map(PathBuf::from)
                .ok_or_else(|| {
                    "Acceptance build requires an isolated SPHYRNA_DATA_DIR".to_string()
                });
            let errors = directory
                .as_deref()
                .ok()
                .and_then(|path| ErrorLog::start(path).ok());
            if let Some(log) = &errors {
                let _ = setup_errors.set(log.clone());
            }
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
            // The isolated native mock harness uses no provider capability.
            // Ordinary builds always perform automatic startup checks.
            #[cfg(feature = "acceptance")]
            let automatic_checks =
                std::env::var("SPHYRNA_ACCEPTANCE_MODE").as_deref() != Ok("mock");
            #[cfg(not(feature = "acceptance"))]
            let automatic_checks = true;
            let checks_engine = engine.clone();
            if let Some(window) = app.get_webview_window("main") {
                window_appearance::follow(engine.clone(), window);
            }
            app.manage(engine);
            app.manage(errors);
            if automatic_checks {
                tauri::async_runtime::spawn(async move {
                    checks_engine.start_provider_checks();
                });
            }
            #[cfg(feature = "acceptance")]
            if let Some(dir) = std::env::var_os("SPHYRNA_CONTROL_DIR") {
                let _ = std::fs::write(
                    PathBuf::from(dir).join("host.json"),
                    format!("{{\"pid\":{}}}", std::process::id()),
                );
            }
            Ok(())
        })
        .manage(RendererConnection::default())
        .invoke_handler(tauri::generate_handler![
            attachment_commands::pick_attachment_files,
            attachment_commands::prepare_message_attachment,
            attachment_commands::remove_draft_attachment,
            attachment_commands::read_draft_attachment,
            attachment_commands::read_message_attachment,
            attachment_commands::read_queued_attachment,
            dispatch,
            read_workspace_changes,
            read_session_control,
            read_session_history,
            read_turn_items,
            read_turn_requests,
            read_request_questions,
            read_question_selections,
            read_item_changes,
            read_history_text,
            read_settings,
            read_local_error_log,
            open_editor,
            connect,
            #[cfg(feature = "acceptance")]
            quit_app,
            #[cfg(feature = "measure")]
            measurement::measure_take
        ]);
    #[cfg(target_os = "macos")]
    let builder = builder.menu(application_menu).on_menu_event(|app, event| {
        if event.id().as_ref() == QUIT_MENU_ITEM {
            #[cfg(feature = "acceptance")]
            if let Some(dir) = std::env::var_os("SPHYRNA_CONTROL_DIR") {
                let _ = std::fs::write(
                    PathBuf::from(dir).join("quit-menu-pid"),
                    std::process::id().to_string(),
                );
            }
            app.exit(0);
        }
    });
    #[cfg(feature = "acceptance")]
    let builder = builder.plugin(tauri_plugin_wdio_webdriver::init());
    #[cfg(all(feature = "acceptance", target_os = "macos"))]
    let builder = if std::env::var("SPHYRNA_ACCEPTANCE_BACKGROUND").as_deref() == Ok("1") {
        builder.activate_ignoring_other_apps(false)
    } else {
        builder
    };
    #[cfg(all(feature = "acceptance", target_os = "macos"))]
    let builder = builder.on_page_load(|view, payload| {
        if matches!(payload.event(), tauri::webview::PageLoadEvent::Finished) {
            record_webcontent_process(view);
        }
    });
    let context = tauri::generate_context!();
    #[cfg(feature = "acceptance")]
    let context = {
        let mut context = context;
        if std::env::var("SPHYRNA_ACCEPTANCE_BACKGROUND").as_deref() == Ok("1") {
            for window in &mut context.config_mut().app.windows {
                window.visible = false;
                window.focus = false;
            }
        }
        context
    };
    let app = builder
        .build(context)
        .inspect_err(|_| {
            if let Some(log) = startup_errors.get() {
                log.record(LocalError::HostStartup);
                let _ = log.flush();
            }
        })
        .expect("build Sphyrna");
    let shutting_down = Arc::new(AtomicBool::new(false));
    let reaped = Arc::new(AtomicBool::new(false));
    app.run(move |app, event| {
        if let tauri::RunEvent::ExitRequested { api, .. } = event
            && !reaped.load(Ordering::SeqCst)
        {
            api.prevent_exit();
            if !shutting_down.swap(true, Ordering::SeqCst) {
                let app = app.clone();
                let engine = app.state::<Engine>().inner().clone();
                let reaped = reaped.clone();
                let errors = app.state::<Option<ErrorLog>>().inner().clone();
                tauri::async_runtime::spawn(async move {
                    if !engine.shutdown_within(SHUTDOWN_LIMIT).await
                        && let Some(log) = &errors
                    {
                        log.record(LocalError::HostOperation);
                    }
                    #[cfg(feature = "measure")]
                    let _ =
                        tauri::async_runtime::spawn_blocking(sphyrna_engine::measurement::finish)
                            .await;
                    if let Some(log) = errors {
                        let _ = tauri::async_runtime::spawn_blocking(move || log.flush()).await;
                    }
                    reaped.store(true, Ordering::SeqCst);
                    app.exit(0);
                });
            }
        }
    });
}
