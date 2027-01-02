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
    fit: ObjectFit,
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
            fit,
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
                        .object_fit(fit)
                        .rounded(corner),
                )
                .when_some(number, |frame, (index, p)| {
                    frame.child(image_number(index, p, cx))
                }),
            _ => frame.child(fallback),
        }
    }
}

fn is_picture(name: &str) -> bool {
    let kind = name.rsplit_once('.').map(|(_, kind)| kind);
    kind.is_some_and(|kind| {
        ["png", "jpg", "jpeg", "gif", "webp"]
            .iter()
            .any(|known| kind.eq_ignore_ascii_case(known))
    })
}

fn image_number(index: usize, p: Palette, cx: &App) -> Div {
    caption(format!("#{index}"), p)
        .absolute()
        .bottom(px(2.))
        .left(px(2.))
        .px(px(2.))
        .rounded(px(4.))
        .bg(p.background.opacity(0.8))
        .font_family(crate::scene::mono_font_family(cx))
        .text_color(p.foreground)
}

fn tile_frame(p: Palette) -> Div {
    div()
        .size(px(80.))
        .flex()
        .items_center()
        .justify_center()
        .rounded(px(8.))
        .overflow_hidden()
        .bg(p.code)
}

/// What a tile shows without a preview.
fn tile_face(name: &str, index: usize, p: Palette, cx: &App) -> Div {
    let face = column()
        .relative()
        .size_full()
        .items_center()
        .justify_center();
    if is_picture(name) {
        return face
            .child(mark("image-square", 16., p.muted))
            .child(image_number(index, p, cx));
    }
    face.gap(px(4.))
        .child(mark("file-document", 16., p.muted))
        .child(caption(name.to_owned(), p).max_w(px(80.)).truncate())
}

impl Conversation {
    /// A file on its way into the draft.
    pub(in crate::desktop) fn preparing_tile(
        name: &str,
        index: usize,
        p: Palette,
        cx: &App,
    ) -> Div {
        tile_frame(p)
            .flex_none()
            .relative()
            .w(px(96.))
            .child(tile_face(name, index, p, cx))
            .child(
                row()
                    .absolute()
                    .inset_0()
                    .justify_center()
                    .rounded(px(8.))
                    .bg(p.background.opacity(0.6))
                    .child(mark("clock", 16., p.muted)),
            )
    }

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
            Request::Message(target)
            | Request::Detail(target)
            | Request::Editing(target)
            | Request::Queued(target) => {
                let surface = match &request {
                    Request::Detail(_) => "detail",
                    Request::Queued(_) => "queued",
                    Request::Editing(_) => "editing",
                    _ => "message",
                };
                format!(
                    "{surface}/{:?}/{:?}/{:?}",
                    target.session, target.item, target.file.id
                )
            }
            Request::Viewer(_) => unreachable!("The viewer owns its sample"),
        };
        let fit = match &request {
            Request::Draft { .. } | Request::Queued(_) | Request::Editing(_) => ObjectFit::Cover,
            _ => ObjectFit::Contain,
        };
        let corner = px(match &request {
            Request::Draft { .. } | Request::Editing(_) => 8.,
            Request::Queued(_) => 4.,
            _ => 0.,
        });
        Tile {
            corner,
            fit,
            key: format!(
                "thumb/{key}/{}/{:?}/{scope}",
                self.conversation.scroll.page,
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
        let picture = is_picture(&label);
        let fallback = tile_face(&label, index, p, cx);
        // A picture keeps its square. Everything else takes the wider tile.
        let frame = tile_frame(p).when(!picture, |tile| tile.w(px(96.)));
        if self.state(cx).attachment || !self.local_draft_file(id, cx) {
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
                place: Place::Message,
                file: file.clone(),
            }),
            fallback,
            None,
            cx,
        ))
    }

    pub(in crate::desktop) fn editing_tile(
        &self,
        session: &str,
        message: &str,
        file: &MessageAttachment,
        index: usize,
        p: Palette,
        cx: &App,
    ) -> Div {
        let fallback = tile_face(&file.name, index, p, cx);
        let picture = file.kind == Kind::Image;
        let frame = tile_frame(p).when(!picture, |tile| tile.w(px(96.)));
        if !picture
            || !self.local_attachment_session(session, cx)
            || self.state(cx).attachment
            || file.id.is_empty()
        {
            return frame.child(fallback);
        }
        frame.child(self.image_tile(
            Request::Editing(Target {
                session: session.into(),
                item: message.into(),
                place: Place::Queue,
                file: file.clone(),
            }),
            fallback,
            Some(index),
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
                place: Place::Queue,
                file: file.clone(),
            }),
            fallback,
            None,
            cx,
        ))
    }
}
