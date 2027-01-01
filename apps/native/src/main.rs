//! The candidate owns a separate profile. The web client and the installed
//! beta never share a writable store with this process.
#![cfg_attr(all(not(debug_assertions), windows), windows_subsystem = "windows")]

// Keep the private product name literal for static menu and prompt labels.
// Registration, profile and activation identifiers have independent lifetimes.
macro_rules! native_app_name {
    () => {
        "ByteBite Code Native"
    };
}

const APP_NAME: &str = native_app_name!();
const QUIT_LABEL: &str = concat!("Quit ", native_app_name!());

mod desktop;
mod icons;
#[cfg(target_os = "macos")]
mod mac_quit;
mod preview;
#[cfg(not(feature = "driver"))]
mod startup;
use bytebite_code_native::{
    activity, awake, checkout, clipboard, commands, connection, extensions, history, host,
    inspector, links, media, message, motion, peer, preferences, remote, scene, search, theme,
    usage,
};

use desktop::Desktop;
use gpui::{
    App, AppContext, KeyBinding, Menu, MenuItem, TitlebarOptions, WindowDecorations, WindowOptions,
    actions, point, px, size,
};
use host::Host;
use std::{cell::RefCell, rc::Rc, sync::Arc, time::Duration};

actions!(
    bytebite,
    [
        Quit,
        HideApplication,
        HideOthers,
        ShowAll,
        NewSession,
        ToggleSidebar,
        Search,
        CloseTab,
        Settings,
        Find,
        TogglePanel,
        Split,
        NextTab,
        PreviousTab,
        NewTab,
        PreviousSession,
        NextSession,
        Waiting,
        Back,
        Forward,
        ProjectsView,
        ActivityView,
        KeyboardShortcuts,
        Minimize,
        Zoom,
        ToggleFullScreen,
        About
    ]
);

