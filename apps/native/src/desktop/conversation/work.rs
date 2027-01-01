//! Fold consecutive tool calls into a quiet line. Keep the original call
//! text and paged output behind it, including failures and interrupted calls.
mod large;
use super::*;
#[cfg(feature = "driver")]
use crate::desktop::acceptance::{self, Control, OutputControl};
use crate::history::{
    display,
    tools::{self, Target},
};
use bytebite_code_contracts::ToolActionKind::{
    Command, Create, Edit, List, Mcp, Read, Search, Web,
};
use bytebite_code_contracts::{HistoryFileChange, HistoryWindow, ToolAction, ToolActionKind};
use large::{Action, CopySource, Response};

pub(super) fn tool(item: &HistoryItem) -> bool {
    item.child_item_id.is_none()
        && item.work.is_some()
        && matches!(
            item.kind,
            ItemKind::CommandExecution
                | ItemKind::Tool
                | ItemKind::WebSearch
                | ItemKind::McpToolCall
        )
}

fn family(item: &HistoryItem) -> ToolActionKind {
    item.work
        .as_ref()
        .and_then(|w| w.action.as_ref())
        .map(|a| a.kind)
        .unwrap_or(match item.kind {
            ItemKind::CommandExecution => Command,
            ItemKind::WebSearch => Web,
            ItemKind::FileChange => Edit,
            _ => Mcp,
        })
}

fn status(item: &HistoryItem, active: bool) -> WorkStatus {
    if !active
        && item
            .work
            .as_ref()
            .is_some_and(|w| w.status == WorkStatus::Running)
    {
        return WorkStatus::Unconfirmed;
    }
    item.work
        .as_ref()
        .map(|w| w.status)
        .unwrap_or(if item.completed {
            WorkStatus::Unconfirmed
        } else {
            WorkStatus::Running
        })
}

fn describe(kind: ToolActionKind, running: bool, n: usize) -> String {
    let (active, finished, object) = match kind {
        Command => ("Running", "Ran", "command"),
        Read => ("Reading", "Read", "file"),
        List => ("Listing", "Listed", "folder"),
        Search => ("Searching", "Searched", "time"),
        Edit => ("Editing", "Edited", "file"),
        Create => ("Creating", "Created", "file"),
        Web => ("Searching", "Searched", "the web"),
        Mcp => ("Using", "Used", "tool"),
    };
    let verb = if running { active } else { finished };
    match kind {
        Command | Mcp if running && n == 1 => format!("{verb} a {object}"),
        Web if running || n == 1 => format!("{verb} the web"),
        Web => format!("{verb} the web {n} times"),
        Search if running => verb.into(),
        Search if n == 1 => format!("{verb} once"),
        _ => format!("{verb} {n} {object}{}", if n > 1 { "s" } else { "" }),
    }
}

fn summarize(items: &[HistoryItem], active: bool) -> String {
    let mut groups = Vec::<(ToolActionKind, bool, usize)>::new();
    let mut paths = HashSet::new();
    let mut outcomes = Vec::<(WorkStatus, usize)>::new();
    for item in items {
        let kind = family(item);
        let status = status(item, active);
        let running = status == WorkStatus::Running;
        if !running && status != WorkStatus::Succeeded {
            if let Some((_, count)) = outcomes.iter_mut().find(|(s, _)| *s == status) {
                *count += 1;
            } else {
                outcomes.push((status, 1));
            }
        }
        if status == WorkStatus::Declined {
            continue;
        }
        let action = item.work.as_ref().and_then(|w| w.action.as_ref());
        if let Some(path) = action.and_then(|a| a.path.as_deref())
            && !paths.insert((kind as u8, running, path))
        {
            continue;
        }
        let added = action
            .filter(|_| kind == Read)
            .map_or(1, |a| a.target.split(", ").count());
        if let Some((_, _, n)) = groups
            .iter_mut()
            .find(|(k, r, _)| *k == kind && *r == running)
        {
            *n += added;
        } else {
            groups.push((kind, running, added));
        }
    }
    groups.sort_by_key(|(_, running, _)| *running);
    let mut text = groups
        .into_iter()
        .enumerate()
        .map(|(i, (kind, running, n))| {
            let mut text = describe(kind, running, n);
            if i > 0 {
                text[..1].make_ascii_lowercase();
            }
            text
        })
        .collect::<Vec<_>>()
        .join(", ");
    for (status, n) in outcomes {
        let suffix = match status {
            WorkStatus::Interrupted => "interrupted",
            WorkStatus::Declined => "declined",
            WorkStatus::Failed => "failed",
            _ => "unconfirmed",
        };
        if !text.is_empty() {
            text.push_str(" · ");
        }
        text.push_str(&format!("{n} {suffix}"));
    }
    text
}

fn activity(item: &HistoryItem) -> Option<String> {
    let action = item.work.as_ref()?.action.as_ref()?;
    let target = &action.target;
    let intent = action.intent.as_deref().filter(|i| *i != target);
    let label = [Some(target.as_str()), intent]
        .into_iter()
        .flatten()
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join(" · ");
    (!label.is_empty()).then_some(label)
}

