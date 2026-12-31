//! A settled Turn keeps live children outside its work disclosure.
//! Reports and deliveries stay at their own positions, even after follow-ups.
use super::*;
use bytebite_code_contracts::{RequestStatus, SubagentState};

fn running_state(h: &History, id: &str) -> &'static str {
    let mut answer = false;
    for link in h
        .control
        .summary
        .child_requests
        .iter()
        .flatten()
        .filter(|link| link.item_id == id)
    {
        if link.requests > link.questions {
            return "awaiting approval";
        }
        answer |= link.questions > 0;
    }
    for request in &h.control.pending_requests {
        if request.status == RequestStatus::Pending && request.child_item_id.as_deref() == Some(id)
        {
            if request.question.is_none() {
                return "awaiting approval";
            }
            answer = true;
        }
    }
    if answer { "awaiting answer" } else { "running" }
}

pub(super) enum Line<'a> {
    Work,
    Delivery(&'a str),
    Report(&'a str, &'static str),
}

impl Desktop {
    pub(super) fn child_row(
        &self,
        key: TabId,
        h: &History,
        id: &str,
        line: Line<'_>,
        cx: &Cx,
    ) -> Option<Stateful<Div>> {
        let child = h.child_line(id)?;
        let p = transcript(Palette::current(cx));
        let (anchor, label, color) = match line {
            Line::Work => match child.state {
                SubagentState::Running => {
                    let status = running_state(h, id);
                    (
                        "work",
                        status,
                        if status == "running" {
                            p.muted
                        } else {
                            p.warning
                        },
                    )
                }
                SubagentState::Failed => ("work", "failed", p.danger),
                SubagentState::Completed => ("work", "done", p.muted),
                SubagentState::Stopped => ("work", "stopped", p.muted),
                SubagentState::Ended => ("work", "ended, outcome not reported", p.muted),
                SubagentState::Unknown => ("work", "end not reported", p.muted),
            },
            Line::Delivery(anchor) => match child.state {
                SubagentState::Completed => (anchor, "finished", p.muted),
                SubagentState::Failed => (anchor, "failed", p.danger),
                SubagentState::Stopped => (anchor, "stopped", p.muted),
                SubagentState::Ended => (anchor, "ended, outcome not reported", p.muted),
                SubagentState::Unknown => (anchor, "end not reported", p.muted),
                SubagentState::Running => return None,
            },
            Line::Report(anchor, label) => (
                anchor,
                label,
                if label == "reported" {
                    p.muted
                } else {
                    p.warning
                },
            ),
        };
        let session = h.control.session_id.clone();
        let epoch = h.control.epoch.clone();
        let generation = self.tabs[&key].read(cx).generation;
        let item = id.to_owned();
        let provider = child
            .provider
            .as_deref()
            .unwrap_or(&h.control.summary.provider);
        let title = if child.title.is_empty() {
            "Subagent"
        } else {
            &child.title
        };
        let mut row = action(
            format!("child-{key}-{anchor}-{id}"),
            format!("{title} {label}"),
            p,
            cx,
            move |this, w, cx| {
                if this.state(cx).covered()
                    || !this.visible_conversation(key, cx)
                    || this.modal_blocks_input(w, cx)
                    || this.model.read(cx).snapshot.epoch != epoch
                    || !this.tab(key, cx).is_some_and(|tab| {
                        tab.generation == generation
                            && tab.session.as_ref() == Some(&session)
                            && tab.history.as_ref().is_some_and(|h| {
                                h.control.epoch == epoch
                                    && h.control.session_id == session
                                    && h.carries_child(&item)
                            })
                    })
                {
                    return;
                }
                this.view_subagent(key, &session, &item, w, cx);
            },
        )
        .w_full()
        .px(px(4.))
        .text_size(px(p.ui_size - 1.))
        .text_color(p.muted)
        .child(sidebar::provider_mark(
            provider,
            cx.global::<Appearance>().preferences.provider_colors,
            p,
        ))
        .child(div().min_w_0().truncate().child(title.to_owned()));
        let mut preview = div().flex_1().min_w_0().truncate();
        if !matches!(line, Line::Report(..)) {
            preview = preview.child(child.preview.clone());
        }
        row = row
            .child(preview)
            .child(div().flex_shrink_0().text_color(color).child(label));
        Some(row)
    }

    pub(super) fn kept_children(
        &self,
        key: TabId,
        h: &History,
        turn: &str,
        cx: &Cx,
    ) -> Option<Div> {
        let ids = h.running_children(turn);
        if ids.is_empty() {
            return None;
        }
        let mut group = column().w_full().gap(px(4.));
        if ids.len() > 1 {
            let mut counts = [0usize; 3];
            let labels = ["awaiting approval", "awaiting answer", "running"];
            for id in ids {
                let status = running_state(h, id);
                if let Some(index) = labels.iter().position(|label| *label == status) {
                    counts[index] += 1;
                }
            }
            let summary = counts
                .into_iter()
                .zip(labels)
                .filter(|(n, _)| *n > 0)
                .map(|(n, label)| format!("{n} {label}"))
                .collect::<Vec<_>>()
                .join(", ");
            let p = transcript(Palette::current(cx));
            let name = format!("{} subagents", ids.len());
            let fold = format!("kept-children-{key}-{turn}");
            let open = self.tabs[&key].read(cx).expanded.contains(&fold);
            group = group.child(
                action(
                    fold.clone(),
                    format!("{name}, {summary}"),
                    p,
                    cx,
                    move |this, _, cx| this.fold(key, &fold, cx),
                )
                .w_full()
                .text_size(px(p.ui_size - 1.))
                .text_color(p.muted)
                .child(mark(
                    if open {
                        "chevron-down"
                    } else {
                        "chevron-right"
                    },
                    12.,
                    p.muted,
                ))
                .child(name)
                .child(div().min_w_0().truncate().child(summary)),
            );
            if !open {
                return Some(group);
            }
        }
        Some(
            group.children(
                ids.iter()
                    .filter_map(|id| self.child_row(key, h, id, Line::Work, cx)),
            ),
        )
    }

    pub(super) fn child_delivery(
        &self,
        key: TabId,
        h: &History,
        anchor: &str,
        tasks: &[String],
        cx: &Cx,
    ) -> Option<Div> {
        if tasks.is_empty() {
            return None;
        }
        let ids = h.delivered_children(tasks);
        // Preserve the notice if any result is still unavailable.
        if ids.len() != tasks.len() {
            return None;
        }
        let mut lines = column().w_full();
        for id in ids {
            lines = lines.child(self.child_row(key, h, id, Line::Delivery(anchor), cx)?);
        }
        Some(lines)
    }

    pub(super) fn child_report(
        &self,
        key: TabId,
        h: &History,
        item: &HistoryItem,
        cx: &Cx,
    ) -> Option<Div> {
        if item.kind != ItemKind::Notice || item.child_request.is_some() || !item.text.complete {
            return None;
        }
        let id = h.latest_child(item.sender_session_id.as_deref()?)?;
        let (status, body) = item.text.preview.split_once("\n\n")?;
        let label = match status {
            "Steering submitted" | "Steering applied" => "reported",
            "Steering was refused" => "report not delivered",
            "Steering delivery is uncertain" => "report sent, delivery unconfirmed",
            _ => return None,
        };
        Some(
            column()
                .w_full()
                .child(self.child_row(key, h, id, Line::Report(&item.id, label), cx)?)
                .child(caption(body.to_owned(), transcript(Palette::current(cx)))),
        )
    }
}