fn keybindings(cx: &mut App) {
    macro_rules! shortcut {
        ($key:literal) => {
            if cfg!(target_os = "macos") {
                concat!("cmd-", $key)
            } else {
                concat!("ctrl-", $key)
            }
        };
    }
    cx.bind_keys([
        KeyBinding::new(shortcut!("q"), Quit, None),
        KeyBinding::new(shortcut!("shift-v"), gpui_base::input::Paste, Some("Input")),
        KeyBinding::new(shortcut!("n"), NewSession, None),
        KeyBinding::new(shortcut!("t"), NewTab, None),
        KeyBinding::new(shortcut!("j"), Waiting, None),
        KeyBinding::new(shortcut!("/"), KeyboardShortcuts, None),
        KeyBinding::new(shortcut!("["), Back, None),
        KeyBinding::new(shortcut!("]"), Forward, None),
        KeyBinding::new(shortcut!("1"), ProjectsView, None),
        KeyBinding::new(shortcut!("2"), ActivityView, None),
        KeyBinding::new(shortcut!("up"), PreviousSession, None),
        KeyBinding::new(shortcut!("down"), NextSession, None),
        // Override GPUI's macOS move-to-start/end at the same input depth.
        // The handler propagates back to the editor whenever it owns the key.
        #[cfg(target_os = "macos")]
        KeyBinding::new("cmd-up", PreviousSession, Some("Input")),
        #[cfg(target_os = "macos")]
        KeyBinding::new("cmd-down", NextSession, Some("Input")),
        KeyBinding::new(shortcut!("b"), ToggleSidebar, None),
        KeyBinding::new(shortcut!("k"), Search, None),
        KeyBinding::new(shortcut!("f"), Find, None),
        KeyBinding::new(shortcut!("w"), CloseTab, None),
        KeyBinding::new(shortcut!(","), Settings, None),
        KeyBinding::new(shortcut!("shift-d"), TogglePanel, None),
        KeyBinding::new(shortcut!("\\"), Split, None),
        KeyBinding::new("ctrl-tab", NextTab, None),
        KeyBinding::new("ctrl-shift-tab", PreviousTab, None),
        // The root otherwise advances focus before a menu can handle Tab.
        KeyBinding::new("tab", gpui::NoAction, Some("SessionActions")),
        KeyBinding::new("shift-tab", gpui::NoAction, Some("SessionActions")),
    ]);
    let mut application = vec![
        MenuItem::action("Settings…", Settings),
        MenuItem::separator(),
    ];
    let mut edit = Vec::new();
    if cfg!(target_os = "macos") {
        use gpui::{OsAction, SystemMenuType};
        use gpui_base::input;
        cx.bind_keys([
            KeyBinding::new("cmd-h", HideApplication, None),
            KeyBinding::new("cmd-alt-h", HideOthers, None),
            KeyBinding::new("cmd-m", Minimize, None),
            KeyBinding::new("ctrl-cmd-f", ToggleFullScreen, None),
        ]);
        cx.on_action(|_: &HideApplication, cx| cx.hide());
        cx.on_action(|_: &HideOthers, cx| cx.hide_other_apps());
        cx.on_action(|_: &ShowAll, cx| cx.unhide_other_apps());
        #[cfg(target_os = "macos")]
        cx.on_action(|_: &About, _| mac_quit::show_about());
        fn front(cx: &mut App, act: fn(&mut gpui::Window)) {
            cx.defer(move |cx| {
                if let Some(window) = cx.active_window() {
                    let _ = window.update(cx, |_, window, _| act(window));
                }
            });
        }
        cx.on_action(|_: &Minimize, cx| front(cx, |window| window.minimize_window()));
        cx.on_action(|_: &Zoom, cx| front(cx, |window| window.zoom_window()));
        cx.on_action(|_: &ToggleFullScreen, cx| front(cx, |window| window.toggle_fullscreen()));
        application.insert(0, MenuItem::separator());
        application.insert(
            0,
            MenuItem::action(concat!("About ", native_app_name!()), About),
        );
        application.extend([
            MenuItem::os_submenu("Services", SystemMenuType::Services),
            MenuItem::separator(),
            MenuItem::action(concat!("Hide ", native_app_name!()), HideApplication),
            MenuItem::action("Hide Others", HideOthers),
            MenuItem::action("Show All", ShowAll),
            MenuItem::separator(),
        ]);
        // Let the first responder decide which actions are available.
        edit.extend([
            MenuItem::os_action("Undo", input::Undo, OsAction::Undo),
            MenuItem::os_action("Redo", input::Redo, OsAction::Redo),
            MenuItem::separator(),
            MenuItem::os_action("Cut", input::Cut, OsAction::Cut),
            MenuItem::os_action("Copy", input::Copy, OsAction::Copy),
            MenuItem::os_action("Paste", input::Paste, OsAction::Paste),
            MenuItem::os_action("Select All", input::SelectAll, OsAction::SelectAll),
            MenuItem::separator(),
        ]);
    }
    application.push(MenuItem::action(QUIT_LABEL, Quit));
    edit.extend([
        MenuItem::action("Search sessions", Search),
        MenuItem::action("Find in session", Find),
    ]);
    let mut menus = vec![
        Menu::new(APP_NAME).items(application),
        Menu::new("File").items([
            MenuItem::action("New session", NewSession),
            MenuItem::action("New tab", NewTab),
            MenuItem::action("Close tab", CloseTab),
        ]),
        Menu::new("Edit").items(edit),
        Menu::new("View").items([
            MenuItem::action("Toggle sidebar", ToggleSidebar),
            MenuItem::action("Toggle side panel", TogglePanel),
            MenuItem::action("Split view", Split),
            MenuItem::action("Keyboard shortcuts", KeyboardShortcuts),
            MenuItem::action("Next session that needs you", Waiting),
            MenuItem::action("Next tab", NextTab),
            MenuItem::action("Previous tab", PreviousTab),
        ]),
    ];
    if cfg!(target_os = "macos") {
        menus.push(Menu::new("Window").items([
            MenuItem::action("Minimize", Minimize),
            MenuItem::action("Zoom", Zoom),
            MenuItem::separator(),
            MenuItem::action("Toggle Full Screen", ToggleFullScreen),
        ]));
    }
    cx.set_menus(menus);
}

// Match the Linux desktop entry stem on Wayland and its StartupWMClass
// on X11. The profile directory is independent of the window identity.
const WINDOW_APP_ID: &str = if cfg!(target_os = "linux") {
    env!("CARGO_BIN_NAME")
} else {
    "dev.bytebite.code.native"
};

fn finish_quit(cx: &App) {
    #[cfg(target_os = "macos")]
    if mac_quit::permit() {
        return;
    }
    cx.quit();
}

