//! Each mounted row owns a single page. Reads share the tool budget and
//! never install expanded text or answer collections into Session control.
use super::*;
use bytebite_code_contracts::{HistoryPage, HistoryReadError, HistoryTextRef, HistoryWindow};
use bytebite_code_native_client::workspace_access::LocalWorkspace;

#[derive(Clone, Debug)]
pub(super) enum Revision {
    Requests(u32),
    Message(String, HistoryTextRef, String),
    TextPage {
        item: String,
        field: String,
        sequence: u32,
        index: usize,
        partial: Option<String>,
    },
    Error(HistoryTextRef, String),
}

#[derive(Clone, Debug)]
pub(super) struct Scope {
    pub(super) key: TabId,
    generation: u64,
    epoch: String,
    session: String,
    pub(super) turn: String,
    revision: Revision,
}

#[derive(Clone, Copy, PartialEq)]
enum MessageView {
    Preview,
    /// The reader folded the text, so it does not load by itself again.
    Folded,
    /// Reads the whole text because the preview came into view.
    Auto,
    Expand,
    Pages,
}

struct Read<T> {
    lease: Arc<()>,
    job: Option<Task<()>>,
    result: Option<Result<Arc<T>, String>>,
    previous: Option<Arc<T>>,
    partial: Option<String>,
    read_at: Option<Instant>,
}

impl Revision {
    fn partial(&self) -> Option<&str> {
        match self {
            Self::TextPage { partial, .. } => partial.as_deref(),
            _ => None,
        }
    }
}

impl<T: 'static> Read<T> {
    fn mounted(id: &str, window: &mut Window, cx: &mut App) -> Entity<Self> {
        window.use_keyed_state(format!("read-{id}"), cx, |_, _| Self {
            lease: Arc::new(()),
            job: None,
            result: None,
            previous: None,
            partial: None,
            read_at: None,
        })
    }

    fn current(&self, revision: &Revision) -> Option<&Result<Arc<T>, String>> {
        self.result
            .as_ref()
            .filter(|_| self.partial.as_deref() == revision.partial())
    }

    fn finish(&mut self, revision: &Revision, result: Result<T, String>) {
        self.partial = revision.partial().map(str::to_owned);
        // Keep exactly one successful page, including across failed retries.
        self.previous = if result.is_err() {
            self.snapshot()
        } else {
            None
        };
        self.result = Some(result.map(Arc::new));
    }

    /// The end of a growing page is read once per step of a stream, not per
    /// fragment.
    fn wait(&self, revision: &Revision, cx: &App) -> Option<Duration> {
        revision.partial()?;
        self.snapshot()?;
        shown::step_left(self.read_at, cx)
    }

    fn snapshot(&self) -> Option<Arc<T>> {
        match &self.result {
            Some(Ok(value)) => Some(value.clone()),
            _ => self.previous.clone(),
        }
    }

    fn retry(&mut self) {
        if matches!(self.result, Some(Err(_))) {
            self.result = None;
        }
    }
}

impl Scope {
    pub(super) fn new(
        conversation: &Conversation,
        turn: &TurnOverview,
        revision: Revision,
    ) -> Option<Self> {
        let tab = conversation;
        let history = tab.history.as_ref()?;
        let scope = Self {
            key: conversation.key,
            generation: tab.generation,
            epoch: history.control.epoch.clone(),
            session: turn.session_id.clone(),
            turn: turn.id.clone(),
            revision,
        };
        scope.mounted(conversation).then_some(scope)
    }

