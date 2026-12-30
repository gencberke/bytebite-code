use super::*;
use gpui_component::{
    Disableable, IconName, Selectable, Sizable,
    button::{Button, ButtonVariants},
    input::{Input, Textarea},
};
use selection::{Selection, boundary};
use std::{cell::Cell, ops::Range, rc::Rc};

fn row() -> Div {
    div().flex().items_center().min_w_0().flex_wrap().gap_2()
}
fn column() -> Div {
    div().flex().flex_col().min_w_0().min_h_0().gap_2()
}

impl Render for Terminal {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = self.palette;
        let mut view = column()
            .size_full()
            .when(self.busy && self.pane.is_none(), |el| {
                el.track_focus(&self.focus)
            })
            .p_3()
            .bg(p.panel)
            .text_color(p.foreground)
            .text_size(px(p.ui_size))
            .child(
                row()
                    .child(div().font_weight(FontWeight::MEDIUM).child("Terminal"))
                    .child(
                        div()
                            .min_w_0()
                            .flex_1()
                            .truncate()
                            .text_color(p.muted)
                            .child(self.label.clone()),
                    )
                    .child(
                        Button::new("close-terminal")
                            .small()
                            .ghost()
                            .label("Close")
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.hide(cx);
                                cx.emit(TerminalEvent::Close);
                            })),
                    ),
            );
        if self.session.is_none() {
            return view.child(self.note(format!(
                "Disconnected. Reattach when {} is online. Pending input will not be replayed.",
                self.label
            )));
        }
        if let Some(error) = &self.error {
            view = view.child(
                self.note(error.chars().take(420).collect::<String>())
                    .text_color(p.warning),
            );
        }
        if let Some(pane) = &self.pane {
            self.console(view, pane, window, cx)
        } else {
            view.child(self.inventory(cx))
        }
    }
}

impl Terminal {
    fn note(&self, text: impl Into<SharedString>) -> Div {
        div()
            .text_size(px((self.palette.ui_size - 1.).max(11.)))
            .text_color(self.palette.muted)
            .child(text.into())
    }

