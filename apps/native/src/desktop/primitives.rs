use super::*;

pub(super) fn row() -> Div {
    div().flex().items_center().min_w_0()
}
pub(super) fn column() -> Div {
    div().flex().flex_col().min_w_0()
}
pub(super) fn fill() -> Div {
    div().flex_1().min_w_0()
}
pub(super) fn mark(name: &'static str, size: f32, color: Hsla) -> Svg {
    svg()
        .path(format!("icons/{name}.svg"))
        .size(px(size))
        .flex_shrink_0()
        .text_color(color)
}

pub(super) fn caption(text: impl Into<SharedString>, p: Palette) -> Div {
    div()
        .text_size(px((p.ui_size - 2.).max(10.)))
        .text_color(p.muted)
        .child(text.into())
}

pub(super) fn action(
    name: impl Into<SharedString>,
    label: impl Into<SharedString>,
    p: Palette,
    cx: &Cx,
    handler: impl Fn(&mut Desktop, &mut Window, &mut Cx) + 'static,
) -> Stateful<Div> {
    let name: SharedString = name.into();
    #[cfg(feature = "driver")]
    let target = acceptance::action_target(&name, cx);
    #[cfg(feature = "driver")]
    let context = if name.starts_with("tab-actions-") {
        Some("DriverTabMenu")
    } else if name == "toggle-sidebar" {
        Some("DriverSidebarToggle")
    } else {
        match name.as_ref() {
            "session-rename" => Some("DriverRename"),
            "session-pin" => Some("DriverPin"),
            "session-delete" => Some("DriverDelete"),
            "attachment-escape" => Some("DriverAttachmentClose"),
            "attachment-+" => Some("DriverAttachmentZoomIn"),
            "copy-attachment" => Some("DriverAttachmentCopy"),
            "retry-attachment" => Some("DriverAttachmentRetry"),
            _ => None,
        }
    };
    row()
        .id(name)
        .map(|button| {
            #[cfg(feature = "driver")]
            let button = button
                .children(target)
                .when_some(context, |button, context| button.key_context(context));
            button
        })
        .role(Role::Button)
        .aria_label(label.into())
        .tab_index(0)
        .cursor_pointer()
        .rounded(px(7.))
        .gap(px(6.))
        .h(px(28.))
        .flex_shrink_0()
        .hover(move |style| style.bg(p.hover))
        .focus_visible(move |style| style.border_1().border_color(p.accent))
        // GPUI synthesizes one click after an unmodified Enter or Space
        // release on the same focused button. A second handler on key down
        // can submit twice or immediately close the menu it just opened.
        .on_click(cx.listener(move |this, _, window, cx| {
            cx.stop_propagation();
            handler(this, window, cx)
        }))
}

/// Anchor menus to the painted control, including when invoked by keyboard.
/// Only controls that actually open a menu carry this measurement.
pub(super) fn menu_action(
    name: impl Into<SharedString>,
    label: impl Into<SharedString>,
    p: Palette,
    cx: &Cx,
    handler: impl Fn(&mut Desktop, &mut Window, &mut Cx) + 'static,
) -> Stateful<Div> {
    let name = name.into();
    let trigger = name.clone();
    let bounds = std::rc::Rc::new(std::cell::Cell::new(Bounds::default()));
    let current = bounds.clone();
    let weak = cx.weak_entity();
    let open = std::rc::Rc::new(move |this: &mut Desktop, w: &mut Window, cx: &mut Cx| {
        handler(this, w, cx);
        if this.state(cx).popover.is_some() {
            this.window_state
                .update(cx, |state, _| state.menu_anchor = current.get());
            this.window_state
                .update(cx, |state, _| state.menu_trigger = Some(trigger.clone()));
        }
    });
    let click = open.clone();
    action(name.clone(), label, p, cx, move |this, w, cx| {
        click(this, w, cx)
    })
    .when(
        name.starts_with("tab-actions-") || name.starts_with("session-menu-"),
        |button| {
            button.on_key_down(cx.listener(move |this, event: &KeyDownEvent, w, cx| {
                if event.keystroke.key == "down"
                    && !event.is_held
                    && !event.keystroke.modifiers.modified()
                {
                    cx.stop_propagation();
                    w.prevent_default();
                    open(this, w, cx);
                }
            }))
        },
    )
    .relative()
    .child(
        canvas(
            |_, _, _| (),
            move |area, _, window, cx| {
                bounds.set(area);
                if weak
                    .read_with(cx, |this, _| {
                        this.state(cx).menu_trigger.as_ref() == Some(&name)
                            && this.state(cx).menu_anchor != area
                    })
                    .unwrap_or(false)
                {
                    window.defer(cx, move |_, cx| {
                        let _ = weak.update(cx, |this, cx| {
                            if this.state(cx).menu_trigger.as_ref() == Some(&name)
                                && this.state(cx).menu_anchor != area
                            {
                                this.window_state
                                    .update(cx, |state, _| state.menu_anchor = area);
                                cx.notify();
                            }
                        });
                    });
                }
            },
        )
        .absolute()
        .inset_0()
        .size_full(),
    )
}

