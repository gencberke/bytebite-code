//! The Subagents list. A row opens its short report in place; only
//! View activity leaves for the child's own page.
use super::{
    Child, Detail,
    marks::{Badge, child_mark, glyph, working},
};
use crate::tooltip::Tooltip;
use crate::{
    appearance::Appearance,
    inspector::{Inspector, Location, Tab, shared::Shared, tabs::strip::control, viewer},
    theme::Palette,
};
use bytebite_code_contracts::{
    BackgroundTask, BackgroundTaskKind, BackgroundTaskState, EngineEvent, EngineUpdate,
    HistoryItem, HistoryWindow, RequestStatus, SessionControl, SessionSummary, Subagent,
    SubagentLoss, SubagentOrigin, SubagentState as State,
};
use gpui::{AnyElement, Context, Div, FontWeight, Window, div, prelude::*, px};
use std::{collections::HashMap, time::Duration};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::inspector) enum Waiting {
    Approval,
    Answer,
}

#[derive(Clone, PartialEq)]
pub(in crate::inspector) struct Entry {
    pub item: String,
    /// None while the child's Session cannot be opened.
    pub target: Option<Detail>,
    title: String,
    state: State,
    background: bool,
    provider: Option<String>,
    instance: Option<String>,
    model: Option<String>,
    effort: Option<String>,
    started_at_ms: f64,
    ended_at_ms: Option<f64>,
    preview: Option<String>,
}

pub(super) struct Standing<'a> {
    pub title: &'a str,
    pub provider: &'a str,
    pub badge: Badge,
    pub status: &'static str,
    pub waiting: bool,
    pub stopping: bool,
    pub model: Option<String>,
    pub effort: Option<String>,
    pub time: Option<String>,
}

#[derive(Default)]
pub(in crate::inspector) struct Agents {
    pub entries: Vec<Entry>,
    provider: String,
    instance: String,
    waiting: HashMap<String, Waiting>,
    /// Children whose stop was sent, and whether it was never confirmed.
    stops: HashMap<String, bool>,
}

pub(in crate::inspector) fn provider_name(provider: &str) -> &str {
    if provider == "Claude" {
        "Claude Code"
    } else {
        provider
    }
}

pub(crate) fn effort_name(effort: &str) -> String {
    if effort == "xhigh" {
        return "Extra high".into();
    }
    let mut chars = effort.chars();
    chars.next().map_or_else(String::new, |first| {
        first.to_uppercase().chain(chars).collect()
    })
}

/// A resolved Claude id may name a version while the catalog lists only its alias.
pub(super) fn model_name(model: &str) -> String {
    let named = || {
        let rest = model.strip_prefix("claude-")?;
        let (family, version) = rest.split_once('-')?;
        if !matches!(family, "opus" | "sonnet" | "haiku") {
            return None;
        }
        let mut parts: Vec<_> = version.split('-').collect();
        if parts.len() > 1 && parts.last().is_some_and(|part| part.len() == 8) {
            parts.pop();
        }
        let number = |part: &&str| {
            matches!(part.len(), 1 | 2) && part.bytes().all(|byte| byte.is_ascii_digit())
        };
        parts
            .iter()
            .all(number)
            .then(|| format!("{} {}", effort_name(family), parts.join(".")))
    };
    named().unwrap_or_else(|| model.to_owned())
}

/// How long work ran: "45s", "1m 4s", "2h 3m".
pub(super) fn elapsed(started_at_ms: f64, until_ms: f64) -> String {
    crate::tool_run::duration(((until_ms - started_at_ms) / 1000.).max(0.) as u64)
}

