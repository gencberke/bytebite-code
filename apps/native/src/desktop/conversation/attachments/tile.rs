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
}

impl RenderOnce for Tile {
    fn render(self, w: &mut Window, cx: &mut App) -> impl IntoElement {
        let Self {
            key,
            engine,
            request,
            fallback,
            number,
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
                .child(img(data.clone()).size_full().object_fit(ObjectFit::Contain))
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

impl Desktop {
    pub(super) fn image_tile(
        &self,
        key: TabId,
        request: Request,
        fallback: Div,
        number: Option<usize>,
        cx: &App,
    ) -> impl IntoElement + use<> {
        let tab = self.tabs[&key].read(cx);
        let scope = match &request {
            Request::Draft { session, id } => format!("draft/{session:?}/{id:?}"),
            Request::Message(target) | Request::Detail(target) => {
                let surface = if matches!(request, Request::Detail(_)) {
                    "detail"
                } else {
                    "message"
                };
                format!(
                    "{surface}/{:?}/{:?}/{:?}",
                    target.session, target.item, target.file.id
                )
            }
            Request::Viewer(_) => unreachable!("The viewer owns its sample"),
        };
        Tile {
            key: format!(
                "thumb/{key}/{}/{:?}/{scope}",
                tab.generation,
                self.model.read(cx).snapshot.epoch
            ),
            engine: self.host.workspace.clone(),
            request,
            fallback,
            number: number.map(|index| (index, Palette::current(cx))),
        }
    }

    pub(in crate::desktop) fn draft_tile(
        &self,
        key: TabId,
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
        let tab = self.tabs[&key].read(cx);
        if !self.submissions.read(cx).online
            || self.closing()
            || self.state(cx).covered()
            || !self.visible_conversation(key, cx)
            || self.attachment_open(cx)
            || tab.archive.is_some()
            || id.is_empty()
            || tab
                .session
                .as_deref()
                .is_some_and(|session| !self.local_attachment_session(key, session, cx))
        {
            return frame.child(fallback);
        }
        frame.child(self.image_tile(
            key,
            Request::Draft {
                session: tab.session.clone(),
                id: id.into(),
            },
            fallback,
            Some(index),
            cx,
        ))
    }

    pub(in crate::desktop) fn detail_tile(
        &self,
        key: TabId,
        session: &str,
        item: &str,
        file: &MessageAttachment,
        p: Palette,
        cx: &App,
    ) -> Div {
        let frame = div().size(px(16.)).flex_none();
        let fallback = div().child(mark("image-square", 16., p.muted));
        if self.state(cx).active != key
            || !self.local_attachment_session(key, session, cx)
            || self.attachment_open(cx)
            || item.is_empty()
            || file.id.is_empty()
        {
            return frame.child(fallback);
        }
        frame.child(self.image_tile(
            key,
            Request::Detail(Target {
                session: session.into(),
                item: item.into(),
                file: file.clone(),
            }),
            fallback,
            None,
            cx,
        ))
    }
}