// Match WebKit's antialiased text. GPUI reads AppleFontSmoothing once before
// rasterizing glyphs. Keep the override in this process's volatile domain.
#[cfg(target_os = "macos")]
fn configure_text_rendering() {
    use objc2_foundation::{
        NSArgumentDomain, NSMutableCopying, NSNumber, NSUserDefaults, ns_string,
    };

    let defaults = NSUserDefaults::standardUserDefaults();
    // SAFETY: Foundation exports this immutable NSString for the process lifetime.
    let domain = unsafe { NSArgumentDomain };
    let arguments = defaults.volatileDomainForName(domain).mutableCopy();
    arguments.insert(ns_string!("AppleFontSmoothing"), &NSNumber::new_i32(0));
    // SAFETY: The original defaults dictionary only gains an NSString/NSNumber pair.
    unsafe { defaults.setVolatileDomain_forName(&arguments, domain) };
}

/// glibc opens another memory arena for nearly every busy thread and seldom
/// returns what one has held. This limits only the running process. An
/// environment variable would also reach agents, terminals and editors.
#[cfg(all(target_os = "linux", target_env = "gnu"))]
fn limit_memory_arenas() {
    // A limit that the user launched the app with stays.
    if ["MALLOC_ARENA_MAX", "GLIBC_TUNABLES"]
        .iter()
        .any(|name| std::env::var_os(name).is_some())
    {
        return;
    }
    // SAFETY: mallopt only stores the limit.
    unsafe { libc::mallopt(libc::M_ARENA_MAX, 2) };
}