/// Finds a short heading in the brief of a child with a one-word native name.
pub(super) fn title(title: &str, brief: Option<&str>) -> String {
    let heading = || {
        let brief = brief?;
        if title.contains(char::is_whitespace) {
            return None;
        }
        let text = brief.trim_start();
        let mut chars = text.char_indices().peekable();
        let mut end = text.len();
        while let Some((at, ch)) = chars.next() {
            let closes = chars.peek().is_none_or(|(_, next)| next.is_whitespace());
            if ch == '\n' || (matches!(ch, '.' | '!' | '?') && closes) {
                end = at;
                break;
            }
        }
        let first = text[..end].trim();
        let hashes = first.trim_start_matches('#');
        let level = first.len() - hashes.len();
        let heading = if (1..=6).contains(&level) && hashes.starts_with(char::is_whitespace) {
            hashes.trim_start()
        } else {
            first
                .split_once(':')
                .filter(|(label, _)| {
                    matches!(
                        label.to_lowercase().as_str(),
                        "task" | "title" | "görev" | "başlık"
                    )
                })
                .map_or(first, |(_, rest)| rest.trim_start())
        };
        let words = heading.split_whitespace().count();
        let plain = |c: char| c.is_alphanumeric() || matches!(c, ' ' | '\'' | '’' | '_' | '-');
        if heading.chars().count() > 52 || !(2..=6).contains(&words) || !heading.chars().all(plain)
        {
            return None;
        }
        let named = heading
            .split_whitespace()
            .next()
            .is_some_and(|word| word.to_lowercase() == title.to_lowercase());
        if named {
            return Some(heading.to_owned());
        }
        if heading == first {
            return None;
        }
        Some(if title == "Subagent" {
            heading.to_owned()
        } else {
            format!("{title} · {heading}")
        })
    };
    heading().unwrap_or_else(|| title.to_owned())
}

/// Markdown links, code marks and line breaks dropped, and cut after 240 characters.
fn plain_line(text: &str) -> String {
    let mut line = String::new();
    let mut count = 0;
    let mut space = false;
    let mut rest = text;
    while let Some(ch) = rest.chars().next() {
        if ch == '['
            && let Some(close) = rest.find("](")
            && let label = &rest[1..close]
            && !label.is_empty()
            && !label.contains([']', '\n'])
            && let Some(end) = rest[close..].find(')')
        {
            let whole = plain_line(label);
            if space && !line.is_empty() {
                line.push(' ');
            }
            space = false;
            count += whole.chars().count();
            line.push_str(&whole);
            rest = &rest[close + end + 1..];
            continue;
        }
        rest = &rest[ch.len_utf8()..];
        if ch.is_whitespace() {
            space = true;
        } else if ch != '`' {
            if space && !line.is_empty() {
                line.push(' ');
                count += 1;
            }
            space = false;
            if count >= 240 {
                line.push('…');
                break;
            }
            line.push(ch);
            count += 1;
        }
    }
    line
}

pub(super) fn outcome(child: &Subagent) -> Option<&'static str> {
    match child.state {
        State::Stopped => Some("Stopped before finishing."),
        State::Unknown => child.lost_at.map(|lost| match lost {
            SubagentLoss::Restart => {
                "The app lost track of this subagent at a restart, before it reported an end."
            }
            SubagentLoss::Turn => "Its turn ended before this subagent reported an end.",
            SubagentLoss::Process => {
                "Its provider process ended before this subagent reported an end."
            }
        }),
        State::Ended if child.unreported.is_empty() => Some("Ended without a reported outcome."),
        _ => None,
    }
}

fn preview(child: &Subagent) -> Option<String> {
    fn present(text: &Option<String>) -> Option<&str> {
        text.as_deref().filter(|text| !text.trim().is_empty())
    }
    let text = if child.state == State::Running {
        match present(&child.last_message) {
            Some(text) => plain_line(text),
            None => format!("Brief · {}", plain_line(present(&child.brief)?)),
        }
    } else {
        plain_line(
            present(&child.failure)
                .or_else(|| present(&child.result))
                .or_else(|| {
                    if child.state == State::Completed {
                        present(&child.last_message)
                    } else {
                        outcome(child)
                    }
                })?,
        )
    };
    Some(text)
}

