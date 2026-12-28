//! Each mounted row owns a single page. Reads share the tool budget and
//! never install expanded text or answer collections into Session control.
use super::*;
use bytebite_code_contracts::{HistoryPage, HistoryReadError, HistoryTextRef, HistoryWindow};
use bytebite_code_engine::Engine;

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
    Expand,
    Pages,
}

struct Read<T> {
    lease: Arc<()>,
    job: Option<Task<()>>,
    result: Option<Result<Arc<T>, String>>,
    previous: Option<Arc<T>>,
    partial: Option<String>,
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
        desktop: &Desktop,
        key: TabId,
        turn: &TurnOverview,
        revision: Revision,
    ) -> Option<Self> {
        let tab = desktop.tabs.get(&key)?;
        let history = tab.history.as_ref()?;
        let scope = Self {
            key,
            generation: tab.generation,
            epoch: history.control.epoch.clone(),
            session: turn.session_id.clone(),
            turn: turn.id.clone(),
            revision,
        };
        scope.mounted(desktop).then_some(scope)
    }

    // Keep the cursor when reopening the same session in this tab. Reads
    // still validate the tab generation and the exact revision on completion.
    pub(super) fn location(&self) -> impl std::fmt::Debug + '_ {
        (self.key, &self.epoch, &self.session, &self.turn)
    }

    fn mounted(&self, desktop: &Desktop) -> bool {
        let Some(tab) = desktop.tabs.get(&self.key) else {
            return false;
        };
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
                                    && row.kind == ItemKind::AssistantMessage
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

    fn ready(&self, desktop: &Desktop) -> bool {
        desktop.model.snapshot.epoch == self.epoch
            && desktop
                .tabs
                .get(&self.key)
                .is_some_and(|tab| tab.generation == self.generation && tab.opening.is_none())
    }

    fn read<T: Send + 'static, U: Send + Sync + 'static>(
        &self,
        desktop: &Desktop,
        id: &str,
        window: &mut Window,
        cx: &mut Cx,
        load: impl FnOnce(&Engine, &Scope, &dyn Fn() -> bool) -> Result<T, String> + Send + 'static,
        finish: impl FnOnce(&mut Desktop, T) -> U + 'static,
    ) -> Result<(Arc<U>, Option<Div>), Div> {
        let p = transcript(desktop.palette);
        // Do not mount a previous generation's page during a session change.
        let ready = self.ready(desktop);
        if matches!(self.revision, Revision::TextPage { .. }) && !ready {
            let message = if desktop
                .tabs
                .get(&self.key)
                .is_some_and(|tab| tab.opening.is_some())
            {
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
            if desktop
                .tabs
                .get(&self.key)
                .is_none_or(|tab| tab.opening.is_none())
            {
                return Err(column().child(caption("Session changed. Reload to view details.", p)));
            }
        } else if state.read(cx).job.is_none() {
            let weak = state.downgrade();
            let lease = Arc::downgrade(&state.read(cx).lease);
            let scope = self.clone();
            let engine = desktop.host.engine.clone();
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
                let _ = this.update_in(cx, |desktop, _, cx| {
                    if let Some(state) = weak.upgrade() {
                        let current = scope.ready(desktop) && scope.mounted(desktop);
                        state.update(cx, |s, _| {
                            s.job = None;
                            if current {
                                s.finish(
                                    &scope.revision,
                                    result.map(|value| finish(desktop, value)),
                                );
                            }
                        });
                        cx.notify();
                    }
                });
            });
            state.update(cx, |s, _| s.job = Some(job));
        }
        // A page read can finish behind the stream. Its result stays
        // visible while a single follow-up catches up to the newest revision.
        if let Some(snapshot) = state.read(cx).snapshot() {
            return Ok((
                snapshot,
                Some(column().child(caption("Updating message…", p))),
            ));
        }
        Err(column().child(caption("Loading…", p)))
    }

    // Only an unfinished assistant field can reuse a validated prefix.
    // Its sequence changes on replacement or a break in the append chain.
    fn live_page(&self, desktop: &Desktop, value: &HistoryTextValue, index: usize) -> Option<Self> {
        let Revision::Message(item, field, _) = &self.revision else {
            return None;
        };
        let history = desktop.tabs.get(&self.key)?.history.as_ref()?;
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
        page.mounted(desktop).then_some(page)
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
        desktop: &Desktop,
        value: &HistoryTextValue,
        preview: Div,
        window: &mut Window,
        cx: &mut Cx,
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
                    && self.live_page(desktop, value, 0).is_some()))
        {
            expanded.update(cx, |view, _| *view = MessageView::Pages);
        }
        let view = *expanded.read(cx);
        let open = view != MessageView::Preview;
        let toggle = button(
            format!("toggle-{id}"),
            if open { "Show less" } else { "Show full text" },
            desktop.palette,
            cx,
            move |_, _, cx| {
                expanded.update(cx, |state, _| {
                    *state = if open {
                        MessageView::Preview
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
            return preview.child(toggle);
        }

        // Install ordinary messages so Markdown, attachments and copy keep
        // their normal rendering path. A successful install unmounts this
        // disclosure. If the history budget is full, keep reading by page.
        if view == MessageView::Expand {
            let field = value.clone();
            let key = self.key;
            if let Err(status) = self.read(
                desktop,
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
                move |desktop, full| {
                    // The same scope was checked immediately before installation.
                    if let Some(history) = desktop
                        .tabs
                        .get_mut(&key)
                        .and_then(|tab| tab.history.as_mut())
                    {
                        let _ = history.install_text(&full);
                    }
                },
            ) {
                return preview.child(status).child(toggle);
            }
        }
        self.text(desktop, value, "", false, window, cx)
            .child(toggle)
    }

    pub(super) fn text(
        &self,
        desktop: &Desktop,
        value: &HistoryTextValue,
        prefix: &str,
        code: bool,
        window: &mut Window,
        cx: &mut Cx,
    ) -> Div {
        let p = transcript(desktop.palette);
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
        let content = |index: usize, text: &str, window: &mut Window, cx: &mut Cx| {
            let rendered = format!("{prefix}{text}");
            let field = reader(format!("body-{id}-{index}"), p, window, cx)
                .max_h(px(256.))
                .when(code, |el| {
                    el.text_color(faint(p)).font_family(
                        theme::Fonts::from_settings(&desktop.model.settings)
                            .code
                            .families[0],
                    )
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
                field.child(
                    gpui_base::SelectableText::new(
                        SharedString::from(format!("selection-{id}-{index}")),
                        rendered,
                    )
                    .in_paint_order(),
                )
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
        let current = *page.read(cx);
        let index = current.min(count - 1);
        if current != index {
            page.update(cx, |value, _| *value = index);
        }
        let field = value.clone();
        let live = self.live_page(desktop, value, index);
        let scope = live.as_ref().unwrap_or(self);
        let job = scope.page_job(&id, index);
        match scope.read(
            desktop,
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
            |_, text| text,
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

    pub(super) fn collection<T: Send + Sync + 'static>(
        &self,
        desktop: &Desktop,
        parent: &str,
        name: &'static str,
        window: &mut Window,
        cx: &mut Cx,
        read: impl FnOnce(
            &Engine,
            &str,
            &str,
            HistoryWindow,
        ) -> Result<HistoryPage<T>, HistoryReadError>
        + Send
        + 'static,
        render: impl FnOnce(&[T], &mut Window, &mut Cx) -> Div,
    ) -> Div {
        let id = format!("receipts-{:?}-{name}-{parent}", self.location());
        let state = window.use_keyed_state(id.clone(), cx, |_, _| HistoryWindow::First);
        let target = state.read(cx).clone();
        let parent = parent.to_owned();
        let result = self.read(
            desktop,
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
            |_, page| page,
        );
        let p = transcript(desktop.palette);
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

pub(super) fn reader(id: String, p: Palette, window: &mut Window, cx: &mut Cx) -> Stateful<Div> {
    let state = window.use_keyed_state(format!("scroll-{id}"), cx, |_, cx| {
        (cx.focus_handle().tab_stop(true), ScrollHandle::new())
    });
    let (focus, scroll) = state.read(cx).clone();
    div()
        .id(id)
        .w_full()
        .overflow_scroll()
        .role(Role::Region)
        .track_focus(&focus)
        .track_scroll(&scroll)
        .focus_visible(move |s| s.border_1().border_color(p.accent))
        .on_key_down(cx.listener(move |_, event: &KeyDownEvent, w, cx| {
            if !focus.is_focused(w) || event.keystroke.modifiers.modified() {
                return;
            }
            let offset = scroll.offset();
            let next = scroll_target(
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

fn scroll_target(
    key: &str,
    mut offset: Point<Pixels>,
    max: Point<Pixels>,
    height: Pixels,
) -> Point<Pixels> {
    let step = px(32.);
    let page = (height - step).max(px(1.));
    match key {
        "up" => offset.y += step,
        "down" => offset.y -= step,
        "left" => offset.x += step,
        "right" => offset.x -= step,
        "pageup" => offset.y += page,
        "pagedown" => offset.y -= page,
        "home" => return point(px(0.), px(0.)),
        "end" => offset.y = -max.y,
        _ => return offset,
    }
    point(
        offset.x.clamp(-max.x, px(0.)),
        offset.y.clamp(-max.y, px(0.)),
    )
}

#[cfg(test)]
mod tests {
    use super::{point, px, scroll_target};

    #[test]
    fn reading_keeps_page_overlap_and_stops_at_the_last_line() {
        let start = point(px(0.), px(0.));
        let max = point(px(40.), px(300.));
        let navigate = |key, offset| scroll_target(key, offset, max, px(256.));
        let page = navigate("pagedown", start);
        assert!(page.y < px(0.) && page.y > px(-256.));
        assert_eq!(navigate("pageup", page), start);
        let end = navigate("pagedown", page);
        assert_eq!(end.y, -max.y);
        assert_eq!(navigate("end", start), end);
        assert_eq!(navigate("down", end), end);
        assert_eq!(navigate("tab", page), page);
        let right = navigate("right", end);
        assert!(right.x < px(0.));
        assert_eq!(navigate("left", right), end);
        assert_eq!(navigate("home", right), start);
    }
}