    // Keep the cursor when reopening the same session in this tab. Reads
    // still validate the tab generation and the exact revision on completion.
    pub(super) fn location(&self) -> impl std::fmt::Debug + '_ {
        (self.key, &self.epoch, &self.session, &self.turn)
    }

    fn mounted(&self, conversation: &Conversation) -> bool {
        let tab = conversation;
        let Some(history) = &tab.history else {
            return false;
        };
        tab.session.as_ref() == Some(&self.session)
            && history.control.epoch == self.epoch
            && history.control.session_id == self.session
            && match &self.revision {
                Revision::Requests(seq) => history.request_sequence(&self.turn) == Some(*seq),
                Revision::Message(id, field, bytes) => history.turns.iter().any(|turn| {
                    turn.id == self.turn
                        && turn.session_id == self.session
                        && history
                            .items
                            .get(&self.turn)
                            .into_iter()
                            .flatten()
                            .chain(&turn.user_message)
                            .chain(&turn.final_assistant_message)
                            .chain(&turn.opening_notice)
                            .any(|item| {
                                item.id == *id
                                    && item.turn_id == self.turn
                                    && item.session_id == self.session
                                    && std::iter::once(&item.text)
                                        .chain(item.work.iter().map(|work| &work.output))
                                        .any(|value| {
                                            !value.complete
                                                && value.text_ref == *field
                                                && value.byte_length == *bytes
                                        })
                            })
                }),
                Revision::TextPage {
                    item,
                    field,
                    sequence,
                    index,
                    ..
                } => {
                    history.item_sequence(&self.turn, item) == Some(*sequence)
                        && history.items.get(&self.turn).is_some_and(|rows| {
                            rows.iter().any(|row| {
                                row.id == *item
                                    && row.turn_id == self.turn
                                    && row.session_id == self.session
                                    && matches!(
                                        row.kind,
                                        ItemKind::AssistantMessage | ItemKind::Plan
                                    )
                                    && !row.completed
                                    && row.text.text_ref.id == *field
                                    && !row.text.complete
                                    && History::text_pages(&row.text).is_some_and(|n| *index < n)
                            })
                        })
                }
                Revision::Error(field, bytes) => history.turns.iter().any(|turn| {
                    turn.id == self.turn
                        && turn.session_id == self.session
                        && !turn.status.is_active()
                        && turn
                            .error
                            .as_ref()
                            .is_some_and(|v| v.text_ref == *field && v.byte_length == *bytes)
                }),
            }
    }

    fn ready(&self, conversation: &Conversation, cx: &App) -> bool {
        conversation.services.model.read(cx).snapshot.epoch == self.epoch
            && conversation.generation == self.generation
            && conversation.opening.is_none()
    }

    fn read<T: Send + 'static, U: Send + Sync + 'static>(
        &self,
        conversation: &Conversation,
        id: &str,
        window: &mut Window,
        cx: &mut ViewCx,
        load: impl FnOnce(&LocalWorkspace, &Scope, &dyn Fn() -> bool) -> Result<T, String>
        + Send
        + 'static,
        finish: impl FnOnce(&mut Conversation, T, &mut App) -> U + 'static,
    ) -> Result<(Arc<U>, Option<Div>), Div> {
        let p = transcript(Palette::current(cx));
        // Do not mount a previous generation's page during a session change.
        let ready = self.ready(conversation, cx);
        if matches!(self.revision, Revision::TextPage { .. }) && !ready {
            let message = if conversation.opening.is_some() {
                "Loading…"
            } else {
                "Session changed. Reload to view details."
            };
            return Err(column().child(caption(message, p)));
        }
        let state = Read::<U>::mounted(id, window, cx);
        if let Some(result) = state.read(cx).current(&self.revision).cloned() {
            let message = match result {
                Ok(value) => return Ok((value, None)),
                Err(message) => message,
            };
            let snapshot = state.read(cx).snapshot();
            let retry = button(format!("reload-{id}"), "Retry", p, cx, move |_, _, cx| {
                state.update(cx, |s, _| s.retry());
                cx.notify();
            });
            #[cfg(feature = "driver")]
            let retry = retry.relative().child(acceptance::control_target(
                self.key,
                acceptance::Control::Output(acceptance::OutputControl::MessageRetry),
            ));
            let status = column()
                .gap(px(4.))
                .when(snapshot.is_some(), |el| {
                    el.child(caption("Showing the previous version of this page.", p))
                })
                .child(caption(message, p).text_color(p.danger))
                .child(retry.self_start());
            return match snapshot {
                Some(value) => Ok((value, Some(status))),
                None => Err(status),
            };
        }
        if !ready {
            if state.read(cx).job.is_some() {
                state.update(cx, |s, _| {
                    s.lease = Arc::new(());
                    s.job = None;
                });
            }
            if conversation.opening.is_none() {
                return Err(column().child(caption("Session changed. Reload to view details.", p)));
            }
        } else if state.read(cx).job.is_some() {
            // Its end draws the row again.
        } else if let Some(wait) = state.read(cx).wait(&self.revision, cx) {
            // The pause ends with a drawing, which reads the newest text.
            let weak = state.downgrade();
            let job = cx.spawn(async move |_, cx| {
                cx.background_executor().timer(wait).await;
                let _ = weak.update(cx, |state, cx| {
                    state.job = None;
                    cx.notify();
                });
            });
            state.update(cx, |s, _| s.job = Some(job));
        } else {
            let weak = state.downgrade();
            let lease = Arc::downgrade(&state.read(cx).lease);
            let scope = self.clone();
            let engine = conversation.workspace.clone();
            let job = cx.spawn_in(window, async move |this, cx| {
                let Ok(permit) = work::READS.acquire().await else {
                    return;
                };
                let target = scope.clone();
                let result = tokio::task::spawn_blocking(move || {
                    let _permit = permit;
                    let cancelled = || lease.upgrade().is_none();
                    if cancelled() {
                        return Err("History read cancelled.".to_owned());
                    }
                    load(&engine, &target, &cancelled)
                })
                .await
                .map_err(|e| e.to_string())
                .and_then(|r| r);
                let _ = this.update_in(cx, |conversation, _, cx| {
                    if let Some(state) = weak.upgrade() {
                        let current = scope.ready(conversation, cx) && scope.mounted(conversation);
                        state.update(cx, |s, cx| {
                            s.job = None;
                            if current {
                                s.finish(
                                    &scope.revision,
                                    result.map(|value| finish(conversation, value, cx)),
                                );
                            }
                        });
                        cx.notify();
                    }
                });
            });
            let now = cx.background_executor().now();
            state.update(cx, |s, _| {
                s.read_at = Some(now);
                s.job = Some(job);
            });
        }
        // A page read can finish behind the stream. Its result stays
        // visible while a single follow-up catches up to the newest revision.
        if let Some(snapshot) = state.read(cx).snapshot() {
            // What a growing page shows is right, and a status would flicker.
            let status = self
                .revision
                .partial()
                .is_none()
                .then(|| column().child(caption("Updating message…", p)));
            return Ok((snapshot, status));
        }
        Err(column().child(caption("Loading…", p)))
    }

    // Only an unfinished assistant field can reuse a validated prefix.
    // Its sequence changes on replacement or a break in the append chain.
    fn live_page(
        &self,
        conversation: &Conversation,
        value: &HistoryTextValue,
        index: usize,
    ) -> Option<Self> {
        let Revision::Message(item, field, _) = &self.revision else {
            return None;
        };
        let history = conversation.history.as_ref()?;
        let page = Self {
            revision: Revision::TextPage {
                item: item.clone(),
                field: field.id.clone(),
                sequence: history.item_sequence(&self.turn, item)?,
                index,
                partial: (!History::full_tool_page(value, index)).then(|| field.revision.clone()),
            },
            ..self.clone()
        };
        page.mounted(conversation).then_some(page)
    }

    fn page_job(&self, id: &str, index: usize) -> String {
        match &self.revision {
            Revision::TextPage { sequence, .. } => {
                format!("{id}-{index}-live-{}-{sequence}", self.generation)
            }
            Revision::Message(..) => format!("{id}-{index}-{:?}", self.revision),
            _ => format!("{id}-{index}"),
        }
    }

    pub(super) fn message(
        &self,
        conversation: &Conversation,
        value: &HistoryTextValue,
        settled: bool,
        preview: Div,
        window: &mut Window,
        cx: &mut ViewCx,
    ) -> Div {
        let Revision::Message(item, field, _) = &self.revision else {
            return preview;
        };
        let id = format!("message-{:?}-{:?}", self.location(), (item, &field.id));
        let expanded = window.use_keyed_state(id.clone(), cx, |_, _| MessageView::Preview);
        // Once a reader is open, settlement may change the revision but
        // must not replace the selected page with a full Markdown layout.
        if *expanded.read(cx) == MessageView::Expand
            && (History::needs_message_pages(value)
                || (History::full_tool_page(value, 0)
                    && self.live_page(conversation, value, 0).is_some()))
        {
            expanded.update(cx, |view, _| *view = MessageView::Pages);
        }
        let highlighted = self.find_hit(conversation, cx).is_some();
        let folded = |view| matches!(view, MessageView::Preview | MessageView::Folded);
        if highlighted && folded(*expanded.read(cx)) {
            // Manual scrolling releases the highlight, not the reader.
            expanded.update(cx, |state, _| *state = MessageView::Expand);
        }
        let view = *expanded.read(cx);
        let open = !folded(view);
        if view == MessageView::Preview
            // Each fragment of a growing text would start the read again.
            && settled
            && loads_by_itself(value)
            && self.ready(conversation, cx)
            && self.live_page(conversation, value, 0).is_none()
        {
            return preview.relative().child(near_view(expanded, cx));
        }
        let toggle = button(
            format!("toggle-{id}"),
            if open { "Show less" } else { "Show full text" },
            Palette::current(cx),
            cx,
            move |conversation, _, cx| {
                if highlighted {
                    conversation.yield_find(cx);
                }
                expanded.update(cx, |state, _| {
                    *state = if open {
                        MessageView::Folded
                    } else {
                        MessageView::Expand
                    };
                });
                cx.notify();
            },
        )
        .aria_expanded(open)
        .self_start();
        #[cfg(feature = "driver")]
        let toggle = toggle.when(!value.complete, |button| {
            use acceptance::{Control, OutputControl};
            let target = if open {
                OutputControl::MessageLess
            } else {
                OutputControl::Message
            };
            button.relative().child(acceptance::control_target(
                self.key,
                Control::Output(target),
            ))
        });
        if !open {
            // The bounded preview does not change while the message grows.
            return preview.child(toggle);
        }
        conversation.reads_item(item);

        // Install ordinary messages so Markdown, attachments and copy keep
        // their normal rendering path. A successful install unmounts this
        // disclosure. If the history budget is full, keep reading by page.
        if matches!(view, MessageView::Auto | MessageView::Expand) {
            let field = value.clone();
            if let Err(status) = self.read(
                conversation,
                &format!("{id}-{:?}", self.revision),
                window,
                cx,
                move |engine, scope, cancelled| {
                    History::expand_cancellable(
                        engine,
                        &scope.epoch,
                        &scope.session,
                        &field,
                        cancelled,
                    )
                },
                move |conversation, full, _| {
                    if let Some(history) = conversation.history.as_mut() {
                        let _ = history.install_text(&full);
                    }
                    conversation.invalidate_gallery();
                },
            ) {
                let preview = preview.child(status);
                return if view == MessageView::Auto {
                    preview
                } else {
                    preview.child(toggle)
                };
            }
        }
        self.text(conversation, value, "", false, window, cx)
            .child(toggle)
    }

    fn find_hit(
        &self,
        conversation: &Conversation,
        cx: &App,
    ) -> Option<std::rc::Rc<message::Find>> {
        let Revision::Message(item, ..) = &self.revision else {
            return None;
        };
        conversation
            .find_hit(cx)
            .filter(|hit| self.ready(conversation, cx) && hit.references(&self.turn, item))
    }

    /// The page that shows the Find match, and the match in that page.
    fn found_page(
        &self,
        conversation: &Conversation,
        value: &HistoryTextValue,
        id: &str,
        hit: &message::Find,
        window: &mut Window,
        cx: &mut ViewCx,
    ) -> Option<(usize, std::ops::Range<usize>)> {
        let Revision::Message(item, ..) = &self.revision else {
            return None;
        };
        // Appended text leaves the place alone, so a growing message is not
        // searched again for each fragment.
        let live = self.live_page(conversation, value, 0);
        let scope = live.as_ref().unwrap_or(self);
        let occurrence = hit.target.position.occurrence;
        let job = scope.page_job(&format!("find-{id}-{occurrence}-{}", hit.query), 0);
        let (item, field, query) = (item.clone(), value.clone(), hit.query.clone());
        let place = scope.read(
            conversation,
            &job,
            window,
            cx,
            move |engine, scope, _| {
                History::find_page(engine, &scope.session, &item, &field, &query, occurrence)
            },
            |_, place, _| place,
        );
        place.ok()?.0.as_ref().clone()
    }

    pub(super) fn text(
        &self,
        conversation: &Conversation,
        value: &HistoryTextValue,
        prefix: &str,
        code: bool,
        window: &mut Window,
        cx: &mut ViewCx,
    ) -> Div {
        let p = transcript(Palette::current(cx));
        let id = match &self.revision {
            Revision::Message(item, field, _) => {
                format!("text-{:?}-{:?}", self.location(), (item, &field.id))
            }
            _ => format!(
                "text-{:?}-{:?}-{}",
                self.location(),
                value.text_ref,
                value.byte_length
            ),
        };
        let mut body = column().w_full().gap(px(4.));
        let hit = self.find_hit(conversation, cx).filter(|_| !value.complete);
        let found = hit
            .as_ref()
            .and_then(|hit| self.found_page(conversation, value, &id, hit, window, cx));
        let content = |index: usize, text: &str, window: &mut Window, cx: &mut ViewCx| {
            let rendered = format!("{prefix}{text}");
            let body = format!("body-{id}-{index}");
            let scroll = reader_scroll(&body, window, cx).read(cx).1.clone();
            let field = reader(body, p, window, cx)
                .max_h(px(256.))
                .when(code, |el| {
                    el.text_color(faint(p))
                        .font_family(crate::scene::mono_font_family(cx))
                });
            #[cfg(feature = "driver")]
            let field = field.when(
                matches!(self.revision, Revision::Requests(_) | Revision::Message(..))
                    && !value.complete
                    && acceptance::measuring_output(cx),
                |field| {
                    field.when_some(History::text_pages(value), |field, count| {
                        field
                            .relative()
                            .child(acceptance::output_body(self.key, index, count, &rendered))
                    })
                },
            );
            if matches!(self.revision, Revision::Message(..)) {
                let mark = hit
                    .as_ref()
                    .zip(found.as_ref())
                    .filter(|(_, (page, range))| {
                        *page == index && rendered.get(range.clone()).is_some()
                    })
                    .map(|(hit, (_, range))| (std::rc::Rc::as_ptr(hit), range.clone()));
                let mut name = format!("selection-{id}-{index}");
                if let Some((hit, _)) = &mark {
                    // Each jump scrolls once, also back to the same match.
                    name.push_str(&format!("-{hit:p}"));
                }
                let mut text = gpui_base::SelectableText::new(SharedString::from(name), rendered)
                    .in_paint_order();
                if let Some((_, range)) = mark {
                    let style = HighlightStyle {
                        color: Some(p.background),
                        background_color: Some(p.foreground),
                        underline: Some(gpui::UnderlineStyle {
                            thickness: px(1.),
                            ..Default::default()
                        }),
                        ..Default::default()
                    };
                    text = text
                        .highlights([(range.clone(), style)])
                        .reveal_range(range)
                        .on_reveal(move |line, window, _| {
                            // The page scrolls inside the transcript, so both move.
                            let view = scroll.bounds();
                            let room = (view.size.height - line.size.height) / 2.;
                            let y = scroll.offset().y - (line.top() - view.top() - room);
                            let y = y.clamp(-scroll.max_offset().y, px(0.));
                            scroll.set_offset(point(scroll.offset().x, y));
                            window.request_autoscroll(view);
                            window.on_next_frame(|window, _| window.refresh());
                        });
                }
                field.child(text)
            } else {
                field.child(rendered)
            }
        };
        if value.complete {
            return body.child(content(0, &value.preview, window, cx));
        }
        let Some(count) = History::text_pages(value) else {
            return body
                .child(content(0, &value.preview, window, cx))
                .child(caption("History text is unavailable.", p));
        };
        let page = window.use_keyed_state(format!("page-{id}"), cx, |_, _| 0usize);
        if let Some((hit, (target, _))) = hit.as_ref().zip(found.as_ref()) {
            // The reader can leave the page again until the next jump.
            let opened = window.use_keyed_state(format!("found-{id}"), cx, |_, _| {
                std::rc::Weak::<message::Find>::new()
            });
            let hit = std::rc::Rc::downgrade(hit);
            if !std::rc::Weak::ptr_eq(opened.read(cx), &hit) {
                opened.update(cx, |opened, _| *opened = hit);
                page.update(cx, |page, _| *page = *target);
            }
        }
        let current = *page.read(cx);
        let index = current.min(count - 1);
        if current != index {
            page.update(cx, |value, _| *value = index);
        }
        let field = value.clone();
        let live = self.live_page(conversation, value, index);
        let scope = live.as_ref().unwrap_or(self);
        let job = scope.page_job(&id, index);
        match scope.read(
            conversation,
            &job,
            window,
            cx,
            move |engine, scope, cancelled| {
                #[cfg(feature = "driver")]
                if acceptance::page_fault() {
                    return Err("Page unavailable.".into());
                }
                History::read_tool_text(
                    engine,
                    &scope.epoch,
                    &scope.session,
                    &field,
                    Some(index),
                    cancelled,
                )
            },
            |_, text, _| text,
        ) {
            Ok((text, status)) => {
                body = body
                    .child(content(index, &text, window, cx))
                    .children(status);
            }
            Err(status) => {
                if index == 0 {
                    body = body.child(content(index, &value.preview, window, cx));
                }
                body = body.child(status);
            }
        }
        if count > 1 {
            body = body.child(work::pager(&id, page, index, count, p, cx));
        }
        body
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn collection<T: Send + Sync + 'static>(
        &self,
        conversation: &Conversation,
        parent: &str,
        name: &'static str,
        window: &mut Window,
        cx: &mut ViewCx,
        read: impl FnOnce(
            &LocalWorkspace,
            &str,
            &str,
            HistoryWindow,
        ) -> Result<HistoryPage<T>, HistoryReadError>
        + Send
        + 'static,
        render: impl FnOnce(&[T], &mut Window, &mut ViewCx) -> Div,
    ) -> Div {
        let id = format!("receipts-{:?}-{name}-{parent}", self.location());
        let state = window.use_keyed_state(id.clone(), cx, |_, _| HistoryWindow::First);
        let target = state.read(cx).clone();
        let parent = parent.to_owned();
        let result = self.read(
            conversation,
            &format!("{id}-{target:?}-{:?}", self.revision),
            window,
            cx,
            move |engine, scope, _| {
                let page = read(engine, &scope.session, &parent, target).map_err(|e| e.message)?;
                if page.parent_id.as_ref() != Some(&parent)
                    || page.session_id != scope.session
                    || page.epoch != scope.epoch
                    || !matches!(scope.revision, Revision::Requests(seq) if page.sequence >= seq)
                {
                    return Err("This request changed while loading.".to_owned());
                }
                Ok(page)
            },
            |_, page, _| page,
        );
        let p = transcript(Palette::current(cx));
        let navigate = |label: &str, target: HistoryWindow| {
            let state = state.clone();
            button(
                format!("{id}-{label}"),
                label.to_owned(),
                p,
                cx,
                move |_, _, cx| {
                    state.update(cx, |s, _| *s = target.clone());
                    cx.notify();
                },
            )
        };
        let page = match result {
            Ok((page, _)) => page,
            Err(status) => {
                return status.when(state.read(cx) != &HistoryWindow::First, |el| {
                    el.child(navigate("First page", HistoryWindow::First).self_start())
                });
            }
        };
        let mut controls = row().gap(px(6.)).flex_wrap();
        if page.has_older
            && let Some(cursor) = &page.before_cursor
        {
            controls = controls.child(navigate(
                &format!("Previous {name}"),
                HistoryWindow::Before {
                    cursor: cursor.clone(),
                },
            ));
        }
        if page.has_newer
            && let Some(cursor) = &page.after_cursor
        {
            controls = controls.child(navigate(
                &format!("Next {name}"),
                HistoryWindow::After {
                    cursor: cursor.clone(),
                },
            ));
        }
        render(&page.entries, window, cx)
            .when(page.has_older || page.has_newer, |el| el.child(controls))
    }
}

