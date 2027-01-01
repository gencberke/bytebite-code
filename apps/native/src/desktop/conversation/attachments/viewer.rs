use super::*;
use bytebite_code_native::media::viewer::Source;
use gpui_base::FocusTrapElement;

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
    pub(super) fn attachment_overlay(&self, w: &Window, cx: &mut ViewCx) -> Option<AnyElement> {
        let view = self.conversation.attachment.as_ref()?;
        if !self.current_attachment(view, cx) || w.visibility() != WindowVisibility::Visible {
            return None;
        }
        let file = &view.target.file;
        let image = file.kind == Kind::Image;
        let p = Palette::current(cx);
        let mut detail = format!(
            "{} · {} · {}",
            file.mime_type,
            size_label(file.size_bytes),
            match view.target.place {
                Place::Queue => "Queued attachment",
                Place::Draft => "Draft attachment",
                Place::Message => "Saved with message",
            }
        );
        if let Content::Picture(_, true) = &view.sample.read(cx).content {
            detail.push_str(" · Still frame (animation exceeds preview limits)");
        }
        if image {
            return Some(self.attachment_picture(view, detail, cx));
        }
        let content = &view.sample.read(cx).content;
        let title = column()
            .flex_1()
            .gap(px(4.))
            .child(
                div()
                    .truncate()
                    .font_weight(FontWeight::MEDIUM)
                    .child(file.name.clone()),
            )
            .child(caption(detail, p).truncate());
        let close = control("Close", "x", "escape", p, cx);
        let body = column()
            .id("attachment-content")
            .gap(px(12.))
            .text_size(px(p.ui_size))
            .text_color(p.foreground)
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
                .p(px(24.))
                .bg(gpui::black().opacity(0.55))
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

impl Conversation {
    /// A picture over the whole window, or why there is none.
    fn attachment_picture(&self, view: &Viewer, detail: String, cx: &mut ViewCx) -> AnyElement {
        let sample = view.sample.read(cx);
        let source = match (&sample.content, &sample.playback) {
            (Content::Picture(data, _), Some(playback)) => {
                let pixels = data.size(0);
                let size = size(
                    u32::from(pixels.width) as f32,
                    u32::from(pixels.height) as f32,
                );
                Source::Playing(playback.clone().into(), size)
            }
            (Content::Picture(data, _), None) => Source::Still(data.clone()),
            _ => Source::None,
        };
        let missing = matches!(source, Source::None).then(|| {
            div()
                .absolute()
                .inset_0()
                .flex()
                .items_center()
                .justify_center()
                .child(message(&sample.content, Palette::new(true, false), cx))
        });
        let name = view.target.file.name.clone();
        view.picture
            .update(cx, |picture, _| picture.show(source, name.clone(), detail));
        div()
            .id("sent-attachment-dialog")
            .role(Role::Dialog)
            .aria_label(name)
            .tab_group()
            .absolute()
            .inset_0()
            .child(view.picture.clone())
            .children(missing)
            .focus_trap("sent-attachment-dialog", &view.focus)
            .into_any_element()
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
