//! Test-only acceptance wiring: scripted provider choice, the isolated data
//! directory, control files, the renderer pause, the Quit command, the WebDriver
//! plugin, window visibility, recorded notifications and WebContent attribution.
//! Ordinary builds get the no-op versions below and carry none of it.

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

/// Native tests click a recorded notification through the same path as a click in macOS (GEN-41).
#[cfg(feature = "acceptance")]
#[tauri::command]
pub(crate) fn click_notification(app: tauri::AppHandle, session_id: String) {
    crate::notifications::clicked(&app, session_id);
}

#[cfg(not(feature = "acceptance"))]
mod disabled {
    use bytebite_code_contracts::ProviderDriver;
    use bytebite_code_engine::ProviderRegistry;
    use bytebite_code_provider::Provider;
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

    pub(crate) fn record_audio_range(
        _method: &str,
        _range: Option<&str>,
        _status: u16,
        _bytes: usize,
        _size: Option<u64>,
    ) {
    }

    #[cfg(target_os = "macos")]
    pub(crate) fn record_quit_menu() {}

    #[cfg(target_os = "macos")]
    pub(crate) fn record_terminate_request() {}

    pub(crate) fn notification_sink() -> Option<Box<dyn crate::notifications::NotificationSink>> {
        None
    }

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
    use bytebite_code_antigravity::AntigravityProvider;
    use bytebite_code_claude::ClaudeProvider;
    use bytebite_code_codex::{CodexProvider, ExecutableSearch};
    use bytebite_code_contracts::ProviderDriver;
    use bytebite_code_engine::ProviderRegistry;
    use bytebite_code_opencode::OpenCodeProvider;
    use bytebite_code_provider::Provider;
    use bytebite_code_provider_test_support::ProcessProvider;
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

    pub(crate) fn record_audio_range(
        method: &str,
        range: Option<&str>,
        status: u16,
        bytes: usize,
        size: Option<u64>,
    ) {
        if let Some(dir) = control_dir() {
            use std::io::Write;
            if let Ok(mut log) = std::fs::OpenOptions::new()
                .create(true)
                .append(true)
                .open(dir.join("audio-ranges.log"))
            {
                let range = range.unwrap_or("-");
                let size = size.map(|s| s.to_string()).unwrap_or_else(|| "-".into());
                // Overlapping media requests must append one whole record.
                let line = format!("{method} {range} {status} {bytes} {size}\n");
                let _ = log.write_all(line.as_bytes());
            }
        }
    }

    fn control_dir() -> Option<PathBuf> {
        std::env::var_os("BYTEBITE_CODE_CONTROL_DIR").map(PathBuf::from)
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
            if std::env::var("BYTEBITE_CODE_TEST_DRIVER").as_deref() == Ok("fake") {
                let executable = std::env::current_exe()
                    .expect("app executable")
                    .parent()
                    .unwrap()
                    .join("bytebite-code-fake-provider");
                let mut fake = ProcessProvider::new(executable);
                fake.scenario =
                    std::env::var("BYTEBITE_CODE_SCENARIO").unwrap_or_else(|_| "success".into());
                fake.control_dir = control_dir();
                provider = Arc::new(fake);
            } else if std::env::var("BYTEBITE_CODE_TEST_DRIVER").as_deref() == Ok("claude") {
                let executable = std::env::var_os("BYTEBITE_CODE_CLAUDE_EXECUTABLE")
                    .map(PathBuf::from)
                    .expect("Claude acceptance requires an explicit scripted executable");
                provider = Arc::new(ClaudeProvider::new(executable));
            } else {
                let mut codex =
                    if let Some(executable) = std::env::var_os("BYTEBITE_CODE_CODEX_EXECUTABLE") {
                        CodexProvider::new(PathBuf::from(executable))
                    } else {
                        let search = std::env::var_os("BYTEBITE_CODE_CODEX_DISCOVERY_ROOT")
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
                codex.trace_dir =
                    std::env::var_os("BYTEBITE_CODE_CODEX_TRACE_DIR").map(PathBuf::from);
                provider = Arc::new(codex);
            }
            std::env::var_os("BYTEBITE_CODE_WORKSPACE")
                .map(PathBuf::from)
                .unwrap_or_else(|| workspace.to_path_buf())
        };
        let primary = if std::env::var("BYTEBITE_CODE_TEST_DRIVER").as_deref() == Ok("claude") {
            "claude"
        } else {
            "default"
        };
        let mut providers =
            ProviderRegistry::new(primary, provider.clone()).expect("acceptance provider");
        // Opt-in dual-provider acceptance follows the ordinary registry and picker.
        if primary != "claude"
            && let Some(executable) = std::env::var_os("BYTEBITE_CODE_CLAUDE_EXECUTABLE")
        {
            providers
                .register(
                    "claude",
                    Arc::new(ClaudeProvider::new(PathBuf::from(executable))),
                )
                .expect("Claude acceptance provider");
        }
        if let Some(executable) = std::env::var_os("BYTEBITE_CODE_ANTIGRAVITY_EXECUTABLE") {
            providers
                .register(
                    "antigravity",
                    Arc::new(AntigravityProvider::new(PathBuf::from(executable))),
                )
                .expect("Antigravity acceptance provider");
        }
        if let Some(executable) = std::env::var_os("BYTEBITE_CODE_OPENCODE_EXECUTABLE") {
            providers
                .register(
                    "opencode",
                    Arc::new(OpenCodeProvider::new(PathBuf::from(executable))),
                )
                .expect("OpenCode acceptance provider");
        }
        Some((provider, providers, workspace))
    }

