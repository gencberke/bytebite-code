//! Test-only acceptance wiring: scripted provider choice, the isolated data
//! directory, control files, the renderer pause, the Quit command, the WebDriver
//! plugin, window visibility and WebContent attribution. Ordinary builds get the
//! no-op versions below and carry none of it.

#[cfg(feature = "acceptance")]
pub(crate) use enabled::*;

#[cfg(not(feature = "acceptance"))]
pub(crate) use disabled::*;

// Native tests can close a hidden acceptance window without sending keyboard input.
#[cfg(feature = "acceptance")]
#[tauri::command]
pub(crate) fn quit_app(app: tauri::AppHandle) {
    app.exit(0);
}

#[cfg(not(feature = "acceptance"))]
mod disabled {
    use sphyrna_contracts::ProviderDriver;
    use sphyrna_engine::ProviderRegistry;
    use sphyrna_provider::Provider;
    use std::{
        path::{Path, PathBuf},
        sync::Arc,
    };

    pub(crate) const ENABLED: bool = false;

    pub(crate) fn install_panic_hook() {}

    pub(crate) fn providers(
        _workspace: &Path,
    ) -> Option<(Arc<dyn Provider>, ProviderRegistry, PathBuf)> {
        None
    }

    pub(crate) fn scripted_executable(_driver: &ProviderDriver) -> Option<PathBuf> {
        None
    }

    pub(crate) fn data_directory() -> Option<Result<PathBuf, String>> {
        None
    }

    pub(crate) fn record_host_started() {}

    pub(crate) async fn pause_renderer_events() {}

    pub(crate) fn record_renderer_resync(_dropped: u64) {}

    #[cfg(target_os = "macos")]
    pub(crate) fn record_quit_menu() {}

    #[cfg(target_os = "macos")]
    pub(crate) fn record_terminate_request() {}

    pub(crate) fn configure_builder(
        builder: tauri::Builder<tauri::Wry>,
    ) -> tauri::Builder<tauri::Wry> {
        builder
    }

    pub(crate) fn configure_context(
        context: tauri::Context<tauri::Wry>,
    ) -> tauri::Context<tauri::Wry> {
        context
    }
}

#[cfg(feature = "acceptance")]
mod enabled {
    use sphyrna_antigravity::AntigravityProvider;
    use sphyrna_claude::ClaudeProvider;
    use sphyrna_codex::{CodexProvider, ExecutableSearch};
    use sphyrna_contracts::ProviderDriver;
    use sphyrna_engine::ProviderRegistry;
    use sphyrna_provider::Provider;
    use sphyrna_provider_test_support::ProcessProvider;
    use std::{
        path::{Path, PathBuf},
        sync::Arc,
    };

    pub(crate) const ENABLED: bool = true;

    #[cfg(target_os = "macos")]
    pub(crate) fn record_window_opacity(opaque: bool) {
        if let Some(dir) = control_dir() {
            // Record each backing application before publishing its latest state.
            use std::io::Write;
            if let Ok(mut log) = std::fs::OpenOptions::new()
                .create(true)
                .append(true)
                .open(dir.join("window-backing-history"))
            {
                let _ = writeln!(log, "{opaque}");
            }
            let _ = std::fs::write(dir.join("window-opaque"), opaque.to_string());
        }
    }

    #[cfg(target_os = "macos")]
    pub(crate) fn record_window_shadow(shadow: bool) {
        if let Some(dir) = control_dir() {
            let _ = std::fs::write(dir.join("window-shadow"), shadow.to_string());
        }
    }

    fn control_dir() -> Option<PathBuf> {
        std::env::var_os("SPHYRNA_CONTROL_DIR").map(PathBuf::from)
    }

    /// Consume a one-shot test marker after the engine committed an accepted Send.
    pub(crate) fn send_reply() -> Result<(), String> {
        if let Some(dir) = control_dir() {
            match std::fs::remove_file(dir.join("drop-send-reply")) {
                Ok(()) => return Err("The Send reply was lost.".into()),
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
                Err(error) => return Err(error.to_string()),
            }
        }
        Ok(())
    }

    pub(crate) fn install_panic_hook() {
        if let Some(dir) = control_dir() {
            let default_hook = std::panic::take_hook();
            std::panic::set_hook(Box::new(move |info| {
                let _ = std::fs::write(dir.join("host-panic.txt"), info.to_string());
                default_hook(info);
            }));
        }
    }