/// An ordinary message shows its whole text without a click. Only a text that
/// would be read by page waits for one.
fn loads_by_itself(value: &HistoryTextValue) -> bool {
    !value.complete && !History::needs_message_pages(value)
}

/// Starts the read of a text once it is drawn in view or close below it. A
/// long Turn draws rows that are many screens away.
fn near_view(view: Entity<MessageView>, cx: &ViewCx) -> impl IntoElement + use<> {
    const NEAR: Pixels = px(240.);
    let owner = cx.weak_entity();
    canvas(
        |_, _, _| (),
        move |bounds, _, window, cx| {
            let seen = window.content_mask().bounds;
            // Above the view it would push down what is read.
            let near = bounds.bottom() > seen.top() && bounds.top() < seen.bottom() + NEAR;
            if !window.is_visible() || !near {
                return;
            }
            window.defer(cx, move |_, cx| {
                let _ = owner.update(cx, |_, cx| {
                    if *view.read(cx) == MessageView::Preview {
                        view.update(cx, |view, _| *view = MessageView::Auto);
                        cx.notify();
                    }
                });
            });
        },
    )
    .absolute()
    .inset_0()
    .size_full()
}

fn reader_scroll(
    id: &str,
    window: &mut Window,
    cx: &mut ViewCx,
) -> Entity<(FocusHandle, ScrollHandle)> {
    window.use_keyed_state(format!("scroll-{id}"), cx, |_, cx| {
        (cx.focus_handle().tab_stop(true), ScrollHandle::new())
    })
}

