//! A short window of absolute Turn positions, independent of the resident history page.
use super::*;
use bytebite_code_contracts::HistoryWindow;

/// At most this many Turns have a mark.
const MARKS: f32 = 9.;

pub(super) fn has_marks(history: &History) -> bool {
    !history.turns.is_empty()
        && history
            .control
            .latest_turn
            .as_ref()
            .is_some_and(|turn| turn.position > 0)
}

fn positions(current: u32, last: u32) -> std::ops::RangeInclusive<u32> {
    let first = current.saturating_sub(4).min(last.saturating_sub(8));
    first..=first.saturating_add(8).min(last)
}

struct Jump {
    from: u64,
    latest: bool,
}

#[derive(Default)]
pub(in crate::desktop) struct State {
    pending: Option<Jump>,
    pub(super) task: Option<super::background::Origin>,
    chosen: Option<u32>,
    scrolling: Option<(Instant, Task<()>)>,
}

impl State {
    pub(in crate::desktop) fn begin(&mut self, jump: Option<(u64, &loading::Destination)>) {
        *self = Self {
            pending: jump.map(|(from, target)| Jump {
                from,
                latest: matches!(target, loading::Destination::Latest),
            }),
            ..Self::default()
        };
    }

    fn seeking_latest(&self) -> bool {
        self.pending.as_ref().is_some_and(|jump| jump.latest)
    }

    pub(in crate::desktop) fn choose(&mut self, position: u32) {
        self.chosen = Some(position);
    }
}

fn current(tab: &Conversation, history: &History, last: u32) -> u32 {
    if let Some(position) = tab.conversation.navigator.chosen {
        return position.min(last);
    }
    if !history.has_newer && tab.list.is_following_tail() {
        return history
            .turns
            .last()
            .map_or(last, |turn| turn.position.min(last));
    }
    let viewport = tab.list.viewport_bounds();
    let line = viewport.top() + viewport.size.height / 4.;
    let mut index = tab
        .list
        .logical_scroll_top()
        .item_ix
        .min(history.turns.len() - 1);
    while index + 1 < history.turns.len()
        && tab
            .list
            .bounds_for_item(index + 1)
            .is_some_and(|b| b.top() <= line)
    {
        index += 1;
    }
    history.turns[index].position.min(last)
}

#[derive(Clone)]
pub(in crate::desktop) struct Destination {
    session: String,
    epoch: String,
    pub(in crate::desktop) position: u32,
    id: Option<String>,
}

impl Destination {
    pub(super) fn at(h: &History, position: u32) -> Self {
        Self {
            session: h.control.session_id.clone(),
            epoch: h.control.epoch.clone(),
            position,
            id: h
                .turns
                .iter()
                .find(|t| t.position == position)
                .map(|t| t.id.clone()),
        }
    }

    #[cfg(all(test, feature = "driver", target_os = "macos"))]
    pub(super) fn of(h: &History, turn: &TurnOverview) -> Self {
        Self {
            session: h.control.session_id.clone(),
            epoch: h.control.epoch.clone(),
            position: turn.position,
            id: Some(turn.id.clone()),
        }
    }

    fn matches(&self, turn: &TurnOverview) -> bool {
        turn.position == self.position
            && turn.session_id == self.session
            && self.id.as_ref().is_none_or(|id| *id == turn.id)
    }

    fn same_session(&self, h: &History) -> bool {
        h.control.session_id == self.session
            && h.control.summary.id == self.session
            && h.control.epoch == self.epoch
            && h.control.latest_turn.as_ref().is_some_and(|last| {
                last.session_id == self.session && last.position >= self.position
            })
    }

    pub(in crate::desktop) fn accepts(&self, h: &History) -> bool {
        self.same_session(h) && h.turns.iter().any(|t| self.matches(t))
    }

    pub(in crate::desktop) fn valid(&self, tab: &Conversation, generation: u64, cx: &App) -> bool {
        !tab.state(cx).covered()
            && tab.visible_conversation(cx)
            && tab.services.model.read(cx).snapshot.epoch == self.epoch
            // The live list does not hold what an archive shows.
            && (tab.archive.is_some()
                || tab.summary(cx).is_some_and(|row| {
                    row.id == self.session
                        && row.archive.is_none()
                        && row.side_chat_expires_at_ms.is_none()
                }))
            && (tab.generation == generation
                && tab.session.as_ref() == Some(&self.session)
                && (tab.opening.is_none() || tab.conversation.navigator.pending.is_some())
                && tab.history.as_ref().is_some_and(|h| {
                    h.control.summary.archive.is_some() == tab.archive.is_some()
                        && self.same_session(h)
                }))
    }
}

