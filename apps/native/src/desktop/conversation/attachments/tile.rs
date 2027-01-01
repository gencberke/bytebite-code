//! The window owns a sample only while its tile is in the rendered tree.
//! Scrolled-out tiles release decoded bytes even if their rows remain mounted.
use super::*;
use bytebite_code_native_client::workspace_access::LocalWorkspace;

#[derive(IntoElement)]
struct Tile {
    key: String,
    engine: LocalWorkspace,
    request: Request,
    fallback: Div,
    number: Option<(usize, Palette)>,
    /// A hidden overflow cuts square, so the picture rounds itself.
    corner: Pixels,
}

impl RenderOnce for Tile {
    fn render(self, w: &mut Window, cx: &mut App) -> impl IntoElement {
        let Self {
            key,
            engine,
            request,
            fallback,
            number,
            corner,
        } = self;
        if w.visibility() != WindowVisibility::Visible {
            return fallback;
        }
        let sample = w.use_keyed_state(key, cx, Sample::empty);
        let weak = sample.downgrade();
        let mounted = sample.read(cx).mounted();
        let observer = canvas(
            |_, _, _| (),
            move |bounds, _, w, cx| {
                let visible =
                    w.is_visible() && !bounds.intersect(&w.content_mask().bounds).is_empty();
                if visible == mounted {
                    return;
                }
                w.defer(cx, move |w, cx| {
                    let _ = weak.update(cx, |sample, cx| {
                        if visible && w.is_visible() {
                            sample.mount(engine, request, w, cx);
                        } else if sample.mounted() {
                            sample.clear(cx);
                            cx.notify();
                        }
                    });
                });
            },
        )
        .absolute()
        .inset_0()
        .size_full();
        let frame = div()
            .relative()
            .size_full()
            .flex()
            .items_center()
            .justify_center()
            .child(observer);
        match &sample.read(cx).content {
            Content::Picture(data, _) => frame
                .child(
                    img(data.clone())
                        .size_full()
                        .object_fit(ObjectFit::Contain)
                        .rounded(corner),
                )
                .when_some(number, |frame, (index, p)| {
                    frame.child(
                        caption(format!("#{index}"), p)
                            .absolute()
                            .bottom(px(2.))
                            .left(px(2.))
                            .px(px(2.))
                            .rounded(px(3.))
                            .bg(p.background.opacity(0.8))
                            .text_color(p.foreground),
                    )
                }),
            _ => frame.child(fallback),
        }
    }
}

impl Conversation {
    pub(super) fn image_tile(
        &self,

        request: Request,
        fallback: Div,
        number: Option<usize>,
        cx: &App,
    ) -> impl IntoElement + use<> {
        let key = self.key;

        let scope = match &request {
            Request::Draft { session, id } => format!("draft/{session:?}/{id:?}"),
            Request::Message(target) | Request::Detail(target) | Request::Queued(target) => {
                let surface = match &request {
                    Request::Detail(_) => "detail",
                    Request::Queued(_) => "queued",
                    _ => "message",
                };
                format!(
                    "{surface}/{:?}/{:?}/{:?}",
                    target.session, target.item, target.file.id
                )
            }
            Request::Viewer(_) => unreachable!("The viewer owns its sample"),
        };
        let corner = px(if matches!(&request, Request::Queued(_)) {
            4.
        } else {
            0.
        });
        Tile {
            corner,
            key: format!(
                "thumb/{key}/{}/{:?}/{scope}",
                self.generation,
                self.services.model.read(cx).snapshot.epoch
            ),
            engine: self.workspace.clone(),
            request,
            fallback,
            number: number.map(|index| (index, Palette::current(cx))),
        }
    }

    pub(in crate::desktop) fn draft_tile(
        &self,
        id: &str,
        label: String,
        index: usize,
        p: Palette,
        cx: &App,
    ) -> Div {
        let fallback = column()
            .items_center()
            .gap(px(4.))
            .w_full()
            .child(mark("file-document", 16., p.muted))
            .child(caption(label, p).max_w_full().truncate());
        let frame = div()
            .size(px(80.))
            .flex()
            .items_center()
            .justify_center()
            .rounded(px(8.))
            .overflow_hidden()
            .bg(p.code);
        if !self.services.submissions.read(cx).online
            || self.closing(cx)
            || self.state(cx).covered()
            || !self.visible_conversation(cx)
            || self.state(cx).attachment
            || self.archive.is_some()
            || id.is_empty()
            || self
                .session
                .as_deref()
                .is_some_and(|session| !self.local_attachment_session(session, cx))
        {
            return frame.child(fallback);
        }
        frame.child(self.image_tile(
            Request::Draft {
                session: self.session.clone(),
                id: id.into(),
            },
            fallback,
            Some(index),
            cx,
        ))
    }

    pub(in crate::desktop) fn detail_tile(
        &self,
        session: &str,
        item: &str,
        file: &MessageAttachment,
        p: Palette,
        cx: &App,
    ) -> Div {
        let frame = div().size(px(16.)).flex_none();
        let fallback = div().child(mark("image-square", 16., p.muted));
        if self.state(cx).active != self.key
            || !self.local_attachment_session(session, cx)
            || self.state(cx).attachment
            || item.is_empty()
            || file.id.is_empty()
        {
            return frame.child(fallback);
        }
        frame.child(self.image_tile(
            Request::Detail(Target {
                session: session.into(),
                item: item.into(),
                queued: false,
                file: file.clone(),
            }),
            fallback,
            None,
            cx,
        ))
    }

    /// The small picture of an image that waits in the queue.
    pub(in crate::desktop) fn queued_tile(
        &self,
        session: &str,
        message: &str,
        file: &MessageAttachment,
        p: Palette,
        cx: &App,
    ) -> Div {
        let frame = row()
            .size(px(32.))
            .justify_center()
            .rounded(px(4.))
            .overflow_hidden()
            .bg(p.hover);
        let fallback = div().child(mark("image-square", 16., p.chat_faint()));
        if !self.local_attachment_session(session, cx)
            || self.state(cx).attachment
            || file.id.is_empty()
        {
            return frame.child(fallback);
        }
        frame.child(self.image_tile(
            Request::Queued(Target {
                session: session.into(),
                item: message.into(),
                queued: true,
                file: file.clone(),
            }),
            fallback,
            None,
            cx,
        ))
    }
}
