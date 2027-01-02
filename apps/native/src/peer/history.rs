use super::*;
use crate::remote::SearchHit;
use bytebite_code_contracts::{HistoryTextRef, ItemKind, MessageAuthor, SessionMessageMatch};

#[derive(Clone)]
enum Source {
    Turn(String),
    Children,
    Child(String, String),
}

pub(super) struct Activity {
    source: Source,
    page: HistoryPage<HistoryItem>,
}

impl Source {
    async fn fetch(
        self,
        remote: &Remote,
        peer: &Peer,
        session: &str,
        window: HistoryWindow,
    ) -> Result<Page, String> {
        let invalid = "The remote computer returned a different activity page.";
        let page = match &self {
            Source::Turn(turn) => {
                remote
                    .items(peer, session, turn, HistoryItemCollection::All, window)
                    .await?
            }
            Source::Children | Source::Child(..) => {
                let (parent, call) = match &self {
                    Source::Child(child, _) => (
                        child.as_str(),
                        Call::ChildActivity {
                            session_id: session.into(),
                            child_item_id: child.clone(),
                            window,
                        },
                    ),
                    _ => (
                        session,
                        Call::Children {
                            session_id: session.into(),
                            window,
                            list: true,
                        },
                    ),
                };
                let Reply::Activity { page } = remote.peer_request(peer, call).await? else {
                    return Err(invalid.into());
                };
                if page.session_id != session
                    || page.parent_id.as_deref() != Some(parent)
                    || !page.entries.iter().all(|item| {
                        item.session_id == session
                            && match &self {
                                Source::Children => {
                                    item.kind == ItemKind::Subagent && item.subagent.is_some()
                                }
                                Source::Child(id, _) => item.child_item_id.as_ref() == Some(id),
                                _ => false,
                            }
                    })
                {
                    return Err(invalid.into());
                }
                page
            }
        };
        Ok(Page::Activity(Activity { source: self, page }))
    }
}

fn matches_hit(item: &HistoryItem, hit: &SessionMessageMatch) -> bool {
    let kind = match hit.author {
        MessageAuthor::User => ItemKind::UserMessage,
        MessageAuthor::Assistant => ItemKind::AssistantMessage,
    };
    item.session_id == hit.session_id
        && item.turn_id == hit.turn_id
        && item.id == hit.message_id
        && item.kind == kind
        && !hit.text_ref.id.is_empty()
        && item.text.text_ref == hit.text_ref
}

async fn matched_message(
    remote: &Remote,
    peer: &Peer,
    id: &str,
    target: SearchHit,
) -> Result<Page, String> {
    let hit = target.hit();
    let invalid = "This message changed. Search again.";
    if hit.session_id != id {
        return Err(invalid.into());
    }
    let page = remote
        .items(
            peer,
            id,
            &hit.turn_id,
            HistoryItemCollection::All,
            HistoryWindow::Around {
                anchor_id: hit.message_id.clone(),
            },
        )
        .await?;
    if !page.entries.iter().any(|item| matches_hit(item, hit)) {
        return Err(invalid.into());
    }
    let (chunk, range) = locate::message(remote, peer, &page.epoch, target).await?;
    Ok(Page::Text(chunk, Some(range)))
}

#[derive(Clone)]
enum Read {
    Timeline(HistoryWindow),
    Activity(Source, HistoryWindow),
    Match(SearchHit),
    Text(HistoryTextRef, HistoryTextWindow),
}

enum Page {
    Timeline(HistoryPage<TurnOverview>),
    Activity(Activity),
    Text(HistoryTextChunk, Option<std::ops::Range<usize>>),
}

impl Page {
    fn epoch(&self) -> &str {
        match self {
            Self::Timeline(p) => &p.epoch,
            Self::Activity(p) => &p.page.epoch,
            Self::Text(p, _) => &p.epoch,
        }
    }
}

impl PeerView {
    pub(super) fn subagent_button(&self, cx: &Context<Self>) -> Button {
        self.read_button(
            "subagents",
            "Subagents",
            Read::Activity(Source::Children, HistoryWindow::Latest),
            cx,
        )
    }

    pub(super) fn open_match(&mut self, hit: SearchHit, cx: &mut Context<Self>) {
        self.read(Read::Match(hit), cx);
    }