impl Entry {
    pub(super) fn new(epoch: &str, parent: &str, item: &HistoryItem) -> Option<Self> {
        let child = item.subagent.as_ref()?;
        let delegated = child.origin == Some(SubagentOrigin::Delegated);
        let target = if delegated {
            Child::from_item(epoch, parent, item)
                .map(|child| Detail::Child(child, HistoryWindow::Latest))
        } else {
            Some(Detail::Agent {
                epoch: epoch.into(),
                item: item.id.clone(),
            })
        };
        Some(Self {
            item: item.id.clone(),
            target,
            title: if delegated {
                child.title.clone()
            } else {
                title(&child.title, child.brief.as_deref())
            },
            state: child.state,
            background: child.background,
            provider: child.provider.clone(),
            instance: child.provider_instance.clone(),
            model: child.model.clone().filter(|model| !model.is_empty()),
            effort: child.effort.clone().filter(|effort| !effort.is_empty()),
            started_at_ms: child.started_at_ms,
            ended_at_ms: child.ended_at_ms,
            preview: preview(child),
        })
    }

    fn running(&self) -> bool {
        self.state == State::Running
    }
}

fn stops(task: &BackgroundTask) -> Option<(String, Option<bool>)> {
    (task.kind == BackgroundTaskKind::Agent).then_some(())?;
    Some((
        task.item_id.clone()?,
        match task.state {
            BackgroundTaskState::Stopping { timed_out } => Some(timed_out),
            _ => None,
        },
    ))
}

/// Requests in a delegated child's own Session, which the parent counts.
fn delegated_waiting(summary: &SessionSummary) -> HashMap<String, Waiting> {
    summary
        .child_requests
        .iter()
        .flatten()
        .filter(|child| child.requests > 0)
        .map(|child| {
            let waiting = if child.requests > child.questions {
                Waiting::Approval
            } else {
                Waiting::Answer
            };
            (child.item_id.clone(), waiting)
        })
        .collect()
}

impl Agents {
    pub(super) fn new(
        entries: Vec<Entry>,
        control: &SessionControl,
        tasks: &[BackgroundTask],
    ) -> Self {
        let mut waiting = HashMap::new();
        for request in &control.pending_requests {
            if let Some(item) = &request.child_item_id
                && request.status == RequestStatus::Pending
                && waiting.get(item) != Some(&Waiting::Approval)
            {
                let kind = if request.question.is_some() {
                    Waiting::Answer
                } else {
                    Waiting::Approval
                };
                waiting.insert(item.clone(), kind);
            }
        }
        waiting.extend(delegated_waiting(&control.summary));
        Self {
            entries,
            provider: control.summary.provider.clone(),
            instance: control.summary.provider_instance.clone(),
            waiting,
            stops: tasks
                .iter()
                .filter_map(stops)
                .filter_map(|(item, stop)| Some((item, stop?)))
                .collect(),
        }
    }

    /// Progress of a listed child replaces its row. Returns whether a row
    /// changed, and whether only a new read can tell what changed.
    pub(in crate::inspector) fn apply(
        &mut self,
        parent: &str,
        events: &[EngineEvent],
    ) -> (bool, bool) {
        let (mut changed, mut read) = (false, false);
        for event in events {
            match &event.update {
                EngineUpdate::ItemChanged { session_id, item } if session_id == parent => {
                    if let Some(entry) = self.entries.iter_mut().find(|entry| entry.item == item.id)
                    {
                        let epoch = match &entry.target {
                            Some(Detail::Child(child, _)) => child.epoch.clone(),
                            Some(Detail::Agent { epoch, .. }) => epoch.clone(),
                            _ => continue,
                        };
                        if let Some(next) = Entry::new(&epoch, parent, item)
                            && next != *entry
                        {
                            *entry = next;
                            changed = true;
                        }
                    }
                }
                EngineUpdate::SessionChanged { session } if session.id == parent => {
                    let waits = delegated_waiting(session);
                    read |= self.entries.iter().any(|entry| {
                        matches!(entry.target, Some(Detail::Child(..)))
                            && waits.get(&entry.item) != self.waiting.get(&entry.item)
                    });
                }
                // A decided request may no longer say whose it was.
                EngineUpdate::RequestChanged {
                    session_id,
                    request,
                    ..
                } if session_id == parent => {
                    read |= !self.waiting.is_empty()
                        || request
                            .as_ref()
                            .is_some_and(|request| request.child_item_id.is_some());
                }
                EngineUpdate::BackgroundTaskChanged { session_id, task }
                    if session_id == parent =>
                {
                    if let Some((item, stop)) = stops(task)
                        && self.stops.get(&item).copied() != stop
                    {
                        match stop {
                            Some(stop) => self.stops.insert(item, stop),
                            None => self.stops.remove(&item),
                        };
                        changed = true;
                    }
                }
                _ => {}
            }
        }
        (changed, read)
    }