pub(super) fn menu_icon(
    name: impl Into<SharedString>,
    label: impl Into<SharedString>,
    glyph: &'static str,
    p: Palette,
    cx: &Cx,
    handler: impl Fn(&mut Desktop, &mut Window, &mut Cx) + 'static,
) -> Stateful<Div> {
    let label = label.into();
    menu_glyph(name, label.clone(), glyph, p, cx, handler).tooltip(move |window, cx| {
        gpui_component::tooltip::Tooltip::new(label.clone()).build(window, cx)
    })
}

pub(super) fn menu_glyph(
    name: impl Into<SharedString>,
    label: impl Into<SharedString>,
    glyph: &'static str,
    p: Palette,
    cx: &Cx,
    handler: impl Fn(&mut Desktop, &mut Window, &mut Cx) + 'static,
) -> Stateful<Div> {
    menu_action(name, label, p, cx, handler)
        .w(px(28.))
        .justify_center()
        .text_color(p.muted)
        .child(mark(glyph, 16., p.muted))
}

pub(super) fn icon(
    name: impl Into<SharedString>,
    label: impl Into<SharedString>,
    glyph: &'static str,
    p: Palette,
    cx: &Cx,
    handler: impl Fn(&mut Desktop, &mut Window, &mut Cx) + 'static,
) -> Stateful<Div> {
    let label = label.into();
    action(name, label.clone(), p, cx, handler)
        .w(px(28.))
        .justify_center()
        .text_color(p.muted)
        .child(mark(glyph, 16., p.muted))
        .tooltip(move |window, cx| {
            gpui_component::tooltip::Tooltip::new(label.clone()).build(window, cx)
        })
}
pub(super) fn button(
    name: impl Into<SharedString>,
    label: impl Into<SharedString>,
    p: Palette,
    cx: &Cx,
    handler: impl Fn(&mut Desktop, &mut Window, &mut Cx) + 'static,
) -> Stateful<Div> {
    let text = label.into();
    action(name, text.clone(), p, cx, handler)
        .px(px(9.))
        .text_size(px(p.ui_size))
        .child(text)
}

pub(super) fn panel(p: Palette) -> Div {
    column()
        .p(px(6.))
        .bg(p.popover)
        .rounded(px(12.))
        .border_1()
        .border_color(p.border)
        .shadow(p.floating_shadow())
        .gap(px(2.))
        .text_color(p.foreground)
        .text_size(px(p.ui_size))
}

pub(super) fn menu_item(
    key: impl Into<SharedString>,
    label: impl Into<SharedString>,
    glyph: &'static str,
    p: Palette,
    cx: &Cx,
    handler: impl Fn(&mut Desktop, &mut Window, &mut Cx) + 'static,
) -> Stateful<Div> {
    let label = label.into();
    action(key, label.clone(), p, cx, move |this, window, cx| {
        let restore = this.state(cx).menu_return.clone();
        if !this.dismiss(cx) {
            return;
        }
        if let Some(focus) = restore.filter(|handle| handle.is_rendered(window)) {
            focus.focus(window, cx);
        }
        handler(this, window, cx);
        cx.notify();
    })
    .w_full()
    .px(px(8.))
    .h(px(30.))
    .gap(px(8.))
    .child(mark(glyph, 15., p.muted))
    .child(div().min_w_0().flex_1().truncate().child(label))
}

pub(super) fn separator(p: Palette) -> Div {
    div().h(px(1.)).bg(p.border).my(px(3.)).flex_shrink_0()
}

pub(super) fn shortcut(key: &str) -> String {
    if cfg!(target_os = "macos") {
        format!("⌘{key}")
    } else {
        format!("Ctrl+{key}")
    }
}

pub(super) fn folder(path: &str) -> String {
    path.trim_end_matches(['/', '\\'])
        .rsplit(['/', '\\'])
        .next()
        .filter(|v| !v.is_empty())
        .unwrap_or(path)
        .to_string()
}

pub(super) fn provider_label(provider: &str) -> &str {
    match provider {
        "codex" => "Codex",
        "claude" | "claude-code" => "Claude Code",
        "opencode" => "OpenCode",
        "antigravity" => "Antigravity",
        _ => provider,
    }
}
