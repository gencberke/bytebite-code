use sphyrna_codex::{CodexProvider, ExecutableSearch};
use sphyrna_contracts::{Command, CommandReceipt, ConnectionEvent, DevelopmentContext, Snapshot};
use sphyrna_engine::Engine;
#[cfg(feature = "acceptance")]
use sphyrna_provider::ProcessProvider;
use sphyrna_provider::Provider;
use std::{
    path::PathBuf,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
};
use tauri::{Manager, State, ipc::Channel};

#[derive(Default)]
struct RendererConnection(Mutex<Option<tauri::async_runtime::JoinHandle<()>>>);

impl Drop for RendererConnection {
    fn drop(&mut self) {
        if let Some(task) = self.0.get_mut().unwrap().take() {
            task.abort();
        }
    }
}

#[tauri::command]
async fn dispatch(engine: State<'_, Engine>, command: Command) -> Result<CommandReceipt, String> {
    Ok(engine.dispatch(command))
}

#[tauri::command]
fn development_context(engine: State<'_, Engine>) -> DevelopmentContext {
    engine.context()
}

#[tauri::command]
fn connect(
    engine: State<'_, Engine>,
    connection: State<'_, RendererConnection>,
    on_event: Channel<ConnectionEvent>,
) -> Snapshot {
    let mut subscription = engine.subscribe();
    let task = tauri::async_runtime::spawn(async move {
        loop {
            match subscription.events.recv().await {
                Ok(event) => {
                    if on_event
                        .send(ConnectionEvent::Update(Box::new(event)))
                        .is_err()
                    {
                        break;
                    }
                }
                Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => {
                    let _ = on_event.send(ConnectionEvent::ResyncRequired);
                    break;
                }
                Err(_) => break,
            }
        }
    });
    // One renderer is in scope. Reconnect replaces its previous forwarding task.
    if let Some(previous) = connection.0.lock().unwrap().replace(task) {
        previous.abort();
    }
    subscription.snapshot
}

#[tauri::command]
fn quit_app(app: tauri::AppHandle) {
    app.exit(0);
}

fn main() {
    #[cfg(feature = "acceptance")]
    if let Some(dir) = std::env::var_os("SPHYRNA_CONTROL_DIR") {
        let default_hook = std::panic::take_hook();
        std::panic::set_hook(Box::new(move |info| {
            let _ = std::fs::write(PathBuf::from(&dir).join("host-panic.txt"), info.to_string());
            default_hook(info);
        }));
    }
    let workspace: PathBuf = std::env::temp_dir().join("sphyrna-development");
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
    // Test scenario selection and gates are deliberately unavailable to ordinary builds.
    let _ = std::fs::create_dir_all(&workspace);
    let builder = tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .setup(move |app| {
            #[cfg(not(feature = "acceptance"))]
            let directory = app.path().app_local_data_dir().map_err(|e| e.to_string());
            #[cfg(feature = "acceptance")]
            let directory = std::env::var_os("SPHYRNA_DATA_DIR")
                .map(PathBuf::from)
                .ok_or_else(|| {
                    "Acceptance build requires an isolated SPHYRNA_DATA_DIR".to_string()
                });
            let engine = match directory {
                Ok(directory) => Engine::open(workspace.clone(), provider.clone(), directory),
                Err(error) => Engine::unavailable(
                    workspace.clone(),
                    provider.clone(),
                    "Application local data directory".into(),
                    error,
                ),
            };
            app.manage(engine);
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
            dispatch,
            development_context,
            connect,
            quit_app
        ]);
    #[cfg(feature = "acceptance")]
    let builder = builder.plugin(tauri_plugin_wdio_webdriver::init());
    let app = builder
        .build(tauri::generate_context!())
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
                tauri::async_runtime::spawn(async move {
                    engine.shutdown().await;
                    reaped.store(true, Ordering::SeqCst);
                    app.exit(0);
                });
            }
        }
    });
}