    fn read(&mut self, read: Read, cx: &mut Context<Self>) {
        if self.reading.is_some() || self.sending || self.disconnected {
            return;
        }
        let Some(id) = self.selected.clone() else {
            return;
        };
        let remote = self.remote.clone();
        let peer = self.peer.clone();
        let selected = id.clone();
        let matching = matches!(read, Read::Match(_));
        self.locating = matching;
        let latest = matches!(read, Read::Timeline(HistoryWindow::Latest));
        self.reading = Some(cx.spawn(async move |this, cx| {
            let result = owned_read(async move {
                match read {
                    Read::Timeline(window) => {
                        remote.history(&peer, &id, window).await.map(Page::Timeline)
                    }
                    Read::Activity(source, window) => {
                        source.fetch(&remote, &peer, &id, window).await
                    }
                    Read::Match(hit) => matched_message(&remote, &peer, &id, hit).await,
                    Read::Text(reference, window) => remote
                        .text(&peer, &id, reference, window)
                        .await
                        .map(|chunk| Page::Text(chunk, None)),
                }
            })
            .await;
            let _ = this.update(cx, |this, cx| {
                this.reading = None;
                this.locating = false;
                if this.disconnected || this.selected.as_ref() != Some(&selected) {
                    return;
                }
                if let Ok(Ok(page)) = result
                    && this
                        .snapshot
                        .as_ref()
                        .is_some_and(|s| s.epoch == page.epoch())
                {
                    let previous = std::mem::replace(&mut this.scroll, ScrollHandle::new());
                    match page {
                        Page::Timeline(p) => {
                            this.page = Some(p);
                            if this.page.as_ref().is_some_and(|page| !page.has_newer) {
                                if latest {
                                    this.scroll.scroll_to_bottom();
                                }
                                this.reload(None, cx);
                            }
                        }
                        Page::Activity(p) => {
                            if this.items.is_none() {
                                this.timeline_scroll = Some(previous);
                            }
                            this.items = Some(p);
                        }
                        Page::Text(p, range) => {
                            this.highlight = range;
                            if this.chunk.is_none() {
                                this.text_return = Some(previous);
                            }
                            this.chunk = Some(p);
                        }
                    }
                } else {
                    this.notice = Some(if matching {
                        "Could not locate the match. Search again or open the session history."
                            .into()
                    } else {
                        "This page is no longer available. Refresh the remote session.".into()
                    });
                }
                cx.notify();
            });
        }));
        cx.notify();
    }

    fn read_button(
        &self,
        id: impl Into<ElementId>,
        label: impl Into<SharedString>,
        read: Read,
        cx: &Context<Self>,
    ) -> Button {
        Button::new(id)
            .small()
            .ghost()
            .label(label)
            .disabled(self.reading.is_some() || self.sending)
            .on_click(cx.listener(move |this, _, _, cx| this.read(read.clone(), cx)))
    }

    fn preview(&self, id: String, value: &HistoryTextValue, cx: &Context<Self>) -> Div {
        self.expand(div().child(value.preview.clone()), id, value, cx)
    }

    fn expand(&self, body: Div, id: String, value: &HistoryTextValue, cx: &Context<Self>) -> Div {
        if value.complete {
            return body;
        }
        body.child(self.read_button(
            id,
            "Read full text",
            Read::Text(value.text_ref.clone(), HistoryTextWindow::Head),
            cx,
        ))
    }