fn main() -> anyhow::Result<()> {
    // Keep the package identity in executable data through LTO and symbol stripping.
    #[cfg(not(debug_assertions))]
    #[cfg(not(any(feature = "driver", feature = "acceptance")))]
    std::hint::black_box(concat!(
        "BYTEBITE_CODE_EXECUTABLE_V1:",
        env!("CARGO_BIN_NAME"),
        ":",
        env!("CARGO_PKG_VERSION"),
        "\0"
    ));
    #[cfg(all(target_os = "linux", target_env = "gnu"))]
    limit_memory_arenas();
    bytebite_code_native::render_process::run_if_requested();
    #[cfg(target_os = "macos")]
    mac_quit::install()?;
    #[cfg(feature = "driver")]
    let plan = desktop::acceptance::Plan::from_args()?;
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .thread_name("bytebite-engine")
        .enable_all()
        .build()?;
    let _guard = runtime.enter();
    let opening = runtime
        .block_on(tokio::task::spawn_blocking(|| {
            let Some((host, messages)) =
                Host::open_or_activate(env!("BYTEBITE_CODE_NATIVE_REVISION"))?
            else {
                return Ok(None);
            };
            let stream = match host.connect() {
                Ok(stream) => stream,
                Err(error) => {
                    tokio::runtime::Handle::current().block_on(host.shutdown());
                    return Err(error);
                }
            };
            let remote = remote::Remote::new(&host);
            let layout = desktop::WindowLayout::load(&host.device_preferences());
            media::restore_volume(host.device_preferences());
            Ok::<_, String>(Some((Arc::new(host), messages, remote, stream, layout)))
        }))
        .map_err(anyhow::Error::from)
        .and_then(|result| result.map_err(anyhow::Error::msg));
    let (host, messages, remote, stream, layout) = match opening {
        Ok(Some(ready)) => ready,
        Ok(None) => return Ok(()),
        Err(error) => {
            #[cfg(not(feature = "driver"))]
            {
                // A failed launch has dropped its host. Do not keep the engine
                // runtime or any remaining tasks alive while the user reads.
                drop(_guard);
                runtime.shutdown_timeout(Duration::from_secs(1));
                #[cfg(target_os = "macos")]
                eprintln!("Could not open {APP_NAME}. {error}");
                startup::show_error();
            }
            return Err(error);
        }
    };
    #[cfg(target_os = "macos")]
    configure_text_rendering();
    let app = gpui_platform::application().with_assets(icons::DesktopIcons);
    bytebite_code_native::notifications::prepare_activation();
    let app_host = host.clone();
    let desktop_slot = Rc::new(RefCell::new(
        None::<(gpui::WeakEntity<Desktop>, gpui::AnyWindowHandle)>,
    ));
    let current = desktop_slot.clone();
    app.on_reopen(move |cx| {
        let target = current.borrow().clone();
        if let Some((desktop, handle)) = target {
            let _ = handle.update(cx, |_, window, cx| {
                let _ = desktop.update(cx, |this, cx| this.reopen(window, cx));
            });
        }
    });
    app.run(move |cx: &mut App| {
        #[cfg(feature = "driver")]
        if plan.is_some() && cx.graphical_environment().is_none() {
            tokio::runtime::Handle::current().block_on(app_host.shutdown());
            eprintln!("native_driver: headless");
            std::process::exit(2);
        }
        gpui_component::init(cx);
        clipboard::watch_shortcuts(cx);
        keybindings(cx);
        // Shutdown can arrive before a window opens.
        // Flush the live editor first, in the same synchronous callback:
        // GPUI gives the returned futures only 200 ms for cleanup.
        let quit_desktop = desktop_slot.clone();
        let quit_host = app_host.clone();
        cx.on_app_quit(move |cx| {
            if let Some((desktop, handle)) = quit_desktop.take() {
                let _ = handle.update(cx, |_, window, cx| {
                    let _ = desktop.update(cx, |this, cx| this.capture_frame(window, cx));
                });
                let _ = desktop.update(cx, |this, cx| this.prepare_for_quit(cx));
            }
            tokio::runtime::Handle::current().block_on(quit_host.shutdown());
            std::future::ready(())
        })
        .detach();
        cx.on_window_closed(|cx, _| {
            if cx.windows().is_empty() {
                finish_quit(cx);
            }
        })
        .detach();
        #[cfg(feature = "driver")]
        let background = plan.is_some()
            && std::env::var_os("BYTEBITE_CODE_NATIVE_BACKGROUND").as_deref() == Some("1".as_ref());
        #[cfg(not(feature = "driver"))]
        let background = false;
        let (display_id, bounds) = layout.placement(cx);
        let focus = !background;
        #[cfg(all(feature = "driver", windows))]
        let (display_id, bounds, focus) = match std::env::var("BYTEBITE_CODE_NATIVE_SECONDARY") {
            Ok(mode) if plan.is_some() => {
                let primary = cx.primary_display().expect("missing primary display");
                let Some(display) = cx.displays().into_iter().find(|d| d.id() != primary.id())
                else {
                    tokio::runtime::Handle::current().block_on(app_host.shutdown());
                    eprintln!("native_driver: secondary display unavailable");
                    std::process::exit(2);
                };
                let id = Some(display.id());
                // Keep the restored size so a relaunch still proves it.
                let bounds = gpui::WindowBounds::centered(id, bounds.get_bounds().size, cx);
                eprintln!(
                    "native_driver: secondary {:?}, {mode}",
                    display.visible_bounds()
                );
                (id, bounds, focus && mode == "focused")
            }
            _ => (display_id, bounds, focus),
        };
        let window_options = WindowOptions {
            show: !background,
            focus,
            app_id: Some(WINDOW_APP_ID.into()),
            display_id,
            window_bounds: Some(bounds),
            window_min_size: Some(size(px(800.), px(600.))),
            titlebar: Some(TitlebarOptions {
                title: Some(APP_NAME.into()),
                // Windows and Linux then leave the top row to `window_frame`.
                appears_transparent: true,
                traffic_light_position: Some(point(px(13.), px(11.))),
            }),
            // Otherwise macOS 27 holds each click on a tab or a control of the
            // title bar until it cannot be a double click.
            app_owns_titlebar_drag: cfg!(target_os = "macos"),
            window_decorations: cfg!(target_os = "linux").then_some(WindowDecorations::Client),
            ..Default::default()
        };
        let opening = cx.open_window(window_options, move |window, cx| {
            let desktop =
                cx.new(|cx| Desktop::new(app_host, messages, remote, stream, layout, window, cx));
            desktop_slot.replace(Some((desktop.downgrade(), window.window_handle())));
            #[cfg(target_os = "macos")]
            mac_quit::watch(&desktop, window, cx);
            #[cfg(feature = "driver")]
            if let Some(plan) = plan {
                plan.start(&desktop, window, cx);
            }
            let close = desktop.downgrade();
            window.on_window_should_close(cx, move |window, cx| {
                let _ = close.update(cx, |this, cx| this.request_close(false, window, cx));
                false
            });
            cx.new(|cx| Desktop::root(desktop, window, cx))
        });
        cx.spawn(async move |cx| match opening.await {
            Ok(window) => {
                let _ = window.update(cx, |_, window, cx| {
                    if focus {
                        cx.activate(true);
                        window.activate_window();
                    }
                    window.refresh();
                });
            }
            Err(error) => {
                eprintln!("Could not open {APP_NAME}. {error}");
                cx.update(|cx| finish_quit(cx));
            }
        })
        .detach();
    });
    runtime.block_on(host.shutdown());
    drop(_guard);
    #[cfg(target_os = "windows")]
    preview::PageHost::finish_cleanup();
    runtime.shutdown_timeout(Duration::from_secs(1));
    Ok(())
}
