//! Fold consecutive tool calls into a quiet line. Keep the original call
//! text and paged output behind it, including failures and interrupted calls.
mod called;
mod diff;
#[cfg(all(test, feature = "driver", target_os = "macos"))]
mod drawn;
mod large;
use super::fold_row::{Line, aside, opened, reading};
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
                | ItemKind::FileChange
        )
}

/// An edit that left every file as it was has nothing to tell.
fn hollow(item: &HistoryItem) -> bool {
    item.kind == ItemKind::FileChange
        && item
            .work
            .as_ref()
            .is_some_and(|work| work.status == WorkStatus::Succeeded && work.change_count == 0)
}

/// What a run steps over without an end: a child's own work, edits without a
/// change, and thoughts that show nothing.
pub(super) fn passed(item: &HistoryItem, pref: SessionViewPreferences) -> bool {
    item.child_item_id.is_some()
        || hollow(item)
        || item.kind == ItemKind::Reasoning
            && (pref.reasoning == ReasoningDetail::Hidden
                || item.completed && item.text.complete && item.text.preview.trim().is_empty())
}

fn joins(item: &HistoryItem) -> bool {
    tool(item) || item.child_item_id.is_none() && item.kind == ItemKind::Reasoning
}

/// Whether an item of a run has a line in it.
pub(super) fn member(item: &HistoryItem, pref: SessionViewPreferences) -> bool {
    joins(item) && !passed(item, pref)
}

/// The items from `start` on that share one header: calls and the thoughts
/// between them. `apart` names a call that stands for itself.
pub(super) fn run(
    items: &[HistoryItem],
    start: usize,
    pref: SessionViewPreferences,
    apart: impl Fn(&HistoryItem) -> bool,
) -> std::ops::Range<usize> {
    let mut end = start + 1;
    if member(&items[start], pref) {
        for (at, item) in items.iter().enumerate().skip(end) {
            if passed(item, pref) {
                continue;
            }
            if !joins(item) || apart(item) {
                break;
            }
            end = at + 1;
        }
    }
    start..end
}

/// Whether the items of one row have a header over them. A thought alone is a
/// line of its own.
pub(super) fn headed(items: &[HistoryItem]) -> bool {
    items.len() > 1 || items.first().is_some_and(tool)
}

/// Whether a run is open until the reader says otherwise.
pub(super) fn opens(items: &[HistoryItem], pref: SessionViewPreferences) -> bool {
    pref.tool_calls == ToolDetail::Open && items.iter().any(tool)
        || pref.reasoning == ReasoningDetail::Open
            && items.iter().any(|item| joins(item) && !tool(item))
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

/// A call of a server's tool, apart from the tools a provider brings along.
fn mcp(item: &HistoryItem) -> bool {
    match item.work.as_ref().and_then(|work| work.action.as_ref()) {
        Some(action) => action.kind == Mcp,
        None => item.kind == ItemKind::McpToolCall,
    }
}

pub(super) fn glyph(item: &HistoryItem) -> &'static str {
    match family(item) {
        Command => "terminal",
        Read => "book-open",
        List => "folder",
        Search => "search",
        Edit | Create => "pencil",
        Web => "globe",
        Mcp if mcp(item) => "mcp",
        Mcp => "tools",
    }
}

/// A run of one kind keeps its glyph. Otherwise changed files tell the most,
/// and then files that were only explored.
fn run_glyph(items: &[&HistoryItem]) -> &'static str {
    let Some(first) = items.first().map(|item| glyph(item)) else {
        return "brain";
    };
    let any = |glyphs: &[&str]| items.iter().any(|item| glyphs.contains(&glyph(item)));
    if items.iter().all(|item| glyph(item) == first) {
        first
    } else if any(&["pencil"]) {
        "pencil"
    } else if any(&["book-open", "folder", "search"]) {
        "search"
    } else {
        "tools"
    }
}

