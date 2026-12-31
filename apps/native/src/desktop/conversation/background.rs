//! Task identities outlive tool rows. A jump may replace a page, but never a
//! more recent edit, selection or scroll. Only the measured row claims focus.
mod output;
mod settlement;
use super::*;
use bytebite_code_contracts::{BackgroundTask, BackgroundTaskKind, BackgroundTaskState as Status};

#[derive(Clone)]
pub(in crate::desktop) struct Address {
    pub(in crate::desktop) epoch: String,
    pub(in crate::desktop) turn: String,
    pub(in crate::desktop) item: String,
    session: String,
    task: String,
}

impl Address {
    fn matches(&self, task: &BackgroundTask) -> bool {
        task.id == self.task
            && task.turn_id.as_ref() == Some(&self.turn)
            && task.item_id.as_ref() == Some(&self.item)
            && task.kind != BackgroundTaskKind::Agent
    }
}

#[derive(Clone)]
pub(in crate::desktop) struct Origin {
    pub(in crate::desktop) address: Address,
    revision: u64,
    prior: Option<FocusHandle>,
    focus: FocusHandle,
    located: bool,
}

impl Origin {
    pub(in crate::desktop) fn valid(
        &self,
        d: &Desktop,
        key: TabId,
        w: &mut Window,
        cx: &mut Cx,
    ) -> bool {
        d.state(cx).active == key
            && d.active_conversation(key, cx)
            && !d.state(cx).covered()
            && !d.closing()
            && d.state(cx).popover.is_none()
            && !d.modal_blocks_input(w, cx)
            && d.navigation.revision == self.revision
            && self.prior == w.focused(cx)
            && d.model.read(cx).snapshot.epoch == self.address.epoch
            && d.summary(key, cx)
                .is_some_and(|s| s.id == self.address.session && s.archive.is_none())
    }

    pub(in crate::desktop) fn position(&self, history: &History) -> Option<u32> {
        let a = &self.address;
        if !history.contains_item(&a.session, &a.epoch, &a.turn, &a.item)
            || !history.tasks.headers().iter().any(|t| a.matches(t))
            || history.control.summary.archive.is_some()
            || !history.items[&a.turn]
                .iter()
                .any(|i| i.id == a.item && standalone(i))
        {
            return None;
        }
        history
            .turns
            .iter()
            .find(|t| t.id == a.turn)
            .map(|t| t.position)
    }
}

pub(super) fn standalone(item: &HistoryItem) -> bool {
    item.child_item_id.is_none() && item.subagent.is_none() && item.kind != ItemKind::Subagent
}

impl Conversation {
    pub(in crate::desktop) fn reveal_task(&mut self, key: TabId, origin: Origin, position: u32) {
        self.expanded.insert(disclosure(key, &origin.address.turn));
        self.conversation.navigator.choose(position);
        self.conversation.navigator.task = Some(origin);
    }
}

impl Desktop {
    pub(in crate::desktop) fn jump_to_task(
        &mut self,
        key: TabId,
        task: &BackgroundTask,
        w: &mut Window,
        cx: &mut Cx,
    ) {
        let (Some(turn), Some(item), Some(row)) =
            (&task.turn_id, &task.item_id, self.summary(key, cx))
        else {
            self.notices
                .show("The original task activity is unavailable.".into(), cx);
            cx.notify();
            return;
        };
        let address = Address {
            epoch: self.model.read(cx).snapshot.epoch.clone(),
            session: row.id.clone(),
            turn: turn.clone(),
            item: item.clone(),
            task: task.id.clone(),
        };
        if !self.allow_passage_close(key, cx) || !self.dismiss(cx) {
            return;
        }
        if self.side_shown(key, cx) {
            self.hide_side(key, w, cx);
        }
        if self.side_shown(key, cx) || self.state(cx).active != key {
            return;
        }
        self.close_search(w, cx);
        self.focus_editor(w, cx);
        let origin = Origin {
            address,
            prior: w.focused(cx),
            revision: self.navigation.revision,
            focus: cx.focus_handle().tab_stop(true),
            located: false,
        };
        if !origin.valid(self, key, w, cx) {
            return;
        }
        self.clear_selection_bar(key, cx);
        let tab = self.tab(key, cx).unwrap();
        if let Some((position, index)) = tab
            .history
            .as_ref()
            .filter(|_| !tab.loading.behind)
            .and_then(|h| {
                let position = origin.position(h)?;
                Some((
                    position,
                    h.turns.iter().position(|t| t.id == origin.address.turn)?,
                ))
            })
        {
            self.tabs[&key].update(cx, |tab, _| {
                tab.cancel_loading();
                tab.reveal_task(key, origin, position);
                tab.list.set_follow_mode(FollowMode::Normal);
                tab.list.scroll_to(ListOffset {
                    item_ix: index,
                    offset_in_item: px(0.),
                });
            });

            cx.notify();
        } else {
            self.load_destination(
                key,
                None,
                Some(navigation::Destination::Task(origin)),
                w,
                cx,
            );
        }
    }

