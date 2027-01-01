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

pub(super) fn kind_glyph(kind: BackgroundTaskKind) -> &'static str {
    match kind {
        BackgroundTaskKind::Command => "terminal",
        BackgroundTaskKind::Agent => "robot",
        _ => "tools",
    }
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
    pub(super) fn valid(&self, tab: &Conversation, w: &mut Window, cx: &mut ViewCx) -> bool {
        let state = tab.state(cx);
        state.active == tab.key
            && tab.active_conversation(cx)
            && !state.covered()
            && !tab.closing(cx)
            && state.popover.is_none()
            && !tab.modal_blocks_input(w, cx)
            && tab.state(cx).navigation_revision == self.revision
            && self.prior == w.focused(cx)
            && tab.services.model.read(cx).snapshot.epoch == self.address.epoch
            && tab
                .summary(cx)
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
    pub(in crate::desktop) fn reveal_task(&mut self, origin: Origin, position: u32) {
        self.expanded
            .insert(disclosure(self.key, &origin.address.turn));
        if let Some(h) = &self.history
            && let Some(item) = h
                .items
                .get(&origin.address.turn)
                .and_then(|items| items.iter().find(|item| item.id == origin.address.item))
            && work::tool(item)
            && h.tasks
                .headers()
                .iter()
                .any(|task| origin.address.matches(task) && !task.state.is_live())
        {
            self.conversation
                .runs
                .set(&item.turn_id, item.position..=item.position, Some(true));
        }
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
            revision: self.state(cx).navigation_revision,
            focus: cx.focus_handle().tab_stop(true),
            located: false,
        };
        // The Side chat, search and focus just moved. The tab checks them.
        self.sync_selection(cx);
        self.tabs[&key].update(cx, |tab, cx| tab.open_task(origin, w, cx));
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
}
impl Conversation {
    fn open_task(&mut self, origin: Origin, w: &mut Window, cx: &mut ViewCx) {
        if !origin.valid(self, w, cx) {
            return;
        }
        self.dismiss_selection(cx);
        if let Some((position, index)) = self
            .history
            .as_ref()
            .filter(|_| !self.loading.behind)
            .and_then(|h| {
                let position = origin.position(h)?;
                Some((
                    position,
                    h.turns.iter().position(|t| t.id == origin.address.turn)?,
                ))
            })
        {
            self.cancel_loading();
            self.reveal_task(origin, position);
            self.list.set_follow_mode(FollowMode::Normal);
            self.list.scroll_to(ListOffset {
                item_ix: index,
                offset_in_item: px(0.),
            });
            self.changed(cx);
        } else {
            self.load_destination(loading::Destination::Task(origin), w, cx);
        }
    }

    fn locate_task(
        &mut self,
        focus: &FocusHandle,
        bounds: Bounds<Pixels>,
        w: &mut Window,
        cx: &mut ViewCx,
    ) {
        let Some(target) = self
            .conversation
            .navigator
            .task
            .as_ref()
            .filter(|t| !t.located && t.focus == *focus)
            .cloned()
        else {
            return;
        };
        if !target.valid(self, w, cx)
            || !self
                .history
                .as_ref()
                .is_some_and(|h| target.position(h).is_some())
        {
            self.conversation.navigator.task = None;
            return;
        }
        let viewport = self.list.viewport_bounds();
        if viewport.is_empty() {
            return;
        }
        let center = viewport.top() + viewport.size.height / 2.;
        self.list
            .scroll_by(bounds.top() + bounds.size.height / 2. - center);
        self.conversation.navigator.task = Some(Origin {
            located: true,
            ..target
        });
        focus.focus(w, cx);
        self.changed(cx);
    }