impl Conversation {
    pub(super) fn tool_run(
        &self,
        items: &[HistoryItem],
        pref: SessionViewPreferences,
        window: &mut Window,
        cx: &mut ViewCx,
    ) -> Div {
        let key = self.key;
        let p = transcript(Palette::current(cx));
        let color = faint(p);
        let id = format!("run-{key}-{}", items[0].id);
        let fold = self
            .conversation
            .detail(&id, pref.tool_calls == ToolDetail::Open);
        let expanded = fold.open;
        let active = self
            .history
            .as_ref()
            .and_then(|h| h.turns.iter().find(|t| t.id == items[0].turn_id))
            .is_some_and(|t| t.status.is_active());
        let running = items
            .iter()
            .rev()
            .find(|i| status(i, active) == WorkStatus::Running);
        let glyph = if items.iter().any(|i| matches!(family(i), Edit | Create)) {
            "pencil"
        } else if items
            .iter()
            .any(|i| matches!(family(i), Read | List | Search))
        {
            "search"
        } else if items.iter().all(|i| family(i) == Command) {
            "square-terminal"
        } else if items.iter().all(|i| family(i) == Web) {
            "globe"
        } else {
            "wrench"
        };
        let summary = summarize(items, active);
        let heading = action(id.clone(), summary.clone(), p, cx, move |this, _, cx| {
            this.toggle_detail(&id, fold, cx)
        })
        .group("tool-run")
        .max_w_full()
        .self_start()
        .h(px(28.))
        .px(px(4.))
        .gap(px(4.))
        .text_size(px(p.ui_size))
        .line_height(relative(1.5))
        .text_color(color)
        .child(
            row()
                .w(px(16.))
                .justify_center()
                .flex_shrink_0()
                .child(mark(glyph, 14., color)),
        )
        .child(
            div()
                .min_w_0()
                .truncate()
                .when(running.is_some(), |d| {
                    d.text_color(p.background.blend(p.foreground.opacity(0.94)))
                })
                .child(summary),
        )
        .when_some(running.and_then(activity), |row, label| {
            row.child(
                div()
                    .ml(px(4.))
                    .min_w_0()
                    .truncate()
                    .text_size(px((p.ui_size - 2.).max(10.)))
                    .child(label),
            )
        })
        .child(
            mark(
                if expanded {
                    "chevron-down"
                } else {
                    "chevron-right"
                },
                14.,
                color,
            )
            .when(!expanded, |svg| {
                svg.opacity(0.).group_hover("tool-run", |s| s.opacity(1.))
            }),
        );
        #[cfg(feature = "driver")]
        let heading = heading.relative().child(acceptance::control_target(
            key,
            Control::Output(OutputControl::Run),
        ));
        let mut body = column().w_full().child(heading);
        if expanded {
            let mut calls = column()
                .ml(px(12.))
                .pl(px(12.))
                .border_l_1()
                .border_color(p.border);
            for item in items {
                calls = calls.child(self.tool_line(item, pref, active, window, cx));
            }
            body = body.child(calls);
        }
        body
    }

    fn call_detail(&self, item: &HistoryItem, action: &ToolAction, cx: &ViewCx) -> Option<Div> {
        let key = self.key;
        let mut row = row().gap(px(6.)).flex_wrap();
        let p = transcript(Palette::current(cx));
        let mut any = false;
        if let Some(ms) = action.duration_ms {
            let elapsed = if ms < 1000 {
                format!("{ms}ms")
            } else if ms < 10000 {
                format!("{}.{:01}s", ms / 1000, ms % 1000 / 100)
            } else {
                line::duration(u64::from(ms / 1000))
            };
            row = row.child(caption(elapsed, p));
            any = true;
        }
        if let Some(code) = action.exit_code
            && (code != 0 || action.kind == Command)
        {
            row = row.child(caption(format!("Exit {code}"), p));
            any = true;
        }
        if self.archive.is_none()
            && item.work.as_ref().is_some_and(|w| w.change_count <= 1)
            && matches!(action.kind, Read | Edit | Create)
            && let Some(path) = action.path.as_deref().filter(|path| !path.contains("://"))
            && let Some(summary) = self.summary(cx).filter(|s| s.id == item.session_id)
            && let Some(reference) = links::reference(path, &summary.workspace)
        {
            let session = item.session_id.clone();
            row = row.child(button(
                format!("open-call-file-{key}-{}", item.id),
                "Open file",
                p,
                cx,
                move |this, w, cx| this.file_link(&session, reference.clone(), w, cx),
            ));
            any = true;
        }
        any.then_some(row)
    }
}

// A mounted disclosure owns its pending read. Unmounting drops the GPUI
// task, and a blocking worker checks its weak lease between text chunks.
#[derive(Default)]
struct DetailRead {
    lease: Arc<()>,
    job: Option<Task<()>>,
    error: Option<String>,
    page: Option<large::Page>,
    failed_revision: Option<String>,
    read_at: Option<Instant>,
}

const COPY_CHANGED: &str = "Content changed before it could be copied.";

pub(super) static READS: tokio::sync::Semaphore = tokio::sync::Semaphore::const_new(2);