    #[cfg(feature = "driver")]
    pub(in crate::desktop) fn driver_focused_task<'a>(
        &self,
        w: &Window,
        cx: &'a App,
    ) -> Option<&'a str> {
        let task = self
            .tab(self.state(cx).active, cx)?
            .conversation
            .navigator
            .task
            .as_ref()?;
        (task.located && task.focus.is_focused(w)).then_some(&task.address.task)
    }

    fn locate_task(
        &mut self,
        key: TabId,
        focus: &FocusHandle,
        bounds: Bounds<Pixels>,
        w: &mut Window,
        cx: &mut Cx,
    ) {
        let Some(tab) = self.tab(key, cx) else {
            return;
        };
        let Some(target) = tab
            .conversation
            .navigator
            .task
            .as_ref()
            .filter(|t| !t.located && t.focus == *focus)
            .cloned()
        else {
            return;
        };
        let valid = target.valid(self, key, w, cx);
        let tab = self.tabs[&key].read(cx);
        if !valid
            || !tab
                .history
                .as_ref()
                .is_some_and(|h| target.position(h).is_some())
        {
            self.tabs[&key].as_mut(cx).conversation.navigator.task = None;
            return;
        }
        let viewport = tab.list.viewport_bounds();
        if viewport.is_empty() {
            return;
        }
        let center = viewport.top() + viewport.size.height / 2.;
        tab.list
            .scroll_by(bounds.top() + bounds.size.height / 2. - center);
        self.tabs[&key]
            .as_mut(cx)
            .conversation
            .navigator
            .task
            .as_mut()
            .unwrap()
            .located = true;
        focus.focus(w, cx);
        cx.notify();
    }

    fn task_focus(
        &self,
        key: TabId,
        task: &BackgroundTask,
        button: Stateful<Div>,
        cx: &Cx,
    ) -> Stateful<Div> {
        let Some(origin) = self.tabs[&key]
            .read(cx)
            .conversation
            .navigator
            .task
            .as_ref()
            .filter(|o| o.address.matches(task))
        else {
            return button;
        };
        let focus = origin.focus.clone();
        let owner = cx.weak_entity();
        button.track_focus(&focus).when(!origin.located, |button| {
            button.relative().child(
                canvas(
                    move |bounds, w, _| {
                        w.on_next_frame(move |w, cx| {
                            let _ =
                                owner.update(cx, |s, cx| s.locate_task(key, &focus, bounds, w, cx));
                        });
                    },
                    |_, _, _, _| (),
                )
                .absolute()
                .inset_0(),
            )
        })
    }
}

pub(super) fn by_item<'a>(h: &'a History, turn: &str) -> HashMap<&'a str, Vec<&'a BackgroundTask>> {
    let mut tasks = HashMap::<_, Vec<_>>::new();
    for task in h.tasks.headers() {
        if task.turn_id.as_deref() == Some(turn)
            && task.kind != BackgroundTaskKind::Agent
            && let Some(id) = task.item_id.as_deref()
        {
            tasks.entry(id).or_default().push(task);
        }
    }
    tasks
}

fn end(reason: bytebite_code_contracts::BackgroundTaskEnd, code: Option<i32>) -> String {
    use bytebite_code_contracts::BackgroundTaskEnd::*;
    match reason {
        Exited => return code.map_or_else(|| "exited".into(), |c| format!("exit {c}")),
        Stopped => "stopped by you",
        Closed => "closed with the app",
        Lost => "lost with its process",
        Unknown => "end not reported",
    }
    .into()
}

impl Desktop {
    fn stop_from_history(&mut self, key: TabId, address: &Address, cx: &mut Cx) {
        if !self.submissions.read(cx).online
            || self.closing()
            || self.switching_peer
            || self.state(cx).workspace_covered()
            || !self.visible_conversation(key, cx)
            || self.model.read(cx).snapshot.epoch != address.epoch
            || !self
                .summary(key, cx)
                .is_some_and(|s| s.id == address.session && s.archive.is_none())
            || !self
                .tab(key, cx)
                .filter(|tab| !tab.loading.behind)
                .and_then(|t| t.history.as_ref())
                .is_some_and(|h| {
                    h.tasks
                        .headers()
                        .iter()
                        .any(|task| address.matches(task) && task.state.can_request_stop())
                })
        {
            return;
        }
        self.submissions.send(
            Purpose::StopTask,
            Command::StopBackgroundTask {
                command_id: id(),
                session_id: address.session.clone(),
                task_id: address.task.clone(),
            },
            cx,
        );
    }

