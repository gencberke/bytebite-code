//! Static reference for the window bindings in main.rs and the local message box.
//! Opening help must never probe a provider or invoke an action to learn its label.
use super::*;

const TITLE: &str = "Keyboard shortcuts";
const MAC: bool = cfg!(target_os = "macos");
const MOD: &str = if MAC { "⌘" } else { "Ctrl" };
const SHIFT: &str = if MAC { "⇧" } else { "Shift" };
const UP: &str = if MAC { "↑" } else { "Up" };
const DOWN: &str = if MAC { "↓" } else { "Down" };
const CHANGES: &[&str] = if MAC {
    &[SHIFT, MOD, "D"]
} else {
    &[MOD, SHIFT, "D"]
};

fn group(
    title: &'static str,
    rows: &[(&'static str, &[&'static str])],
    p: Palette,
) -> Stateful<Div> {
    let mut group = column()
        .id(title)
        .role(Role::Group)
        .aria_label(title)
        .flex_none()
        .child(caption(title, p).font_weight(FontWeight::MEDIUM).pb(px(4.)));
    for &(label, keys) in rows {
        let caps = row()
            .flex_none()
            .gap(px(2.))
            .children(keys.iter().map(|&key| {
                caption(key, p)
                    .flex()
                    .items_center()
                    .justify_center()
                    .min_w(px(20.))
                    .min_h(px(20.))
                    .px(px(4.))
                    .rounded(px(4.))
                    .border_1()
                    .border_color(p.border)
                    .bg(p.panel)
                    .font_weight(FontWeight::MEDIUM)
            }));
        group = group.child(
            row()
                .min_h(px(32.))
                .gap(px(12.))
                .child(fill().child(label))
                .child(caps),
        );
    }
    group
}

fn sections(wide: bool, p: Palette) -> Div {
    let go = group(
        "Go to",
        &[
            ("Search and actions", &[MOD, "K"]),
            ("Next session that needs you", &[MOD, "J"]),
            ("Previous session", &[MOD, UP]),
            ("Next session", &[MOD, DOWN]),
            ("Back", &[MOD, "["]),
            ("Forward", &[MOD, "]"]),
        ],
        p,
    );
    let sessions = group(
        "Sessions",
        &[
            ("New session", &[MOD, "N"]),
            ("New tab", &[MOD, "T"]),
            ("Close tab", &[MOD, "W"]),
            ("Find in session", &[MOD, "F"]),
            ("Toggle changes", CHANGES),
        ],
        p,
    );
    let window = group(
        "Window",
        &[
            ("Toggle sidebar", &[MOD, "B"]),
            ("Projects view", &[MOD, "1"]),
            ("Activity view", &[MOD, "2"]),
            ("Settings", &[MOD, ","]),
            ("Keyboard shortcuts", &[MOD, "/"]),
            ("Split view", &[MOD, "\\"]),
            ("Quit", &[MOD, "Q"]),
        ],
        p,
    );
    let composer = group(
        "Message box",
        &[
            ("Send", &["↵"]),
            ("New line", &[SHIFT, "↵"]),
            ("Queue or steer instead", &[MOD, "↵"]),
            ("Stop the running turn", &["Esc", "Esc"]),
            ("Commands and skills", &["/"]),
            ("Bring back the last turn’s message", &[UP]),
            ("Mention a file", &["@"]),
        ],
        p,
    );
    let left = column().gap(px(24.)).child(go).child(sessions);
    let right = column().gap(px(24.)).child(window).child(composer);
    if wide {
        row()
            .items_start()
            .gap(px(32.))
            .child(left.flex_1())
            .child(right.flex_1())
    } else {
        column().gap(px(24.)).child(left).child(right)
    }
}

pub(super) fn overview(p: Palette, window: &mut Window, cx: &mut Cx) -> Div {
    let size = window.viewport_size();
    let width = (size.width.as_f32() - 32.).clamp(1., 672.);
    let height = (size.height.as_f32() - 64.).max(1.);
    let state = window.use_keyed_state("shortcut-overview", cx, |w, cx| {
        let focus = cx.focus_handle();
        focus.focus(w, cx);
        (focus, cx.focus_handle(), ScrollHandle::new())
    });
    let (focus, close, scroll) = state.read(cx).clone();
    let header = row()
        .flex_none()
        .gap(px(12.))
        .child(
            fill()
                .id("shortcuts-heading")
                .role(Role::Heading)
                .aria_level(1)
                .aria_label(TITLE)
                .font_weight(FontWeight::MEDIUM)
                .text_size(px(p.ui_size + 2.))
                .child(TITLE),
        )
        .child(
            icon("shortcuts-close", "Close", "x", p, cx, |this, w, cx| {
                this.dismiss_menu(w, cx);
            })
            .track_focus(&close),
        );
    let body = column()
        .id("shortcut-list")
        .min_h_0()
        .overflow_y_scroll()
        .track_scroll(&scroll)
        .child(sections(width >= 640., p).flex_none());
    let panel = panel(p)
        .id("keyboard-shortcuts")
        .role(Role::Region)
        .aria_label(TITLE)
        .w(px(width))
        .max_h(px(height))
        .p(px(20.))
        .gap(px(16.))
        .track_focus(&focus)
        .focus_visible(move |style| style.border_color(p.ring))
        // Reuse the window's Tab override. The root would otherwise move
        // focus into the workspace before this region receives the key.
        .key_context("SessionActions")
        .on_key_down(cx.listener(move |_, event: &KeyDownEvent, w, cx| {
            let key = &event.keystroke;
            if key.key == "tab"
                && !key.modifiers.control
                && !key.modifiers.platform
                && !key.modifiers.alt
            {
                w.prevent_default();
                cx.stop_propagation();
                if close.is_focused(w) {
                    focus.focus(w, cx);
                } else {
                    close.focus(w, cx);
                }
                return;
            }
            if key.modifiers.modified() {
                return;
            }
            let offset = scroll.offset();
            let next = bytebite_code_native::reading::scroll_target(
                &key.key,
                offset,
                scroll.max_offset(),
                scroll.bounds().size.height,
            );
            if next != offset {
                scroll.set_offset(next);
                cx.stop_propagation();
                cx.notify();
            }
        }))
        .child(header)
        .child(body)
        .occlude();
    div()
        .absolute()
        .inset_0()
        .flex()
        .items_center()
        .justify_center()
        .child(bytebite_code_native::motion::dialog(
            "shortcut-dialog",
            panel,
            p.motion,
            cx,
        ))
}