impl Desktop {
    #[cfg(feature = "driver")]
    pub(in crate::desktop) fn hold_page_reads() -> Option<tokio::sync::SemaphorePermit<'static>> {
        READS.try_acquire_many(2).ok()
    }
}
impl Conversation {
    fn start_tool_read(
        &self,
        request: tools::Request,
        action: Action,
        state: &Entity<DetailRead>,
        window: &mut Window,
        cx: &mut ViewCx,
    ) {
        if state.read(cx).job.is_some() {
            return;
        }
        let generation = self.generation;
        let copy = matches!(action, Action::Copy(..));
        let snapshot = !matches!(action, Action::Install);
        let revision = match &action {
            Action::Page(value, ..) => Some(value.text_ref.revision.clone()),
            _ => None,
        };
        let Some(history) = self.history.as_ref().filter(|h| {
            self.opening.is_none()
                && (!copy || h.control.epoch == self.services.model.read(cx).snapshot.epoch)
                && (h.current_tool(&request) || (snapshot && h.current_output_prefix(&request)))
        }) else {
            if copy {
                // Even a rejected Copy supersedes an earlier pending request.
                crate::clipboard::cancel(cx);
                state.update(cx, |s, _| s.error = Some(COPY_CHANGED.into()));
                cx.notify();
            }
            return;
        };
        let epoch = history.control.epoch.clone();
        let session = history.control.session_id.clone();
        let intent = copy.then(|| {
            // Closing the tab releases it before its rows. The notice still owes an answer.
            self.services.notices.clone().update(cx, |_, cx| {
                crate::clipboard::CopyIntent::begin_mounted(state, cx, |notices, cx| {
                    if notices.text.is_none() {
                        notices.text = Some("Copy cancelled. Try again.".into());
                        cx.notify();
                    }
                })
            })
        });
        let lease = Arc::downgrade(&state.read(cx).lease);
        let weak = state.downgrade();
        let engine = self.workspace.clone();
        let job = cx.spawn_in(window, async move |this, cx| {
            let Ok(permit) = READS.acquire().await else {
                return;
            };
            let read = request.clone();
            let ticket = intent.clone();
            let result = tokio::task::spawn_blocking(move || {
                let _permit = permit;
                let cancelled = || {
                    lease.upgrade().is_none()
                        || ticket.as_ref().is_some_and(|copy| !copy.is_current())
                };
                match action {
                    Action::Install => read.read(&engine, cancelled).map(Response::Install),
                    Action::Page(value, index, dropped) => History::read_tool_text(
                        &engine,
                        &epoch,
                        &session,
                        &value,
                        Some(index),
                        cancelled,
                    )
                    .map(|text| Response::Page(large::Page::new(&value, index, dropped, text))),
                    Action::Copy(value, source) => {
                        let text = History::read_tool_text(
                            &engine, &epoch, &session, &value, None, cancelled,
                        )?;
                        match source {
                            CopySource::Output(0) => Ok(Response::Copy(text)),
                            CopySource::Output(bytes) => {
                                Ok(Response::Copy(tools::output_prefix(bytes) + &text))
                            }
                            CopySource::Diff(kind) => {
                                display::copy_paged_diff(&kind, &text).map(Response::Copy)
                            }
                        }
                    }
                }
            })
            .await
            .map_err(|e| e.to_string())
            .and_then(|r| r);
            let _ = this.update_in(cx, |this, window, cx| {
                let Some(state) = weak.upgrade() else {
                    return;
                };
                // Release the slot even when the tab is reopening or the
                // requested field disappeared while the worker was running.
                if let Some(intent) = &intent {
                    intent.read_finished(cx);
                }
                state.update(cx, |s, _| s.job = None);
                cx.notify();
                let Some(_history) = this
                    .history
                    .as_ref()
                    .filter(|_| this.generation == generation && this.opening.is_none())
                    .filter(|h| {
                        (!copy || h.control.epoch == this.services.model.read(cx).snapshot.epoch)
                            && (h.current_tool(&request)
                                || (snapshot && h.current_output_prefix(&request)))
                    })
                else {
                    if copy {
                        state.update(cx, |s, _| s.error = Some(COPY_CHANGED.into()));
                    }
                    return;
                };
                let mut page = None;
                let error = match result {
                    _ if intent.as_ref().is_some_and(|copy| !copy.is_current()) => {
                        Some("Copy cancelled.".into())
                    }
                    Ok(Response::Install(response)) => this
                        .history
                        .as_mut()
                        .unwrap()
                        .install_tool(&request, response)
                        .err(),

                    Ok(Response::Page(text)) => {
                        page = Some(text);
                        None
                    }
                    Ok(Response::Copy(text)) => {
                        if let Some(intent) = intent
                            && window.is_visible()
                            && window.is_window_active()
                            && this.can_copy_conversation(cx)
                        {
                            intent.write(text, cx).err()
                        } else {
                            Some("Copy cancelled.".into())
                        }
                    }
                    Err(error) => Some(error),
                };
                state.update(cx, |s, _| {
                    if page.is_some() {
                        s.page = page;
                    }
                    s.failed_revision = error.as_ref().and(revision);
                    s.error = error;
                });
            });
        });
        let now = cx.background_executor().now();
        state.update(cx, |s, _| {
            s.error = None;
            s.failed_revision = None;
            s.read_at = Some(now);
            s.job = Some(job);
        });
    }