    /// Acceptance runs use only the scripted driver selected by the host harness.
    pub(crate) fn scripted_executable(driver: &ProviderDriver) -> Option<PathBuf> {
        let key = match driver {
            ProviderDriver::Codex => "BYTEBITE_CODE_CODEX_EXECUTABLE",
            ProviderDriver::Claude => "BYTEBITE_CODE_CLAUDE_EXECUTABLE",
        };
        Some(std::env::var_os(key).map(PathBuf::from).unwrap_or_default())
    }

    pub(crate) fn data_directory() -> Option<Result<PathBuf, String>> {
        Some(
            std::env::var_os("BYTEBITE_CODE_DATA_DIR")
                .map(PathBuf::from)
                .ok_or_else(|| {
                    "Acceptance build requires an isolated BYTEBITE_CODE_DATA_DIR".to_string()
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

    /// Acceptance builds record what would be delivered instead of calling macOS, whose
    /// notification center needs an installed bundle (GEN-41). `notifications.json` in the control
    /// directory holds the permission, the requests made, every delivery, what is shown now and
    /// the Dock badge. `BYTEBITE_CODE_NOTIFICATION_PERMISSION` sets the starting permission (default
    /// not determined); asking grants it unless `BYTEBITE_CODE_NOTIFICATION_REQUEST` is `deny`.
    pub(crate) fn notification_sink() -> Option<Box<dyn crate::notifications::NotificationSink>> {
        use crate::notifications::Permission;
        let permission = match std::env::var("BYTEBITE_CODE_NOTIFICATION_PERMISSION").as_deref() {
            Ok("authorized") => Permission::Authorized,
            Ok("denied") => Permission::Denied,
            Ok("unavailable") => Permission::Unavailable,
            _ => Permission::NotDetermined,
        };
        let grant = if std::env::var("BYTEBITE_CODE_NOTIFICATION_REQUEST").as_deref() == Ok("deny")
        {
            Permission::Denied
        } else {
            Permission::Authorized
        };
        let sink = RecordingSink {
            file: control_dir().map(|dir| dir.join("notifications.json")),
            grant,
            record: std::sync::Mutex::new(NotificationRecord {
                permission,
                ..NotificationRecord::default()
            }),
        };
        sink.write(&sink.record.lock().unwrap());
        Some(Box::new(sink))
    }

    #[derive(serde::Serialize)]
    #[serde(rename_all = "camelCase")]
    struct NotificationRecord {
        permission: crate::notifications::Permission,
        requests: usize,
        delivered: Vec<crate::notifications::Notification>,
        shown: Vec<crate::notifications::Notification>,
        badge: usize,
    }

    impl Default for NotificationRecord {
        fn default() -> Self {
            Self {
                permission: crate::notifications::Permission::NotDetermined,
                requests: 0,
                delivered: Vec::new(),
                shown: Vec::new(),
                badge: 0,
            }
        }
    }

    struct RecordingSink {
        file: Option<PathBuf>,
        grant: crate::notifications::Permission,
        record: std::sync::Mutex<NotificationRecord>,
    }

    impl RecordingSink {
        fn write(&self, record: &NotificationRecord) {
            if let Some(file) = &self.file
                && let Ok(json) = serde_json::to_vec_pretty(record)
            {
                // Replace the file whole, so a reader never sees half of it.
                let partial = file.with_extension("json.partial");
                if std::fs::write(&partial, json).is_ok() {
                    let _ = std::fs::rename(partial, file);
                }
            }
        }

        fn update(&self, change: impl FnOnce(&mut NotificationRecord)) {
            if let Ok(mut record) = self.record.lock() {
                change(&mut record);
                self.write(&record);
            }
        }
    }

    impl crate::notifications::NotificationSink for RecordingSink {
        fn permission(&self) -> crate::notifications::Permission {
            self.record
                .lock()
                .map(|record| record.permission)
                .unwrap_or(crate::notifications::Permission::Unavailable)
        }

        fn request_permission(&self) -> crate::notifications::Permission {
            let mut answer = crate::notifications::Permission::Unavailable;
            self.update(|record| {
                record.requests += 1;
                if record.permission == crate::notifications::Permission::NotDetermined {
                    record.permission = self.grant;
                }
                answer = record.permission;
            });
            answer
        }

        fn show(&self, notification: &crate::notifications::Notification) -> Result<(), String> {
            self.update(|record| {
                record.delivered.push(notification.clone());
                record
                    .shown
                    .retain(|shown| shown.session_id != notification.session_id);
                record.shown.push(notification.clone());
            });
            Ok(())
        }

        fn remove(&self, session_ids: &[String]) {
            self.update(|record| {
                record
                    .shown
                    .retain(|shown| !session_ids.contains(&shown.session_id))
            });
        }

        fn remove_all(&self) {
            self.update(|record| record.shown.clear());
        }

        fn set_badge(&self, count: usize) {
            #[cfg(windows)]
            crate::notifications::windows::taskbar_count(count);
            self.update(|record| record.badge = count);
        }
    }

    pub(crate) fn configure_builder(
        builder: tauri::Builder<tauri::Wry>,
    ) -> tauri::Builder<tauri::Wry> {
        let mut builder = builder.plugin(tauri_plugin_wdio_webdriver::init());
        if let Ok(name) = std::env::var("BYTEBITE_CODE_ACCEPTANCE_LAYOUT") {
            let name = serde_json::to_string(&name).unwrap();
            builder = builder.plugin(
                tauri::plugin::Builder::<tauri::Wry>::new("acceptance-layout")
                    .js_init_script(format!("window.__BYTEBITE_CODE_LAYOUT__ = {name};"))
                    .build(),
            );
        }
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
        // Let a local acceptance run start on a chosen display from its first frame.
        #[cfg(windows)]
        if let Ok(origin) = std::env::var("BYTEBITE_CODE_ACCEPTANCE_ORIGIN")
            && let Some((x, y)) = origin.split_once(',')
            && let (Ok(x), Ok(y)) = (x.parse::<i32>(), y.parse::<i32>())
            && let Some(main) = context
                .config_mut()
                .app
                .windows
                .iter_mut()
                .find(|w| w.label == "main")
        {
            main.center = false;
            main.x = Some(x.into());
            main.y = Some(y.into());
        }
        if background() {
            for window in &mut context.config_mut().app.windows {
                window.visible = false;
                window.focus = false;
                window.focusable = false;
            }
        }
        context
    }

    fn background() -> bool {
        std::env::var("BYTEBITE_CODE_ACCEPTANCE_BACKGROUND").as_deref() == Ok("1")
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