/// What a call was made on, without its verb.
pub(in crate::desktop) fn target(item: &HistoryItem) -> Option<String> {
    let work = item.work.as_ref()?;
    let named = work.action.as_ref().map(|action| action.target.as_str());
    let name = named
        .filter(|name| !name.is_empty())
        .or_else(|| work.title.preview.lines().next())
        .filter(|name| !name.is_empty())?;
    Some(if mcp(item) {
        called::target(name, item.text.complete.then_some(&item.text.preview))
    } else if named == Some(name) {
        name.to_owned()
    } else {
        name.chars().take(240).collect()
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

/// What the calls did, and the outcomes that stand in small words after it.
fn summarize(
    items: &[&HistoryItem],
    result: impl Fn(&HistoryItem) -> WorkStatus,
) -> (String, Vec<String>) {
    let declined = items
        .iter()
        .all(|item| result(item) == WorkStatus::Declined);
    // New files among edited ones are edits too.
    let edited = items.iter().any(|item| family(item) == Edit);
    let mut names = HashMap::<bool, String>::new();
    let mut groups = Vec::<(ToolActionKind, bool, bool, usize)>::new();
    let mut paths = HashSet::new();
    let mut outcomes = Vec::<(WorkStatus, usize)>::new();
    for item in items {
        let kind = match family(item) {
            Create if edited => Edit,
            kind => kind,
        };
        let status = result(item);
        if status == WorkStatus::Unconfirmed && items.len() == 1 {
            let target = target(item).unwrap_or_else(|| "command".into());
            return (format!("Outcome unconfirmed · {target}"), Vec::new());
        }
        let running = status == WorkStatus::Running;
        if !running && status != WorkStatus::Succeeded {
            if let Some((_, count)) = outcomes.iter_mut().find(|(s, _)| *s == status) {
                *count += 1;
            } else {
                outcomes.push((status, 1));
            }
        }
        if status == WorkStatus::Declined && !declined {
            continue;
        }
        let action = item.work.as_ref().and_then(|w| w.action.as_ref());
        let page = kind == Read && action.is_some_and(|a| called::web_page(&a.target));
        let path = action
            .and_then(|a| a.path.as_deref())
            .filter(|p| !p.is_empty() && !p.contains("://"));
        if let Some(path) = path
            && !paths.insert((kind as u8, running, page, path))
        {
            continue;
        }
        let added = match (kind, &item.work) {
            (Read, _) if !page && path.is_none() => {
                action.map_or(1, |a| a.target.split(", ").count())
            }
            (Edit | Create, Some(work)) => work.change_count.max(1) as usize,
            _ => 1,
        };
        if matches!(kind, Edit | Create)
            && let Some(name) = edited_file(item)
        {
            names.insert(running, name);
        }
        if let Some((_, _, _, n)) = groups
            .iter_mut()
            .find(|(k, r, web, _)| *k == kind && *r == running && *web == page)
        {
            *n += added;
        } else {
            groups.push((kind, running, page, added));
        }
    }
    // Changed files tell the most, and what goes on now comes last.
    groups.sort_by_key(|(kind, running, _, _)| (*running, !matches!(kind, Edit | Create)));
    let mut text = groups
        .into_iter()
        .enumerate()
        .map(|(i, (kind, running, page, n))| {
            let name = names
                .get(&running)
                .filter(|_| n == 1 && matches!(kind, Edit | Create));
            let mut text = match name {
                Some(name) => {
                    let all = describe(kind, running, n);
                    format!("{} {name}", all.split(' ').next().unwrap_or_default())
                }
                None if page => describe(kind, running, n).replace("file", "web page"),
                None => describe(kind, running, n),
            };
            if declined {
                let end = text.find(' ').unwrap_or(text.len());
                text.replace_range(..end, &verb(kind, WorkStatus::Declined));
            }
            if i > 0 {
                text[..1].make_ascii_lowercase();
            }
            text
        })
        .collect::<Vec<_>>()
        .join(", ");
    let after = called::outcomes(&mut text, &outcomes, declined);
    (text, after)
}

/// The lines that the edits of a run changed. None when one of them is not
/// counted, because a part must not look like the whole.
fn changed_lines(calls: &[&HistoryItem]) -> Option<(u64, u64)> {
    let mut total = None;
    for work in calls.iter().filter_map(|call| call.work.as_ref()) {
        if work.change_count == 0 || work.status != WorkStatus::Succeeded {
            continue;
        }
        let lines = work.lines?;
        let (added, removed) = total.unwrap_or_default();
        total = Some((
            added + u64::from(lines.additions),
            removed + u64::from(lines.deletions),
        ));
    }
    total.filter(|total| *total != (0, 0))
}

/// The name of the one file that an edit is about.
fn edited_file(item: &HistoryItem) -> Option<String> {
    let work = item.work.as_ref()?;
    let action = work.action.as_ref();
    let path = action
        .and_then(|action| action.path.as_deref())
        .or_else(|| action.map(|action| action.target.as_str()))
        .filter(|path| !path.is_empty() && work.change_count <= 1)?;
    Some(names(path).0.to_owned())
}

/// A file's name and the folder it is in.
fn names(path: &str) -> (&str, &str) {
    path.rsplit_once(['/', '\\'])
        .map_or((path, ""), |(folder, name)| (name, folder))
}

fn activity(item: &HistoryItem) -> Option<String> {
    let action = item.work.as_ref()?.action.as_ref()?;
    let target = target(item).unwrap_or_default();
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
    /// The header of a run. Its items are rows of their own below it.
    pub(super) fn run_heading(
        &self,
        items: &[HistoryItem],
        pref: SessionViewPreferences,
        ended: &[(u32, WorkStatus)],
        window: &mut Window,
        cx: &ViewCx,
    ) -> Div {
        let key = self.key;
        let p = transcript(Palette::current(cx));
        let id = format!("run-{key}-{}", items[0].id);
        let fold = self.run_fold(items, pref);
        let active = self
            .history
            .as_ref()
            .and_then(|h| h.turns.iter().find(|t| t.id == items[0].turn_id))
            .is_some_and(|t| t.status.is_active());
        let members = || items.iter().filter(|item| member(item, pref));
        let calls: Vec<_> = members().filter(|item| tool(item)).collect();
        let result = |item: &HistoryItem| {
            ended
                .iter()
                .find(|(at, _)| *at == item.position)
                .map_or_else(|| status(item, active), |(_, status)| *status)
        };
        let running = calls
            .iter()
            .rev()
            .find(|item| result(item) == WorkStatus::Running);
        let thinking = active
            && members()
                .next_back()
                .is_some_and(|item| item.kind == ItemKind::Reasoning && !item.completed);
        let (summary, after) = if calls.is_empty() {
            ("Thinking".to_owned(), Vec::new())
        } else {
            summarize(&calls, result)
        };
        let title = after
            .iter()
            .fold(summary.clone(), |title, after| format!("{title} {after}"));
        let now = match running {
            Some(call) => activity(call),
            None => (thinking && !calls.is_empty()).then(|| "Thinking".to_owned()),
        };
        let lines = changed_lines(&calls);
        let title = match lines {
            Some((added, removed)) => format!("{title}, {added} added, {removed} removed"),
            None => title,
        };
        let turn = items[0].turn_id.clone();
        let span = items[0].position..=items[items.len() - 1].position;
        let heading = Line {
            glyph: run_glyph(&calls),
            tint: None,
            label: div()
                .child(
                    div()
                        .min_w_0()
                        .truncate()
                        .when(running.is_some() || thinking, |d| d.text_color(reading(p)))
                        .child(summary),
                )
                .children(after.into_iter().map(|after| aside(after, p))),
            trailing: (lines.is_some() || now.is_some()).then(|| {
                row()
                    .min_w_0()
                    .gap(px(8.))
                    .children(lines.map(|(added, removed)| {
                        bytebite_code_native::inspector::change_counts(added, removed, p)
                    }))
                    .children(now.map(|now| {
                        aside(now, p)
                            .flex_shrink(1.)
                            .min_w_0()
                            .max_w(px(448.))
                            .truncate()
                    }))
            }),
            inline: true,
        }
        .opens_by(id, title, fold.open, p, window, cx, move |this, cx| {
            this.yield_find(cx);
            let open = (fold.open == fold.default_open).then_some(!fold.open);
            this.conversation.runs.set(&turn, span.clone(), open);
            cx.notify();
        });
        #[cfg(feature = "driver")]
        let heading = heading.relative().child(acceptance::control_target(
            key,
            Control::Output(OutputControl::Run),
        ));
        #[cfg(feature = "driver")]
        let heading = heading.when(self.archive.is_some() && !fold.open, |heading| {
            heading.child(acceptance::control_target(
                key,
                Control::Archive(acceptance::ArchiveControl::Activity),
            ))
        });
        column().w_full().child(heading)
    }

    pub(super) fn run_fold(
        &self,
        items: &[HistoryItem],
        pref: SessionViewPreferences,
    ) -> DetailFold {
        let default_open = opens(items, pref);
        DetailFold {
            default_open,
            open: self.conversation.runs.open(items).unwrap_or(default_open),
        }
    }
}

/// Where the items of an open run stand, below its header.
pub(super) fn below(p: Palette) -> Div {
    column()
        .ml(px(12.))
        .pl(px(12.))
        .border_l_1()
        .border_color(p.border)
}

type Span = std::ops::RangeInclusive<u32>;

/// The runs that the reader opened or closed, by their place in the Turn. An
/// older page moves the start of a run, and a full history cuts it off.
#[derive(Default)]
pub(super) struct RunFolds(Vec<(String, Span, bool)>);

impl RunFolds {
    fn meets(entry: &(String, Span, bool), turn: &str, span: &Span) -> bool {
        entry.0 == turn && entry.1.start() <= span.end() && span.start() <= entry.1.end()
    }

    fn open(&self, items: &[HistoryItem]) -> Option<bool> {
        let (first, last) = (items.first()?, items.last()?);
        let span = first.position..=last.position;
        let mut entries = self.0.iter();
        let entry = entries.find(|entry| Self::meets(entry, &first.turn_id, &span))?;
        Some(entry.2)
    }

    /// None follows the setting again.
    pub(super) fn set(&mut self, turn: &str, span: Span, open: Option<bool>) {
        self.0.retain(|entry| !Self::meets(entry, turn, &span));
        self.0
            .extend(open.map(|open| (turn.to_owned(), span, open)));
    }
}

/// What a call came to: its outcome, its exit code and how long it took.
fn outcome(status: WorkStatus, action: Option<&ToolAction>, p: Palette) -> Option<Div> {
    let running = status == WorkStatus::Running;
    let exit = action
        .filter(|_| !running)
        .and_then(|a| Some((a.kind, a.exit_code?)))
        // Only a command's own zero is news.
        .filter(|(kind, code)| *code != 0 || *kind == Command)
        .map(|(_, code)| code);
    let failed = exit.is_some_and(|code| code != 0);
    let word = match status {
        WorkStatus::Interrupted => Some("interrupted"),
        WorkStatus::Declined => Some("declined"),
        WorkStatus::Unconfirmed => Some("outcome unconfirmed"),
        // A failed tool may have no exit code that says so.
        WorkStatus::Failed if !failed => Some("failed"),
        WorkStatus::Running if action.is_some_and(|a| a.intent.is_some()) => Some("running"),
        _ => None,
    };
    let elapsed = action
        .filter(|_| !running)
        .and_then(|a| a.duration_ms)
        .map(|ms| {
            if ms < 1000 {
                format!("{ms}ms")
            } else if ms < 10000 {
                format!("{}.{:01}s", ms / 1000, ms % 1000 / 100)
            } else {
                line::duration(u64::from(ms / 1000))
            }
        });
    if word.is_none() && exit.is_none() && elapsed.is_none() {
        return None;
    }
    let red = |el: Div, red: bool| el.when(red, |el| el.text_color(p.danger));
    Some(
        row()
            .flex_shrink_0()
            .gap(px(8.))
            .children(word.map(|word| red(aside(word, p), status == WorkStatus::Failed)))
            .children(exit.map(|code| red(aside(format!("exit {code}"), p), failed)))
            .children(elapsed.map(|elapsed| aside(elapsed, p))),
    )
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
        let copied = match &action {
            Action::Copy(.., name) => Some(name.clone()),
            _ => None,
        };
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
                    Action::Copy(value, source, _) => {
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
                            let result = intent.write(text, cx);
                            if let Some(name) = copied {
                                this.copied(name, result.clone(), cx);
                            }
                            result.err()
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
        // The work of a fork's source is only read here: what its page did not
        // bring, its patches among them, has no read of its own.
        let own = (self.history.as_ref())
            .and_then(|h| h.item_sequence(&item.turn_id, &item.id))
            .is_some();
        if own && files && work.status == WorkStatus::Succeeded {
            // Each file is a line, however many one edit changed.
            return self.saved_files(item, window, cx);
        }
        let input = tools::input(item);
        let output = tools::output(item);
        let deleted = work.output_deleted_at_ms.is_some();
        let changed = own && work.change_count > 0;
        let content = input.is_some() || output.is_some() || deleted || changed;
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
        let intent = action
            .and_then(|a| a.intent.clone())
            .filter(|s| !s.is_empty());
        let (title, label) = if let Some(intent) = intent {
            let words = div().min_w_0().truncate().text_color(reading(p));
            (intent.clone(), div().child(words.child(intent)))
        } else {
            let target = if files && work.change_count > 1 {
                format!("{} files", work.change_count)
            } else if tools::command(item) && action.is_none_or(|a| a.target.is_empty()) {
                "command".into()
            } else {
                target(item).unwrap_or_else(|| "tool".into())
            };
            let path = action
                .filter(|a| work.change_count <= 1 && matches!(a.kind, Read | Edit | Create))
                .and_then(|a| a.path.as_deref());
            let verb = verb(kind, status);
            let title = format!("{verb} {target}");
            let open = format!("open-call-file-{key}-{}", item.id);
            let label = div()
                .child(div().flex_shrink_0().child(verb))
                .child(self.named_file(open, path, target, item, cx));
            (title, label)
        };
        let line = Line {
            glyph: glyph(item),
            tint: (status == WorkStatus::Failed).then(|| p.danger.opacity(0.7)),
            label,
            trailing: outcome(status, action, p),
            inline: false,
        };
        // Output keeps the color of its outcome.
        let color = if status == WorkStatus::Failed {
            p.danger
        } else {
            faint(p)
        };
        let line = if content {
            let call = line.opens(id, title, fold, p, window, cx);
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
            call
        } else {
            line.still(id, p)
        };
        let body = column().w_full().gap(px(4.)).child(line);
        if !open {
            return body;
        }
        let mut details = opened();
        let mut well = column()
            .w_full()
            .relative()
            .rounded(px(12.))
            .bg(p.code)
            .gap(px(8.))
            .px(px(12.))
            .py(px(8.));
        if own
            && let Some(value) = input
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
            // Its first line stands beside the copy of the output.
            well = well.child(input.when(output.is_some(), |el| el.pr(px(24.))));
            if !value.complete && !own {
                well = well.child(caption("Partial input preview", p));
            } else if !value.complete {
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
        let mut corner = None;
        if copy.read(cx).job.is_some() {
            well = well.child(caption("Copying…", p));
        } else if let Some(error) = copy.read(cx).error.clone() {
            well = well.child(caption(error, p));
        }
        if deleted {
            well = well.child(caption("Output deleted to save space", p));
        } else if own
            && let Some(value) = output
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
            if copyable
                && let Some(button) = self.copy_large_tool(
                    item,
                    value,
                    CopySource::Output(work.output_dropped_bytes),
                    copy,
                    cx,
                )
            {
                corner = Some(button);
            }
            well = well.child(output_page);
        } else if let Some(value) = output {
            if value.complete {
                corner = own.then(|| self.copy_tool(item, None, cx));
            } else if !own {
                well = well.child(caption("Partial output preview", p));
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
        // Above the text, which scrolls below it.
        well = well
            .when(corner.is_some() && input.is_none(), |el| el.pt(px(32.)))
            .children(corner.map(|copy| copy.absolute().top(px(4.)).right(px(4.))));
        if input.is_some() || output.is_some() || deleted {
            details = details.child(well);
        }
        if changed {
            details = details.child(self.saved_files(item, window, cx));
        }
        body.child(details)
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

/// The row of one changed file, and a control that shows under the pointer there.
const FILE: &str = "changed-file";

fn pointed(button: Stateful<Div>) -> Stateful<Div> {
    button
        .opacity(0.)
        .group_hover(FILE, |s| s.opacity(1.))
        .focus(|s| s.opacity(1.))
}

/// A saved patch as its row shows it, kept while the row is mounted.
struct Patch {
    counts: display::Summary,
    /// Only while the patch is open.
    lines: Option<std::rc::Rc<diff::Lines>>,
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
                .font_family(crate::scene::mono_font_family(cx))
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
        let name = id.clone();
        Some(self.copy_icon(id, label, cx, move |s, w, cx| {
            crate::clipboard::cancel(cx);
            if w.is_visible()
                && w.is_window_active()
                && s.can_copy_conversation(cx)
                && s.generation == generation
            {
                s.start_tool_read(
                    request.clone(),
                    Action::Copy(field.clone(), source.clone(), name.clone()),
                    &copy,
                    w,
                    cx,
                );
            }
        }))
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
            "Copy changed lines"
        } else {
            "Copy output"
        };
        let name = format!("copy-tool-{key}-{id}-{}", field.id);
        let copied = name.clone();
        self.copy_icon(name, label, cx, move |s, w, cx| {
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
            s.finish_message_copy(copied.clone(), intent, Ok(literal), cx);
        })
    }

    fn saved_files(&self, item: &HistoryItem, window: &mut Window, cx: &mut ViewCx) -> Div {
        let history = self.history.as_ref();
        let Some(page) = history.as_ref().and_then(|h| h.changes(&item.id)) else {
            // As high as the line that it will be.
            let read = self.tool_read(item, Target::Files(HistoryWindow::First), window, cx);
            return row().min_h(px(28.)).px(px(4.)).child(read);
        };
        let mut body = column().w_full();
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
            "add" => ("Created", "file-upload"),
            "delete" => ("Deleted", "trash"),
            _ => ("Edited", "pencil"),
        };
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
            |_, _| Patch {
                counts: display::scan_diff(kind, diff, |_, _, _| ()),
                lines: None,
            },
        );
        let (added, removed, rows) = {
            let patch = patch.read(cx);
            (patch.counts.added, patch.counts.removed, patch.counts.rows)
        };
        let label = format!("{verb} {path}, {added} added, {removed} removed");
        let link = (kind != "delete").then_some(path.as_str());
        let (name, folder) = names(path);
        let count = |sign: &str, n: usize, color: Hsla| {
            (n > 0).then(|| aside(format!("{sign}{n}"), p).text_color(color))
        };
        let toggle = Line {
            glyph,
            tint: None,
            label: div()
                .child(div().flex_shrink_0().child(verb))
                .child(div().flex_shrink_0().max_w_full().child(self.edited_name(
                    format!("open-{id}"),
                    link,
                    name,
                    item,
                    cx,
                )))
                .child(
                    aside(folder.to_owned(), p)
                        .flex_shrink(1.)
                        .min_w_0()
                        .truncate(),
                ),
            trailing: Some(
                row()
                    .flex_shrink_0()
                    .gap(px(4.))
                    .children(count("+", added, p.diff_added()))
                    .children(count("−", removed, p.diff_removed())),
            ),
            inline: false,
        }
        .opens(id.clone(), label, fold, p, window, cx);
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
        let mut header = row().gap(px(4.)).child(toggle);
        if !file.diff.complete {
            if !expanded {
                return column().w_full().group(FILE).child(header);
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
                    header = header.child(pointed(button));
                }
            }
            return column()
                .w_full()
                .group(FILE)
                .gap(px(4.))
                .child(header)
                .child(opened().child(content));
        }
        let line = column().w_full().gap(px(4.)).child(header);
        let mut body = opened();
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
                let lines = patch.update(cx, |patch, cx| {
                    let lines = || std::rc::Rc::new(diff::Lines::new(path, kind, diff, cx));
                    patch.lines.get_or_insert_with(lines).clone()
                });
                let copy = self.copy_tool(item, Some(file), cx);
                let open = link
                    .and_then(|path| self.open_in_files(format!("files-{id}"), path, item, p, cx));
                // Their ground shows with them, not over the code at rest.
                let focus = window
                    .use_keyed_state(format!("tools-{id}"), cx, |_, cx| cx.focus_handle())
                    .read(cx)
                    .clone();
                let focused = focus.contains_focused(window, cx);
                let tools = row()
                    .track_focus(&focus)
                    .opacity(if focused { 1. } else { 0. })
                    .group_hover(FILE, |s| s.opacity(1.))
                    .absolute()
                    .top(px(4.))
                    .right(px(4.))
                    .rounded(px(6.))
                    .bg(p.background)
                    .child(copy)
                    .children(open);
                body = body.child(
                    div()
                        .group(FILE)
                        .relative()
                        .w_full()
                        .child(lines.draw(format!("lines-{id}"), p, window, cx))
                        .child(tools),
                );
            }
            return line.child(body);
        }
        if patch.read(cx).lines.is_some() {
            patch.update(cx, |patch, _| patch.lines = None);
        }
        line
    }

    /// Where a file link of this item leads, if it leads anywhere.
    fn edited_reference(
        &self,
        path: &str,
        item: &HistoryItem,
        cx: &ViewCx,
    ) -> Option<links::FileReference> {
        let summary = self.summary(cx).filter(|s| s.id == item.session_id)?;
        (self.archive.is_none() && !path.contains("://"))
            .then(|| links::tool_reference(path, &summary.workspace))?
    }

    /// The name on an edit's line. It opens the file, which shows only under
    /// the pointer, because the line itself opens the changed lines.
    fn edited_name(
        &self,
        id: String,
        path: Option<&str>,
        name: &str,
        item: &HistoryItem,
        cx: &ViewCx,
    ) -> AnyElement {
        let p = transcript(Palette::current(cx));
        let text = div()
            .min_w_0()
            .truncate()
            .text_color(reading(p))
            .child(name.to_owned());
        let Some(reference) = path.and_then(|path| self.edited_reference(path, item, cx)) else {
            return text.into_any_element();
        };
        const NAME: &str = "edited-name";
        let session = item.session_id.clone();
        let title = SharedString::from(format!("Open {}", path.unwrap_or_default()));
        action(id, title.clone(), within_row(p), cx, move |this, w, cx| {
            this.file_link(&session, reference.clone(), w, cx)
        })
        .group(NAME)
        .min_w_0()
        .h(px(20.))
        .child(text.group_hover(NAME, |s| s.underline()))
        .tooltip(move |w, cx| {
            bytebite_code_native::tooltip::Tooltip::new(title.clone()).build(w, cx)
        })
        .into_any_element()
    }

    fn open_in_files(
        &self,
        id: String,
        path: &str,
        item: &HistoryItem,
        p: Palette,
        cx: &ViewCx,
    ) -> Option<Stateful<Div>> {
        let reference = self.edited_reference(path, item, cx)?;
        let session = item.session_id.clone();
        Some(
            action(id, "Open in Files", p, cx, move |this, w, cx| {
                this.file_link(&session, reference.clone(), w, cx)
            })
            .size(px(24.))
            .justify_center()
            .tooltip(|w, cx| {
                bytebite_code_native::tooltip::Tooltip::new("Open in Files").build(w, cx)
            })
            .child(mark("folders", 14., faint(p))),
        )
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
    use super::{
        Command, Read, RunFolds, SessionViewPreferences, changed_lines, describe, headed, passed,
        run, segments, summarize,
    };
    use bytebite_code_contracts::HistoryItem;
    use serde_json::json;

    fn item(kind: &str, text: &str, child: bool) -> HistoryItem {
        let value = |text: &str| {
            json!({"preview": text, "complete": true, "byteLength": text.len().to_string(),
                "textRef": {"id": text, "revision": "1"}})
        };
        let mut item = json!({
            "id": text, "turnId": "t", "sessionId": "s", "position": 1, "kind": kind,
            "completed": true, "createdAtMs": 1, "text": value(text)
        });
        if matches!(kind, "commandExecution" | "fileChange") {
            item["work"] = json!({
                "title": value("ls"), "status": "succeeded", "output": value(""),
                "outputDroppedBytes": 0, "changeCount": usize::from(kind == "fileChange")
            });
        }
        if child {
            item["childItemId"] = "child".into();
        }
        serde_json::from_value(item).unwrap()
    }

    #[test]
    fn a_run_stays_open_when_a_page_moves_its_start() {
        let call = |position| {
            let mut call = item("commandExecution", &format!("call-{position}"), false);
            call.position = position;
            call
        };
        let run: Vec<_> = (1..=6).map(call).collect();
        let mut folds = RunFolds::default();
        folds.set("t", 3..=4, Some(true));
        assert_eq!(folds.open(&run), Some(true), "after an older page");
        assert_eq!(folds.open(&run[3..]), Some(true), "after a release");
        assert_eq!(folds.open(&run[4..]), None, "another run");
        folds.set("t", 1..=6, None);
        assert_eq!(folds.open(&run[2..4]), None);
    }

    #[test]
    fn thoughts_share_the_header_of_the_calls_around_them() {
        let items = [
            item("reasoning", "why", false),
            item("commandExecution", "a", false),
            item("reasoning", "", false),
            item("commandExecution", "inner", true),
            item("commandExecution", "b", false),
            item("reasoning", "", false),
            item("assistantMessage", "so far", false),
            item("reasoning", "alone", false),
        ];
        let mut pref = SessionViewPreferences::default();
        // An empty thought and a child's own call neither end nor extend it.
        assert_eq!(run(&items, 0, pref, |_| false), 0..5);
        assert_eq!(run(&items, 0, pref, |item| item.id == "b"), 0..2);
        // A thought that shows nothing takes no call after it along.
        assert_eq!(run(&items, 2, pref, |_| false), 2..3);
        assert!(headed(&items[0..5]));
        assert_eq!(run(&items, 7, pref, |_| false), 7..8);
        assert!(!headed(&items[7..8]));
        pref.reasoning = super::ReasoningDetail::Hidden;
        assert_eq!(run(&items, 1, pref, |_| false), 1..5);
    }

    #[test]
    fn edits_share_the_header_of_the_calls_around_them() {
        let edit = |id: &str, kind: &str, files: u32, status: &str| {
            let mut edit = item("fileChange", id, false);
            let work = edit.work.as_mut().unwrap();
            work.change_count = files;
            work.lines = serde_json::from_value(json!({"additions": files, "deletions": 1})).ok();
            work.status = serde_json::from_value(json!(status)).unwrap();
            let target = format!("src/{id}");
            let action = json!({"kind": kind, "target": target, "path": target});
            work.action = Some(serde_json::from_value(action).unwrap());
            edit
        };
        let pref = SessionViewPreferences::default();
        let items = [
            item("commandExecution", "a", false),
            edit("nothing.rs", "edit", 0, "succeeded"),
            edit("one.rs", "edit", 1, "succeeded"),
            item("assistantMessage", "so far", false),
        ];
        assert_eq!(run(&items, 0, pref, |_| false), 0..3);
        // Alone it says nothing, so it has no header and no line.
        assert!(passed(&items[1], pref));
        let told = |items: &[&HistoryItem]| summarize(items, |item| super::status(item, true)).0;
        assert_eq!(
            told(&[&items[0], &items[2]]),
            "Edited one.rs, ran 1 command"
        );
        let new = edit("new.rs", "create", 1, "succeeded");
        assert_eq!(told(&[&new]), "Created new.rs");
        let many = edit("many", "edit", 3, "succeeded");
        assert_eq!(told(&[&new, &many]), "Edited 4 files");
        assert_eq!(changed_lines(&[&items[0], &new, &many]), Some((4, 2)));
        // Saved before lines were counted.
        let mut old = new.clone();
        old.work.as_mut().unwrap().lines = None;
        assert_eq!(changed_lines(&[&old, &many]), None);
        let now = edit("now.rs", "edit", 0, "running");
        assert_eq!(told(&[&now, &items[2]]), "Edited one.rs, editing now.rs");
    }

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