    fn item(&self, item: &HistoryItem, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let p = self.palette;
        let mut body = div().flex().flex_col().flex_shrink_0().min_w_0().gap_2();
        let id = format!("remote-{}-{}-{}", self.visit, item.session_id, item.id);
        if let Some(child) = &item.subagent {
            body = body
                .child(
                    div()
                        .font_weight(FontWeight::MEDIUM)
                        .child(child.title.clone()),
                )
                .child(self.note(format!("{:?}", child.state)));
            for text in [
                child.brief.as_ref(),
                child.progress.as_ref(),
                child.result.as_ref().or(child.last_message.as_ref()),
                child.failure.as_ref(),
            ]
            .into_iter()
            .flatten()
            {
                body = body.child(text.clone());
            }
            body = body.child(self.read_button(
                format!("child-{id}"),
                "View subagent activity",
                Read::Activity(
                    Source::Child(item.id.clone(), child.title.clone()),
                    HistoryWindow::Latest,
                ),
                cx,
            ));
        }
        match item.kind {
            ItemKind::UserMessage => {
                body = body
                    .bg(p.user_message)
                    .rounded_lg()
                    .px_3()
                    .py_2()
                    .child(item.text.preview.clone());
            }
            ItemKind::AssistantMessage => {
                body = body.child(
                    if item.completed && item.text.complete && item.child_item_id.is_none() {
                        crate::message::reply(
                            &id,
                            &item.text.preview,
                            p,
                            Default::default(),
                            window,
                            cx,
                        )
                    } else {
                        crate::message::assistant(
                            &id,
                            &item.text.preview,
                            item.completed,
                            p,
                            window,
                            cx,
                        )
                    },
                );
            }
            _ => {
                body = body.child(self.note(format!("{:?}", item.kind)));
                if !item.text.preview.is_empty() {
                    body = body.child(item.text.preview.clone());
                }
            }
        }
        if let Some(work) = &item.work {
            body = body
                .child(self.preview(format!("title-{id}"), &work.title, cx))
                .child(self.note(format!("{:?}", work.status)));
            if !work.output.preview.is_empty() || !work.output.complete {
                body = body.child(
                    self.preview(format!("output-{id}"), &work.output, cx)
                        .bg(p.code)
                        .rounded_md()
                        .p_2()
                        .text_size(px(p.code_size)),
                );
            }
        }
        self.expand(body, id, &item.text, cx)
    }

    fn back(&self, cx: &Context<Self>) -> Button {
        Button::new("back-to-history")
            .small()
            .ghost()
            .label(if self.chunk.is_some() && self.items.is_some() {
                "Back to activity"
            } else {
                "Back to session"
            })
            .on_click(cx.listener(|this, _, _, cx| {
                this.reading = None;
                if this.chunk.take().is_some() {
                    this.highlight = None;
                    this.scroll = this.text_return.take().unwrap_or_else(ScrollHandle::new);
                } else {
                    this.items = None;
                    this.scroll = this
                        .timeline_scroll
                        .take()
                        .unwrap_or_else(ScrollHandle::new);
                }
                if this.items.is_none() && this.page.as_ref().is_some_and(|p| !p.has_newer) {
                    this.reload(None, cx);
                }
                cx.notify();
            }))
    }