    fn tool_read(
        &self,
        item: &HistoryItem,
        target: Target,
        window: &mut Window,
        cx: &mut ViewCx,
    ) -> Div {
        let key = self.key;

        let Some(h) = self.history.as_ref() else {
            return div();
        };
        let Some(sequence) = h.item_sequence(&item.turn_id, &item.id) else {
            return div();
        };
        let (suffix, label) = match &target {
            Target::Field(value) => (format!("{:?}", value.text_ref), None),
            Target::Files(HistoryWindow::First) => ("files".to_string(), None),
            Target::Files(HistoryWindow::After { cursor }) => {
                (format!("next-{cursor}"), Some("Next files"))
            }
            Target::Files(HistoryWindow::Before { cursor }) => {
                (format!("previous-{cursor}"), Some("Previous files"))
            }
            _ => return div(),
        };
        let Some(request) = h.tool_request(item, target) else {
            return div();
        };
        let id = format!(
            "activity-{key}-{}-{}-{sequence}-{suffix}",
            self.generation, item.id
        );
        let state = window.use_keyed_state(id.clone(), cx, |_, _| DetailRead::default());
        let p = transcript(Palette::current(cx));
        let error = state.read(cx).error.clone();
        if label.is_none() && error.is_none() && state.read(cx).job.is_none() {
            self.start_tool_read(request.clone(), Action::Install, &state, window, cx);
        }
        if state.read(cx).job.is_some() {
            return caption("Loading…", p);
        }
        let mut body = row().gap(px(6.));
        let label = if let Some(error) = error {
            body = body.child(caption(error, p).flex_1());
            "Retry"
        } else if let Some(label) = label {
            label
        } else {
            return body;
        };
        body.child(button(
            format!("read-{id}"),
            label,
            p,
            cx,
            move |s, w, cx| s.start_tool_read(request.clone(), Action::Install, &state, w, cx),
        ))
    }

    pub(super) fn tool_line(
        &self,
        item: &HistoryItem,
        pref: SessionViewPreferences,
        active: bool,
        window: &mut Window,
        cx: &mut ViewCx,
    ) -> Div {
        let key = self.key;
        let Some(work) = &item.work else {
            return div();
        };
        let p = transcript(Palette::current(cx));
        let files = item.kind == ItemKind::FileChange;
        if files && work.status == WorkStatus::Succeeded && work.change_count <= 1 {
            return if work.change_count == 0 {
                div()
            } else {
                self.saved_files(item, window, cx)
            };
        }
        let input = tools::input(item);
        let output = tools::output(item);
        let deleted = work.output_deleted_at_ms.is_some();
        let content = input.is_some() || output.is_some() || deleted || work.change_count > 0;
        let id = format!("item-{key}-{}", item.id);
        let fold = self
            .conversation
            .detail(&id, pref.command_output == ToolDetail::Open);
        let open = content && fold.open;
        if open || !content {
            // The first output also adds the disclosure itself.
            self.reads_item(&item.id);
        }
        let status = status(item, active);
        let kind = family(item);
        let action = work.action.as_ref();
        let title = action
            .and_then(|a| a.intent.clone())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| {
                let target = if files && work.change_count > 1 {
                    format!("{} files", work.change_count)
                } else if let Some(a) = action.filter(|a| !a.target.is_empty()) {
                    a.target.clone()
                } else if tools::command(item) {
                    "command".into()
                } else {
                    work.title
                        .preview
                        .lines()
                        .next()
                        .unwrap_or("tool")
                        .chars()
                        .take(240)
                        .collect()
                };
                format!("{} {target}", verb(kind, status))
            });
        let glyph = match kind {
            Command => "square-terminal",
            Read | List | Search => "search",
            Edit | Create => "pencil",
            Web => "globe",
            Mcp => "wrench",
        };
        let color = if status == WorkStatus::Failed {
            p.danger
        } else {
            faint(p)
        };
        let mut line = row().w_full().gap(px(5.));
        let label = row()
            .flex_1()
            .gap(px(5.))
            .child(mark(glyph, 14., color))
            .child(div().min_w_0().truncate().child(title.clone()));
        if content {
            let call = action_button(id, title, label, fold, p, cx);
            #[cfg(feature = "driver")]
            let call = call.relative().child(acceptance::control_target(
                key,
                Control::Output(OutputControl::Call),
            ));
            // A completed large-output turn also contains a short failed
            // attempt. Target only the command that actually has paged output.
            #[cfg(feature = "driver")]
            let call = call.when(
                tools::command(item) && output.and_then(History::tool_pages).is_some(),
                |call| {
                    call.child(acceptance::control_target(
                        key,
                        Control::Archive(acceptance::ArchiveControl::Command),
                    ))
                },
            );
            line = line.child(call);
        } else {
            line = line.child(label);
        }
        let result = match status {
            WorkStatus::Interrupted => Some("interrupted"),
            WorkStatus::Declined => Some("declined"),
            WorkStatus::Unconfirmed => Some("outcome unconfirmed"),
            WorkStatus::Failed => Some("failed"),
            WorkStatus::Running if action.is_some_and(|a| a.intent.is_some()) => Some("running"),
            _ => None,
        };
        if let Some(result) = result {
            line = line.child(caption(result, p).text_color(color));
        }
        if let Some(action) = action
            && let Some(detail) = self.call_detail(item, action, cx)
        {
            line = line.child(detail);
        }
        let mut body = column().w_full().gap(px(4.)).child(line);
        if !open {
            return body;
        }
        let mut well = column()
            .w_full()
            .rounded(px(8.))
            .bg(p.code)
            .gap(px(4.))
            .p(px(8.));
        if let Some(value) = input
            && let Some(count) = History::tool_pages(value)
        {
            well = well.child(
                self.large_field(item, value, count, None, p.foreground, window, cx)
                    .0,
            );
        } else if let Some(value) = input {
            let text = if tools::command(item) {
                SharedString::from(value.preview.clone())
            } else {
                prepared(
                    &format!("input-{key}-{}", item.id),
                    format!(
                        "{:?}",
                        (&value.text_ref, &value.byte_length, value.complete)
                    ),
                    window,
                    cx,
                    || display::readable_json(&value.preview).into_owned(),
                )
            };
            let input = self.tool_text(
                format!("input-{key}-{}", item.id),
                &text,
                p.foreground,
                window,
                cx,
            );
            #[cfg(feature = "driver")]
            let input = input.when(
                tools::command(item) && value.complete && acceptance::measuring_command(cx),
                |field| {
                    field
                        .relative()
                        .child(acceptance::output_body(key, 0, 1, &text))
                },
            );
            well = well.child(input);
            if !value.complete {
                well = well.child(self.tool_read(item, Target::Field(value.clone()), window, cx));
            }
        }