    fn waiting(&self, entry: &Entry) -> Option<Waiting> {
        self.waiting
            .get(&entry.item)
            .copied()
            .filter(|_| entry.running())
    }

    fn badge(&self, entry: &Entry) -> Badge {
        match (entry.state, self.waiting(entry)) {
            (_, Some(Waiting::Answer)) => Badge::NeedsAnswer,
            (_, Some(Waiting::Approval)) => Badge::NeedsApproval,
            (State::Running, _) if entry.background => Badge::Background,
            (State::Running, _) => Badge::Running,
            (State::Completed, _) => Badge::Done,
            (State::Failed, _) => Badge::Failed,
            _ => Badge::Neutral,
        }
    }

    fn status(&self, entry: &Entry) -> &'static str {
        if entry.running()
            && let Some(timed_out) = self.stops.get(&entry.item)
        {
            return if *timed_out {
                "Stop not confirmed"
            } else {
                "Stopping"
            };
        }
        match (entry.state, self.waiting(entry)) {
            (_, Some(Waiting::Answer)) => "Awaiting answer",
            (_, Some(Waiting::Approval)) => "Awaiting approval",
            (state, _) => state_name(state),
        }
    }

    /// The parent's provider, which a child without one of its own runs on.
    pub(super) fn provider(&self) -> &str {
        &self.provider
    }

    /// How a listed child stands now, in the words of its row and its page.
    pub(super) fn standing<'a>(&'a self, entry: &'a Entry, names: &Shared) -> Standing<'a> {
        let time = match (entry.state, entry.ended_at_ms) {
            (State::Ended | State::Unknown, _) => None,
            (State::Running, _) => Some(now_ms()),
            (_, ended) => ended,
        };
        Standing {
            title: &entry.title,
            provider: entry.provider.as_deref().unwrap_or(&self.provider),
            badge: self.badge(entry),
            status: self.status(entry),
            waiting: self.waiting(entry).is_some(),
            stopping: entry.running() && self.stops.contains_key(&entry.item),
            model: entry.model.as_ref().map(|model| {
                let instance = entry.instance.as_deref().unwrap_or(&self.instance);
                model_name(&names.model_label(instance, model))
            }),
            effort: entry.effort.as_deref().map(effort_name),
            time: time.map(|until| elapsed(entry.started_at_ms, until)),
        }
    }

    /// Waiting children first, then running and settled ones in launch order.
    fn order(&self) -> [Vec<&Entry>; 3] {
        let mut groups: [Vec<&Entry>; 3] = Default::default();
        for entry in &self.entries {
            let group = if !entry.running() {
                2
            } else if self.waiting(entry).is_some() {
                0
            } else {
                1
            };
            groups[group].push(entry);
        }
        groups
    }

    pub(super) fn ticking(&self) -> bool {
        self.entries.iter().any(Entry::running)
    }
}

pub(super) fn state_name(state: State) -> &'static str {
    match state {
        State::Running => "Running",
        State::Completed => "Completed",
        State::Failed => "Failed",
        State::Stopped | State::Ended | State::Unknown => "Done",
    }
}

fn now_ms() -> f64 {
    chrono::Utc::now().timestamp_millis() as f64
}

