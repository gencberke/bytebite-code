//! A large field keeps only the mounted page. Copy reads the raw bytes again
//! on demand, under the disclosure's separate copy lease.
use super::*;

pub(super) enum Action {
    Install,
    Page(HistoryTextValue, usize, Option<u32>),
    /// The name is the one of the button that was clicked.
    Copy(HistoryTextValue, CopySource, String),
}

#[derive(Clone)]
pub(super) enum CopySource {
    Output(u32),
    Diff(String),
}

pub(super) enum Response {
    Install(tools::Loaded),
    Page(Page),
    Copy(String),
}

#[derive(Clone)]
pub(super) struct Page {
    text: SharedString,
    dropped: Option<u32>,
    revision: Option<String>,
}

impl Page {
    pub(super) fn new(
        value: &HistoryTextValue,
        index: usize,
        dropped: Option<u32>,
        text: String,
    ) -> Self {
        let changes = dropped.is_none()
            || dropped == Some(u32::MAX)
            || !History::full_tool_page(value, index);
        Self {
            text: text.into(),
            dropped,
            revision: changes.then(|| value.text_ref.revision.clone()),
        }
    }

    fn current(&self, value: &HistoryTextValue, dropped: Option<u32>) -> bool {
        self.dropped == dropped
            && self
                .revision
                .as_ref()
                .is_none_or(|r| *r == value.text_ref.revision)
    }
}

impl DetailRead {
    // Copy reads and validates the entire field at click time. Keep its
    // control mounted while the last displayed page is being refreshed.
    fn copyable(&self) -> bool {
        self.error.is_none() && self.page.is_some()
    }

    /// A page that grows is read once per step of a stream, not per fragment.
    fn wait(&self, cx: &App) -> Option<Duration> {
        self.page.as_ref()?;
        shown::step_left(self.read_at, cx)
    }

    fn needs_page(&self, value: &HistoryTextValue, dropped: Option<u32>) -> bool {
        self.job.is_none()
            && self
                .page
                .as_ref()
                .is_none_or(|page| !page.current(value, dropped))
    }
}

// Only moving to a different field or page drops an in-flight read. Keep
// the last verified snapshot marked as updating during a rapid head trim.
pub(super) fn selection(
    id: &str,
    count: Option<usize>,
    window: &mut Window,
    cx: &mut App,
) -> (Entity<usize>, usize) {
    let page = window.use_keyed_state(format!("page-{id}"), cx, |_, _| 0usize);
    // A preview is temporary. Only the actual page count may clamp the selection.
    let Some(count) = count else {
        return (page, 0);
    };
    let selected = *page.read(cx);
    let index = selected.min(count.saturating_sub(1));
    if selected != index {
        page.update(cx, |previous, _| *previous = index);
    }
    (page, index)
}

fn mounted_page(
    id: &str,
    sequence: Option<u32>,
    count: usize,
    window: &mut Window,
    cx: &mut App,
) -> (Entity<usize>, usize, Entity<DetailRead>) {
    let (page, index) = selection(id, Some(count), window, cx);
    let state = window.use_keyed_state(format!("chunk-{id}-{sequence:?}-{index}"), cx, |_, _| {
        DetailRead::default()
    });
    (page, index, state)
}

pub(super) fn mounted_copy(
    item: impl std::fmt::Debug,
    window: &mut Window,
    cx: &mut App,
) -> Entity<DetailRead> {
    window.use_keyed_state(format!("copy-read-{item:?}"), cx, |_, _| {
        DetailRead::default()
    })
}

impl Desktop {
    // Use one navigation key on both sides of the inline-to-paged transition.
}
impl Conversation {
    pub(super) fn output_id(&self, item: &HistoryItem, _: &App) -> String {
        let key = self.key;

        let h = self.history.as_ref();
        let field = (
            key,
            &item.session_id,
            h.map(|h| &h.control.epoch),
            &item.turn_id,
            &item.id,
            item.work.as_ref().map(|w| &w.output.text_ref.id),
        );
        format!("output-{field:?}")
    }

    #[allow(clippy::too_many_arguments)]
    fn output_slice(
        &self,
        item: &HistoryItem,
        id: &str,
        index: usize,
        count: usize,
        raw: &str,
        source: String,
        dropped: u32,
        color: Hsla,
        window: &mut Window,
        cx: &mut ViewCx,
    ) -> Div {
        let key = self.key;
        let command = tools::command(item);
        let rendered = prepared(
            &format!("{id}-{index}"),
            format!("{:?}", (source, raw.len(), command, dropped)),
            window,
            cx,
            || {
                let clean = display::terminal(raw, command);
                if index == 0 && dropped > 0 {
                    tools::output_prefix(dropped) + &clean
                } else {
                    clean.into_owned()
                }
            },
        );
        let slice = self.tool_slice(id, index, rendered.clone(), color, window, cx);
        #[cfg(feature = "driver")]
        let slice = slice.when(acceptance::measuring_output(cx), |view| {
            view.relative()
                .child(acceptance::output_body(key, index, count, &rendered))
        });
        #[cfg(not(feature = "driver"))]
        let _ = (key, count);
        slice
    }