        let copy_id = (
            key,
            self.generation,
            &item.session_id,
            self.history.as_ref().map(|h| h.control.epoch.clone()),
            &item.turn_id,
            &item.id,
        );
        // The copy belongs to this disclosure, even if paging or a replacement
        // changes the field while the worker is reading the clicked snapshot.
        let copy = large::mounted_copy(copy_id, window, cx);
        if copy.read(cx).job.is_some() {
            well = well.child(caption("Copying…", p));
        } else if let Some(error) = copy.read(cx).error.clone() {
            well = well.child(caption(error, p));
        }
        if deleted {
            well = well.child(caption("Output deleted to save space", p));
        } else if let Some(value) = output
            && let Some(count) = History::tool_pages(value)
        {
            let (output_page, copyable) = self.large_field(
                item,
                value,
                count,
                Some(work.output_dropped_bytes),
                color,
                window,
                cx,
            );
            let mut actions = row().h(px(22.)).justify_end();
            if copyable
                && let Some(button) = self.copy_large_tool(
                    item,
                    value,
                    CopySource::Output(work.output_dropped_bytes),
                    copy,
                    cx,
                )
            {
                actions = actions.child(button);
            }
            well = well.child(actions).child(output_page);
        } else if let Some(value) = output {
            if value.complete {
                well = well.child(self.copy_tool(item, None, cx).self_end());
            } else {
                well = well.child(self.tool_read(item, Target::Field(value.clone()), window, cx));
            }
            if item.completed && value.complete && History::text_pages(value).unwrap_or(1) == 1 {
                let id = self.output_id(item, cx);
                let command = tools::command(item);
                let dropped = work.output_dropped_bytes;
                let shown = prepared(
                    &id,
                    format!(
                        "{:?}",
                        (&value.text_ref, &value.byte_length, command, dropped)
                    ),
                    window,
                    cx,
                    || {
                        let clean = display::terminal(&value.preview, command);
                        tools::output_prefix(dropped) + &display::readable_json(&clean)
                    },
                );
                well = well.child(self.tool_text(id, &shown, color, window, cx));
            } else {
                well = well.child(self.inline_output(
                    item,
                    value,
                    work.output_dropped_bytes,
                    color,
                    window,
                    cx,
                ));
            }
        }
        if input.is_some() || output.is_some() || deleted {
            body = body.child(well);
        }
        if work.change_count > 0 {
            body = body.child(self.saved_files(item, window, cx));
        }
        body
    }
}
struct Prepared {
    input: String,
    text: SharedString,
}

/// Text derived from a captured field. It is kept with the open row and made
/// again only when `input`, which names the field's revision, changes.
fn prepared(
    id: &str,
    input: String,
    window: &mut Window,
    cx: &mut App,
    prepare: impl Fn() -> String,
) -> SharedString {
    let state = window.use_keyed_state(format!("prepared-{id}"), cx, |_, _| Prepared {
        text: prepare().into(),
        input: input.clone(),
    });
    if state.read(cx).input != input {
        state.update(cx, |state, _| {
            state.text = prepare().into();
            state.input = input;
        });
    }
    state.read(cx).text.clone()
}

/// A saved patch as its row shows it, kept while the row is mounted.
struct Patch {
    counts: display::Summary,
    rows: usize,
    page: Option<(usize, Vec<PatchLine>)>,
}

#[derive(Clone)]
struct PatchLine {
    sign: char,
    number: u64,
    text: SharedString,
}

impl Patch {
    const LINES: usize = 160;

    fn count(kind: &str, diff: &str) -> Self {
        let mut rows = 0;
        let counts = display::scan_diff(kind, diff, |_, _, _| rows += 1);
        Self {
            counts,
            rows,
            page: None,
        }
    }

    fn lines(&mut self, kind: &str, diff: &str, index: usize) -> Vec<PatchLine> {
        if let Some((_, lines)) = self.page.as_ref().filter(|(page, _)| *page == index) {
            return lines.clone();
        }
        let (mut row, mut lines) = (0, Vec::new());
        display::scan_diff(kind, diff, |sign, number, text| {
            if row / Self::LINES == index {
                lines.push(PatchLine {
                    sign,
                    number,
                    text: text.to_owned().into(),
                });
            }
            row += 1;
        });
        self.page = Some((index, lines.clone()));
        lines
    }
}

fn action_button(
    id: String,
    title: String,
    label: Div,
    fold: DetailFold,
    p: Palette,
    cx: &ViewCx,
) -> Stateful<Div> {
    let open = fold.open;
    action(id.clone(), title, p, cx, move |s, _, cx| {
        s.toggle_detail(&id, fold, cx)
    })
    .flex_1()
    .flex_shrink(1.)
    .px(px(4.))
    .text_size(px(p.ui_size))
    .child(label)
    .child(mark(
        if open {
            "chevron-down"
        } else {
            "chevron-right"
        },
        12.,
        faint(p),
    ))
}