struct Preview {
    id: String,
    prompt: String,
    reply: String,
}

// Expanded messages can be megabytes long. Bound even whitespace scanning
// before trimming or copying text for the nine accessible names.
fn excerpt(text: &str) -> Option<String> {
    const LIMIT: usize = 160;
    let end = text.char_indices().nth(LIMIT).map(|(at, _)| at);
    let prefix = text[..end.unwrap_or(text.len())].trim();
    if prefix.is_empty() {
        return None;
    }
    let mut short = String::with_capacity(prefix.len() + 3);
    for word in prefix.split_whitespace() {
        if !short.is_empty() {
            short.push(' ');
        }
        short.push_str(word);
    }
    if end.is_some() {
        if short.chars().count() == LIMIT {
            short.pop();
            // Prefer whole words, but keep a useful prefix of long paths and code.
            if let Some((head, tail)) = short.rsplit_once(' ')
                && tail.chars().count() < 32
            {
                short.truncate(head.len());
            }
        }
        short.push('…');
    }
    Some(short)
}

fn prompt(turn: &TurnOverview) -> String {
    let user = turn.user_message.as_ref();
    user.and_then(|m| m.child_request.as_ref())
        .map(|c| c.task_title.as_str())
        .filter(|s| !s.is_empty())
        .or_else(|| {
            user.map(|m| m.text.preview.as_str())
                .filter(|s| !s.is_empty())
        })
        .or_else(|| {
            turn.opening_notice
                .as_ref()
                .map(|m| m.text.preview.as_str())
        })
        .and_then(excerpt)
        .unwrap_or_else(|| {
            if user
                .and_then(|m| m.attachments.as_ref())
                .is_some_and(|a| !a.is_empty())
            {
                "Attachment".into()
            } else {
                "Turn".into()
            }
        })
}

fn reply(turn: &TurnOverview) -> String {
    turn.final_assistant_message
        .as_ref()
        .map(|m| m.text.preview.as_str())
        .filter(|s| !s.is_empty())
        .or_else(|| turn.error.as_ref().map(|e| e.preview.as_str()))
        .and_then(excerpt)
        .unwrap_or_else(|| {
            match turn.status {
                TurnStatus::Working => "Working…",
                TurnStatus::Stopping => "Stopping…",
                TurnStatus::Completed => "Completed",
                TurnStatus::Interrupted => "Interrupted",
                TurnStatus::Failed => "Failed",
            }
            .into()
        })
}

fn preview(turn: &TurnOverview) -> Preview {
    Preview {
        id: turn.id.clone(),
        prompt: prompt(turn),
        reply: reply(turn),
    }
}

fn turn_label(position: u32, prompt: Option<&str>, active: bool) -> String {
    let mut label = format!("Turn {}", u64::from(position) + 1);
    if let Some(text) = prompt {
        label.push_str(": ");
        label.push_str(text);
    }
    if active {
        label.push_str(", current turn");
    }
    label
}

// A mounted mark keeps its preview while either input still points to it.
#[derive(Default)]
struct Hover {
    pointer: bool,
    keyboard: bool,
    job: Option<Task<()>>,
    open: bool,
    result: Option<Option<Preview>>,
}

impl Conversation {
    // A jump invalidates history reads immediately, but until it finishes
    // the preceding frame still scrolls this same resident page.
    pub(super) fn scrolls_resident_page(&self, generation: u64) -> bool {
        self.generation == generation
            || (self
                .conversation
                .navigator
                .pending
                .as_ref()
                .is_some_and(|jump| jump.from == generation)
                && self.history.is_some())
    }

    pub(super) fn cancel_turn_jump(&mut self) -> bool {
        // Only scrolling a resident page can cancel a jump. A queued jump
        // can still own the first transcript read when the list is empty.
        if self.conversation.navigator.pending.is_none() || self.history.is_none() {
            return false;
        }
        // The resident history also receives every event during a jump.
        self.cancel_loading();
        true
    }