    pub(super) fn inline_output(
        &self,
        item: &HistoryItem,
        value: &HistoryTextValue,
        dropped: u32,
        color: Hsla,
        window: &mut Window,
        cx: &mut ViewCx,
    ) -> Div {
        let id = self.output_id(item, cx);
        let count = value
            .complete
            .then(|| History::text_pages(value).unwrap_or(1));
        let (page, index) = selection(&id, count, window, cx);
        let count = count.unwrap_or(1);
        let raw = History::inline_output(&value.preview, index);
        // A full page of a growing output stays as it is, like `Page`.
        let source = if dropped != u32::MAX && History::full_tool_page(value, index) {
            let sequence = self
                .history
                .as_ref()
                .and_then(|h| h.item_sequence(&item.turn_id, &item.id));
            format!("full-{sequence:?}")
        } else {
            value.text_ref.revision.clone()
        };
        let mut body = self.output_slice(
            item, &id, index, count, raw, source, dropped, color, window, cx,
        );
        if count > 1 {
            body = body.child(pager(
                &id,
                page,
                index,
                count,
                transcript(Palette::current(cx)),
                cx,
            ));
        }
        body
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn large_field(
        &self,
        item: &HistoryItem,
        value: &HistoryTextValue,
        count: usize,
        dropped: Option<u32>,
        color: Hsla,
        window: &mut Window,
        cx: &mut ViewCx,
    ) -> (Div, bool) {
        let Some(history) = self.history.as_ref() else {
            return (div(), false);
        };
        let Some(request) = history.tool_request(item, Target::Field(value.clone())) else {
            return (div(), false);
        };
        let id = if dropped.is_some() {
            self.output_id(item, cx)
        } else {
            format!("large-{:?}", (self.output_id(item, cx), &value.text_ref.id))
        };
        let sequence = history.item_sequence(&item.turn_id, &item.id);
        let (page, index, state) = mounted_page(&id, sequence, count, window, cx);
        let p = transcript(Palette::current(cx));
        let mut body = column().w_full().gap(px(4.));
        let read = state.read(cx);
        if read.needs_page(value, dropped) {
            if let Some(error) = read
                .error
                .clone()
                .filter(|_| read.failed_revision.as_ref() == Some(&value.text_ref.revision))
            {
                let field = value.clone();
                let retry = state.clone();
                body = body.child(row().child(caption(error, p).flex_1()).child(button(
                    format!("retry-{id}"),
                    "Retry",
                    p,
                    cx,
                    move |s, w, cx| {
                        s.start_tool_read(
                            request.clone(),
                            Action::Page(field.clone(), index, dropped),
                            &retry,
                            w,
                            cx,
                        );
                    },
                )));
            } else if let Some(wait) = read.wait(cx) {
                // Its end draws the row again, which then reads the newest text.
                let job = cx.spawn({
                    let state = state.downgrade();
                    async move |_, cx| {
                        cx.background_executor().timer(wait).await;
                        let _ = state.update(cx, |read, cx| {
                            read.job = None;
                            cx.notify();
                        });
                    }
                });
                state.update(cx, |read, _| read.job = Some(job));
            } else {
                self.start_tool_read(
                    request,
                    Action::Page(value.clone(), index, dropped),
                    &state,
                    window,
                    cx,
                );
            }
        }
        if state.read(cx).page.is_none() && state.read(cx).error.is_none() {
            body = body.child(caption("Loading…", p));
        }
        if let Some(snapshot) = state.read(cx).page.clone() {
            // A page that only grew shows its own text, without the newest part.
            if snapshot.dropped != dropped && state.read(cx).job.is_some() {
                body = body.child(caption("Updating output…", p));
            }
            let slice = match snapshot.dropped {
                Some(bytes) => self.output_slice(
                    item,
                    &id,
                    index,
                    count,
                    &snapshot.text,
                    // A stable page names no revision. Its reader is new
                    // whenever the field was replaced.
                    format!("{:?}", (state.entity_id(), &snapshot.revision)),
                    bytes,
                    color,
                    window,
                    cx,
                ),
                None => self.tool_slice(&id, index, snapshot.text.clone(), color, window, cx),
            };
            #[cfg(feature = "driver")]
            let slice = slice.when(
                item.kind == ItemKind::FileChange
                    && dropped.is_none()
                    && acceptance::measuring_output(cx),
                |view| {
                    view.relative().child(acceptance::output_body(
                        self.key,
                        index,
                        count,
                        &snapshot.text,
                    ))
                },
            );
            body = body.child(slice);
        }
        let copyable = state.read(cx).copyable();
        (body.child(pager(&id, page, index, count, p, cx)), copyable)
    }
}
#[cfg(all(test, feature = "driver"))]
mod tests {
    use super::{History, HistoryTextValue, Page, mounted_copy, mounted_page};
    use gpui::{Context, Entity, IntoElement, Render, Window, div};
    use std::sync::Arc;