    fn inventory(&self, cx: &Context<Self>) -> impl IntoElement + use<> {
        let mut content = column().id("terminal-shells").flex_1().overflow_y_scroll();
        if self.busy {
            return content.child(self.note("Waiting for the remote computer…"));
        }
        if let Some(name) = &self.name {
            return content.child("Shell name").child(Input::new(name).aria_label("Shell name"))
                .child(self.note(format!("This runs a login shell as the desktop user on {}. Commands can access or delete files outside this workspace.",self.label)))
                .child(row().justify_end()
                    .child(Button::new("cancel-open").small().label("Cancel").on_click(cx.listener(|this,_,_,cx|{
                        this.name=None;this.error=None;cx.notify();
                    })))
                    .child(Button::new("open-shell").small().primary().label("Open shell").on_click(cx.listener(|this,_,w,cx|this.connect(None,w,cx)))));
        }
        content = content.child(
            row()
                .justify_end()
                .child(
                    Button::new("refresh-terminal")
                        .small()
                        .ghost()
                        .label("Refresh")
                        .on_click(cx.listener(|this, _, _, cx| this.refresh(cx))),
                )
                .child(
                    Button::new("new-shell")
                        .small()
                        .primary()
                        .label("New shell")
                        .on_click(cx.listener(|this, _, window, cx| {
                            if this.session.is_none() || this.busy || this.pane.is_some() {
                                return;
                            }
                            let label = format!("Shell {}", this.shells.len() + 1);
                            let input = cx.new(|cx| {
                                InputState::new(window, cx)
                                    .placeholder(label)
                                    .validate(|text, _| text.encode_utf16().take(25).count() <= 24)
                            });
                            cx.subscribe_in(
                                &input,
                                window,
                                |this, source, event: &gpui_component::input::InputEvent, w, cx| {
                                    if this.name.as_ref() == Some(source)
                                        && matches!(
                                            event,
                                            gpui_component::input::InputEvent::PressEnter {
                                                shift: false,
                                                ..
                                            }
                                        )
                                    {
                                        this.connect(None, w, cx);
                                    }
                                },
                            )
                            .detach();
                            input.update(cx, |input, cx| input.focus(window, cx));
                            this.name = Some(input);
                            this.error = None;
                            cx.notify();
                        })),
                ),
        );
        if self.shells.is_empty() && self.error.is_none() {
            return content.child(
                column()
                    .items_center()
                    .py_6()
                    .child("No open shells")
                    .child(self.note(format!(
                        "Start a shell in this Session’s workspace on {}.",
                        self.label
                    ))),
            );
        }
        for shell in &self.shells {
            let id = shell.id.clone();
            content = content.child(
                row()
                    .py_2()
                    .border_b_1()
                    .border_color(self.palette.border)
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .child(shell.label.clone()),
                    )
                    .child(self.note(if shell.attached {
                        "Attached"
                    } else {
                        "Detached"
                    }))
                    .child(
                        Button::new(format!("attach-{id}"))
                            .small()
                            .label("Reattach")
                            .on_click(
                                cx.listener(move |this, _, w, cx| this.connect(Some(&id), w, cx)),
                            ),
                    ),
            );
        }
        content.child(self.note("Detached shells stay available for 15 minutes. Only one connection can type or resize a shell."))
    }

    fn console(
        &self,
        mut view: Div,
        pane: &Pane,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Div {
        let generation = self.generation;
        let mut header = row().child(
            div()
                .min_w_0()
                .flex_1()
                .truncate()
                .font_weight(FontWeight::MEDIUM)
                .child(pane.label.clone()),
        );
        if pane.lease.is_none() {
            header = header.child(
                Button::new("back-to-shells")
                    .small()
                    .label("Back to shells")
                    .on_click(cx.listener(|this, _, _, cx| this.leave(false, cx))),
            );
        } else if !pane.confirm_close {
            header = header
                .child(
                    Button::new("detach-shell")
                        .small()
                        .label("Detach")
                        .on_click(cx.listener(|this, _, _, cx| this.leave(false, cx))),
                )
                .child(
                    Button::new("close-shell")
                        .small()
                        .danger()
                        .label("Close shell")
                        .on_click(cx.listener(|this, _, _, cx| {
                            if let Some(p) = &mut this.pane {
                                p.confirm_close = true;
                                p.control = false;
                                p.cancel_paste();
                                this.error = None;
                                cx.notify();
                            }
                        })),
                );
        }
        view = view.child(header);
        if pane.confirm_close {
            view = view.child(
                column()
                    .p_2()
                    .bg(self.palette.code)
                    .rounded_md()
                    .child(format!("Close “{}” on {}?", pane.label, self.label))
                    .child(self.note("This ends running processes. Unsaved work may be lost."))
                    .child(
                        row()
                            .justify_end()
                            .child(
                                Button::new("keep-running")
                                    .small()
                                    .label("Cancel")
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        if let Some(p) = &mut this.pane {
                                            p.confirm_close = false;
                                            cx.notify();
                                        }
                                    })),
                            )
                            .child(
                                Button::new("end-processes")
                                    .small()
                                    .danger()
                                    .label("End processes")
                                    .on_click(cx.listener(|this, _, _, cx| this.leave(true, cx))),
                            ),
                    ),
            );
        }
        if pane.gap {
            view = view.child(
                self.note("Older output was discarded. The visible screen may be incomplete.")
                    .text_color(self.palette.warning),
            );
        }
        if pane.exited {
            view = view.child(self.note("Shell exited. Close the shell to clear this view."));
        } else if pane.lease.is_some() && !pane.ready {
            view = view.child(self.note("Restoring terminal history…"));
        }
        view = view.child(self.grid(pane, window, cx));
        if let Some(editor) = &pane.paste {
            return view.child(
                column()
                    .child(format!("Paste into {} on {}", pane.label, self.label))
                    .child(Textarea::new(editor).aria_label("Paste terminal text"))
                    .child(
                        row()
                            .child(self.note("Newlines may run commands.").flex_1())
                            .child(
                                Button::new("cancel-paste")
                                    .small()
                                    .label("Cancel")
                                    .on_click(cx.listener(|this, _, w, cx| {
                                        if let Some(p) = &mut this.pane {
                                            p.cancel_paste();
                                            this.focus.focus(w, cx);
                                            this.error = None;
                                            cx.notify();
                                        }
                                    })),
                            )
                            .child(
                                Button::new("send-paste")
                                    .small()
                                    .primary()
                                    .label("Send")
                                    .disabled(editor.read(cx).text().len() == 0 || !pane.ready)
                                    .on_click(cx.listener(move |this, _, w, cx| {
                                        if generation == this.generation {
                                            this.paste(w, cx)
                                        }
                                    })),
                            ),
                    ),
            );
        }
        let selected = pane.selection.is_some_and(|selection| selection.nonempty());
        let mut actions = row()
            .gap_1()
            .id("terminal-keys")
            .role(Role::Group)
            .aria_label("Terminal keys");
        if pane.interactive() {
            for label in ["Ctrl", "Ctrl+C", "Esc", "Tab"] {
                actions = actions.child(
                    Button::new(label)
                        .small()
                        .label(label)
                        .when(label == "Ctrl", |el| {
                            el.ghost()
                                .selected(pane.control)
                                .aria_selected(pane.control)
                        })
                        .on_click(cx.listener(move |this, _, w, cx| {
                            this.panel_key(generation, label, w, cx)
                        })),
                );
            }
            actions = actions.child(
                Button::new("paste-text")
                    .small()
                    .ghost()
                    .icon(IconName::Copy)
                    .accessibility_label("Paste text")
                    .tooltip("Paste text")
                    .on_click(cx.listener(move |this, _, w, cx| {
                        if generation == this.generation {
                            this.begin_paste(false, w, cx)
                        }
                    })),
            );
            for (label, icon) in [
                ("Left", IconName::ArrowLeft),
                ("Down", IconName::ArrowDown),
                ("Up", IconName::ArrowUp),
                ("Right", IconName::ArrowRight),
            ] {
                actions = actions.child(
                    Button::new(label)
                        .small()
                        .ghost()
                        .icon(icon)
                        .accessibility_label(label)
                        .tooltip(label)
                        .on_click(cx.listener(move |this, _, w, cx| {
                            this.panel_key(generation, label, w, cx)
                        })),
                );
            }
        }
        actions = actions.child(
            Button::new("copy-screen")
                .small()
                .ghost()
                .label(if selected {
                    "Copy selection"
                } else {
                    "Copy screen"
                })
                .on_click(cx.listener(move |this, _, _, cx| {
                    if generation == this.generation {
                        this.copy(selected, cx)
                    }
                })),
        );
        if pane.parser.screen().scrollback() > 0 {
            actions = actions.child(
                Button::new("terminal-tail")
                    .small()
                    .label("Latest")
                    .on_click(cx.listener(|this, _, _, cx| this.scroll(-i32::MAX, cx))),
            );
        }
        if pane.interactive() {
            actions = actions.child(self.note(if self.focused(window) {
                "Typing on remote computer"
            } else {
                "Click the terminal to type"
            }));
        }
        view.child(actions)
    }

    fn grid(&self, pane: &Pane, window: &Window, cx: &Context<Self>) -> impl IntoElement + use<> {
        let p = self.palette;
        let family = if cfg!(target_os = "windows") {
            "Consolas"
        } else if cfg!(target_os = "macos") {
            "Menlo"
        } else {
            "DejaVu Sans Mono"
        };
        let size = p.code_size.clamp(10., 28.);
        let height = (size * 1.45).ceil();
        let font_id = window.text_system().resolve_font(&font(family));
        let width = cx
            .text_system()
            .advance(font_id, px(size), 'M')
            .map(|s| f32::from(s.width))
            .unwrap_or(size * 0.6)
            .max(1.);
        let screen = pane.parser.screen();
        let focused = self.focused(window);
        let mut rows = div()
            .flex()
            .flex_col()
            .size_full()
            .overflow_hidden()
            .font_family(family)
            .text_size(px(size))
            .line_height(px(height))
            .whitespace_nowrap();
        for r in 0..screen.size().0 {
            rows = rows.child(div().h(px(height)).flex_shrink_0().child(line(
                screen,
                r,
                p,
                focused,
                pane.selection,
            )));
        }
        let generation = self.generation;
        let weak = cx.weak_entity();
        let previous = pane.desired;
        let origin = Rc::new(Cell::new(Point::default()));
        let measured = origin.clone();
        let grid = move || mouse::Grid {
            origin: origin.get(),
            width,
            height,
        };
        let measure = canvas(
            |_, _, _| (),
            move |bounds, _, window, cx| {
                measured.set(bounds.origin);
                let w = f32::from(bounds.size.width);
                let h = f32::from(bounds.size.height);
                if w < 2. * width || h < height {
                    return;
                }
                let size = (
                    (w / width).floor().clamp(2., 512.) as u16,
                    (h / height).floor().clamp(1., 256.) as u16,
                );
                if size != previous {
                    window.defer(cx, move |_, cx| {
                        let _ = weak.update(cx, |this, cx| {
                            this.measure(generation, size, cx);
                        });
                    });
                }
            },
        )
        .absolute()
        .size_full();
        div()
            .id("remote-terminal-screen")
            .flex_1()
            .min_h_0()
            .w_full()
            .overflow_hidden()
            .rounded_md()
            .bg(p.background)
            .border_1()
            .border_color(if focused { p.accent } else { p.border })
            .p_1()
            .key_context(keyboard::CONTEXT)
            .track_focus(&self.focus)
            .aria_label(format!("Remote shell on {}", self.label))
            .cursor_text()
            .map(|mut screen| {
                for button in [MouseButton::Left, MouseButton::Middle, MouseButton::Right] {
                    let grid = grid.clone();
                    let release = {
                        let grid = grid.clone();
                        move |this: &mut Terminal,
                              event: &MouseUpEvent,
                              _: &mut Window,
                              cx: &mut Context<Terminal>| {
                            if generation != this.generation {
                                return;
                            }
                            this.pointer(
                                grid(),
                                event.position,
                                event.modifiers,
                                mouse::Action::Up(button),
                                cx,
                            );
                            if button == MouseButton::Left
                                && let Some(selection) =
                                    this.pane.as_mut().and_then(|p| p.selection.as_mut())
                            {
                                selection.finish();
                            }
                        }
                    };
                    screen = screen
                        .on_mouse_down(
                            button,
                            cx.listener(move |this, event: &MouseDownEvent, w, cx| {
                                if generation != this.generation {
                                    return;
                                }
                                let cell = grid();
                                let tracked = this.pointer(
                                    cell,
                                    event.position,
                                    event.modifiers,
                                    mouse::Action::Down(button),
                                    cx,
                                );
                                if !tracked {
                                    if button != MouseButton::Left {
                                        return;
                                    }
                                    let Some(p) = this
                                        .pane
                                        .as_mut()
                                        .filter(|p| p.paste.is_none() && !p.confirm_close)
                                    else {
                                        return;
                                    };
                                    p.selection = Some(Selection::start(boundary(
                                        event.position,
                                        cell.origin,
                                        width,
                                        height,
                                        p.parser.screen(),
                                    )));
                                }
                                this.focus.focus(w, cx);
                                cx.notify();
                                cx.stop_propagation();
                            }),
                        )
                        .on_mouse_up(button, cx.listener(release.clone()))
                        .on_mouse_up_out(button, cx.listener(release));
                }
                screen
            })
            .on_mouse_move(cx.listener({
                let grid = grid.clone();
                move |this, event: &MouseMoveEvent, w, cx| {
                    if generation != this.generation {
                        return;
                    }
                    let cell = grid();
                    if this.focused(w)
                        && w.is_window_active()
                        && this.pointer(
                            cell,
                            event.position,
                            event.modifiers,
                            mouse::Action::Move(event.pressed_button),
                            cx,
                        )
                    {
                        return;
                    }
                    if event.pressed_button == Some(MouseButton::Left)
                        && let Some(p) = &mut this.pane
                        && let Some(selection) = &mut p.selection
                        && selection.extend(boundary(
                            event.position,
                            cell.origin,
                            width,
                            height,
                            p.parser.screen(),
                        ))
                    {
                        cx.notify();
                    }
                }
            }))
            .on_key_down(cx.listener(Self::key_down))
            .on_scroll(cx.listener(move |this, event: &ScrollEvent, w, cx| {
                if generation != this.generation {
                    return;
                }
                if let Some(p) = &mut this.pane {
                    p.wheel += f32::from(event.delta.pixel_delta(px(height * 3.)).y);
                    let lines = (p.wheel / height).trunc() as i32;
                    p.wheel %= height;
                    if !w.is_window_active() {
                        p.wheel = 0.;
                        return;
                    }
                    if !this.focused(w)
                        || !this.pointer(
                            grid(),
                            event.position,
                            event.modifiers,
                            mouse::Action::Wheel(lines),
                            cx,
                        )
                    {
                        this.scroll(lines, cx);
                    }
                    cx.stop_propagation();
                }
            }))
            .child(
                div()
                    .relative()
                    .size_full()
                    .overflow_hidden()
                    .child(rows)
                    .child(measure),
            )
    }
}