impl Inspector {
    /// The clocks of running children follow the seconds while they are seen.
    pub(super) fn keep_agents_ticking(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let ticks = |view: &Self| {
            view.visible
                && !view.side_selected()
                && match &view.screen.location {
                    Location::Root(Tab::Session) => view
                        .screen
                        .page
                        .agents
                        .as_ref()
                        .is_some_and(Agents::ticking),
                    Location::Detail(_) => (view.screen.page.report.as_ref())
                        .is_some_and(|report| report.agents.ticking()),
                    _ => false,
                }
        };
        if self.agent_clock.is_some() || !window.is_visible() || !ticks(self) {
            return;
        }
        self.agent_clock = Some(cx.spawn_in(window, async move |this, cx| {
            loop {
                let past = chrono::Utc::now().timestamp_millis().rem_euclid(1000) as u64;
                cx.background_executor()
                    .timer(Duration::from_millis(1000 - past))
                    .await;
                let goes_on = this.update_in(cx, |view, window, cx| {
                    let live = window.is_visible() && ticks(view);
                    if live {
                        cx.notify();
                    } else {
                        view.agent_clock = None;
                    }
                    live
                });
                if !goes_on.unwrap_or(false) {
                    break;
                }
            }
        }));
    }

    pub(in crate::inspector) fn agents_list(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        self.keep_agents_ticking(window, cx);
        let p = Palette::current(cx);
        let small = px((p.ui_size - 2.).max(10.));
        let Some(agents) = &self.screen.page.agents else {
            return div().into_any_element();
        };
        let groups = agents.order();
        let [waiting, running, settled] = groups.each_ref().map(Vec::len);
        let failed = groups[2]
            .iter()
            .filter(|entry| entry.state == State::Failed)
            .count();
        let neutral = groups[2]
            .iter()
            .any(|entry| !matches!(entry.state, State::Failed | State::Completed));
        let approval = groups[0]
            .iter()
            .any(|entry| agents.waiting(entry) == Some(Waiting::Approval));
        let count = |count: usize, mark, label: &str| {
            (count > 0).then(|| {
                div()
                    .flex()
                    .items_center()
                    .gap(px(4.))
                    .child(mark)
                    .child(format!("{count} {label}"))
            })
        };
        let counts = div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap_x(px(12.))
            .gap_y(px(4.))
            .px(px(8.))
            .py(px(12.))
            .text_size(small)
            .line_height(px(16.))
            .text_color(p.muted)
            .children(count(
                waiting,
                glyph(
                    if approval {
                        "lock-circle"
                    } else {
                        "question-mark-circle"
                    },
                    14.,
                    p.agent_question(),
                ),
                "waiting",
            ))
            .children(count(running, glyph("record", 14., working(p)), "running"))
            .children(count(failed, glyph("x-circle", 14., p.danger), "failed"))
            .children(
                count(
                    settled - failed,
                    if neutral {
                        glyph("empty-circle", 14., p.chat_faint())
                    } else {
                        glyph("check-circle", 14., p.success)
                    },
                    if neutral { "done" } else { "completed" },
                )
                .map(|count| count.ml_auto()),
            );
        let empty = agents.entries.is_empty();
        let list = div()
            .id("subagents")
            .size_full()
            .flex()
            .flex_col()
            .overflow_y_scroll()
            .track_scroll(&self.screen.agents_scroll)
            .px(px(12.))
            .pt(px(4.))
            .pb(px(16.))
            .child(if empty {
                counts.child("No subagents yet")
            } else {
                counts
            })
            .children(
                groups
                    .iter()
                    .flatten()
                    .map(|entry| self.agent_row(agents, entry, p, cx)),
            );
        viewer::scroll_area(list, &self.screen.agents_scroll).into_any_element()
    }