    pub(super) fn background_row(
        &self,
        key: TabId,
        task: &BackgroundTask,
        w: &mut Window,
        cx: &mut Cx,
    ) -> Div {
        let tab = self.tabs[&key].read(cx);
        let h = tab.history.clone().unwrap();
        let session = &h.control.session_id;
        let p = transcript(Palette::current(cx));
        let fold = format!("task-disclosure-{key}-{}", task.id);
        let open = tab.expanded.contains(&fold);
        let pending = self
            .submissions
            .read(cx)
            .task_stops
            .pending(session, &task.id);
        let can_stop = self.submissions.read(cx).online
            && !self.closing()
            && !tab.loading.behind
            && tab.archive.is_none()
            && !pending
            && task.state.can_request_stop();
        let mut failed = false;
        let meta = match task.state {
            Status::Ended {
                reason, exit_code, ..
            } => {
                failed = reason == bytebite_code_contracts::BackgroundTaskEnd::Exited
                    && exit_code.is_some_and(|c| c != 0);
                end(reason, exit_code)
            }
            Status::Stopping { timed_out: true } => "stop not confirmed".into(),
            Status::Stopping { .. } => "stopping".into(),
            Status::Running if pending => "stopping".into(),
            Status::Running => {
                live_clock(format!("background-clock-{key}-{}", task.id), w, cx);
                let now = chrono::Utc::now().timestamp_millis().max(0) as u64;
                duration(now.saturating_sub(task.started_at_ms) / 1000)
            }
        };
        let verb = if task.state.is_live() {
            "Started"
        } else {
            "Ran"
        };
        let glyph = if task.state.is_live() {
            "record"
        } else if task.kind == BackgroundTaskKind::Command {
            "square-terminal"
        } else {
            "wrench"
        };
        let command = task.label.clone();
        let label = task.short_label.as_ref().unwrap_or(&task.label);
        let button = action(
            fold.clone(),
            format!("{verb} {command}, {meta}"),
            p,
            cx,
            move |this, _, cx| {
                if let Some(view) = this.tabs.get(&key) {
                    view.update(cx, |tab, _| {
                        if !tab.expanded.remove(&fold) {
                            tab.expanded.insert(fold.clone());
                        }
                    });

                    cx.notify();
                }
            },
        )
        .aria_expanded(open)
        .w_full()
        .gap(px(6.))
        .px(px(6.))
        .text_color(p.muted)
        .tooltip(move |w, cx| gpui_component::tooltip::Tooltip::new(command.clone()).build(w, cx))
        .child(mark(glyph, 14., p.muted))
        .child(verb)
        .child(
            fill()
                .truncate()
                .text_color(p.foreground)
                .child(label.clone()),
        )
        .child(
            caption(meta, p)
                .flex_shrink_0()
                .when(failed, |s| s.text_color(p.danger))
                .when(can_stop, |s| {
                    s.group_hover("task-activity", |s| s.opacity(0.))
                }),
        )
        .child(mark(
            if open {
                "chevron-down"
            } else {
                "chevron-right"
            },
            14.,
            p.muted,
        ));
        let mut line = row()
            .w_full()
            .relative()
            .group("task-activity")
            .child(self.task_focus(key, task, button, cx));
        if can_stop && let (Some(turn), Some(item)) = (&task.turn_id, &task.item_id) {
            let address = Address {
                epoch: h.control.epoch.clone(),
                session: session.clone(),
                turn: turn.clone(),
                item: item.clone(),
                task: task.id.clone(),
            };
            line = line.child(
                icon(
                    format!("task-stop-{key}-{}", task.id),
                    format!("Stop {}", task.label),
                    "stop-circle",
                    p,
                    cx,
                    move |s, _, cx| s.stop_from_history(key, &address, cx),
                )
                .absolute()
                .right(px(24.))
                .top(px(2.))
                .size(px(24.))
                .opacity(0.)
                .group_hover("task-activity", |s| s.opacity(1.))
                .focus_visible(move |s| s.opacity(1.).bg(p.background)),
            );
        }
        let block = column().w_full().child(line);
        if open {
            block.child(output::details(self, key, session, task, w, cx))
        } else {
            block
        }
    }
}