    fn task_focus(
        &self,
        task: &BackgroundTask,
        button: Stateful<Div>,
        cx: &ViewCx,
    ) -> Stateful<Div> {
        let Some(origin) = self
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
                            let _ = owner
                                .update(cx, |this, cx| this.locate_task(&focus, bounds, w, cx));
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
pub(super) type Jobs<'a> = HashMap<&'a str, Vec<&'a BackgroundTask>>;

pub(super) fn apart(item: &HistoryItem, tasks: &[&BackgroundTask]) -> bool {
    standalone(item) && (!work::tool(item) || tasks.iter().any(|task| task.state.is_live()))
}

pub(super) fn outcome(tasks: &[&BackgroundTask]) -> Option<WorkStatus> {
    use bytebite_code_contracts::BackgroundTaskEnd::*;
    tasks
        .iter()
        .filter_map(|task| {
            let Status::Ended {
                reason, exit_code, ..
            } = task.state
            else {
                return None;
            };
            Some(match (reason, exit_code) {
                (Exited, Some(0)) => WorkStatus::Succeeded,
                (Exited, Some(_)) => WorkStatus::Failed,
                (Exited, None) | (Unknown, _) => WorkStatus::Unconfirmed,
                _ => WorkStatus::Interrupted,
            })
        })
        .max_by_key(|status| match status {
            WorkStatus::Failed => 3,
            WorkStatus::Interrupted => 2,
            WorkStatus::Unconfirmed => 1,
            _ => 0,
        })
}

pub(super) fn by_item<'a>(h: &'a History, turn: &str) -> Jobs<'a> {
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

impl Conversation {
    fn stop_task(&self, address: &Address, cx: &mut ViewCx) {
        if !self.services.submissions.read(cx).online
            || self.closing(cx)
            || self.state(cx).switching_peer
            || self.state(cx).workspace_covered()
            || !self.visible_conversation(cx)
            || self.services.model.read(cx).snapshot.epoch != address.epoch
            || !self
                .summary(cx)
                .is_some_and(|s| s.id == address.session && s.archive.is_none())
            || !self
                .history
                .as_ref()
                .filter(|_| !self.loading.behind)
                .is_some_and(|h| {
                    h.tasks
                        .headers()
                        .iter()
                        .any(|task| address.matches(task) && task.state.can_request_stop())
                })
        {
            return;
        }
        self.services.submissions.send(
            Purpose::StopTask,
            Command::StopBackgroundTask {
                command_id: id(),
                session_id: address.session.clone(),
                task_id: address.task.clone(),
            },
            cx,
        );
    }

    /// The tasks that outlived their Turn, which its folded work would hide.
    /// A task that carries a child is the line of that child.
    pub(super) fn kept_tasks(
        &self,
        h: &History,
        turn: &str,
        w: &mut Window,
        cx: &mut ViewCx,
    ) -> Option<Stateful<Div>> {
        let kept = h.tasks.headers().iter().filter(|task| {
            task.turn_id.as_deref() == Some(turn)
                && task.item_id.is_some()
                && task.state.is_live()
                && !settlement::child_task(h, task)
        });
        let rows: Vec<_> = kept.map(|task| self.background_row(task, w, cx)).collect();
        let id = format!("kept-tasks-{}-{turn}", self.key);
        (!rows.is_empty()).then(|| column().id(id).w_full().gap(px(12.)).children(rows))
    }

