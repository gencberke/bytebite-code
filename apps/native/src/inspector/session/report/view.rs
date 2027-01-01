//! A subagent's page, drawn as the conversation draws its messages and calls.
use super::{Block, call_id, run_id, whole};
#[cfg(feature = "driver")]
use crate::inspector::render::child_probe;
use crate::{
    appearance::Appearance,
    history::{History, display, tools},
    inspector::{
        Inspector, InspectorEvent, Location, Screen, change_counts,
        session::{
            Detail,
            list::provider_name,
            marks::{Badge, child_mark},
        },
        tabs::strip::{control, glyph},
        viewer::scroll_area,
        worker,
    },
    message,
    theme::Palette,
    tool_run,
    tooltip::Tooltip,
};
use bytebite_code_contracts::{
    HistoryItem, HistoryTextValue, HistoryWindow, SubagentState, WorkStatus,
};
use gpui::{
    AnyElement, Context, Div, FontWeight, Hsla, SharedString, Stateful, Window, div,
    linear_color_stop, linear_gradient, prelude::*, px, relative, transparent_black,
};
use gpui_base::SelectableText;

/// A line that opens, whose text and chevron answer the pointer.
const LINE: &str = "child-line";
/// The height of a folded prompt, as in the conversation.
const PROMPT: f32 = 176.;

struct Line {
    id: String,
    title: String,
    glyph: &'static str,
    tint: Option<Hsla>,
    label: Div,
    trailing: Div,
    /// None where there is nothing below the line.
    open: Option<bool>,
}

fn small(p: Palette) -> gpui::Pixels {
    px((p.ui_size - 2.).max(10.))
}

fn heading(text: &'static str, color: Hsla, p: Palette) -> Div {
    div()
        .px(px(4.))
        .text_size(px(p.ui_size))
        .line_height(px(20.))
        .font_weight(FontWeight::MEDIUM)
        .text_color(color)
        .child(text)
}

fn quiet_heading(text: &'static str, p: Palette) -> Div {
    heading(text, p.muted, p)
        .text_size(small(p))
        .line_height(px(16.))
}

fn section() -> Div {
    div().flex().flex_col().w_full().min_w_0().gap(px(4.))
}

impl Inspector {
    /// The child's mark, name and model, with its state and the way to its
    /// Session at the right.
    pub(in crate::inspector) fn report_header(&self, cx: &Context<Self>) -> Option<Div> {
        let report = self.screen.page.report.as_ref()?;
        let now = (report.agents).standing(report.agents.entries.first()?, &self.shared);
        let p = Palette::current(cx);
        let colors = cx.global::<Appearance>().preferences.provider_colors;
        const MISSING: &str = "Not reported";
        let known: Vec<_> = [now.model.as_deref(), now.effort.as_deref()]
            .into_iter()
            .flatten()
            .collect();
        let identity = match known.as_slice() {
            [] => MISSING.to_owned(),
            known => known.join(" · "),
        };
        let mut about = format!(
            "{} · Model: {} · Effort: {}",
            provider_name(now.provider),
            now.model.as_deref().unwrap_or(MISSING),
            now.effort.as_deref().unwrap_or(MISSING)
        );
        if let Some(role) = &report.role {
            about.push_str(&format!(" · Role: {role}"));
        }
        let state = match now.status {
            "Completed" => "done".to_owned(),
            status => status.to_lowercase(),
        };
        let state_color = match now.badge {
            _ if now.waiting => p.agent_question(),
            Badge::Failed => p.danger,
            _ => p.muted,
        };
        let title = SharedString::from(now.title.to_owned());
        let name = div()
            .flex()
            .flex_col()
            .flex_1()
            .min_w_0()
            .gap(px(2.))
            .child(
                div()
                    .id("inspector-title")
                    .line_clamp(3)
                    .line_height(px(20.))
                    .font_weight(FontWeight::MEDIUM)
                    .child(title.clone())
                    .tooltip(move |window, cx| Tooltip::new(title.clone()).build(window, cx)),
            )
            .child(
                div()
                    .id("child-identity")
                    .truncate()
                    .text_size(small(p))
                    .line_height(px(20.))
                    .text_color(p.muted)
                    .child(identity)
                    .tooltip(move |window, cx| Tooltip::new(about.clone()).build(window, cx)),
            );
        let standing = div()
            .flex()
            .flex_col()
            .flex_none()
            .items_end()
            .gap(px(2.))
            .child(
                div()
                    .flex()
                    .gap(px(8.))
                    .text_size(small(p))
                    .line_height(px(20.))
                    .text_color(p.muted)
                    .child(div().text_color(state_color).child(state))
                    .children(now.time),
            )
            .children(self.open_child(p, cx));
        Some(
            div()
                .flex()
                .flex_none()
                .items_start()
                .w_full()
                .gap(px(8.))
                .py(px(8.))
                .pl(px(8.))
                .pr(px(16.))
                .border_b_1()
                .border_color(p.border)
                .text_size(px(p.ui_size))
                .children(self.back_button(p, cx).map(|back| back.mt(px(-2.))))
                .child(child_mark(now.provider, now.badge, colors, p).mt(px(2.)))
                .child(name)
                .child(standing),
        )
    }