    pub(in crate::desktop) fn timeline(cx: &ViewCx) -> ListState {
        let list = ListState::new(0, ListAlignment::Top, px(680.));
        // A long reply is parsed in the background. Its empty first layout
        // must not pull in earlier Turns or move the reader.
        let rows = cx.weak_entity();
        list.set_item_measurement_readiness(move |index, cx| {
            rows.upgrade()
                .is_none_or(|tab| tab.read(cx).measured(index, cx))
        });
        let weak = cx.weak_entity();
        list.set_scroll_handler(move |event, window, cx| {
            let weak = weak.clone();
            let moved = event.moved;
            let up = event.toward_start;
            window.defer(cx, move |window, cx| {
                let _ = weak.update(cx, |tab, cx| {
                    // Momentum pushing against the loaded end agrees with an
                    // outstanding jump to latest. A reversal still cancels it.
                    if !moved && !up && tab.conversation.navigator.seeking_latest() {
                        return;
                    }
                    if moved || tab.conversation.navigator.pending.is_some() {
                        tab.reader_scrolled(window, cx);
                    } else if !up
                        && !tab.list.is_following_tail()
                        && tab.list.is_scrolled_to_end() == Some(true)
                        && tab.history.as_ref().is_some_and(|h| {
                            !h.needs_latest_read(tab.services.submissions.read(cx).online)
                        })
                    {
                        // An explicit Turn jump can end exactly at the bottom
                        // in Normal mode. A downward step there resumes live.
                        tab.reader_scrolled(window, cx);
                        tab.list.set_follow_mode(FollowMode::Tail);
                        App::notify(cx, tab.body.entity_id());
                    }
                    if up {
                        tab.near_older_edge(window, cx);
                    } else {
                        tab.near_newer_edge(window, cx);
                    }
                    if moved {
                        cx.emit(Event::Prune);
                    }
                });
            });
        });
        list
    }
    fn reader_scrolled(&mut self, window: &Window, cx: &mut ViewCx) {
        self.yield_find(cx);
        self.conversation.navigator.task = None;
        if self.cancel_turn_jump() {
            cx.emit(Event::Changed);
        }
        let Some(h) = self.history.as_ref().filter(|h| !h.turns.is_empty()) else {
            return;
        };
        // Search and explicit jumps hold a position in Normal mode. Once the
        // reader scrolls again, the actual live edge can resume following.
        if h.needs_latest_read(self.services.submissions.read(cx).online) {
            self.list.set_follow_mode(FollowMode::Normal);
        } else {
            self.list.follow_tail_on_return();
        }
        let Some(last) = h.control.latest_turn.as_ref().filter(|t| t.position > 0) else {
            return;
        };
        let frozen = current(self, h, last.position);
        let state = &mut self.conversation.navigator;
        state.choose(frozen);
        // A trackpad can deliver several deltas in one frame. Keep one timer
        // for the gesture and move its deadline with the last delta.
        let deadline = cx.background_executor().now() + Duration::from_millis(140);
        if let Some((due, _)) = &mut state.scrolling {
            *due = deadline;
            return;
        }
        let scrolling = cx.spawn_in(window, async move |this, cx| {
            let mut due = deadline;
            loop {
                let wait = due.saturating_duration_since(cx.background_executor().now());
                cx.background_executor().timer(wait).await;
                let next = this.update_in(cx, |this, _, cx| {
                    let state = &mut this.conversation.navigator;
                    let end = state.scrolling.as_ref()?.0;
                    if end > cx.background_executor().now() {
                        return Some(end);
                    }
                    state.scrolling = None;
                    let chosen = state.chosen.take();
                    if let Some(h) = this.history.as_ref().filter(|h| !h.turns.is_empty())
                        && let Some(last) = &h.control.latest_turn
                        && chosen != Some(current(this, h, last.position))
                    {
                        App::notify(cx, this.body.entity_id());
                    }
                    None
                });
                let Ok(Some(end)) = next else { break };
                due = end;
            }
        });
        state.scrolling = Some((deadline, scrolling));
    }