    /// The scripted primary provider, its registry and the acceptance workspace.
    pub(crate) fn providers(
        workspace: &Path,
    ) -> Option<(Arc<dyn Provider>, ProviderRegistry, PathBuf)> {
        let provider: Arc<dyn Provider>;
        let workspace = {
            if std::env::var("SPHYRNA_TEST_DRIVER").as_deref() == Ok("fake") {
                let executable = std::env::current_exe()
                    .expect("app executable")
                    .parent()
                    .unwrap()
                    .join("sphyrna-fake-provider");
                let mut fake = ProcessProvider::new(executable);
                fake.scenario =
                    std::env::var("SPHYRNA_SCENARIO").unwrap_or_else(|_| "success".into());
                fake.control_dir = control_dir();
                provider = Arc::new(fake);
            } else if std::env::var("SPHYRNA_TEST_DRIVER").as_deref() == Ok("claude") {
                let executable = std::env::var_os("SPHYRNA_CLAUDE_EXECUTABLE")
                    .map(PathBuf::from)
                    .expect("Claude acceptance requires an explicit scripted executable");
                provider = Arc::new(ClaudeProvider::new(executable));
            } else {
                let mut codex =
                    if let Some(executable) = std::env::var_os("SPHYRNA_CODEX_EXECUTABLE") {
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
                .unwrap_or_else(|| workspace.to_path_buf())
        };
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
        if let Some(executable) = std::env::var_os("SPHYRNA_ANTIGRAVITY_EXECUTABLE") {
            providers
                .register(
                    "antigravity",
                    Arc::new(AntigravityProvider::new(PathBuf::from(executable))),
                )
                .expect("Antigravity acceptance provider");
        }
        Some((provider, providers, workspace))
    }

    /// Acceptance runs use only the scripted driver selected by the host harness.
    pub(crate) fn scripted_executable(driver: &ProviderDriver) -> Option<PathBuf> {
        let key = match driver {
            ProviderDriver::Codex => "SPHYRNA_CODEX_EXECUTABLE",
            ProviderDriver::Claude => "SPHYRNA_CLAUDE_EXECUTABLE",
        };
        Some(std::env::var_os(key).map(PathBuf::from).unwrap_or_default())
    }

    pub(crate) fn data_directory() -> Option<Result<PathBuf, String>> {
        Some(
            std::env::var_os("SPHYRNA_DATA_DIR")
                .map(PathBuf::from)
                .ok_or_else(|| {
                    "Acceptance build requires an isolated SPHYRNA_DATA_DIR".to_string()
                }),
        )
    }

    pub(crate) fn record_host_started() {
        if let Some(dir) = control_dir() {
            let _ = std::fs::write(
                dir.join("host.json"),
                format!("{{\"pid\":{}}}", std::process::id()),
            );
        }
    }

    /// Acceptance delays the real receiver; overflowing the actual engine
    /// broadcast exercises the same Lagged path as a stalled renderer.
    pub(crate) async fn pause_renderer_events() {
        if let Some(dir) = control_dir() {
            let pause = dir.join("pause-renderer-events");
            if pause.exists() {
                let _ = std::fs::write(dir.join("renderer-paused"), "paused\n");
                while pause.exists() {
                    tokio::time::sleep(std::time::Duration::from_millis(10)).await;
                }
            }
        }
    }

    pub(crate) fn record_renderer_resync(dropped: u64) {
        if let Some(dir) = control_dir() {
            use std::io::Write;
            if let Ok(mut file) = std::fs::OpenOptions::new()
                .create(true)
                .append(true)
                .open(dir.join("renderer-resync.jsonl"))
            {
                let _ = writeln!(
                    file,
                    "{{\"kind\":\"resyncRequired\",\"dropped\":{dropped}}}"
                );
            }
        }
    }

    #[cfg(target_os = "macos")]
    pub(crate) fn record_quit_menu() {
        if let Some(dir) = control_dir() {
            let _ = std::fs::write(dir.join("quit-menu-pid"), std::process::id().to_string());
        }
    }

    /// AppKit's terminate (Dock Quit, a quit Apple event) reached the awaited shutdown.
    #[cfg(target_os = "macos")]
    pub(crate) fn record_terminate_request() {
        if let Some(dir) = control_dir() {
            let _ = std::fs::write(
                dir.join("terminate-request-pid"),
                std::process::id().to_string(),
            );
        }
    }

    pub(crate) fn configure_builder(
        builder: tauri::Builder<tauri::Wry>,
    ) -> tauri::Builder<tauri::Wry> {
        let builder = builder.plugin(tauri_plugin_wdio_webdriver::init());
        #[cfg(target_os = "macos")]
        let builder = if background() {
            builder.activate_ignoring_other_apps(false)
        } else {
            builder
        };
        #[cfg(target_os = "macos")]
        let builder = builder.on_page_load(|view, payload| {
            if matches!(payload.event(), tauri::webview::PageLoadEvent::Finished) {
                record_webcontent_process(view);
            }
        });
        builder
    }

    pub(crate) fn configure_context(
        mut context: tauri::Context<tauri::Wry>,
    ) -> tauri::Context<tauri::Wry> {
        if background() {
            for window in &mut context.config_mut().app.windows {
                window.visible = false;
                window.focus = false;
            }
        }
        context
    }

    fn background() -> bool {
        std::env::var("SPHYRNA_ACCEPTANCE_BACKGROUND").as_deref() == Ok("1")
    }

    // Read-only process attribution for the native acceptance resource sampler.
    // WKWebView has no public renderer PID getter on this SDK; validate the local
    // private method signature and keep all access out of ordinary builds.
    #[cfg(target_os = "macos")]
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
            if let Some(dir) = control_dir() {
                let host = std::process::id();
                let valid = pid > 0 && pid as u32 != host;
                let _ = std::fs::write(
                    dir.join("renderer-process.json"),
                    format!("{{\"host\":{host},\"webContent\":{pid},\"valid\":{valid}}}"),
                );
            }
        });
    }
}