    #[gpui::test]
    fn streaming_preserves_only_the_mounted_output_prefix(cx: &mut gpui::TestAppContext) {
        #[derive(Default)]
        struct Output {
            sequence: u32,
            revision: u32,
            dropped: u32,
            bytes: usize,
            page: Option<Entity<usize>>,
            reads: usize,
            visible: usize,
            pending: Option<Page>,
            lease: std::sync::Weak<()>,
            copy: std::sync::Weak<()>,
        }

        impl Render for Output {
            fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
                let value = HistoryTextValue {
                    text_ref: bytebite_code_contracts::HistoryTextRef {
                        id: "output".into(),
                        revision: self.revision.to_string(),
                    },
                    preview: "stream".into(),
                    byte_length: self.bytes.to_string(),
                    complete: false,
                };
                let (page, index, state) = mounted_page(
                    "output",
                    Some(self.sequence),
                    History::tool_pages(&value).unwrap(),
                    window,
                    cx,
                );
                let copy = mounted_copy("item", window, cx);
                if self.revision == 0 {
                    self.copy = Arc::downgrade(&copy.read(cx).lease);
                }
                self.page = Some(page);
                self.visible = index;
                state.update(cx, |read, cx| {
                    if read.needs_page(&value, Some(self.dropped)) {
                        self.reads += 1;
                        self.pending = Some(Page::new(
                            &value,
                            index,
                            Some(self.dropped),
                            "loaded".into(),
                        ));
                        read.job = Some(cx.spawn(async |_, _| std::future::pending().await));
                    }
                    if (10..=12).contains(&self.revision) {
                        // While the head is moving, keep the last verified text
                        // and its original byte counter, not a newer caption.
                        assert_eq!(read.page.as_ref().and_then(|p| p.dropped), Some(0));
                        assert!(read.copyable());
                    }
                    if matches!(self.revision, 3 | 7..=9 | 12..) && read.job.take().is_some() {
                        let page = self.pending.take().unwrap();
                        if page.dropped == Some(self.dropped) {
                            read.page = Some(page);
                        }
                    }
                    if self.revision == 13 {
                        assert!(read.copyable());
                    }
                    self.lease = Arc::downgrade(&read.lease);
                });
                div()
            }
        }

        const PAGE: usize = 16 * 1024;
        let (view, cx) = cx.add_window_view(|_, _| Output {
            bytes: 6 * PAGE,
            ..Default::default()
        });
        let mut frame = |select: Option<usize>, bytes, dropped, sequence| {
            let lease = view.update(cx, |output, cx| {
                if let Some(index) = select {
                    output
                        .page
                        .as_ref()
                        .unwrap()
                        .update(cx, |page, _| *page = index);
                }
                output.bytes = bytes;
                output.dropped = dropped;
                output.sequence = sequence;
                output.revision += 1;
                cx.notify();
                output.lease.clone()
            });
            cx.run_until_parked();
            cx.update(|_, cx| {
                let output = view.read(cx);
                assert!(output.copy.upgrade().is_some());
                (output.visible, output.reads, lease.upgrade().is_some())
            })
        };
        assert_eq!(frame(Some(5), 6 * PAGE, 0, 0), (5, 2, false));
        assert_eq!(frame(None, 6 * PAGE + 1, 0, 0), (5, 2, true));
        assert_eq!(frame(None, 6 * PAGE + 2, 0, 0), (5, 2, true));
        assert_eq!(frame(None, 6 * PAGE + 3, 0, 0), (5, 2, true));
        assert_eq!(frame(Some(6), 6 * PAGE + 4, 0, 0), (6, 3, false));
        assert_eq!(frame(None, 6 * PAGE + 5, 0, 0), (6, 3, true));
        assert_eq!(frame(None, 6 * PAGE + 6, 0, 0), (6, 3, true));
        // Catch up once after the pending read finishes. No more reads once full.
        assert_eq!(frame(None, 7 * PAGE, 0, 0), (6, 4, true));
        assert_eq!(frame(None, 7 * PAGE + 1, 0, 0), (6, 4, true));
        assert_eq!(frame(None, 7 * PAGE, 1, 0), (6, 5, true));
        assert_eq!(frame(None, 7 * PAGE, 2, 0), (6, 5, true));
        assert_eq!(frame(None, 7 * PAGE, 3, 0), (6, 5, true));
        assert_eq!(frame(None, 7 * PAGE, 3, 0), (6, 6, true));
        assert_eq!(frame(None, 7 * PAGE, u32::MAX, 0), (6, 7, true));
        assert_eq!(frame(None, 7 * PAGE, u32::MAX, 0), (6, 8, true));
        assert_eq!(frame(None, 5 * PAGE, u32::MAX, 0), (4, 9, false));
        // A page no longer in the retained range must not silently reappear.
        assert_eq!(frame(None, 7 * PAGE, u32::MAX, 0), (4, 10, true));
        // Settlement replaces the read lease, but keeps the reader's position.
        assert_eq!(frame(None, 7 * PAGE, 0, 1), (4, 11, false));
    }
}
