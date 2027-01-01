use super::*;
use gpui_base::FocusTrapElement;

pub(super) struct Picture {
    scale: f32,
    offset: Point<Pixels>,
    drag: Option<Point<Pixels>>,
    moved: bool,
}

impl Default for Picture {
    fn default() -> Self {
        Self {
            scale: 1.,
            offset: Point::default(),
            drag: None,
            moved: false,
        }
    }
}

impl Picture {
    pub(super) fn scale(&mut self, factor: f32) {
        let next = (self.scale * factor).clamp(1., 8.);
        self.offset = if next == 1. {
            Point::default()
        } else {
            self.offset * (next / self.scale)
        };
        self.scale = next;
    }
    fn clamp(&self, w: &Window) -> Point<Pixels> {
        let viewport = w.viewport_size();
        let dx = (viewport.width - px(64.)).max(px(0.)) * ((self.scale - 1.) / 2.);
        let dy = (viewport.height - px(112.)).max(px(0.)) * ((self.scale - 1.) / 2.);
        point(self.offset.x.clamp(-dx, dx), self.offset.y.clamp(-dy, dy))
    }
}

fn control(
    label: &'static str,
    glyph: &'static str,
    command: &'static str,
    p: Palette,
    cx: &ViewCx,
) -> Stateful<Div> {
    icon(
        format!("attachment-{command}"),
        label,
        glyph,
        p,
        cx,
        move |this, w, cx| this.attachment_command(command, w, cx),
    )
}

impl Conversation {
    pub(super) fn adjust_picture(
        &mut self,
        w: &Window,
        cx: &mut ViewCx,
        adjust: impl FnOnce(&mut Picture),
    ) {
        let Some(view) = &self.conversation.attachment else {
            return;
        };
        if !self.current_attachment(view, cx) || view.target.file.kind != Kind::Image {
            return;
        }
        if let Some(view) = &mut self.conversation.attachment {
            adjust(&mut view.picture);
            view.picture.offset = view.picture.clamp(w);
        }
        self.changed(cx);
    }

