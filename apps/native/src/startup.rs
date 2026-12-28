//! A failed launch has no Desktop. Never pass diagnostics, paths, or a
//! partially opened profile into this window.
use crate::{Quit, icons::DesktopIcons};
use gpui::{
    App, Bounds, Context, FocusHandle, FontWeight, KeyBinding, Menu, MenuItem, Role,
    TitlebarOptions, Window, WindowBounds, WindowOptions, div, prelude::*, px, size,
};
use gpui_component::{
    Root,
    button::{Button, ButtonVariants},
};

const TITLE: &str = "ByteBite Code Native couldn’t start";
const DETAIL: &str = "Check whether another copy is running. If the problem continues, keep your saved data in place and contact support.";

struct StartupError {
    close: FocusHandle,
}

impl Render for StartupError {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
            .id("startup-error")
            .role(Role::AlertDialog)
            .aria_label(TITLE)
            .aria_description(DETAIL)
            .size_full()
            .flex()
            .flex_col()
            .justify_center()
            .p_6()
            .gap_3()
            .child(
                div()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_size(px(18.))
                    .line_height(px(24.))
                    .child(TITLE),
            )
            .child(div().text_size(px(14.)).line_height(px(21.)).child(DETAIL))
            .child(
                div().flex().justify_end().pt_2().child(
                    Button::new("close-startup-error")
                        .primary()
                        .label("Close")
                        .accessibility_label("Close and quit ByteBite Code Native")
                        .track_focus(&self.close)
                        .on_click(|_, _, cx| cx.quit()),
                ),
            )
    }
}

pub(super) fn show_error() {
    let app = gpui_platform::application().with_assets(DesktopIcons);
    app.run(|cx: &mut App| {
        #[cfg(target_os = "linux")]
        if cx.graphical_environment().is_none() {
            cx.quit();
            return;
        }
        // NSApplication terminates the process itself, before main can
        // return its error. This isolated error UI owns no engine or store.
        #[cfg(target_os = "macos")]
        cx.on_app_quit(|_| async {
            std::process::exit(1);
        })
        .detach();
        gpui_component::init(cx);
        let shortcuts = if cfg!(target_os = "macos") {
            ["cmd-q", "cmd-w"]
        } else {
            ["ctrl-q", "ctrl-w"]
        };
        cx.bind_keys(
            shortcuts
                .into_iter()
                .chain(["escape", "enter", "space"])
                .map(|key| KeyBinding::new(key, Quit, None)),
        );
        cx.on_action(|_: &Quit, cx| cx.quit());
        cx.set_menus([Menu::new("ByteBite Code Native")
            .items([MenuItem::action("Quit ByteBite Code Native", Quit)])]);
        cx.on_window_closed(|cx, _| cx.quit()).detach();
        let bounds = Bounds::centered(None, size(px(472.), px(236.)), cx);
        let options = WindowOptions {
            app_id: Some("dev.bytebite.code.native".into()),
            window_bounds: Some(WindowBounds::Windowed(bounds)),
            window_min_size: Some(size(px(440.), px(220.))),
            titlebar: Some(TitlebarOptions {
                title: Some("ByteBite Code Native".into()),
                appears_transparent: false,
                traffic_light_position: None,
            }),
            ..Default::default()
        };
        let opening = cx.open_window(options, |window, cx| {
            gpui_component::Theme::change(window.appearance(), Some(window), cx);
            let close = cx.focus_handle();
            window.focus(&close, cx);
            let view = cx.new(|_| StartupError { close });
            cx.new(|cx| Root::new(view, window, cx))
        });
        cx.spawn(async move |cx| match opening.await {
            Ok(window) => {
                let _ = window.update(cx, |_, window, cx| {
                    cx.activate(true);
                    window.activate_window();
                    window.refresh();
                });
            }
            Err(_) => {
                let _ = cx.update(|cx| cx.quit());
            }
        })
        .detach();
    });
}