    fn open_child(&self, p: Palette, cx: &Context<Self>) -> Option<Stateful<Div>> {
        let Location::Detail(Detail::Child(target, _)) = &self.screen.location else {
            return None;
        };
        self.screen.page.child_history.as_ref()?;
        (self.session.as_ref()).filter(|s| s.id == target.parent && !s.archived)?;
        let id = format!("open-child-{}-{}", target.epoch, target.item);
        #[cfg(feature = "driver")]
        let probe = child_probe(cx, id.clone());
        let target = target.clone();
        let plain = Palette {
            hover: transparent_black(),
            ..p
        };
        let open = control(
            SharedString::from(id),
            "Open session",
            plain,
            cx,
            move |_, this, _, cx| {
                let selected = matches!(
                    &this.screen.location,
                    Location::Detail(Detail::Child(current, _)) if current == &target
                );
                let parent = this.session.as_ref();
                if selected
                    && this.visible
                    && this.shows_body()
                    && parent.is_some_and(|s| s.id == target.parent && !s.archived)
                {
                    cx.emit(InspectorEvent::OpenChild {
                        epoch: target.epoch.clone(),
                        parent: target.parent.clone(),
                        child: target.session.clone(),
                    });
                }
            },
        )
        .group("open-child")
        .h(px(20.))
        .font_weight(FontWeight::MEDIUM)
        .child(
            div()
                .group_hover("open-child", |text| text.underline())
                .child("Open session"),
        );
        #[cfg(feature = "driver")]
        let open = open.relative().children(probe);
        Some(open)
    }

    pub(in crate::inspector) fn report_body(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        self.keep_agents_ticking(window, cx);
        let Some(list) = self.screen.reading.list.clone() else {
            return div().flex_1().into_any_element();
        };
        let blocks = gpui::list(
            list.clone(),
            cx.processor(|this, at: usize, window, cx| this.report_block(at, window, cx)),
        );
        scroll_area(blocks.size_full().pt(px(12.)), &list).into_any_element()
    }