    fn attachment_image(
        &self,
        data: Arc<RenderImage>,
        view: &Viewer,
        w: &Window,
        cx: &ViewCx,
    ) -> AnyElement {
        let offset = view.picture.clamp(w);
        let scale = view.picture.scale;
        let size = data.size(0);
        let (width, height) = (u32::from(size.width) as f32, u32::from(size.height) as f32);
        let viewport = w.viewport_size();
        let fit = ((viewport.width.as_f32() - 64.) / width)
            .min((viewport.height.as_f32() - 112.) / height)
            .max(0.);
        let image = match &view.sample.read(cx).playback {
            Some(playback) => playback.clone().into_any_element(),
            None => img(data)
                .size_full()
                .object_fit(ObjectFit::Contain)
                .into_any_element(),
        };
        let image = div()
            .absolute()
            .left(relative((1. - scale) / 2.))
            .top(relative((1. - scale) / 2.))
            .w(relative(scale))
            .h(relative(scale))
            .child(image);
        div()
            .id("attachment-viewport")
            .role(Role::Button)
            .aria_label(format!(
                "Preview of {}, {:.0}% zoom",
                view.target.file.name,
                scale * 100.
            ))
            .w(px(width * fit))
            .h(px(height * fit))
            .max_w_full()
            .max_h_full()
            .overflow_hidden()
            .cursor_pointer()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, e: &MouseDownEvent, w, cx| {
                    cx.stop_propagation();
                    this.adjust_picture(w, cx, |p| {
                        p.drag = Some(e.position);
                        p.moved = false;
                    });
                }),
            )
            .on_mouse_move(cx.listener(|this, e: &MouseMoveEvent, w, cx| {
                if e.dragging() {
                    this.adjust_picture(w, cx, |p| {
                        if let Some(last) = p.drag.replace(e.position) {
                            p.moved = true;
                            if p.scale > 1. {
                                p.offset += e.position - last;
                            }
                        }
                    });
                }
            }))
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|this, _, w, cx| {
                    this.adjust_picture(w, cx, |p| p.drag = None);
                }),
            )
            .on_click(cx.listener(|this, _, w, cx| {
                cx.stop_propagation();
                this.adjust_picture(w, cx, |p| {
                    if !p.moved {
                        p.scale(if p.scale > 1. { 0. } else { 2. });
                    }
                });
            }))
            .on_pinch(cx.listener(|this, e: &PinchEvent, w, cx| {
                cx.stop_propagation();
                this.adjust_picture(w, cx, |p| p.scale(1. + e.delta));
            }))
            .on_scroll(cx.listener(|this, e: &ScrollEvent, w, cx| {
                cx.stop_propagation();
                let delta = e.delta.pixel_delta(px(18.));
                this.adjust_picture(w, cx, |p| {
                    if e.modifiers.control {
                        p.scale((delta.y.as_f32() * 0.01).exp());
                    } else {
                        p.offset += delta;
                    }
                });
            }))
            .child(
                div()
                    .relative()
                    .size_full()
                    .left(offset.x)
                    .top(offset.y)
                    .child(image),
            )
            .into_any_element()
    }

    pub(super) fn attachment_overlay(&self, w: &Window, cx: &ViewCx) -> Option<AnyElement> {
        let view = self.conversation.attachment.as_ref()?;
        if !self.current_attachment(view, cx) || w.visibility() != WindowVisibility::Visible {
            return None;
        }
        let file = &view.target.file;
        let content = &view.sample.read(cx).content;
        let image = file.kind == Kind::Image;
        let p = if image {
            Palette::new(true, false)
        } else {
            Palette::current(cx)
        };
        let mut detail = format!(
            "{} · {} · {}",
            file.mime_type,
            size_label(file.size_bytes),
            if view.target.queued {
                "Queued attachment"
            } else {
                "Saved with message"
            }
        );
        if let Content::Picture(_, true) = content {
            detail.push_str(" · Still frame (animation exceeds preview limits)");
        }
        let mut title = column()
            .flex_1()
            .gap(px(4.))
            .child(
                div()
                    .truncate()
                    .font_weight(FontWeight::MEDIUM)
                    .child(file.name.clone()),
            )
            .child(caption(detail, p).truncate());
        if image {
            title = title.text_center();
        }
        let close = control("Close", "x", "escape", p, cx);
        let mut body = column()
            .id("attachment-content")
            .gap(px(12.))
            .text_size(px(p.ui_size))
            .text_color(p.foreground);
        if image {
            let mut toolbar = row().flex_none().gap(px(4.)).justify_center();
            if self
                .history
                .as_ref()
                .and_then(|h| adjacent(h, &view.target, true))
                .is_some()
            {
                toolbar = toolbar
                    .child(control("Previous image", "chevron-left-md", "left", p, cx))
                    .child(control("Next image", "chevron-right-md", "right", p, cx));
            }
            if matches!(content, Content::Picture(..)) {
                toolbar = toolbar
                    .child(control("Zoom out", "minus", "-", p, cx))
                    .child(button(
                        "fit-attachment",
                        format!("{:.0}%", view.picture.scale * 100.),
                        p,
                        cx,
                        |this, w, cx| this.attachment_command("0", w, cx),
                    ))
                    .child(control("Zoom in", "plus", "+", p, cx));
            }
            body = body
                .size_full()
                .items_center()
                .px(px(32.))
                .py(px(12.))
                .child(
                    row()
                        .w_full()
                        .flex_none()
                        .gap(px(8.))
                        .child(div().w(px(28.)))
                        .child(title)
                        .child(close),
                )
                .child(
                    column()
                        .flex_1()
                        .min_h_0()
                        .w_full()
                        .items_center()
                        .justify_center()
                        .overflow_hidden()
                        .child(match content {
                            Content::Picture(data, _) => {
                                self.attachment_image(data.clone(), view, w, cx)
                            }
                            _ => message(content, p, cx),
                        }),
                )
                .child(toolbar);
        } else {
            body = body
                .w_full()
                .max_w(px(672.))
                .max_h_full()
                .p(px(24.))
                .bg(p.popover)
                .rounded(px(16.))
                .shadow_lg()
                .on_click(|_, _, cx| cx.stop_propagation())
                .child(
                    row()
                        .w_full()
                        .flex_none()
                        .gap(px(8.))
                        .child(title)
                        .child(close),
                )
                .child(message(content, p, cx))
                .when(matches!(content, Content::Text(_)), |el| {
                    el.child(
                        row()
                            .w_full()
                            .gap(px(8.))
                            .child(caption("Preview only · up to 2,048 characters", p).flex_1())
                            .child(
                                button(
                                    "copy-attachment",
                                    if view.copied {
                                        "Preview copied"
                                    } else {
                                        "Copy preview"
                                    },
                                    p,
                                    cx,
                                    |this, w, cx| this.attachment_command("copy", w, cx),
                                )
                                .self_end(),
                            ),
                    )
                });
        }
        Some(
            div()
                .id("sent-attachment-dialog")
                .role(Role::Dialog)
                .aria_label(file.name.clone())
                .tab_group()
                .absolute()
                .inset_0()
                .occlude()
                .flex()
                .items_center()
                .justify_center()
                .when(!image, |el| el.p(px(24.)))
                .bg(gpui::black().opacity(if image { 0.94 } else { 0.55 }))
                .on_click(cx.listener(|this, _, w, cx| {
                    cx.stop_propagation();
                    this.attachment_command("escape", w, cx);
                }))
                .child(body)
                .focus_trap("sent-attachment-dialog", &view.focus)
                .into_any_element(),
        )
    }
}

fn message(content: &Content, p: Palette, cx: &ViewCx) -> AnyElement {
    match content {
        Content::Loading => caption("Preparing attachment…", p).into_any_element(),
        Content::Failed => column()
            .gap(px(8.))
            .child(caption("Could not preview this attachment.", p))
            .child(button(
                "retry-attachment",
                "Retry preview",
                p,
                cx,
                |this, w, cx| this.attachment_command("retry", w, cx),
            ))
            .into_any_element(),
        Content::Text(text) => div()
            .id("attachment-text")
            .aria_label("Prepared attachment text")
            .w_full()
            .max_h(px(384.))
            .min_h_0()
            .overflow_scroll()
            .p(px(12.))
            .rounded(px(8.))
            .bg(p.code)
            .font_family("monospace")
            .text_size(px(p.code_size))
            .line_height(relative(1.5))
            .child(text.clone())
            .into_any_element(),
        _ => caption("No preview is available for this attachment.", p).into_any_element(),
    }
}
