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

pub(super) fn action<V: 'static>(
    name: impl Into<SharedString>,
    label: impl Into<SharedString>,
    p: Palette,
    cx: &Context<V>,
    handler: impl Fn(&mut V, &mut Window, &mut Context<V>) + 'static,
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
        .cursor_default()
        .rounded(px(7.))
        .gap(px(6.))
        .h(px(28.))
        .flex_shrink_0()
        .hover(move |style| style.bg(p.hover))
        .active(move |style| style.bg(p.pressed))
        .focus_visible(move |style| style.shadow(p.focus_ring()))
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
pub(super) fn menu_action<V: MenuHost>(
    name: impl Into<SharedString>,
    label: impl Into<SharedString>,
    p: Palette,
    cx: &Context<V>,
    handler: impl Fn(&mut V, &mut Window, &mut Context<V>) + 'static,
) -> Stateful<Div> {
    let name = name.into();
    let trigger = name.clone();
    let bounds = std::rc::Rc::new(std::cell::Cell::new(Bounds::default()));
    let current = bounds.clone();
    let weak = cx.weak_entity();
    let open = std::rc::Rc::new(move |this: &mut V, w: &mut Window, cx: &mut Context<V>| {
        handler(this, w, cx);
        this.anchor(current.get(), trigger.clone(), cx);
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
                        this.menu_state().read(cx).menu_trigger.as_ref() == Some(&name)
                            && this.menu_state().read(cx).menu_anchor != area
                    })
                    .unwrap_or(false)
                {
                    window.defer(cx, move |_, cx| {
                        let _ = weak.update(cx, |this, cx| {
                            if this.menu_state().read(cx).menu_trigger.as_ref() == Some(&name)
                                && this.menu_state().read(cx).menu_anchor != area
                            {
                                this.menu_state()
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

pub(super) fn menu_icon<V: MenuHost>(
    name: impl Into<SharedString>,
    label: impl Into<SharedString>,
    glyph: &'static str,
    p: Palette,
    cx: &Context<V>,
    handler: impl Fn(&mut V, &mut Window, &mut Context<V>) + 'static,
) -> Stateful<Div> {
    let label = label.into();
    menu_glyph(name, label.clone(), glyph, p, cx, handler).tooltip(move |window, cx| {
        bytebite_code_native::tooltip::Tooltip::new(label.clone()).build(window, cx)
    })
}

pub(super) fn menu_glyph<V: MenuHost>(
    name: impl Into<SharedString>,
    label: impl Into<SharedString>,
    glyph: &'static str,
    p: Palette,
    cx: &Context<V>,
    handler: impl Fn(&mut V, &mut Window, &mut Context<V>) + 'static,
) -> Stateful<Div> {
    menu_action(name, label, p, cx, handler)
        .w(px(28.))
        .justify_center()
        .text_color(p.muted)
        .child(mark(glyph, 16., p.muted))
}

pub(super) fn icon<V: 'static>(
    name: impl Into<SharedString>,
    label: impl Into<SharedString>,
    glyph: &'static str,
    p: Palette,
    cx: &Context<V>,
    handler: impl Fn(&mut V, &mut Window, &mut Context<V>) + 'static,
) -> Stateful<Div> {
    let label = label.into();
    action(name, label.clone(), p, cx, handler)
        .w(px(28.))
        .justify_center()
        .text_color(p.muted)
        .child(mark(glyph, 16., p.muted))
        .tooltip(move |window, cx| {
            bytebite_code_native::tooltip::Tooltip::new(label.clone()).build(window, cx)
        })
}

pub(super) fn shortcut_keys(key: &'static str, cx: &App) -> gpui_component::kbd::Kbd {
    gpui_component::kbd::Kbd::new(Keystroke {
        modifiers: Modifiers::secondary_key(cx),
        key: key.into(),
        key_char: None,
    })
}

/// An icon whose tooltip also names its shortcut.
pub(super) fn icon_with_shortcut<V: 'static>(
    (name, label, glyph): (&'static str, &'static str, &'static str),
    key: &'static str,
    p: Palette,
    cx: &Context<V>,
    handler: impl Fn(&mut V, &mut Window, &mut Context<V>) + 'static,
) -> Stateful<Div> {
    let keys = shortcut_keys(key, cx);
    action(name, label, p, cx, handler)
        .w(px(28.))
        .justify_center()
        .text_color(p.muted)
        .child(mark(glyph, 16., p.muted))
        .tooltip(move |window, cx| {
            bytebite_code_native::tooltip::Tooltip::new(label)
                .key_binding(Some(keys.clone()))
                .build(window, cx)
        })
}

/// For a control inside a row that shows the pointer itself.
pub(super) fn within_row(p: Palette) -> Palette {
    Palette {
        hover: transparent_black(),
        pressed: transparent_black(),
        ..p
    }
}

pub(super) fn button<V: 'static>(
    name: impl Into<SharedString>,
    label: impl Into<SharedString>,
    p: Palette,
    cx: &Context<V>,
    handler: impl Fn(&mut V, &mut Window, &mut Context<V>) + 'static,
) -> Stateful<Div> {
    let text = label.into();
    action(name, text.clone(), p, cx, handler)
        .px(px(9.))
        .text_size(px(p.ui_size))
        .child(text)
}

pub(super) fn confirmation(p: Palette) -> Div {
    panel(p)
        .w(px(448.))
        .p(px(24.))
        .rounded(px(16.))
        .gap(px(16.))
}

pub(super) fn destructive(button: Stateful<Div>, p: Palette) -> Stateful<Div> {
    button
        .bg(p.danger)
        .text_color(gpui::rgb(if p.dark { 0x450a0a } else { 0xffffff }))
        .hover(move |s| s.bg(p.danger.opacity(0.9)))
        .active(move |s| s.bg(p.danger.opacity(0.8)))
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

pub(super) fn menu_item<V: MenuItems>(
    key: impl Into<SharedString>,
    label: impl Into<SharedString>,
    glyph: &'static str,
    p: Palette,
    cx: &Context<V>,
    handler: impl Fn(&mut V, &mut Window, &mut Context<V>) + 'static,
) -> Stateful<Div> {
    let label = label.into();
    let handler: MenuAction<V> = std::rc::Rc::new(handler);
    action(key, label.clone(), p, cx, move |this, window, cx| {
        this.run_menu(handler.clone(), window, cx)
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

pub(super) type MenuAction<V> = std::rc::Rc<dyn Fn(&mut V, &mut Window, &mut Context<V>)>;
pub(super) trait MenuHost: Sized + 'static {
    fn menu_state(&self) -> &Entity<WindowState>;
    fn anchor(&mut self, bounds: Bounds<Pixels>, name: SharedString, cx: &mut Context<Self>);
}
/// A view whose menu items close the menu before they act.
pub(super) trait MenuItems: MenuHost {
    fn run_menu(&mut self, action: MenuAction<Self>, window: &mut Window, cx: &mut Context<Self>);
}
impl MenuHost for Desktop {
    fn menu_state(&self) -> &Entity<WindowState> {
        &self.window_state
    }
    fn anchor(&mut self, bounds: Bounds<Pixels>, name: SharedString, cx: &mut Cx) {
        if self.state(cx).popover.is_some() {
            self.window_state.update(cx, |s, _| {
                s.menu_anchor = bounds;
                s.menu_trigger = Some(name);
            });
        }
    }
}
impl MenuItems for Desktop {
    fn run_menu(&mut self, action: MenuAction<Self>, window: &mut Window, cx: &mut Cx) {
        if self.dismiss_action(window, cx) {
            action(self, window, cx);
            cx.notify();
        }
    }
}
impl Desktop {
    pub(super) fn dismiss_action(&mut self, window: &mut Window, cx: &mut Cx) -> bool {
        let restore = self.state(cx).menu_return.clone();
        if !self.dismiss(cx) {
            return false;
        }
        if let Some(focus) = restore.filter(|h| h.is_rendered(window)) {
            focus.focus(window, cx);
        }
        true
    }
}