fn verb(kind: ToolActionKind, status: WorkStatus) -> String {
    let (active, done, base) = match kind {
        Command => ("Running", "Ran", "run"),
        Read => ("Reading", "Read", "read"),
        List => ("Listing", "Listed", "list"),
        Search | Web => ("Searching", "Searched", "search"),
        Edit => ("Editing", "Edited", "edit"),
        Create => ("Creating", "Created", "create"),
        Mcp => ("Using", "Used", "use"),
    };
    match status {
        WorkStatus::Running => active.into(),
        WorkStatus::Failed => format!("Tried to {base}"),
        WorkStatus::Declined => format!("Did not {base}"),
        WorkStatus::Unconfirmed => "Outcome unconfirmed".into(),
        _ => done.into(),
    }
}

impl Conversation {
    /// A multi-megabyte reply or diff must not create millions of native
    /// text layouts. The pager is local to the mounted, expanded field.
    pub(super) fn tool_text(
        &self,
        id: String,
        text: &SharedString,
        color: Hsla,
        window: &mut Window,
        cx: &mut ViewCx,
    ) -> Div {
        let p = transcript(Palette::current(cx));
        let starts = segments(text);
        let (page, index) = large::selection(&id, Some(starts.len()), window, cx);
        let slice = if starts.len() == 1 {
            text.clone()
        } else {
            let end = starts.get(index + 1).copied().unwrap_or(text.len());
            SharedString::from(text[starts[index]..end].to_owned())
        };
        let mut block = self.tool_slice(&id, index, slice.clone(), color, window, cx);
        #[cfg(feature = "driver")]
        if id.starts_with("task-output-") && acceptance::measuring_output(cx) {
            block = block.relative().child(acceptance::output_body(
                self.state(cx).active,
                index,
                starts.len(),
                &slice,
            ));
        }
        if starts.len() > 1 {
            block = block.child(pager(&id, page, index, starts.len(), p, cx));
        }
        block
    }

    fn tool_slice(
        &self,
        id: &str,
        index: usize,
        slice: SharedString,
        color: Hsla,
        window: &mut Window,
        cx: &mut ViewCx,
    ) -> Div {
        let p = transcript(Palette::current(cx));
        column().w_full().child(
            history_page::reader(format!("text-{id}-{index}"), p, window, cx)
                .max_h(px(256.))
                .text_size(px(p.code_size))
                .text_color(color)
                .font_family(
                    theme::Fonts::from_settings(&self.services.model.read(cx).settings)
                        .code
                        .families[0],
                )
                .child(slice),
        )
    }

    fn copy_large_tool(
        &self,
        item: &HistoryItem,
        value: &HistoryTextValue,
        source: CopySource,
        copy: Entity<DetailRead>,
        cx: &ViewCx,
    ) -> Option<Stateful<Div>> {
        let key = self.key;
        if copy.read(cx).job.is_some() {
            return None;
        }

        let generation = self.generation;
        let request = self
            .history
            .as_ref()?
            .tool_request(item, Target::Field(value.clone()))?;
        let label = match &source {
            CopySource::Output(_) => "Copy output",
            CopySource::Diff(_) => "Copy diff",
        };
        let id = format!("copy-tool-{key}-{}-{}", item.id, value.text_ref.id);
        let field = value.clone();
        Some(
            icon(
                id,
                label,
                "copy",
                transcript(Palette::current(cx)),
                cx,
                move |s, w, cx| {
                    crate::clipboard::cancel(cx);
                    if w.is_visible()
                        && w.is_window_active()
                        && s.can_copy_conversation(cx)
                        && s.generation == generation
                    {
                        s.start_tool_read(
                            request.clone(),
                            Action::Copy(field.clone(), source.clone()),
                            &copy,
                            w,
                            cx,
                        );
                    }
                },
            )
            .size(px(22.)),
        )
    }

    fn copy_tool(
        &self,
        item: &HistoryItem,
        file: Option<&HistoryFileChange>,
        cx: &ViewCx,
    ) -> Stateful<Div> {
        let key = self.key;
        let Some(work) = &item.work else {
            unreachable!()
        };
        let turn = item.turn_id.clone();
        let id = item.id.clone();
        let session = item.session_id.clone();
        let generation = self.generation;
        let sequence = self
            .history
            .as_ref()
            .and_then(|h| h.item_sequence(&turn, &id));
        let field = file.map_or(&work.output, |f| &f.diff).text_ref.clone();
        let file_id = file.map(|f| f.id.clone());
        let dropped = work.output_dropped_bytes;
        let label = if file.is_some() {
            "Copy diff"
        } else {
            "Copy output"
        };
        let name = format!("copy-tool-{key}-{id}-{}", field.id);
        icon(
            name,
            label,
            "copy",
            Palette::current(cx),
            cx,
            move |s, w, cx| {
                let intent = crate::clipboard::CopyIntent::begin(cx);
                if !w.is_window_active() || !w.is_visible() || !s.can_copy_conversation(cx) {
                    return;
                }
                let tab = &*s;
                if !(tab.generation == generation
                    && tab.session.as_ref() == Some(&session)
                    && tab.opening.is_none())
                {
                    return;
                }
                let Some(h) = tab.history.as_ref().filter(|h| {
                    h.control.session_id == session && h.item_sequence(&turn, &id) == sequence
                }) else {
                    return;
                };
                let Some(row) = h.items.get(&turn).and_then(|rows| {
                    rows.iter()
                        .find(|i| i.id == id && i.turn_id == turn && i.session_id == session)
                }) else {
                    return;
                };
                let literal = if let Some(file_id) = &file_id {
                    let Some(file) = h.changes(&id).and_then(|p| {
                        p.entries.iter().find(|f| {
                            f.id == *file_id
                                && f.diff.complete
                                && f.change.complete
                                && f.diff.text_ref == field
                        })
                    }) else {
                        return;
                    };
                    display::copy_diff(&file.change.preview, &file.diff.preview)
                } else {
                    let Some(value) = tools::output(row).filter(|value| {
                        value.complete
                            && value.text_ref == field
                            && row
                                .work
                                .as_ref()
                                .is_some_and(|work| work.output_dropped_bytes == dropped)
                    }) else {
                        return;
                    };
                    tools::output_prefix(dropped) + &value.preview
                };
                if let Err(error) = intent.write(literal, cx) {
                    s.services.notices.first(error, cx);
                    cx.notify();
                }
            },
        )
        .size(px(22.))
    }