    fn report_block(&self, at: usize, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let p = Palette::current(cx).transcript();
        let report = self.screen.page.report.as_ref();
        let Some((report, block)) = report.and_then(|r| Some((r, r.blocks.get(at)?))) else {
            return div().into_any_element();
        };
        let (block, space) = match block {
            Block::Brief(text) => {
                // Three lines, so that the result below it stays near.
                let height = (p.ui_size * 1.6 * 3.).ceil();
                let size = Palette {
                    chat_size: p.ui_size,
                    ..p
                };
                let words = self.message_words("child-brief", text, size, window, cx);
                let inset = section()
                    .px(px(8.))
                    .py(px(8.))
                    .rounded(px(12.))
                    .bg(p.code)
                    .child(quiet_heading("Brief", p))
                    .child(
                        self.folded_text("brief", height, p.background.blend(p.code), words, p, cx)
                            .px(px(4.)),
                    );
                (inset, 16.)
            }
            Block::Result(text) | Block::Progress(text) => {
                let name = match block {
                    Block::Result(_) => "Result",
                    _ => "Progress",
                };
                let words = self.message_words("child-result", text, p, window, cx);
                let words = div().w_full().min_w_0().px(px(4.)).child(words);
                let result = section().child(heading(name, p.foreground, p)).child(words);
                (result, 16.)
            }
            Block::Failure(text) => {
                let words = div()
                    .w_full()
                    .px(px(4.))
                    .text_size(px(p.chat_size))
                    .line_height(relative(1.6))
                    .text_color(p.chat_reading())
                    .child(SelectableText::new("child-failure", text.clone()).in_paint_order());
                let failure = section()
                    .child(heading("Failure", p.danger, p))
                    .child(words);
                (failure, 16.)
            }
            Block::Activity => (quiet_heading("Activity", p), 4.),
            Block::Prompt { id, from, text } => {
                let id = format!("prompt-{id}");
                let words = self.message_words(&format!("child-{id}"), text, p, window, cx);
                let bubble = div()
                    .flex()
                    .flex_col()
                    .min_w_0()
                    .max_w(relative(0.85))
                    .gap(px(4.))
                    .px(px(12.))
                    .py(px(8.))
                    .rounded(px(16.))
                    .bg(p.user_message)
                    .text_color(p.foreground)
                    .children(from.map(|from| {
                        div()
                            .text_size(small(p))
                            .line_height(px(16.))
                            .text_color(p.chat_faint())
                            .child(from)
                    }))
                    .child(self.folded_text(&id, PROMPT, p.user_message, words, p, cx));
                (section().items_end().child(bubble), 12.)
            }
            Block::Reply { id, text } => {
                let words = self.message_words(&format!("child-reply-{id}"), text, p, window, cx);
                (section().px(px(4.)).child(words), 12.)
            }
            Block::Run { items, active } => (self.call_run(items, *active, p, cx), 8.),
            Block::Agent {
                provider,
                title,
                state,
            } => {
                let provider = provider.as_deref().unwrap_or(report.agents.provider());
                (self.nested_child(provider, title, *state, p, cx), 8.)
            }
            Block::Note(text) => {
                let note = div()
                    .px(px(4.))
                    .text_size(small(p))
                    .line_height(px(16.))
                    .text_color(p.muted)
                    .child(text.clone());
                (note, 8.)
            }
            Block::Older => (self.page_turn(true, p, cx), 8.),
            Block::Newer => (self.page_turn(false, p, cx), 8.),
        };
        // A list lays out its rows without their margins.
        div()
            .w_full()
            .px(px(12.))
            .pb(px(space))
            .child(block)
            .into_any_element()
    }

    /// A message in the conversation's Markdown. Its files open in the panel.
    fn message_words(
        &self,
        id: &str,
        text: &SharedString,
        p: Palette,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let report = self.screen.page.report.as_ref();
        let files = report.and_then(|r| r.workspace.clone()).map(|workspace| {
            let weak = cx.weak_entity();
            message::FileLinks {
                workspace,
                open: Box::new(move |reference, window, cx| {
                    let _ = weak.update(cx, |this, cx| this.open_file_at(reference, window, cx));
                }),
            }
        });
        let text: &str = text;
        let actions = message::Interactions {
            files,
            ..Default::default()
        };
        message::reply(id, text, p, actions, window, cx)
    }

    /// Cuts `content` at a height, not at a line, so a list or a code block
    /// fades out instead of breaking.
    fn folded_text(
        &self,
        id: &str,
        height: f32,
        ground: Hsla,
        content: AnyElement,
        p: Palette,
        cx: &Context<Self>,
    ) -> Div {
        let tall = self.screen.reading.tall.get(id).copied().unwrap_or(false);
        let folded = !self.screen.reading.opened.contains(id);
        let (name, owner) = (id.to_owned(), cx.weak_entity());
        let limit = px(height + 1.);
        let body = div()
            .relative()
            .min_w_0()
            .when(folded, |body| body.max_h(px(height)).overflow_hidden())
            .on_children_prepainted(move |bounds, _, cx| {
                let higher = bounds.first().is_some_and(|b| b.size.height > limit);
                if higher == tall {
                    return;
                }
                let (name, owner) = (name.clone(), owner.clone());
                cx.defer(move |cx| {
                    let _ = owner.update(cx, |this, cx| {
                        this.screen.reading.tall.insert(name, higher);
                        cx.notify();
                    });
                });
            })
            .child(content)
            .when(folded && tall, |body| {
                let fade = linear_gradient(
                    180.,
                    linear_color_stop(ground.opacity(0.), 0.),
                    linear_color_stop(ground, 1.),
                );
                let fade = div().h(px(height * 0.4)).bg(fade);
                body.child(fade.absolute().left_0().right_0().bottom_0())
            });
        let toggle = tall.then(|| {
            let label = match (folded, id) {
                (false, _) => "Show less",
                (true, "brief") => "Show full brief",
                (true, _) => "Show full message",
            };
            let id = id.to_owned();
            control(
                SharedString::from(format!("fold-{id}")),
                label,
                p,
                cx,
                move |_, this, _, cx| this.toggle_reading(&id, cx),
            )
            .aria_expanded(!folded)
            .self_start()
            .h(px(24.))
            .px(px(8.))
            .mt(px(4.))
            .ml(px(-8.))
            .text_size(small(p))
            .text_color(p.chat_faint())
            .child(label)
        });
        div()
            .flex()
            .flex_col()
            .min_w_0()
            // A column measures a part that is cut without its limit.
            .child(div().min_w_0().child(body))
            .children(toggle)
    }