    pub(super) fn history(&self, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let mut body = div()
            .flex()
            .flex_col()
            .flex_shrink_0()
            .min_w_0()
            .w_full()
            .gap_4()
            .p_4()
            .text_size(px(self.palette.chat_size));
        if let Some(page) = &self.chunk {
            body = body.child(self.back(cx)).child(self.note(format!(
                "Bytes {}–{} of {}",
                page.start_byte, page.end_byte, page.total_bytes
            )));
            if let Some(cursor) = &page.before_cursor {
                body = body.child(self.read_button(
                    "prev-text",
                    "Previous text",
                    Read::Text(
                        page.text_ref.clone(),
                        HistoryTextWindow::Before {
                            cursor: cursor.clone(),
                        },
                    ),
                    cx,
                ));
            }
            if let Some(range) = self.highlight.clone() {
                let style = HighlightStyle {
                    color: Some(self.palette.accent),
                    font_weight: Some(FontWeight::BOLD),
                    ..Default::default()
                };
                body = body.child(
                    StyledText::new(SharedString::from(page.text.clone()))
                        .with_highlights([(range, style)]),
                );
            } else {
                body = body.child(page.text.clone());
            }
            if let Some(cursor) = &page.after_cursor {
                body = body.child(self.read_button(
                    "next-text",
                    "Next text",
                    Read::Text(
                        page.text_ref.clone(),
                        HistoryTextWindow::After {
                            cursor: cursor.clone(),
                        },
                    ),
                    cx,
                ));
            }
            return body;
        }
        if let Some(Activity { source, page }) = &self.items {
            body = body.child(self.back(cx));
            let title = match source {
                Source::Turn(_) => "Turn activity",
                Source::Children => "Subagents",
                Source::Child(_, title) => title.as_str(),
            };
            body = body
                .child(
                    div()
                        .font_weight(FontWeight::MEDIUM)
                        .child(title.to_owned()),
                )
                .child(self.read_button(
                    "latest-activity",
                    "Latest activity",
                    Read::Activity(source.clone(), HistoryWindow::Latest),
                    cx,
                ));
            if page.entries.is_empty() {
                body = body.child(self.note("No activity to show."));
            }
            if let Some(cursor) = &page.before_cursor {
                body = body.child(self.read_button(
                    "prev-activity",
                    "Earlier activity",
                    Read::Activity(
                        source.clone(),
                        HistoryWindow::Before {
                            cursor: cursor.clone(),
                        },
                    ),
                    cx,
                ));
            }
            for item in &page.entries {
                body = body.child(self.item(item, window, cx));
            }
            if let Some(cursor) = &page.after_cursor {
                body = body.child(self.read_button(
                    "next-activity",
                    "More activity",
                    Read::Activity(
                        source.clone(),
                        HistoryWindow::After {
                            cursor: cursor.clone(),
                        },
                    ),
                    cx,
                ));
            }
            return body;
        }
        let Some(page) = &self.page else {
            return body;
        };
        if let Some(cursor) = &page.before_cursor {
            body = body.child(self.read_button(
                "older",
                "Earlier turns",
                Read::Timeline(HistoryWindow::Before {
                    cursor: cursor.clone(),
                }),
                cx,
            ));
        }
        for (index, t) in page.entries.iter().enumerate() {
            if let Some(item) = &t.opening_notice {
                body = body.child(self.item(item, window, cx));
            }
            if let Some(item) = &t.user_message {
                body = body.child(self.item(item, window, cx));
            }
            let status = match t.status {
                TurnStatus::Working => "Working",
                TurnStatus::Stopping => "Stopping",
                TurnStatus::Completed => "Completed",
                TurnStatus::Failed => "Failed",
                TurnStatus::Interrupted => "Interrupted",
            };
            body = body.child(self.read_button(
                format!("turn-{index}"),
                format!("{status} · View activity ({})", t.item_count),
                Read::Activity(Source::Turn(t.id.clone()), HistoryWindow::Latest),
                cx,
            ));
            if let Some(item) = &t.final_assistant_message {
                body = body.child(self.item(item, window, cx));
            }
            if let Some(button) = self.fork_button(Some(index), cx) {
                body = body.child(button);
            }
            if let Some(error) = &t.error {
                body = body.child(
                    self.preview(format!("error-{index}"), error, cx)
                        .text_color(self.palette.danger),
                );
            }
        }
        if let Some(cursor) = &page.after_cursor {
            body = body.child(self.read_button(
                "newer",
                "Later turns",
                Read::Timeline(HistoryWindow::After {
                    cursor: cursor.clone(),
                }),
                cx,
            ));
        }
        if page.has_newer {
            body = body.child(self.read_button(
                "latest",
                "Jump to latest",
                Read::Timeline(HistoryWindow::Latest),
                cx,
            ));
        }
        body
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[::core::prelude::v1::test]
    fn a_reused_message_id_cannot_redirect_a_search_hit() {
        let hit = SessionMessageMatch {
            session_id: "s".into(),
            turn_id: "t".into(),
            message_id: "m".into(),
            text_ref: HistoryTextRef {
                id: "body".into(),
                revision: "r1".into(),
            },
            author: MessageAuthor::Assistant,
            created_at_ms: 0.,
            snippet: "found".into(),
            snippet_matches: vec![],
            find_query: "found".into(),
        };
        let item = HistoryItem {
            id: hit.message_id.clone(),
            session_id: hit.session_id.clone(),
            turn_id: hit.turn_id.clone(),
            position: 0,
            kind: ItemKind::AssistantMessage,
            completed: true,
            created_at_ms: 0.,
            text: HistoryTextValue {
                preview: "found".into(),
                complete: true,
                byte_length: "5".into(),
                text_ref: hit.text_ref.clone(),
            },
            attachments: None,
            skills: None,
            work: None,
            subagent: None,
            child_item_id: None,
            sender_session_id: None,
            child_request: None,
            compaction: None,
            inline_compaction: None,
            delegated_task_ids: None,
        };
        assert!(matches_hit(&item, &hit));
        let changes: [fn(&mut SessionMessageMatch); 5] = [
            |h| h.session_id.push('2'),
            |h| h.turn_id.push('2'),
            |h| h.message_id.push('2'),
            |h| h.text_ref.revision.push('2'),
            |h| h.author = MessageAuthor::User,
        ];
        for change in changes {
            let mut stale = hit.clone();
            change(&mut stale);
            assert!(!matches_hit(&item, &stale));
        }
    }
}