    fn saved_files(&self, item: &HistoryItem, window: &mut Window, cx: &mut ViewCx) -> Div {
        let history = self.history.as_ref();
        let Some(page) = history.as_ref().and_then(|h| h.changes(&item.id)) else {
            return self.tool_read(item, Target::Files(HistoryWindow::First), window, cx);
        };
        let mut body = column().w_full().gap(px(5.));
        if page.has_older
            && let Some(cursor) = &page.before_cursor
        {
            body = body.child(self.tool_read(
                item,
                Target::Files(HistoryWindow::Before {
                    cursor: cursor.clone(),
                }),
                window,
                cx,
            ));
        }
        for file in &page.entries {
            let mut pending = false;
            let diff = (!History::exceeds_read_limit(&file.diff)).then_some(&file.diff);
            for field in [&file.path, &file.change].into_iter().chain(diff) {
                if !field.complete {
                    pending = true;
                    body =
                        body.child(self.tool_read(item, Target::Field(field.clone()), window, cx));
                }
            }
            if !pending {
                body = body.child(self.saved_file(item, file, window, cx));
            }
        }
        if page.has_newer
            && let Some(cursor) = &page.after_cursor
        {
            body = body.child(self.tool_read(
                item,
                Target::Files(HistoryWindow::After {
                    cursor: cursor.clone(),
                }),
                window,
                cx,
            ));
        }
        body
    }