    pub(super) fn background_row(
        &self,
        task: &BackgroundTask,
        w: &mut Window,
        cx: &mut ViewCx,
    ) -> Div {
        let key = self.key;

        let h = self.history.as_ref().unwrap();
        let session = &h.control.session_id;
        let p = transcript(Palette::current(cx));
        let fold = format!("task-disclosure-{key}-{}", task.id);
        let open = self.expanded.contains(&fold);
        let pending = self
            .services
            .submissions
            .read(cx)
            .task_stops
            .pending(session, &task.id);
        let can_stop = self.services.submissions.read(cx).online
            && !self.closing(cx)
            && !self.loading.behind
            && self.archive.is_none()
            && !pending
            && task.state.can_request_stop();
        let mut failed = false;
        let (word, time) = match task.state {
            Status::Ended {
                reason,
                exit_code,
                at_ms,
                ..
            } => {
                failed = reason == bytebite_code_contracts::BackgroundTaskEnd::Exited
                    && exit_code.is_some_and(|c| c != 0);
                let ran = duration(at_ms.saturating_sub(task.started_at_ms) / 1000);
                (end(reason, exit_code), Some(div().child(ran)))
            }
            Status::Stopping { timed_out: true } => ("stop not confirmed".into(), None),
            Status::Stopping { .. } => ("stopping".into(), None),
            Status::Running if pending => ("stopping".into(), None),
            // Its seconds change without drawing the transcript around it.
            Status::Running => {
                let clock = line::counted(
                    format!("background-clock-{key}-{}", task.id),
                    String::new(),
                    task.started_at_ms as f64,
                    line::Room::Left,
                    faint(p),
                    w,
                    cx,
                );
                ("running".to_owned(), Some(clock))
            }
        };
        let verb = if task.state.is_live() {
            "Started"
        } else {
            "Ran"
        };
        let glyph = if task.state.is_live() {
            mark("record", 16., p.muted)
        } else {
            fold_row::lit(mark(kind_glyph(task.kind), 14., faint(p)), p)
        };
        let command = task.label.clone();
        let label = task.short_label.as_ref().unwrap_or(&task.label);
        let (handle, visible) = fold_row::focus(&fold, w, cx);
        let visible = visible
            || self
                .conversation
                .navigator
                .task
                .as_ref()
                .is_some_and(|origin| {
                    origin.address.matches(task)
                        && w.last_input_was_keyboard()
                        && origin.focus.is_focused(w)
                });
        let stop_id = format!("task-stop-{key}-{}", task.id);
        let stop = can_stop.then(|| fold_row::focus(&stop_id, w, cx));
        let swap = visible || stop.as_ref().is_some_and(|(_, shown)| *shown);
        let meta = row()
            .flex_shrink_0()
            .gap(px(8.))
            .text_size(px((p.ui_size - 2.).max(10.)))
            .child(
                fold_row::lit(div().child(word.clone()), p)
                    .when(failed, |s| s.text_color(p.danger)),
            )
            .children(time)
            .when(can_stop, |s| {
                s.when(swap, |s| s.opacity(0.))
                    .group_hover("task-activity", |s| s.opacity(0.))
            });
        let button = fold_row::bare(
            fold.clone(),
            format!("{verb} {command}, {word}"),
            open,
            p,
            cx,
            move |this, cx| this.toggle_row(&fold, cx),
        )
        .track_focus(&handle)
        .w_full()
        .tooltip(move |w, cx| {
            bytebite_code_native::tooltip::Tooltip::new(command.clone()).build(w, cx)
        })
        .child(
            row()
                .flex_1()
                .gap(px(4.))
                .child(
                    row()
                        .w(px(16.))
                        .justify_center()
                        .flex_shrink_0()
                        .child(glyph),
                )
                .child(
                    row()
                        .flex_1()
                        .gap(px(8.))
                        .child(fold_row::lit(div().flex_shrink_0().child(verb), p))
                        .child(
                            div()
                                .min_w_0()
                                .truncate()
                                .text_color(fold_row::reading(p))
                                .child(label.clone()),
                        ),
                ),
        )
        .child(meta)
        .child(fold_row::chevron(open, p).when(visible, |s| s.opacity(1.)));
        let mut line = row()
            .w_full()
            .relative()
            .group("task-activity")
            .child(self.task_focus(task, button, cx));
        if let (Some((stop, _)), Some(turn), Some(item)) = (stop, &task.turn_id, &task.item_id) {
            let address = Address {
                epoch: h.control.epoch.clone(),
                session: session.clone(),
                turn: turn.clone(),
                item: item.clone(),
                task: task.id.clone(),
            };
            line = line.child(
                icon(
                    stop_id,
                    format!("Stop {}", task.label),
                    "stop-circle",
                    p,
                    cx,
                    move |this, _, cx| this.stop_task(&address, cx),
                )
                .absolute()
                .right(px(24.))
                .top(px(2.))
                .size(px(24.))
                .track_focus(&stop)
                .when(!swap, |s| s.opacity(0.))
                .group_hover("task-activity", |s| s.opacity(1.))
                .focus_visible(move |s| s.opacity(1.).bg(p.background)),
            );
        }
        let block = column().w_full().child(line);
        if open {
            let details = output::details(self, key, session, task, w, cx);
            block.child(fold_row::opened().pt(px(4.)).child(details))
        } else {
            block
        }
    }
}