pub(super) fn reader(
    id: String,
    p: Palette,
    window: &mut Window,
    cx: &mut ViewCx,
) -> Stateful<Div> {
    let (focus, scroll) = reader_scroll(&id, window, cx).read(cx).clone();
    div()
        .id(id)
        .w_full()
        .overflow_scroll()
        .role(Role::Region)
        .track_focus(&focus)
        .track_scroll(&scroll)
        .focus_visible(move |s| s.shadow(p.focus_ring()))
        .on_key_down(cx.listener(move |_, event: &KeyDownEvent, w, cx| {
            if !focus.is_focused(w) || event.keystroke.modifiers.modified() {
                return;
            }
            let offset = scroll.offset();
            let next = bytebite_code_native::reading::scroll_target(
                &event.keystroke.key,
                offset,
                scroll.max_offset(),
                scroll.bounds().size.height,
            );
            if next != offset {
                scroll.set_offset(next);
                cx.stop_propagation();
                cx.notify();
            }
        }))
}

#[cfg(test)]
mod tests {
    use super::{HistoryTextValue, loads_by_itself};
    use serde_json::json;

    #[test]
    fn only_a_text_too_long_for_one_layout_waits_for_a_click() {
        let text = |bytes: usize, complete| -> HistoryTextValue {
            serde_json::from_value(json!({
                "preview": "a", "complete": complete, "byteLength": bytes.to_string(),
                "textRef": {"id": "field", "revision": "1"}
            }))
            .unwrap()
        };
        assert!(loads_by_itself(&text(20_000, false)));
        assert!(loads_by_itself(&text(512 * 1024, false)));
        assert!(!loads_by_itself(&text(512 * 1024 + 1, false)));
        assert!(!loads_by_itself(&text(1, true)));
    }
}