    fn agent_row(&self, agents: &Agents, entry: &Entry, p: Palette, cx: &Context<Self>) -> Div {
        let small = px((p.ui_size - 2.).max(10.));
        let expanded = self.screen.expanded_agent.as_ref() == Some(&entry.item);
        let Standing {
            provider,
            badge,
            status,
            waiting,
            stopping,
            model,
            effort,
            time,
            ..
        } = agents.standing(entry, &self.shared);
        let name = provider_name(provider).to_owned();
        let identity = model.clone().unwrap_or_else(|| name.clone());
        let shows_status = !expanded && (stopping || waiting);
        let caption = if shows_status {
            Some(status.to_owned())
        } else if !expanded && entry.running() {
            entry.preview.clone().or(effort)
        } else {
            effort
        };
        let colors = cx.global::<Appearance>().preferences.provider_colors;
        let item = entry.item.clone();
        let generation = self.generation;
        let hover = gpui::SharedString::from(format!("agent-{}", entry.item));
        let full_title = entry.title.clone();
        let row = control(
            gpui::SharedString::from(format!("agent-row-{}", entry.item)),
            format!("{}, {status}", entry.title),
            p,
            cx,
            move |_, this, _, cx| {
                if this.generation != generation {
                    return;
                }
                let screen = &mut this.screen;
                screen.expanded_agent =
                    (screen.expanded_agent.as_ref() != Some(&item)).then(|| item.clone());
                cx.notify();
            },
        )
        .group(hover.clone())
        .aria_expanded(expanded)
        .relative()
        .w_full()
        .min_h(px(40.))
        .items_start()
        .justify_start()
        .gap(px(8.))
        .p(px(8.))
        .text_color(p.muted)
        .child(child_mark(provider, badge, colors, p).mt(px(2.)))
        .child(
            div()
                .flex()
                .flex_col()
                .flex_1()
                .min_w_0()
                .gap(px(4.))
                .child(
                    div()
                        .flex()
                        .items_start()
                        .gap(px(6.))
                        .child(
                            div()
                                .min_w_0()
                                .text_size(px(p.ui_size))
                                .line_height(px(20.))
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(p.foreground)
                                .when(!expanded, |title| title.truncate())
                                .child(entry.title.clone()),
                        )
                        .child(
                            glyph(
                                if expanded {
                                    "chevron-down-md"
                                } else {
                                    "chevron-right-md"
                                },
                                14.,
                                p.muted,
                            )
                            .mt(px(3.))
                            .when(!expanded, |chevron| {
                                chevron
                                    .invisible()
                                    .group_hover(hover, |chevron| chevron.visible())
                            }),
                        )
                        .children(time.map(|time| {
                            div()
                                .ml_auto()
                                .flex_none()
                                .text_size(small)
                                .line_height(px(20.))
                                .child(time)
                        })),
                )
                .child(
                    div()
                        .flex()
                        .gap(px(4.))
                        .text_size(small)
                        .line_height(px(16.))
                        .child(
                            div()
                                .truncate()
                                .when(caption.is_some() && !shows_status, |identity| {
                                    identity.max_w(gpui::relative(0.5)).flex_none()
                                })
                                .child(identity),
                        )
                        .when_some(caption, |line, caption| {
                            line.child("·").child(
                                div()
                                    .min_w_0()
                                    .truncate()
                                    .when(shows_status, |caption| caption.flex_none())
                                    .when(shows_status && waiting, |caption| {
                                        caption.text_color(p.agent_question())
                                    })
                                    .child(caption),
                            )
                        }),
                ),
        )
        .tooltip(move |window, cx| Tooltip::new(full_title.clone()).build(window, cx));
        #[cfg(feature = "driver")]
        let row = row.children(
            (!expanded)
                .then(|| self.agent_probe(entry, "child-row", cx))
                .flatten(),
        );
        let card = div().flex_none().child(row);
        if !expanded {
            return card;
        }
        let about = match &model {
            Some(_) => format!("{name} · {status}"),
            None => status.to_owned(),
        };
        card.my(px(4.)).rounded(px(12.)).bg(p.code).child(
            div()
                .flex()
                .flex_col()
                .items_start()
                .gap(px(8.))
                .pl(px(32.))
                .pr(px(12.))
                .pb(px(12.))
                .child(
                    div()
                        .text_size(small)
                        .line_height(px(16.))
                        .text_color(p.muted)
                        .child(about),
                )
                .children(entry.preview.clone().map(|preview| {
                    div()
                        .w_full()
                        .text_size(px(p.ui_size))
                        .line_height(gpui::relative(1.625))
                        .child(preview)
                }))
                .children(entry.target.clone().map(|target| {
                    let open = control(
                        gpui::SharedString::from(format!("view-agent-{}", entry.item)),
                        format!("View activity of {}", entry.title),
                        p,
                        cx,
                        move |_, this, window, cx| {
                            if this.generation == generation {
                                this.open(Location::Detail(target.clone()), window, cx);
                            }
                        },
                    )
                    .relative()
                    .h(px(24.))
                    .px(px(6.))
                    .ml(px(-6.))
                    .gap(px(4.))
                    .text_size(small)
                    .font_weight(FontWeight::MEDIUM)
                    .child("View activity")
                    .child(glyph("arrow-right", 14., p.foreground));
                    #[cfg(feature = "driver")]
                    let open = open.children(self.agent_probe(entry, "child-activity", cx));
                    open
                })),
        )
    }

