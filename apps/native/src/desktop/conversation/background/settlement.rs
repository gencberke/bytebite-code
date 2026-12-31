//! An outliving task reports its result exactly once in the loaded window.
//! A provider continuation owns that line when it is present.
use super::*;
use bytebite_code_contracts::{BackgroundTaskEnd, TurnOrigin};

fn child_task(history: &History, task: &BackgroundTask) -> bool {
    task.kind == BackgroundTaskKind::Agent
        || task
            .item_id
            .as_deref()
            .is_some_and(|id| history.carries_child(id))
        || task
            .turn_id
            .as_ref()
            .and_then(|turn| history.items.get(turn))
            .is_some_and(|items| {
                items
                    .iter()
                    .any(|i| Some(&i.id) == task.item_id.as_ref() && !standalone(i))
            })
}

impl Desktop {
    pub(in crate::desktop::conversation) fn standalone_task_ends(
        &self,
        key: TabId,
        turn: &TurnOverview,
        w: &mut Window,
        cx: &mut Cx,
    ) -> Vec<Div> {
        let h = self.tabs[&key].read(cx).history.clone().unwrap();
        h.tasks
            .headers()
            .iter()
            .filter(|task| {
                let Status::Ended {
                    at_ms, after_turn, ..
                } = task.state
                else {
                    return false;
                };
                task.turn_id.as_ref() == Some(&turn.id)
                    && after_turn
                        .unwrap_or_else(|| turn.settled_at_ms.is_none_or(|end| at_ms as f64 > end))
                    && !h.turns.iter().any(|t| {
                        t.origin == TurnOrigin::Provider
                            && t.background_task_id.as_ref() == Some(&task.id)
                    })
            })
            .filter_map(|task| self.task_end_line(key, task, w, cx))
            .collect()
    }

    pub(in crate::desktop::conversation) fn task_end_line(
        &self,
        key: TabId,
        task: &BackgroundTask,
        w: &mut Window,
        cx: &mut Cx,
    ) -> Option<Div> {
        let Status::Ended {
            reason,
            exit_code,
            at_ms,
            ..
        } = task.state
        else {
            return None;
        };
        let tab = self.tabs[&key].read(cx);
        let history = tab.history.clone()?;
        if child_task(&history, task) {
            return None;
        }
        let p = transcript(Palette::current(cx));
        let fold = format!("task-end-{key}-{}", task.id);
        let open = tab.expanded.contains(&fold);
        let glyph = if task.kind == BackgroundTaskKind::Command {
            "square-terminal"
        } else {
            "wrench"
        };
        let label = task.short_label.as_ref().unwrap_or(&task.label).clone();
        let elapsed = duration(at_ms.saturating_sub(task.started_at_ms) / 1000);
        let (what, code, after) = match (reason, exit_code) {
            (BackgroundTaskEnd::Exited, Some(code)) => (
                "exited with".to_string(),
                Some(code),
                format!("after {elapsed}"),
            ),
            (BackgroundTaskEnd::Unknown, _) => (
                format!("ran {elapsed}, end not reported"),
                None,
                String::new(),
            ),
            _ => (end(reason, exit_code), None, format!("after {elapsed}")),
        };
        let spoken = if let Some(code) = code {
            format!("{label} {what} code {code} {after}")
        } else {
            format!("{label} {what} {after}")
        };
        let disclosure = action(fold.clone(), spoken, p, cx, move |s, _, cx| {
            if let Some(view) = s.tabs.get(&key) {
                view.update(cx, |tab, _| {
                    if !tab.expanded.remove(&fold) {
                        tab.expanded.insert(fold.clone());
                    }
                });

                cx.notify();
            }
        })
        .aria_expanded(open)
        .w_full()
        .px(px(6.))
        .text_color(faint(p))
        .text_size(px(p.ui_size))
        .child(mark(glyph, 14., faint(p)))
        .child(
            div()
                .min_w_0()
                .truncate()
                .text_color(p.foreground)
                .child(label),
        )
        .child(what)
        .when_some(code, |el, code| {
            el.child(
                div()
                    .when(code != 0, |s| s.text_color(p.danger))
                    .child(format!("code {code}")),
            )
        })
        .child(after)
        .child(fill())
        .child(mark(
            if open {
                "chevron-down"
            } else {
                "chevron-right"
            },
            14.,
            faint(p),
        ));
        Some(column().w_full().child(disclosure).when(open, |block| {
            block.child(output::details(
                self,
                key,
                &history.control.session_id,
                task,
                w,
                cx,
            ))
        }))
    }
}
