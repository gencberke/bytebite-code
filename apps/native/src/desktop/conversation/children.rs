//! A settled Turn keeps live children outside its work disclosure.
//! Reports and deliveries stay at their own positions, even after follow-ups.
use super::*;
use crate::desktop::fading_line::fading_line;
use bytebite_code_contracts::{
    BackgroundTaskKind, BackgroundTaskState, ChildRequestKind, RequestStatus, SubagentState,
};
use bytebite_code_native::inspector::marks::{Badge, child_mark, child_stack};
use bytebite_code_native_client::history::child_words;

const ROW: &str = "child";

#[derive(Clone, Copy, PartialEq)]
enum Wait {
    Approval,
    Answer,
}

/// What a running child waits for. An approval is what a reader acts on first.
fn waits(h: &History, id: &str) -> Option<Wait> {
    let links = h.control.summary.child_requests.iter().flatten();
    let linked = links.filter(|link| link.item_id == id).map(|link| {
        if link.requests > link.questions {
            Wait::Approval
        } else {
            Wait::Answer
        }
    });
    let own = h.control.pending_requests.iter().filter(|request| {
        request.status == RequestStatus::Pending && request.child_item_id.as_deref() == Some(id)
    });
    let own = own.map(|request| match request.question {
        None => Wait::Approval,
        Some(_) => Wait::Answer,
    });
    linked.chain(own).min_by_key(|wait| *wait == Wait::Answer)
}

/// How a child stands now, in the words and the badge of its line.
#[derive(Clone, Copy)]
struct Standing {
    word: &'static str,
    badge: Badge,
    live: bool,
}

fn standing(h: &History, id: &str) -> Option<Standing> {
    let child = h.child_line(id)?;
    let live = child.state == SubagentState::Running;
    let wait = waits(h, id).filter(|_| live);
    let task =
        h.tasks.headers().iter().find(|task| {
            task.kind == BackgroundTaskKind::Agent && task.item_id.as_deref() == Some(id)
        });
    let stop = task.filter(|_| live).and_then(|task| match task.state {
        BackgroundTaskState::Stopping { timed_out: true } => Some("stop not confirmed"),
        BackgroundTaskState::Stopping { .. } => Some("stopping"),
        _ => None,
    });
    let (word, badge) = match (child.state, wait) {
        (_, Some(Wait::Approval)) => ("awaiting approval", Badge::NeedsApproval),
        (_, Some(Wait::Answer)) => ("awaiting answer", Badge::NeedsAnswer),
        (SubagentState::Running, _) if child.background => ("running", Badge::Background),
        (SubagentState::Running, _) => ("running", Badge::Running),
        (SubagentState::Failed, _) => ("failed", Badge::Failed),
        (SubagentState::Completed, _) => ("done", Badge::Done),
        // The panel tells why it ended.
        _ => ("done", Badge::Neutral),
    };
    Some(Standing {
        word: stop.unwrap_or(word),
        badge,
        live,
    })
}

/// The counts of a group in the order a reader acts on them. A settled group
/// names only what failed.
fn counts(children: &[Standing]) -> Option<String> {
    const RANK: [&str; 7] = [
        "awaiting approval",
        "awaiting answer",
        "stop not confirmed",
        "stopping",
        "running",
        "failed",
        "done",
    ];
    let live = children.iter().any(|child| child.live);
    let told = RANK.into_iter().filter(|word| live || *word != "done");
    let told = told.filter_map(|word| {
        let n = children.iter().filter(|child| child.word == word).count();
        (n > 0).then(|| format!("{n} {word}"))
    });
    let told = told.collect::<Vec<_>>().join(", ");
    (!told.is_empty()).then_some(told)
}

/// The badge of a group: what waits, then what runs, then what failed.
fn group_badge(children: &[Standing]) -> Badge {
    use Badge::*;
    [NeedsApproval, NeedsAnswer, Running, Background, Failed]
        .into_iter()
        .find(|badge| children.iter().any(|child| child.badge == *badge))
        .unwrap_or(if children.iter().all(|child| child.badge == Done) {
            Done
        } else {
            Neutral
        })
}