    pub(in crate::inspector) fn toggle_reading(&mut self, id: &str, cx: &mut Context<Self>) {
        let reading = &mut self.screen.reading;
        if !reading.opened.remove(id) {
            reading.opened.insert(id.to_owned());
        }
        // What opens at the end must not push its own line out of sight.
        if let Some(list) = &reading.list {
            list.pause_following_tail();
        }
        self.read_opened_calls(cx);
        cx.notify();
    }

    /// A page holds only the start of a call's texts. The rest is read for the
    /// calls that are open, and again when one of them went on.
    pub(in crate::inspector) fn read_opened_calls(&mut self, cx: &mut Context<Self>) {
        let Some(report) = &self.screen.page.report else {
            return;
        };
        let wanted = report.partial(&self.screen.reading);
        if wanted.is_empty() {
            return;
        }
        let engine = self.engine.clone();
        let (epoch, session) = (report.epoch.clone(), report.session.clone());
        self.call_read = Some(cx.spawn(async move |this, cx| {
            let read = worker(move || {
                let texts = wanted.into_iter().map(|(name, value)| {
                    let full = History::expand(&engine, &epoch, &session, &value);
                    let text = full.ok().map(|full| SharedString::from(full.preview));
                    (name, (value, text))
                });
                Ok(texts.collect::<Vec<_>>())
            });
            let Ok(texts) = read.await else {
                return;
            };
            let _ = this.update(cx, |view, cx| {
                view.screen.reading.fields.extend(texts);
                cx.notify();
            });
        }));
    }

    fn work_line(&self, line: Line, p: Palette, cx: &Context<Self>) -> Stateful<Div> {
        let Line {
            id,
            title,
            glyph: icon,
            tint,
            label,
            trailing,
            open,
        } = line;
        let reading = p.chat_reading();
        let answers = open.is_some();
        let icon = glyph(icon, 14., tint.unwrap_or(p.chat_faint()))
            .when(answers && tint.is_none(), |icon| {
                icon.group_hover(LINE, move |s| s.text_color(reading))
            });
        let name = SharedString::from(format!("line-{id}"));
        let row = if answers {
            let plain = Palette {
                hover: transparent_black(),
                ..p
            };
            control(name, title, plain, cx, move |_, this, _, cx| {
                this.toggle_reading(&id, cx)
            })
            .group(LINE)
        } else {
            div().id(name).flex().flex_none().items_center()
        };
        row.when_some(open, |row, open| row.aria_expanded(open))
            .w_full()
            .min_w_0()
            .h(px(28.))
            .justify_start()
            .gap(px(8.))
            .px(px(4.))
            .text_size(px(p.ui_size))
            .line_height(relative(1.5))
            .text_color(p.chat_faint())
            .child(icon)
            .child(
                label
                    .flex()
                    .items_center()
                    .min_w_0()
                    .gap(px(8.))
                    .when(answers, |label| {
                        label.group_hover(LINE, move |s| s.text_color(reading))
                    }),
            )
            .child(
                trailing
                    .flex()
                    .flex_1()
                    .items_center()
                    .min_w_0()
                    .gap(px(8.))
                    .text_size(small(p)),
            )
            .children(open.map(|open| {
                let chevron = if open {
                    "chevron-down-md"
                } else {
                    "chevron-right-md"
                };
                glyph(chevron, 14., p.chat_faint())
                    .when(!open, |icon| icon.opacity(0.))
                    .group_hover(LINE, move |s| s.opacity(1.).text_color(reading))
            }))
    }