    pub(super) fn scroll_marks(
        &mut self,
        generation: u64,
        delta: Pixels,
        window: &Window,
        cx: &mut ViewCx,
    ) {
        if self.state(cx).covered() || !self.visible_conversation(cx) || delta == px(0.) {
            return;
        }
        if !self.scrolls_resident_page(generation) {
            return;
        }
        let left = (self.list.max_offset_for_scrollbar().y
            + self.list.scroll_px_offset_for_scrollbar().y)
            .max(px(0.));
        if delta > px(0.) && self.conversation.navigator.seeking_latest() && left == px(0.) {
            return;
        }
        if delta > px(0.) && self.history.as_ref().is_some_and(|h| h.has_newer) {
            // A page can arrive before paint. Never carry an overshoot
            // beyond the resident edge into unseen messages.
            if left == px(0.) {
                self.near_newer_edge(window, cx);
                return;
            }
            self.reader_scrolled(window, cx);
            self.list.scroll_by(delta.min(left));
        } else {
            self.reader_scrolled(window, cx);
            self.list.scroll_by(delta);
        }
        if delta < px(0.) {
            self.near_older_edge(window, cx);
        } else {
            self.near_newer_edge(window, cx);
        }
        cx.emit(Event::Prune);
        App::notify(cx, self.body.entity_id());
    }