/// The words after a child's name when it ended, of which "failed" is red.
fn ending(state: SubagentState, ran: Option<String>) -> (&'static str, String) {
    let after = ran.map(|ran| format!(" after {ran}")).unwrap_or_default();
    match state {
        SubagentState::Completed => ("finished", after),
        SubagentState::Failed => ("failed", after),
        SubagentState::Stopped => ("stopped", after),
        SubagentState::Ended => ("ended", ", outcome not reported".into()),
        SubagentState::Unknown => ("end not reported", String::new()),
        SubagentState::Running => ("is running", String::new()),
    }
}

/// What a line says about a child at one place of the conversation.
pub(super) enum Told<'a> {
    Ended,
    Asked(ChildRequestKind, &'a str),
    Reported { verb: &'static str, words: &'a str },
}

pub(super) fn asked(kind: ChildRequestKind) -> &'static str {
    match kind {
        ChildRequestKind::Approval => "asked for approval",
        ChildRequestKind::Question => "asked a question",
    }
}

fn question_text(p: Palette) -> Hsla {
    rgb(if p.dark { 0xffb86a } else { 0xca3500 }).into()
}

impl Conversation {
    fn child_provider<'a>(&self, h: &'a History, id: &str) -> &'a str {
        h.child_line(id)
            .and_then(|child| child.provider.as_deref())
            .unwrap_or(&h.control.summary.provider)
    }

    /// The line of a child, which opens it in the panel.
    fn child_button(
        &self,
        h: &History,
        id: &str,
        name: String,
        label: String,
        p: Palette,
        cx: &ViewCx,
    ) -> Stateful<Div> {
        let session = h.control.session_id.clone();
        let epoch = h.control.epoch.clone();
        let generation = self.generation;
        let selected = self.child_selected(id);
        let item = id.to_owned();
        let current = h.current_child(id);
        let washes = match selected {
            // The pointer does not take the fill away.
            true => Palette {
                hover: p.selected,
                pressed: p.selected,
                ..p
            },
            false => within_row(p),
        };
        action(name, label, washes, cx, move |this, w, cx| {
            if this.state(cx).covered()
                || !this.visible_conversation(cx)
                || this.modal_blocks_input(w, cx)
                || this.services.model.read(cx).snapshot.epoch != epoch
                || !(this.generation == generation
                    && this.session.as_ref() == Some(&session)
                    && this.history.as_ref().is_some_and(|h| {
                        h.control.epoch == epoch
                            && h.control.session_id == session
                            && h.carries_child(&item)
                            && (!current || h.current_child(&item))
                    }))
            {
                return;
            }
            cx.emit(Event::Subagent(session.clone(), item.clone()));
        })
        .group(ROW)
        .w_full()
        .h_auto()
        .min_h(px(32.))
        .px(px(4.))
        .py(px(6.))
        .gap(px(8.))
        .text_size(px(p.ui_size))
        .line_height(relative(1.4))
        .text_color(faint(p))
        .when(selected, |el| {
            el.bg(p.selected).text_color(fold_row::reading(p))
        })
    }

    fn set_child_shown(&mut self, item: Option<String>, cx: &mut ViewCx) {
        if self.conversation.child_shown != item {
            self.conversation.child_shown = item;
            cx.notify();
        }
    }

    /// Whether the panel shows this child now.
    fn child_selected(&self, id: &str) -> bool {
        self.conversation.child_shown.as_deref() == Some(id)
    }

    fn child_chevron(&self, id: &str, focused: bool, p: Palette) -> Svg {
        let shown = focused || self.child_selected(id);
        mark("chevron-right-md", 14., faint(p))
            .when(!shown, |el| el.opacity(0.))
            .when(shown, |el| el.text_color(fold_row::reading(p)))
            .group_hover(ROW, move |s| s.opacity(1.).text_color(fold_row::reading(p)))
    }

    pub(super) fn child_row(
        &self,
        h: &History,
        id: &str,
        window: &mut Window,
        cx: &mut ViewCx,
    ) -> Option<Stateful<Div>> {
        let key = self.key;
        let child = h.child_line(id)?;
        let now = standing(h, id)?;
        let p = transcript(Palette::current(cx));
        let reading = fold_row::reading(p);
        let selected = self.child_selected(id);
        let quiet = if selected { reading } else { faint(p) };
        let title = match child.title.as_str() {
            "" => "Subagent",
            title => title,
        };
        let elapsed = if now.live {
            // Its seconds change without drawing the transcript around it.
            Some(line::counted(
                format!("child-clock-{key}-{id}"),
                String::new(),
                child.started_at_ms,
                line::Room::Left,
                quiet,
                window,
                cx,
            ))
        } else {
            ran(child.state, child.started_at_ms, child.ended_at_ms).map(|ran| div().child(ran))
        };
        let word = div()
            .map(|el| match now.word {
                "awaiting approval" | "awaiting answer" => el.text_color(question_text(p)),
                "failed" => el.text_color(p.danger),
                _ => el.group_hover(ROW, move |s| s.text_color(reading)),
            })
            .child(now.word);
        let meta = row()
            .flex_shrink_0()
            .max_w(relative(0.5))
            .justify_end()
            .gap(px(8.))
            .text_size(px((p.ui_size - 2.).max(10.)))
            .child(word)
            .children(elapsed);
        let name = row()
            .flex_1()
            .min_w_0()
            .gap(px(6.))
            .children(child.role.clone().map(|role| {
                div()
                    .max_w(relative(0.33))
                    .truncate()
                    .group_hover(ROW, move |s| s.text_color(reading))
                    .child(role)
            }))
            .child(
                div()
                    .min_w_0()
                    .truncate()
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(reading)
                    .child(title.to_owned()),
            );
        let preview = (!child.preview.is_empty()).then(|| {
            div()
                .w_full()
                .text_size(px((p.ui_size - 2.).max(10.)))
                .text_color(reading)
                .child(fading_line(child.preview.clone()))
        });
        let colors = cx.global::<Appearance>().preferences.provider_colors;
        let summary = column()
            .flex_1()
            .min_w_0()
            .gap(px(4.))
            .child(row().gap(px(8.)).child(name).child(meta))
            .children(preview);
        let label = format!("{title} {}", now.word);
        let name = format!("child-{key}-work-{id}");
        let (handle, visible) = fold_row::focus(&name, window, cx);
        let button = self
            .child_button(h, id, name, label, p, cx)
            .track_focus(&handle);
        Some(
            button
                .child(
                    child_mark(self.child_provider(h, id), now.badge, colors, p)
                        .self_start()
                        .mt(px(2.)),
                )
                .child(summary)
                .child(self.child_chevron(id, visible, p)),
        )
    }

    /// One child, or several that stand together under one header.
    pub(super) fn child_rows(
        &self,
        h: &History,
        ids: &[&str],
        window: &mut Window,
        cx: &mut ViewCx,
    ) -> Option<Div> {
        let (first, rest) = ids.split_first()?;
        if rest.is_empty() {
            let row = self.child_row(h, first, window, cx)?;
            return Some(column().w_full().child(row));
        }
        let live = ids
            .iter()
            .any(|id| standing(h, id).is_some_and(|now| now.live));
        // It stays as it was when it appeared, and never folds under the reader.
        let id = format!("children-{}-{first}", self.key);
        let appeared = window.use_keyed_state(format!("{id}-live"), cx, |_, _| live);
        let fold = self.conversation.detail(&id, *appeared.read(cx));
        let name = id.clone();
        Some(
            self.child_group(h, ids, name, fold.open, window, cx, move |this, cx| {
                this.toggle_detail(&id, fold, cx)
            }),
        )
    }

    #[allow(clippy::too_many_arguments)]
    fn child_group(
        &self,
        h: &History,
        ids: &[&str],
        id: String,
        open: bool,
        window: &mut Window,
        cx: &mut ViewCx,
        toggle: impl Fn(&mut Conversation, &mut ViewCx) + 'static,
    ) -> Div {
        let p = transcript(Palette::current(cx));
        let children: Vec<_> = ids.iter().filter_map(|id| standing(h, id)).collect();
        let providers: Vec<_> = ids
            .iter()
            .take(5)
            .map(|id| self.child_provider(h, id).to_owned())
            .collect();
        let counts = counts(&children);
        let name = format!("{} subagents", ids.len());
        let label = match &counts {
            Some(counts) => format!("{name}, {counts}"),
            None => name.clone(),
        };
        let colors = cx.global::<Appearance>().preferences.provider_colors;
        let (handle, visible) = fold_row::focus(&id, window, cx);
        let header = fold_row::bare(id, label, open, p, cx, toggle)
            .track_focus(&handle)
            .h(px(32.))
            .max_w_full()
            .self_start()
            .child(child_stack(&providers, group_badge(&children), colors, p))
            .child(
                div()
                    .flex_shrink_0()
                    .when(children.iter().any(|child| child.live), |el| {
                        el.text_color(fold_row::reading(p))
                    })
                    .child(name),
            )
            .children(counts.map(|counts| {
                fold_row::aside(format!("· {counts}"), p)
                    .flex_shrink(1.)
                    .min_w_0()
            }))
            .child(fold_row::chevron(open, p).when(visible, |el| el.opacity(1.)));
        let mut group = column().w_full().child(header);
        if open {
            let rows: Vec<_> = ids
                .iter()
                .filter_map(|id| self.child_row(h, id, window, cx))
                .collect();
            group = group.child(work::below(p).children(rows));
        }
        group
    }

    pub(super) fn kept_children(
        &self,
        h: &History,
        turn: &str,
        window: &mut Window,
        cx: &mut ViewCx,
    ) -> Option<Div> {
        let ids: Vec<_> = h
            .running_children(turn)
            .iter()
            .map(String::as_str)
            .collect();
        if ids.len() < 2 {
            return self.child_rows(h, &ids, window, cx);
        }
        // Folded, so that the reply stays in view.
        let fold = format!("kept-children-{}-{turn}", self.key);
        let open = self.expanded.contains(&fold);
        let name = fold.clone();
        Some(
            self.child_group(h, &ids, name, open, window, cx, move |this, cx| {
                this.fold(&fold, cx)
            }),
        )
    }

    /// A line that tells what happened with a child, at the place where it did.
    pub(super) fn child_event(
        &self,
        h: &History,
        anchor: &str,
        id: &str,
        told: Told<'_>,
        window: &mut Window,
        cx: &ViewCx,
    ) -> Option<Stateful<Div>> {
        let child = h.child_line(id)?;
        let p = transcript(Palette::current(cx));
        let reading = fold_row::reading(p);
        let title = match &told {
            Told::Asked(_, title) => *title,
            _ if child.title.is_empty() => "Subagent",
            _ => child.title.as_str(),
        };
        let reported = matches!(told, Told::Reported { .. });
        let (verb, after, badge) = match told {
            Told::Ended => {
                let ran = ran(child.state, child.started_at_ms, child.ended_at_ms);
                let (verb, after) = ending(child.state, ran);
                (verb, after, standing(h, id).map(|now| now.badge))
            }
            Told::Asked(kind, _) => (asked(kind), String::new(), None),
            Told::Reported { verb, words } => {
                (verb, format!(": {}", child_words::plain_line(words)), None)
            }
        };
        let colors = cx.global::<Appearance>().preferences.provider_colors;
        let provider = self.child_provider(h, id);
        let glyph = match badge {
            Some(badge) => child_mark(provider, badge, colors, p),
            None => row()
                .justify_center()
                .size(px(16.))
                .flex_shrink_0()
                .child(sidebar::provider_mark(provider, colors, p)),
        };
        let failed = verb == "failed";
        let phrase = div()
            .map(|el| {
                if reported {
                    el.flex_1().min_w_0().truncate()
                } else {
                    el.flex_shrink_0()
                }
            })
            .group_hover(ROW, move |s| s.text_color(reading));
        let phrase = if failed {
            phrase
                .flex()
                .whitespace_nowrap()
                .child(div().text_color(p.danger).child(verb))
                .child(after.replacen(' ', "\u{a0}", 1))
        } else {
            phrase.child(format!("{verb}{after}"))
        };
        let words = row()
            .flex_1()
            .min_w_0()
            .gap(px(4.))
            .children(child.role.clone().map(|role| {
                div()
                    .flex_shrink_0()
                    .group_hover(ROW, move |s| s.text_color(reading))
                    .child(role)
            }))
            .child(
                div()
                    .map(|el| {
                        if reported {
                            el.flex_shrink_0().max_w(relative(0.5))
                        } else {
                            el.min_w_0()
                        }
                    })
                    .truncate()
                    .text_color(reading)
                    .child(title.to_owned()),
            )
            .child(phrase);
        let name = format!("child-{}-{anchor}-{id}", self.key);
        let (handle, visible) = fold_row::focus(&name, window, cx);
        let button = self
            .child_button(h, id, name, format!("{title} {verb}"), p, cx)
            .track_focus(&handle);
        Some(
            button
                .child(glyph)
                .child(words)
                .child(self.child_chevron(id, visible, p)),
        )
    }

    pub(super) fn child_delivery(
        &self,
        h: &History,
        anchor: &str,
        tasks: &[String],
        window: &mut Window,
        cx: &ViewCx,
    ) -> Option<Div> {
        let ids = h.delivered_children(tasks);
        // Without a known child its notice says what arrived.
        (!ids.is_empty()).then(|| {
            column().w_full().children(
                ids.into_iter()
                    .filter_map(|id| self.child_event(h, anchor, id, Told::Ended, window, cx)),
            )
        })
    }

    /// A child's Request that began a Turn is not a message of the user.
    pub(super) fn child_asked(
        &self,
        h: &History,
        item: &HistoryItem,
        window: &mut Window,
        cx: &ViewCx,
    ) -> Option<Div> {
        let notice = item.child_request.as_ref()?;
        let sender = item.sender_session_id.as_deref()?;
        let line = h
            .request_child(sender, item.position, &notice.task_title)
            .and_then(|id| {
                self.child_event(
                    h,
                    &item.id,
                    id,
                    Told::Asked(notice.kind, &notice.task_title),
                    window,
                    cx,
                )
            });
        Some(match line {
            Some(line) => column().w_full().child(line),
            None => caption(
                format!("{} {}", notice.task_title, asked(notice.kind)),
                transcript(Palette::current(cx)),
            ),
        })
    }

    pub(super) fn child_report(
        &self,
        h: &History,
        item: &HistoryItem,
        window: &mut Window,
        cx: &ViewCx,
    ) -> Option<Div> {
        if item.kind != ItemKind::Notice || item.child_request.is_some() || !item.text.complete {
            return None;
        }
        let id = h.latest_child(item.sender_session_id.as_deref()?)?;
        let (status, words) = item.text.preview.split_once("\n\n")?;
        let verb = match status {
            "Steering submitted" | "Steering applied" => "reported",
            "Steering was refused" => "report not delivered",
            "Steering delivery is uncertain" => "report sent, delivery unconfirmed",
            _ => return None,
        };
        let told = Told::Reported { verb, words };
        let line = self.child_event(h, &item.id, id, told, window, cx)?;
        Some(column().w_full().child(line))
    }
}