    /// Calls in a row, folded into what they came to.
    fn call_run(&self, items: &[HistoryItem], active: bool, p: Palette, cx: &Context<Self>) -> Div {
        let id = run_id(items);
        let calls: Vec<_> = items.iter().collect();
        let result = |item: &HistoryItem| tool_run::status(item, active);
        let (summary, after) = tool_run::summarize(&calls, result);
        let running = (calls.iter().rev()).find(|item| result(item) == WorkStatus::Running);
        let now = running.and_then(|item| tool_run::activity(item));
        let title = (after.iter()).fold(summary.clone(), |title, after| format!("{title} {after}"));
        let open = self.screen.reading.opened.contains(&id);
        let label = div()
            .child(
                div()
                    .min_w_0()
                    .truncate()
                    .when(running.is_some(), |words| {
                        words.text_color(p.chat_reading())
                    })
                    .child(summary),
            )
            .children(
                (after.into_iter()).map(|after| div().flex_none().text_size(small(p)).child(after)),
            );
        let trailing = div()
            .children(
                tool_run::changed_lines(&calls)
                    .map(|(added, removed)| change_counts(added, removed, p).flex_none()),
            )
            .children(now.map(|now| div().min_w_0().truncate().child(now)));
        let line = Line {
            id,
            title,
            glyph: tool_run::run_glyph(&calls),
            tint: None,
            label,
            trailing,
            open: Some(open),
        };
        let run = div().flex().flex_col().w_full().min_w_0();
        let run = run.child(self.work_line(line, p, cx));
        if !open {
            return run;
        }
        run.child(
            div()
                .flex()
                .flex_col()
                .min_w_0()
                .ml(px(12.))
                .pl(px(12.))
                .border_l_1()
                .border_color(p.border)
                .children(items.iter().map(|item| self.call_line(item, active, p, cx))),
        )
    }

    fn call_line(&self, item: &HistoryItem, active: bool, p: Palette, cx: &Context<Self>) -> Div {
        let status = tool_run::status(item, active);
        let (verb, target) = tool_run::line(item, status);
        let title = match &verb {
            Some(verb) => format!("{verb} {target}"),
            None => target.clone(),
        };
        let work = item.work.as_ref();
        let (input, output) = (tools::input(item), tools::output(item));
        let deleted = work.is_some_and(|work| work.output_deleted_at_ms.is_some());
        let content = input.is_some() || output.is_some() || deleted;
        let id = call_id(item);
        let open = content && self.screen.reading.opened.contains(&id);
        let failed = status == WorkStatus::Failed;
        let ending = tool_run::ending(status, work.and_then(|work| work.action.as_ref()));
        let line = Line {
            id,
            title,
            glyph: tool_run::glyph(item),
            tint: failed.then(|| p.danger.opacity(0.7)),
            label: div()
                .children(verb.map(|verb| div().flex_none().child(verb)))
                .child(
                    div()
                        .min_w_0()
                        .truncate()
                        .text_color(p.chat_reading())
                        .child(target),
                ),
            trailing: div()
                .justify_end()
                .children(ending.into_iter().map(|(word, red)| {
                    div()
                        .flex_none()
                        .when(red, |word| word.text_color(p.danger))
                        .child(word)
                })),
            open: content.then_some(open),
        };
        let call = div().flex().flex_col().w_full().min_w_0();
        let call = call.child(self.work_line(line, p, cx));
        if !open {
            return call;
        }
        let quiet = if failed { p.danger } else { p.chat_faint() };
        call.child(
            div()
                .flex()
                .flex_col()
                .min_w_0()
                .gap(px(8.))
                .ml(px(24.))
                .mb(px(8.))
                .px(px(12.))
                .py(px(8.))
                .rounded(px(12.))
                .bg(p.code)
                .children(input.map(|value| {
                    let text = |text: &str| match tools::command(item) {
                        true => text.to_owned(),
                        false => display::readable_json(text).into_owned(),
                    };
                    self.call_text(
                        format!("input-{}", item.id),
                        value,
                        text,
                        p.foreground,
                        p,
                        cx,
                    )
                }))
                .children(output.map(|value| {
                    let dropped = work.map_or(0, |work| work.output_dropped_bytes);
                    let text = |text: &str| {
                        let clean = display::terminal(text, tools::command(item));
                        tools::output_prefix(dropped) + &display::readable_json(&clean)
                    };
                    self.call_text(format!("output-{}", item.id), value, text, quiet, p, cx)
                }))
                .children(deleted.then(|| {
                    div()
                        .text_size(small(p))
                        .text_color(p.muted)
                        .child("Output deleted to save space")
                })),
        )
    }