    pub(super) fn navigate_turn(
        &mut self,
        generation: u64,
        target: Destination,
        window: &mut Window,
        cx: &mut ViewCx,
    ) {
        if !target.valid(self, generation, cx) || !self.can_leave_selection(cx) {
            return;
        }
        let history = self.history.as_ref().unwrap();
        if let Some(index) = history
            .turns
            .iter()
            .position(|t| t.position == target.position)
        {
            if !target.matches(&history.turns[index]) {
                return;
            }
            self.cancel_turn_jump();
            self.conversation.navigator.begin(None);
            self.conversation.navigator.choose(target.position);
            self.list.set_follow_mode(FollowMode::Normal);
            self.list.scroll_to(ListOffset {
                item_ix: index,
                offset_in_item: px(0.),
            });
            self.dismiss_selection(cx);
            cx.notify();
        } else {
            self.load_destination(loading::Destination::Turn(target), window, cx);
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn preview_mark(
        &self,
        generation: u64,
        target: Destination,
        state: &Entity<Hover>,
        keyboard: bool,
        present: bool,
        window: &Window,
        cx: &mut ViewCx,
    ) {
        let start = state.update(cx, |s, cx| {
            if keyboard {
                s.keyboard = present;
                cx.notify();
            } else {
                s.pointer = present;
            }
            if !s.pointer && !s.keyboard {
                *s = Hover::default();
                cx.notify();
                return false;
            }
            s.job.is_none()
        });
        if start {
            self.hover_turn(generation, target, state, window, cx);
        }
    }

    fn hover_turn(
        &self,
        generation: u64,
        target: Destination,
        state: &Entity<Hover>,
        window: &Window,
        cx: &mut ViewCx,
    ) {
        let weak = state.downgrade();
        let job = cx.spawn_in(window, async move |this, cx| {
            cx.background_executor()
                .timer(Duration::from_millis(80))
                .await;
            let engine = this.update_in(cx, |this, _, cx| {
                let state = weak.upgrade()?;
                if !target.valid(this, generation, cx) {
                    return None;
                }
                state.update(cx, |s, cx| {
                    s.open = true;
                    cx.notify();
                });
                target.id.is_none().then(|| this.workspace.clone())
            });
            let Ok(Some(engine)) = engine else { return };
            let request = target.clone();
            let result = tokio::task::spawn_blocking(move || {
                let mut page = engine
                    .read_session_history(
                        &request.session,
                        HistoryWindow::AtTurn {
                            position: request.position,
                        },
                    )
                    .ok()?;
                if page.session_id != request.session
                    || page.epoch != request.epoch
                    || page.parent_id.is_some()
                    || page.entries.len() != 1
                {
                    return None;
                }
                let turn = page.entries.pop()?;
                request.matches(&turn).then(|| preview(&turn))
            })
            .await
            .ok()
            .flatten();
            let _ = this.update_in(cx, |this, _, cx| {
                if let Some(state) = weak.upgrade()
                    && target.valid(this, generation, cx)
                {
                    state.update(cx, |s, cx| {
                        s.result = Some(result);
                        cx.notify();
                    });
                }
            });
        });
        state.update(cx, |s, _| s.job = Some(job));
    }

    pub(super) fn turn_navigator(
        &self,
        h: &History,
        width: f32,
        window: &mut Window,
        cx: &mut ViewCx,
    ) -> Option<Div> {
        let key = self.key;
        let last = h.control.latest_turn.as_ref()?.position;
        if !has_marks(h) {
            return None;
        }

        let generation = self.generation;
        let reading = current(self, h, last);
        let left = ((width - column_limit(cx)) / 2. - 48.).max(0.);
        // Centered on the whole conversation with its composer, which both end
        // at the window's foot. So a composer that grows does not move the marks,
        // until it would cover them.
        let list = self.list.viewport_bounds();
        let top = if list.size.height > px(0.) {
            list.top()
        } else {
            px(chrome::BAR)
        };
        let room = px(MARKS * 16.);
        let above = ((window.viewport_size().height - top - room) / 2.).max(px(0.));
        let p = Palette {
            hover: transparent_black(),
            ..Palette::current(cx)
        };
        let mut marks = column()
            .id(format!("turn-nav-{key}"))
            .role(Role::Group)
            .aria_label("Conversation turns")
            .on_scroll(cx.listener(move |this, e: &ScrollEvent, w, cx| {
                cx.stop_propagation();
                this.scroll_marks(generation, -e.delta.pixel_delta(px(16.)).y, w, cx);
            }))
            .on_key_down(cx.listener(move |this, event: &KeyDownEvent, w, cx| {
                if event.keystroke.modifiers.modified() {
                    return;
                }

                let delta = match event.keystroke.key.as_str() {
                    "up" => px(-40.),
                    "down" => px(40.),
                    "pageup" => -this.list.viewport_bounds().size.height,
                    "pagedown" => this.list.viewport_bounds().size.height,
                    _ => return,
                };
                cx.stop_propagation();
                this.scroll_marks(generation, delta, w, cx);
            }));
        let mut tip = None;
        let range = positions(reading, last);
        let center = i64::from(*range.start()) + i64::from(*range.end());
        for position in range {
            let id = format!("turn-mark-{key}-{generation}-{position}");
            let state = window.use_keyed_state(format!("hover-{id}"), cx, |_, _| Hover::default());
            let tab = cx.weak_entity();
            let focus = window.use_keyed_state(format!("focus-{id}"), cx, |w, context| {
                let handle = context.focus_handle().tab_stop(true);
                let watch = |present: bool, w: &mut Window, context: &mut App| {
                    let owner = tab.clone();
                    let weak = state.downgrade();
                    let change = move |w: &mut Window, cx: &mut App| {
                        if present && !w.last_input_was_keyboard() {
                            return;
                        }
                        let Some(state) = weak.upgrade() else { return };
                        let _ = owner.update(cx, |this, cx| {
                            let Some(history) = this.history.as_ref() else {
                                return;
                            };
                            let target = Destination::at(history, position);
                            this.preview_mark(generation, target, &state, true, present, w, cx);
                        });
                    };
                    if present {
                        w.on_focus_in(&handle, context, change)
                    } else {
                        w.on_focus_out(&handle, context, move |_, w, cx| change(w, cx))
                    }
                };
                let enter = watch(true, w, context);
                let leave = watch(false, w, context);
                (handle, enter, leave)
            });
            let handle = &focus.read(cx).0;
            let hover = state.read(cx);
            let resident = h
                .turns
                .iter()
                .find(|t| t.position == position && t.session_id == h.control.session_id);
            let cached = hover.result.as_ref().and_then(Option::as_ref);
            let resident_prompt = resident.map(prompt);
            let title = resident_prompt
                .as_deref()
                .or_else(|| cached.map(|e| e.prompt.as_str()));
            let target = Destination {
                session: h.control.session_id.clone(),
                epoch: h.control.epoch.clone(),
                position,
                id: resident
                    .map(|t| t.id.clone())
                    .or_else(|| cached.map(|e| e.id.clone())),
            };
            let active = position == reading;
            let label = turn_label(position, title, active);
            if hover.open && target.valid(self, generation, cx) {
                let prompt = title
                    .map(str::to_owned)
                    .unwrap_or_else(|| turn_label(position, None, false));
                let reply = resident
                    .map(reply)
                    .or_else(|| cached.map(|e| e.reply.clone()))
                    .unwrap_or_else(|| {
                        if hover.result.is_some() {
                            "Could not load this turn.".into()
                        } else {
                            "Loading…".into()
                        }
                    });
                tip = Some(
                    column()
                        .absolute()
                        .left(px(44.))
                        .mt(px((2 * i64::from(position) - center) as f32 * 16.))
                        .w(px((width - left - 52.).clamp(0., 320.)))
                        .bg(p.popover)
                        .rounded(px(12.))
                        .p(px(12.))
                        .shadow_md()
                        .gap(px(4.))
                        .text_size(px(p.ui_size))
                        .line_height(relative(20. / 14.))
                        .text_color(p.foreground)
                        .child(
                            div()
                                .line_clamp(2)
                                .font_weight(FontWeight::MEDIUM)
                                .child(prompt),
                        )
                        .child(div().line_clamp(3).text_color(p.muted).child(reply)),
                );
            }
            let keyboard = hover.keyboard;
            let click = target.clone();
            marks = marks.child(
                action(id, label, p, cx, move |this, w, cx| {
                    this.navigate_turn(generation, click.clone(), w, cx)
                })
                .track_focus(handle)
                .group("turn-mark")
                .h(px(16.))
                .w(px(40.))
                .justify_center()
                .on_hover(cx.listener(move |this, hovered: &bool, w, cx| {
                    this.preview_mark(generation, target.clone(), &state, false, *hovered, w, cx);
                }))
                .child(
                    div()
                        .h(px(2.))
                        .rounded_full()
                        .w(px(if active { 16. } else { 12. }))
                        .bg(p.foreground.opacity(if active {
                            1.
                        } else if keyboard {
                            0.6
                        } else {
                            0.3
                        }))
                        .when(!active, |d| {
                            d.group_hover("turn-mark", move |s| s.bg(p.foreground.opacity(0.6)))
                        }),
                ),
            );
        }
        Some(
            column()
                .absolute()
                .left(px(left))
                .top_0()
                .bottom_0()
                .w(px(40.))
                .child(div().h(above).min_h_0().flex_shrink_1())
                .child(
                    column()
                        .relative()
                        .h(room)
                        .flex_shrink_0()
                        .justify_center()
                        .child(marks)
                        .children(tip),
                ),
        )
    }
}
#[cfg(test)]
mod tests {
    use super::{Destination, TurnOverview, excerpt, positions, preview, turn_label};
    use serde_json::json;

    #[test]
    fn marks_follow_absolute_positions_at_both_edges_of_a_paged_conversation() {
        assert_eq!(positions(1, 1), 0..=1);
        assert_eq!(positions(1, 120), 0..=8);
        assert_eq!(positions(60, 120), 56..=64);
        assert_eq!(positions(119, 120), 112..=120);
        assert_eq!(positions(u32::MAX, u32::MAX).count(), 9);
    }

    #[test]
    fn long_unicode_names_keep_the_turn_number_and_current_location() {
        let question = format!("  What\n  about  {}", "🦊".repeat(524_288));
        let title = excerpt(&question).unwrap();
        assert!(title.starts_with("What about 🦊"));
        assert!(title.ends_with('…'));
        assert!(title.chars().count() <= 160);
        assert_eq!(
            turn_label(41, Some(&title), true),
            format!("Turn 42: {title}, current turn")
        );
        assert_eq!(turn_label(41, None, false), "Turn 42");
        assert_eq!(excerpt(&"界".repeat(160)), Some("界".repeat(160)));
        let words = format!("{} example nextword", "界".repeat(150));
        assert_eq!(
            excerpt(&words),
            Some(format!("{} example…", "界".repeat(150)))
        );
    }

    #[test]
    fn a_previewed_destination_rejects_replacements_at_the_same_ordinal() {
        let field = json!({"preview":"test","complete":true,"byteLength":"4","textRef":{"id":"field","revision":"1"}});
        let mut turn: TurnOverview = serde_json::from_value(json!({
            "id":"expected","sessionId":"first","position":12,
            "origin":"user","status":"failed","startedAtMs":1,
            "modelProvider":field,"modelId":field,"runtimeMode":field,
            "itemCount":1,"requestCount":0,"noticeCount":0,"planCount":0,
            "hasUnfinishedContent":false,"hasUnfinishedMessageContent":false,
            "userMessage":{"id":"message","sessionId":"first","turnId":"expected",
              "position":0,"kind":"userMessage","createdAtMs":1,"completed":true,"text":field}
        }))
        .unwrap();
        let shared_prefix = "界".repeat(200);
        turn.id = format!("{shared_prefix}-original");
        let shown = preview(&turn);
        assert_eq!(shown.prompt, "test");
        assert_eq!(shown.reply, "Failed");
        let target = Destination {
            session: "first".into(),
            epoch: "engine".into(),
            position: 12,
            id: Some(shown.id),
        };
        assert!(target.matches(&turn));
        turn.session_id = "second".into();
        assert!(!target.matches(&turn));
        turn.session_id = "first".into();
        turn.id = format!("{shared_prefix}-replacement");
        assert!(!target.matches(&turn));
    }
}