/// How long a child ran. Without a reported end nobody knows.
fn ran(state: SubagentState, started_at_ms: f64, ended_at_ms: Option<f64>) -> Option<String> {
    let ended =
        ended_at_ms.filter(|_| !matches!(state, SubagentState::Ended | SubagentState::Unknown))?;
    Some(duration(((ended - started_at_ms) / 1000.).max(0.) as u64))
}

impl Desktop {
    /// The row of the child whose page the panel shows stays filled.
    pub(in crate::desktop) fn mark_shown_children(&self, cx: &mut App) {
        for key in self.shown_tabs(cx) {
            let Some(tab) = self.tabs.get(&key) else {
                continue;
            };
            let session = tab.read(cx).session.as_deref();
            let item = std::iter::once(&self.inspector)
                .chain(self.other_panel.as_ref().map(|panel| &panel.view))
                .filter_map(|panel| panel.read(cx).shown_child())
                .find(|(owner, _)| session == Some(*owner))
                .map(|(_, item)| item.to_owned());
            tab.update(cx, |tab, cx| tab.set_child_shown(item, cx));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{Badge, Standing, counts, ending, group_badge};
    use bytebite_code_contracts::SubagentState;

    #[test]
    fn a_group_names_what_a_reader_acts_on_first() {
        let child = |word, badge, live| Standing { word, badge, live };
        let done = child("done", Badge::Done, false);
        let mut group = vec![
            done,
            child("running", Badge::Running, true),
            child("awaiting approval", Badge::NeedsApproval, true),
            child("running", Badge::Background, true),
        ];
        let told = counts(&group);
        let all = "1 awaiting approval, 2 running, 1 done";
        assert_eq!(told.as_deref(), Some(all));
        assert!(group_badge(&group) == Badge::NeedsApproval);
        // A settled group names only what went wrong.
        group.truncate(1);
        assert_eq!(counts(&group), None);
        group.push(child("failed", Badge::Failed, false));
        assert_eq!(counts(&group).as_deref(), Some("1 failed"));
        let (verb, after) = ending(SubagentState::Completed, Some("4m 2s".into()));
        assert_eq!(format!("{verb}{after}"), "finished after 4m 2s");
    }
}