fn line(
    screen: &vt100::Screen,
    row: u16,
    p: Palette,
    focused: bool,
    selection: Option<Selection>,
) -> StyledText {
    let mut text = String::new();
    let mut runs: Vec<(Range<usize>, HighlightStyle)> = Vec::new();
    let (_, cols) = screen.size();
    let cursor = screen.cursor_position();
    for col in 0..cols {
        let Some(cell) = screen.cell(row, col) else {
            break;
        };
        if cell.is_wide_continuation() {
            continue;
        }
        let start = text.len();
        if cell.has_contents() {
            text.push_str(cell.contents())
        } else {
            text.push(' ');
        }
        let mut fg = color(cell.fgcolor(), p.foreground, p);
        let mut bg = color(cell.bgcolor(), p.background, p);
        if cell.inverse() {
            std::mem::swap(&mut fg, &mut bg);
        }
        if selection.is_some_and(|s| s.contains((row, col))) {
            fg = p.accent_text;
            bg = p.accent;
        } else if focused
            && !screen.hide_cursor()
            && screen.scrollback() == 0
            && cursor == (row, col)
        {
            fg = p.accent_text;
            bg = p.accent;
        }
        let style = HighlightStyle {
            color: Some(fg),
            background_color: (bg != p.background).then_some(bg),
            font_weight: cell.bold().then_some(FontWeight::BOLD),
            font_style: cell.italic().then_some(FontStyle::Italic),
            fade_out: cell.dim().then_some(0.35),
            underline: cell.underline().then_some(UnderlineStyle {
                thickness: px(1.),
                ..Default::default()
            }),
            ..Default::default()
        };
        if let Some((range, last)) = runs.last_mut()
            && *last == style
        {
            range.end = text.len();
        } else {
            runs.push((start..text.len(), style));
        }
    }
    StyledText::new(text).with_highlights(runs)
}

fn color(color: vt100::Color, default: Hsla, p: Palette) -> Hsla {
    let (r, g, b) = match color {
        vt100::Color::Default => return default,
        vt100::Color::Rgb(r, g, b) => (r, g, b),
        vt100::Color::Idx(n) if n < 16 => {
            let value = [
                0x101010, 0xcd3131, 0x0dbc79, 0xe5e510, 0x2472c8, 0xbc3fbc, 0x11a8cd, 0xe5e5e5,
                0x666666, 0xf14c4c, 0x23d18b, 0xf5f543, 0x3b8eea, 0xd670d6, 0x29b8db, 0xffffff,
            ][n as usize];
            if !p.dark && n == 7 {
                return p.foreground;
            }
            return rgb(value).into();
        }
        vt100::Color::Idx(n) if n < 232 => {
            let n = n - 16;
            let level = |v: u8| if v == 0 { 0 } else { 55 + 40 * v };
            (level(n / 36), level(n / 6 % 6), level(n % 6))
        }
        vt100::Color::Idx(n) => {
            let level = 8 + (n - 232) * 10;
            (level, level, level)
        }
    };
    rgb((u32::from(r) << 16) | (u32::from(g) << 8) | u32::from(b)).into()
}
