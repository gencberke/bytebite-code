//! The steps that an agent reported for a Turn, below a header that folds
//! them. While a step is open the list ends the conversation.
use super::*;
use crate::activity::{Indicator, state::SessionState};
use bytebite_code_contracts::{TaskStatus, TurnTasks};

/// Where the list of a Turn stands.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Place {
    /// In the work, which folds with its Turn.
    Work,
    Last,
}

pub(super) fn place<'a>(h: &History, turn: &'a TurnOverview) -> Option<(Place, &'a TurnTasks)> {
    let tasks = (turn.progress.as_ref()?.tasks.as_ref()).filter(|t| !t.steps.is_empty())?;
    let latest = h
        .control
        .latest_turn
        .as_ref()
        .is_some_and(|t| t.id == turn.id);
    let done = tasks
        .steps
        .iter()
        .all(|s| s.status == TaskStatus::Completed);
    let last = turn.status.is_active() || latest && !done;
    Some((if last { Place::Last } else { Place::Work }, tasks))
}

impl Conversation {
    pub(super) fn task_list(
        &self,
        h: &History,
        turn: &TurnOverview,
        tasks: &TurnTasks,
        cx: &ViewCx,
    ) -> Div {
        let p = transcript(Palette::current(cx));
        // The children of a settled Turn can still work on its step.
        let working = turn.status.is_active() || !h.running_children(&turn.id).is_empty();
        let steps = &tasks.steps;
        let done = steps
            .iter()
            .filter(|s| s.status == TaskStatus::Completed)
            .count();
        let label = format!("Tasks {done}/{}", steps.len());
        let id = format!("tasks-{}-{}", self.key, turn.id);
        let fold = self.conversation.detail(&id, true);
        let current = [TaskStatus::InProgress, TaskStatus::Pending]
            .into_iter()
            .find_map(|status| steps.iter().find(|s| s.status == status))
            .filter(|_| !fold.open);
        let header = fold_row::bare(
            id.clone(),
            label.clone(),
            fold.open,
            p,
            cx,
            move |this, cx| this.toggle_detail(&id, fold, cx),
        )
        .w_full()
        .child(fold_row::lit(mark("tasks", 16., faint(p)), p))
        .child(fold_row::lit(div().flex_shrink_0().child(label), p))
        .child(fold_row::lit(
            mark(
                if fold.open {
                    "chevron-down-md"
                } else {
                    "chevron-right-md"
                },
                14.,
                faint(p),
            ),
            p,
        ))
        .children(
            current
                .map(|step| fold_row::lit(div().min_w_0().truncate().child(step.text.clone()), p)),
        );
        let rows = steps.iter().map(|step| {
            let state = match step.status {
                TaskStatus::Completed => Some(SessionState::Done),
                TaskStatus::InProgress if working => Some(SessionState::Working),
                TaskStatus::InProgress => Some(SessionState::Paused),
                TaskStatus::Pending => None,
            };
            let glyph = state
                .and_then(|state| Indicator::for_state(state, None, p))
                .map_or_else(|| mark("empty-circle", 16., faint(p)), Indicator::render);
            let color = match step.status {
                TaskStatus::Completed => faint(p),
                TaskStatus::InProgress if working => p.foreground,
                _ => fold_row::reading(p),
            };
            row()
                .items_start()
                .gap(px(8.))
                .text_color(color)
                .child(glyph.mt(px(2.)))
                .child(div().flex_1().min_w_0().child(step.text.clone()))
        });
        column()
            .w_full()
            .gap(px(4.))
            .text_size(px(p.ui_size))
            .line_height(relative(1.5))
            .child(header)
            .when(fold.open, |el| {
                el.child(column().gap(px(6.)).px(px(4.)).pb(px(4.)).children(rows))
            })
    }
}