    /// One text of an open call, which scrolls in its own place.
    fn call_text(
        &self,
        id: String,
        value: &HistoryTextValue,
        shown: impl Fn(&str) -> String,
        color: Hsla,
        p: Palette,
        cx: &Context<Self>,
    ) -> Div {
        const PART: &str = "Only the start is shown.";
        let preview = value.preview.as_str();
        let (text, note) = match self.screen.reading.fields.get(&id) {
            _ if value.complete => (preview, None),
            Some((_, Some(text))) => (&**text, None),
            None if whole(value) => (preview, Some("Loading…")),
            _ => (preview, Some(PART)),
        };
        let id = SharedString::from(id);
        let words = SelectableText::new(SharedString::from(format!("text-{id}")), shown(text));
        div()
            .flex()
            .flex_col()
            .min_w_0()
            .gap(px(4.))
            .child(
                // A column measures a part that scrolls without its limit.
                div().w_full().child(
                    div()
                        .id(id)
                        .w_full()
                        .max_h(px(256.))
                        .overflow_y_scroll()
                        .font_family(crate::scene::mono_font_family(cx))
                        .text_size(px(p.code_size))
                        .line_height(relative(4. / 3.))
                        .text_color(color)
                        .child(words.in_paint_order()),
                ),
            )
            .children(note.map(|note| {
                div()
                    .text_size(small(p))
                    .line_height(px(16.))
                    .text_color(p.muted)
                    .child(note)
            }))
    }

    /// A child of the child. It opens from the child's own Session.
    fn nested_child(
        &self,
        provider: &str,
        title: &str,
        state: SubagentState,
        p: Palette,
        cx: &Context<Self>,
    ) -> Div {
        let colors = cx.global::<Appearance>().preferences.provider_colors;
        let (badge, word) = match state {
            SubagentState::Running => (Badge::Running, "running"),
            SubagentState::Completed => (Badge::Done, "done"),
            SubagentState::Failed => (Badge::Failed, "failed"),
            _ => (Badge::Neutral, "done"),
        };
        div()
            .flex()
            .items_center()
            .w_full()
            .min_w_0()
            .h(px(32.))
            .gap(px(8.))
            .px(px(4.))
            .text_size(px(p.ui_size))
            .child(child_mark(provider, badge, colors, p))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(p.chat_reading())
                    .child(title.to_owned()),
            )
            .child(
                div()
                    .flex_none()
                    .text_size(small(p))
                    .text_color(match badge {
                        Badge::Failed => p.danger,
                        _ => p.chat_faint(),
                    })
                    .child(word),
            )
    }

    fn page_turn(&self, older: bool, p: Palette, cx: &Context<Self>) -> Div {
        let (id, label) = match older {
            true => ("older-child", "Earlier messages"),
            false => ("newer-child", "Later messages"),
        };
        let turn = control(id, label, p, cx, move |_, this, window, cx| {
            this.turn_child_page(older, window, cx)
        })
        .h(px(24.))
        .px(px(8.))
        .text_size(small(p))
        .text_color(p.chat_faint())
        .child(label);
        div().flex().w_full().justify_center().child(turn)
    }

    /// Pages within the selected child. Back still returns to the list.
    fn turn_child_page(&mut self, older: bool, window: &mut Window, cx: &mut Context<Self>) {
        let Location::Detail(Detail::Child(target, _)) = &self.screen.location else {
            return;
        };
        let history = self.screen.page.child_history.as_ref();
        let Some(history) = history.filter(|_| self.visible && self.shows_body()) else {
            return;
        };
        let page = if older {
            (history.older.clone()).map(|cursor| HistoryWindow::Before { cursor })
        } else {
            (history.newer.clone()).map(|cursor| HistoryWindow::After { cursor })
        };
        let Some(page) = page else {
            return;
        };
        self.screen = Screen::new(Location::Detail(Detail::Child(target.clone(), page)));
        self.reload(window, cx);
    }
}
