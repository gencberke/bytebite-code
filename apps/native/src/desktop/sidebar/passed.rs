//! What the reader scrolled past in Activity. Needs you, Working and Done stand at the top of
//! the list, so a small pill over it keeps their marks and counts once their last card is gone.
//! Pressing one goes back to its section. It opens and reads no Session.
use super::*;
use bytebite_code_native::{motion, theme, tooltip::Tooltip};

const TRACKED: [&str; 3] = ["activity:needs-you", "activity:working", "activity:done"];

/// The tracked headings with nothing left in view, for the row at the top of the list.
fn passed(rows: &[Row], top: usize) -> Vec<usize> {
    let heading = |row: &Row| matches!(row, Row::Heading { .. });
    (0..top.min(rows.len()))
        .filter(
            |&at| matches!(&rows[at], Row::Heading { key, .. } if TRACKED.contains(&key.as_str())),
        )
        .filter(|&at| {
            let members = rows[at + 1..].iter().take_while(|row| !heading(row));
            at + 1 + members.count() <= top
        })
        .collect()
}

fn offset(list: &ListState) -> Pixels {
    -list.scroll_px_offset_for_scrollbar().y
}

/// Moves the top of the list towards `row`, leaving `rest` of the way.
fn approach(list: &ListState, row: usize, rest: f32) {
    let (top, from) = (list.logical_scroll_top(), offset(list));
    list.scroll_to(ListOffset {
        item_ix: row,
        offset_in_item: px(0.),
    });
    if rest > 0. {
        let way = from - offset(list);
        list.scroll_to(top);
        list.scroll_by(-way * (1. - rest));
    }
}

/// The list on its way to a section. Any other scroll ends it where it is.
pub(super) struct Glide {
    key: String,
    started: std::time::Instant,
    /// How much of the way was left in the last frame, and where the list was.
    rest: f32,
    at: ListOffset,
}

impl SessionRows {
    /// Takes the next step of a glide, before the rows are laid out.
    pub(super) fn glide(&mut self, list: &ListState, window: &mut Window, cx: &mut App) {
        let Some(mut glide) = self.glide.take() else {
            return;
        };
        if list.logical_scroll_top() != glide.at {
            return;
        }
        let row = self.sidebar.read_with(cx, |view, _| {
            (view.sidebar_rows.iter())
                .position(|row| matches!(row, Row::Heading { key, .. } if *key == glide.key))
        });
        let Ok(Some(row)) = row else {
            return;
        };
        let whole = theme::MOTION_SLOW_MS as f32 / 1000.;
        let time = glide.started.elapsed().as_secs_f32() / whole;
        let still = theme::motion_reduced(Palette::current(cx).motion, cx.reduce_motion());
        if still || time >= 1. {
            return approach(list, row, 0.);
        }
        let rest = 1. - motion::ease_out(time);
        approach(list, row, (rest / glide.rest).clamp(0., 1.));
        glide.rest = rest.max(f32::EPSILON);
        glide.at = list.logical_scroll_top();
        self.glide = Some(glide);
        window.request_animation_frame();
    }
}

impl Sidebar {
    /// Goes back to a section, which opens when it was folded.
    fn return_to(&mut self, key: &str, cx: &mut Cx) {
        if self.collapsed.remove(key) {
            self.rebuild_sidebar(cx);
            cx.notify();
        }
        let glide = Glide {
            key: key.to_owned(),
            started: std::time::Instant::now(),
            rest: 1.,
            at: self.sidebar_list.logical_scroll_top(),
        };
        self.session_rows.update(cx, |rows, cx| {
            rows.glide = Some(glide);
            cx.notify();
        });
    }

    /// The section's own mark. Needs you lists the most pressing Session first and shows its mark.
    fn section_mark(&self, heading: usize, key: &str, p: Palette, cx: &App) -> Option<Indicator> {
        let state = match key {
            "activity:working" => SessionState::Working,
            "activity:done" => SessionState::Done,
            _ => {
                let first = match self.sidebar_rows.get(heading + 1) {
                    Some(Row::Session {
                        source,
                        index,
                        background,
                        ..
                    }) => {
                        let owner = self.sidebar_state.computers.source(*source);
                        let snapshot = match (*source, owner) {
                            (0, _) => Some(&self.services.model.read(cx).snapshot),
                            (_, owner) => owner.map(|owner| &owner.snapshot),
                        };
                        snapshot
                            .and_then(|snapshot| snapshot.sessions.get(*index))
                            .map(|session| session_state(session, *background))
                    }
                    _ => None,
                };
                first
                    .filter(|state| *state != SessionState::Idle)
                    .unwrap_or(SessionState::NeedsApproval)
            }
        };
        Indicator::for_state(state, None, p)
    }

    pub(super) fn draw_passed(&self, cx: &mut Cx) -> Option<AnyElement> {
        if !self.activity {
            return None;
        }
        let top = self.sidebar_list.logical_scroll_top().item_ix;
        let passed = passed(&self.sidebar_rows, top);
        if passed.is_empty() {
            return None;
        }
        let p = sidebar_palette(Palette::current(cx));
        let entries: Vec<_> = (passed.into_iter())
            .filter_map(|at| {
                let Row::Heading {
                    key, title, count, ..
                } = &self.sidebar_rows[at]
                else {
                    return None;
                };
                let name = SharedString::from(format!("{title}, {count}"));
                let section = key.clone();
                Some(
                    action(
                        format!("passed-{key}"),
                        format!("Show {name}"),
                        p,
                        cx,
                        move |this, _, cx| this.return_to(&section, cx),
                    )
                    .h(px(22.))
                    .px(px(6.))
                    .gap(px(4.))
                    .rounded_full()
                    // It goes once the list is back, so the text field keeps the focus.
                    .on_mouse_down(MouseButton::Left, |_, window, _| window.prevent_default())
                    .tooltip(move |w, cx| Tooltip::new(name.clone()).build(w, cx))
                    .children(self.section_mark(at, key, p, cx).map(Indicator::render))
                    .child(caption(count.to_string(), p).text_color(p.foreground)),
                )
            })
            .collect();
        let pill = row()
            .p(px(1.))
            .rounded_full()
            .bg(p.popover)
            .border_1()
            .border_color(p.border)
            .shadow(p.floating_shadow())
            // The cards under it take no press or hover. The wheel still moves the list.
            .block_mouse_except_scroll()
            .children(entries);
        Some(
            div()
                .absolute()
                .top(px(2.))
                .left_0()
                .right(px(8.))
                .flex()
                .justify_center()
                .child(motion::floating(
                    "passed-sections",
                    pill,
                    true,
                    p.motion,
                    cx,
                ))
                .into_any_element(),
        )
    }
}

#[cfg(test)]
mod tests;
