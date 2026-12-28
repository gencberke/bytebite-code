//! A large field keeps only the mounted page. Copy reads the raw bytes again
//! on demand, under the same revision check and cancellation lease.
use super::*;

pub(super) enum Action {
    Install,
    Page(HistoryTextValue, usize),
    Copy(HistoryTextValue, u32),
}

pub(super) enum Response {
    Install(tools::Loaded),
    Page(String),
    Copy(String),
}

impl Desktop {
    pub(super) fn large_field(
        &self,
        key: TabId,
        item: &HistoryItem,
        value: &HistoryTextValue,
        count: usize,
        dropped: Option<u32>,
        color: Hsla,
        window: &mut Window,
        cx: &mut Cx,
    ) -> Div {
        let tab = &self.tabs[&key];
        let Some(history) = tab.history.as_ref() else {
            return div();
        };
        let Some(request) = history.tool_request(item, Target::Field(value.clone())) else {
            return div();
        };
        let id = format!(
            "large-{key}-{}-{}-{}-{}-{:?}-{:?}-{dropped:?}",
            tab.generation,
            item.id,
            item.session_id,
            history.control.epoch,
            history.item_sequence(&item.turn_id, &item.id),
            value.text_ref
        );
        let page = window.use_keyed_state(format!("page-{id}"), cx, |_, _| 0usize);
        let index = (*page.read(cx)).min(count - 1);
        let state = window.use_keyed_state(format!("chunk-{id}-{index}"), cx, |_, _| {
            DetailRead::default()
        });
        let p = transcript(self.palette);
        let mut body = column().w_full().gap(px(4.));
        let read = state.read(cx);
        if read.job.is_some() {
            body = body.child(caption(
                if read.page.is_some() {
                    "Copying…"
                } else {
                    "Loading…"
                },
                p,
            ));
        } else if read.page.is_none() {
            if let Some(error) = read.error.clone() {
                let field = value.clone();
                // Keep navigation usable even if this particular chunk is unreadable.
                let retry = row().child(caption(error, p).flex_1()).child(button(
                    format!("retry-{id}"),
                    "Retry",
                    p,
                    cx,
                    move |s, w, cx| {
                        s.start_tool_read(
                            key,
                            request.clone(),
                            Action::Page(field.clone(), index),
                            &state,
                            w,
                            cx,
                        );
                    },
                ));
                return body
                    .child(retry)
                    .child(pager(&id, page, index, count, p, cx));
            }
            self.start_tool_read(
                key,
                request,
                Action::Page(value.clone(), index),
                &state,
                window,
                cx,
            );
            return caption("Loading…", p);
        } else if let Some(bytes) = dropped {
            if let Some(error) = read.error.clone() {
                body = body.child(caption(error, p));
            }
            let field = value.clone();
            let copy = state.clone();
            body = body.child(
                icon(
                    format!("copy-{id}"),
                    "Copy output",
                    "copy",
                    p,
                    cx,
                    move |s, w, cx| {
                        if !s.covered() && s.visible_tabs().any(|k| k == key) {
                            s.start_tool_read(
                                key,
                                request.clone(),
                                Action::Copy(field.clone(), bytes),
                                &copy,
                                w,
                                cx,
                            );
                        }
                    },
                )
                .size(px(22.))
                .self_end(),
            );
        }
        if let Some(text) = state.read(cx).page.as_deref() {
            let rendered = if let Some(bytes) = dropped {
                let clean = display::terminal(text, tools::command(item));
                if index == 0 && bytes > 0 {
                    std::borrow::Cow::Owned(tools::output_prefix(bytes) + &clean)
                } else {
                    clean
                }
            } else {
                std::borrow::Cow::Borrowed(text)
            };
            body = body.child(self.tool_slice(&id, index, &rendered, color));
        }
        body.child(pager(&id, page, index, count, p, cx))
    }
}