    /// The driver presses a row to open its report, then View activity in it.
    #[cfg(feature = "driver")]
    fn agent_probe(&self, entry: &Entry, control: &str, cx: &gpui::App) -> Option<AnyElement> {
        let Some(Detail::Child(child, _)) = &entry.target else {
            return None;
        };
        let probe = cx.try_global::<crate::inspector::ChildProbe>()?;
        (probe.0)(&format!("{control}-{}-{}", child.epoch, child.item), cx)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn child(id: &str, state: &str) -> HistoryItem {
        serde_json::from_value(json!({
            "id": id, "sessionId": "parent", "turnId": "t", "position": 1,
            "kind": "subagent", "completed": true, "createdAtMs": 1,
            "text": {"preview": "", "complete": true, "byteLength": "0",
                     "textRef": {"id": "field", "revision": "1"}},
            "subagent": {"title": "Ping", "state": state, "startedAtMs": 0,
                         "lastMessage": "Read [the `plan`](plan.md)\n and went on"}
        }))
        .unwrap()
    }

    #[test]
    fn waiting_children_come_first_and_progress_replaces_only_its_row() {
        let entry = |id, state| Entry::new("epoch", "parent", &child(id, state)).unwrap();
        let mut agents = Agents {
            entries: vec![
                entry("done", "completed"),
                entry("runs", "running"),
                entry("asks", "running"),
            ],
            waiting: HashMap::from([
                ("asks".into(), Waiting::Answer),
                // A settled child waits for nothing.
                ("done".into(), Waiting::Approval),
            ]),
            ..Default::default()
        };
        let order = agents.order().map(|group| {
            group
                .into_iter()
                .map(|entry| entry.item.clone())
                .collect::<Vec<_>>()
        });
        assert_eq!(order, [vec!["asks"], vec!["runs"], vec!["done"]]);
        assert_eq!(
            agents.entries[1].preview.as_deref(),
            Some("Read the plan and went on")
        );
        let event = |update| {
            serde_json::from_value::<EngineEvent>(json!({
                "sequence": 1, "update": update
            }))
            .unwrap()
        };
        let failed = event(json!({
            "kind": "itemChanged", "sessionId": "parent", "item": child("runs", "failed")
        }));
        assert_eq!(agents.apply("parent", &[failed]), (true, false));
        assert_eq!(agents.status(&agents.entries[1]), "Failed");
    }

    #[test]
    fn a_short_native_name_takes_its_heading_from_the_brief() {
        assert_eq!(
            title("Ping", Some("Ping the reader. Then stop.")),
            "Ping the reader"
        );
        assert_eq!(
            title("Explore", Some("# Error paths\nFind them")),
            "Explore · Error paths"
        );
        assert_eq!(title("Explore", Some("Find the error paths")), "Explore");
        assert_eq!(model_name("claude-opus-4-6-20260101"), "Opus 4.6");
        assert_eq!(model_name("gpt-6"), "gpt-6");
    }
}