    fn saved_file(
        &self,
        item: &HistoryItem,
        file: &HistoryFileChange,
        window: &mut Window,
        cx: &mut ViewCx,
    ) -> Div {
        let key = self.key;
        let p = transcript(Palette::current(cx));
        let id = format!("patch-{key}-{}-{}", item.id, file.id);
        let fold = self.conversation.detail(&id, false);
        let expanded = fold.open;
        let path = &file.path.preview;
        let kind = file.change.preview.as_str();
        let (verb, glyph) = match kind {
            "add" => ("Created", "file-pen"),
            "delete" => ("Deleted", "trash-2"),
            _ => ("Edited", "pencil"),
        };
        let label = format!("{verb} {path}");
        let page = window.use_keyed_state(
            format!("diff-{id}-{}", file.diff.text_ref.revision),
            cx,
            |_, _| 0usize,
        );
        let index = *page.read(cx);
        // A partial hunk cannot establish counts, line numbers or copy text.
        let diff = if file.diff.complete {
            file.diff.preview.as_str()
        } else {
            ""
        };
        let patch = window.use_keyed_state(
            format!(
                "patch-{id}-{kind}-{}-{}",
                file.diff.text_ref.revision, file.diff.complete
            ),
            cx,
            |_, _| Patch::count(kind, diff),
        );
        let (added, removed, rows) = {
            let patch = patch.read(cx);
            (patch.counts.added, patch.counts.removed, patch.counts.rows)
        };
        let mut title = row()
            .flex_1()
            .gap(px(6.))
            .child(mark(glyph, 14., p.muted))
            .child(verb);
        let name = folder(path);
        if self.archive.is_none()
            && kind != "delete"
            && !path.contains("://")
            && let Some(summary) = self.summary(cx).filter(|s| s.id == item.session_id)
            && let Some(reference) = links::reference(path, &summary.workspace)
        {
            let session = item.session_id.clone();
            title = title.child(
                action(
                    format!("open-{id}"),
                    path.clone(),
                    p,
                    cx,
                    move |s, w, cx| s.file_link(&session, reference.clone(), w, cx),
                )
                .flex_shrink(1.)
                .child(div().min_w_0().truncate().child(name)),
            );
        } else {
            title = title.child(div().min_w_0().truncate().child(name));
        }
        if added > 0 {
            title = title.child(caption(format!("+{added}"), p).text_color(p.success));
        }
        if removed > 0 {
            title = title.child(caption(format!("−{removed}"), p).text_color(p.danger));
        }
        let toggle = action_button(id.clone(), label, title, fold, p, cx);
        #[cfg(feature = "driver")]
        let toggle = toggle.when(!file.diff.complete, |button| {
            let control = if expanded {
                OutputControl::DiffLess
            } else {
                OutputControl::Diff
            };
            button
                .relative()
                .child(acceptance::control_target(key, Control::Output(control)))
        });
        let mut header = row().child(toggle);
        if !file.diff.complete {
            if !expanded {
                return column().w_full().child(header);
            }
            let Some(count) = History::text_pages(&file.diff) else {
                return column()
                    .child(header)
                    .child(caption("Line diff unavailable.", p));
            };
            let (content, copyable) =
                self.large_field(item, &file.diff, count, None, p.foreground, window, cx);
            let copy = large::mounted_copy((&id, self.generation, &file.diff.text_ref), window, cx);
            if copy.read(cx).job.is_some() {
                header = header.child(caption("Copying…", p));
            } else {
                if let Some(error) = copy.read(cx).error.clone() {
                    header = header.child(caption(error, p));
                }
                if copyable
                    && let Some(button) = self.copy_large_tool(
                        item,
                        &file.diff,
                        CopySource::Diff(kind.to_owned()),
                        copy,
                        cx,
                    )
                {
                    #[cfg(feature = "driver")]
                    let button = button.relative().child(acceptance::control_target(
                        key,
                        Control::Output(OutputControl::DiffCopy),
                    ));
                    header = header.child(button);
                }
            }
            return column().w_full().child(header).child(content);
        }
        if rows > 0 {
            header = header.child(self.copy_tool(item, Some(file), cx));
        }
        let mut body = column().w_full().child(header);
        if expanded {
            if rows == 0 {
                body = body.child(caption(
                    if kind == "update" && !file.diff.preview.is_empty() {
                        "Line diff unavailable."
                    } else {
                        "No line changes to show."
                    },
                    p,
                ));
            } else {
                let lines = patch.update(cx, |patch, _| patch.lines(kind, diff, index));
                let lines = lines.into_iter().map(|line| {
                    let tone = match line.sign {
                        '+' => p.success,
                        '-' => p.danger,
                        _ => p.muted,
                    };
                    let number = if line.sign == '…' {
                        String::new()
                    } else {
                        line.number.to_string()
                    };
                    row()
                        .w_full()
                        .items_start()
                        .when(matches!(line.sign, '+' | '-'), |el| {
                            el.bg(tone.opacity(0.09))
                        })
                        .child(
                            div()
                                .w(px(65.))
                                .flex_shrink_0()
                                .text_right()
                                .text_color(tone)
                                .child(format!("{number} {} ", line.sign)),
                        )
                        .child(div().flex_1().min_w_0().child(line.text))
                });
                body = body.child(
                    history_page::reader(format!("lines-{id}-{index}"), p, window, cx)
                        .flex()
                        .flex_col()
                        .min_w_0()
                        .max_h(px(256.))
                        .rounded(px(8.))
                        .bg(p.code)
                        .text_size(px(p.code_size))
                        .font_family(
                            theme::Fonts::from_settings(&self.services.model.read(cx).settings)
                                .code
                                .families[0],
                        )
                        .children(lines),
                );
                let rows = patch.read(cx).rows;
                if rows > Patch::LINES {
                    let count = rows.div_ceil(Patch::LINES);
                    body = body.child(pager(&id, page, index, count, p, cx));
                }
            }
        }
        body
    }
}
pub(super) fn pager<V: 'static>(
    id: &str,
    page: Entity<usize>,
    index: usize,
    count: usize,
    p: Palette,
    cx: &Context<V>,
) -> Div {
    let mut controls = row().gap(px(6.)).justify_center();
    if index > 0 {
        let page = page.clone();
        controls = controls.child(button(
            format!("previous-{id}"),
            "Previous",
            p,
            cx,
            move |_, _, cx| {
                page.update(cx, |n, cx| {
                    *n = index - 1;
                    cx.notify();
                });
            },
        ));
    }
    controls = controls.child(caption(format!("{} of {count}", index + 1), p));
    if index + 1 < count {
        let next = button(format!("next-{id}"), "Next", p, cx, move |_, _, cx| {
            page.update(cx, |n, cx| {
                *n = index + 1;
                cx.notify();
            });
        });
        #[cfg(feature = "driver")]
        let next = next.when_some(
            acceptance::next_output_target(cx, id),
            |next, (key, control)| {
                next.relative()
                    .child(acceptance::control_target(key, control))
            },
        );
        controls = controls.child(next);
    }
    controls
}

pub(super) const PAGE_BYTES: usize = 16 * 1024;

pub(super) fn segments(text: &str) -> Vec<usize> {
    let mut starts = vec![0];
    let mut start = 0;
    while text.len() - start > PAGE_BYTES {
        let mut end = start + PAGE_BYTES;
        while !text.is_char_boundary(end) {
            end -= 1;
        }
        if let Some(last) = text
            .as_bytes()
            .get(start + PAGE_BYTES / 2..end)
            .and_then(|s| s.iter().rposition(|b| *b == b'\n'))
        {
            end = start + PAGE_BYTES / 2 + last + 1;
        }
        starts.push(end);
        start = end;
    }
    starts
}

#[cfg(test)]
mod tests {
    use super::{Command, Read, describe, segments};
    #[test]
    fn large_output_segments_keep_every_utf8_byte() {
        let text = format!("a{}\n{}", "🦈".repeat(3100), "é".repeat(40000));
        let mut edges = segments(&text);
        edges.push(text.len());
        assert!(edges.len() > 3);
        for pair in edges.windows(2) {
            assert!(text.is_char_boundary(pair[0]) && pair[1] - pair[0] <= 16384);
        }
    }
    #[test]
    fn tool_headings_distinguish_live_work_from_past_work() {
        assert_eq!(describe(Command, true, 1), "Running a command");
        assert_eq!(describe(Command, false, 2), "Ran 2 commands");
        assert_eq!(describe(Read, true, 1), "Reading 1 file");
    }
}
