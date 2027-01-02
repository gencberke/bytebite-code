//! The subagents at work, on the top left corner of the composer. They stay
//! in sight while their lines are scrolled away, and one that ended stays
//! until the user sees it.
use super::super::conversation::{Standing, group_badge, standing};
use super::*;
use bytebite_code_contracts::TurnOrigin;
use bytebite_code_native::inspector::marks::{Badge, child_stack};
use std::collections::{HashMap, HashSet};

/// As many marks as the stack draws. The others are a count.
const STACKED: usize = 5;
/// As many children as a history keeps.
const HELD: usize = 500;
/// The notch stands where the tray does, clear of the round corner.
const INSET: f32 = 23.;
/// The part behind what follows. The 6px gap above that belongs to it too.
const BEHIND: f32 = 12.;
const GAP: f32 = 6.;

const UNREAD: &str = "Could not read the subagents. Open the list to try again.";
const STALE: &str = "Could not refresh. Last known state:";

/// The children that a Session has shown at work. What they are and how they
/// stand is read from its history.
#[derive(Default)]
struct Held {
    ids: Vec<String>,
    user_turn: Option<String>,
}

impl Held {
    /// Whether one that ended left.
    fn follow(&mut self, working: &[String], seen: bool, user_turn: Option<&str>) -> bool {
        let sent = match (self.user_turn.as_deref(), user_turn) {
            (Some(before), Some(now)) => before != now,
            _ => false,
        };
        if let Some(turn) = user_turn
            && self.user_turn.as_deref() != Some(turn)
        {
            self.user_turn = Some(turn.to_owned());
        }
        if self.ids == working {
            return false;
        }
        if seen || sent {
            let live: HashSet<_> = working.iter().collect();
            let left = self.ids.iter().any(|id| !live.contains(id));
            self.ids.clear();
            self.ids.extend_from_slice(working);
            return left;
        }
        let known: HashSet<_> = self.ids.iter().collect();
        let added: Vec<_> = working
            .iter()
            .filter(|id| !known.contains(id))
            .cloned()
            .collect();
        self.ids.extend(added);
        let over = self.ids.len().saturating_sub(HELD);
        self.ids.drain(..over);
        over > 0
    }
}

/// By Session, for the run of the app. A Session has an entry only while it
/// holds a child, and keeps it when its tab closes or its engine restarts.
#[derive(Default)]
struct Followed(HashMap<String, Held>);

impl gpui::Global for Followed {}

/// The working children and the held ones, in launch order. `position` knows
/// the children that are still the latest task of their Session.
fn on_notch<'a>(
    working: &'a [String],
    held: &'a [String],
    position: impl Fn(&str) -> Option<u32>,
) -> Vec<&'a str> {
    // The history already keeps the current working set in launch order.
    if held.is_empty() || working == held {
        return working.iter().map(String::as_str).collect();
    }
    let mut ids: Vec<_> = working
        .iter()
        .chain(held)
        .filter_map(|id| Some((position(id)?, id.as_str())))
        .collect();
    ids.sort_unstable();
    ids.dedup();
    ids.into_iter().map(|(_, id)| id).collect()
}

fn held<'a>(h: &History, cx: &'a App) -> &'a [String] {
    cx.try_global::<Followed>()
        .and_then(|followed| followed.0.get(&h.control.session_id))
        .map(|held| held.ids.as_slice())
        .unwrap_or_default()
}

fn shown<'a>(h: &'a History, cx: &'a App) -> Vec<&'a str> {
    on_notch(h.children_at_work(), held(h, cx), |id| {
        let child = h.child_line(id).filter(|_| h.current_child(id))?;
        Some(child.position)
    })
}

fn note(unread: bool, empty: bool) -> Option<&'static str> {
    unread.then_some(if empty { UNREAD } else { STALE })
}

/// "Title: state" of each child.
fn states(h: &History, ids: &[&str]) -> Vec<String> {
    ids.iter()
        .filter_map(|id| {
            let title = match h.child_line(id)?.title.as_str() {
                "" => "Subagent",
                title => title,
            };
            Some(format!("{title}: {}", standing(h, id)?.word))
        })
        .collect()
}

fn spoken(note: Option<&str>, states: &[String]) -> String {
    let mut label = "Subagents.".to_owned();
    let states = states.join(", ");
    for part in note.into_iter().chain([states.as_str()]) {
        if !part.is_empty() {
            label.push(' ');
            label.push_str(part);
        }
    }
    label
}

impl Conversation {
    /// Remembers who works, so that the notch can still say how it ended.
    /// `seen` while the Subagents tab of this Session is in front. Call it
    /// when the history, the panel or the shown tabs change, not in a frame.
    pub(in crate::desktop) fn follow_subagents(&mut self, seen: bool, cx: &mut ViewCx) {
        let Some(h) = &self.history else {
            return;
        };
        let working = h.children_at_work();
        if working.is_empty() && held(h, cx).is_empty() {
            return;
        }
        let turn = h.control.latest_turn.as_ref();
        let turn = turn.filter(|turn| turn.origin == TurnOrigin::User);
        let session = &h.control.session_id;
        let sessions = &mut cx.default_global::<Followed>().0;
        let held = sessions.entry(session.clone()).or_default();
        let left = held.follow(working, seen, turn.map(|turn| turn.id.as_str()));
        if held.ids.is_empty() {
            sessions.remove(session);
        }
        // A child that starts is drawn with the change that brought it.
        if left {
            cx.notify();
        }
    }

    /// Stands on the tray, or on the message frame without one. Whatever
    /// follows it covers its foot.
    pub(super) fn subagent_notch(&self, p: Palette, window: &Window, cx: &ViewCx) -> Option<Div> {
        let h = self.history.as_ref()?;
        let unread = h.children_unread();
        let ids = shown(h, cx);
        if ids.is_empty() && !unread {
            return None;
        }
        let badge = if unread {
            Badge::Neutral
        } else {
            let children: Vec<Standing> = ids.iter().filter_map(|id| standing(h, id)).collect();
            group_badge(&children)
        };
        let providers: Vec<_> = ids
            .iter()
            .take(STACKED)
            .map(|id| self.child_provider(h, id).to_owned())
            .collect();
        let more = ids.len().saturating_sub(STACKED);
        // The tooltip reads fresh titles on demand. Only accessibility needs
        // all the words on every frame of the composer.
        let label = if window.is_a11y_active() {
            SharedString::from(spoken(note(unread, ids.is_empty()), &states(h, &ids)))
        } else {
            SharedString::from("Subagents")
        };
        let colors = cx.global::<Appearance>().preferences.provider_colors;
        // The badge is cut out of the mark in the color below it.
        let surface = Palette {
            background: p.popover,
            ..p
        };
        let session = h.control.session_id.clone();
        let weak = cx.weak_entity();
        let button = action(
            format!("subagent-notch-{}", self.key),
            label,
            p,
            cx,
            move |this, w, cx| {
                if this.state(cx).covered()
                    || !this.visible_conversation(cx)
                    || this.modal_blocks_input(w, cx)
                    || this.session.as_ref() != Some(&session)
                {
                    return;
                }
                cx.emit(Event::Subagents(session.clone()));
            },
        )
        .h(px(24.))
        .px(px(8.))
        .gap(px(8.))
        .rounded_t(px(11.))
        .rounded_b(px(0.))
        .text_size(px((p.ui_size - 2.).max(10.)))
        .text_color(p.muted)
        .child(child_stack(&providers, badge, colors, surface))
        .children((more > 0).then(|| div().child(format!("+{more}"))))
        // The caret stays in the draft.
        .on_mouse_down(MouseButton::Left, |_, window, _| window.prevent_default())
        .tooltip(move |w, cx| {
            let tab = weak.clone();
            // A state can change under the pointer.
            Tooltip::element(move |_, cx| {
                let mut lines = column();
                if let Some(tab) = tab.upgrade()
                    && let Some(h) = &tab.read(cx).history
                {
                    let ids = shown(h, cx);
                    lines = lines
                        .children(note(h.children_unread(), ids.is_empty()))
                        .children(states(h, &ids).into_iter().map(|line| div().child(line)));
                }
                lines
            })
            .build(w, cx)
        });
        // Only the part in sight is the button. A press on the top edge of
        // the message frame must not reach it.
        Some(
            row().px(px(INSET)).mb(px(-BEHIND - GAP)).child(
                div()
                    .flex_none()
                    .rounded_t(px(12.))
                    .border_1()
                    .border_color(if p.dark {
                        gpui::transparent_black()
                    } else {
                        p.border
                    })
                    .bg(p.popover)
                    .pb(px(BEHIND))
                    .child(button),
            ),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::{HELD, Held, STALE, UNREAD, note, on_notch, spoken};
    use ::core::prelude::v1::test;

    fn ids(ids: &[&str]) -> Vec<String> {
        ids.iter().map(|id| id.to_string()).collect()
    }

    #[test]
    fn an_end_stays_until_it_is_seen_or_the_user_sends_the_next_message() {
        let mut held = Held::default();
        assert!(!held.follow(&ids(&["a", "b"]), false, Some("one")));
        assert!(!held.follow(&ids(&["b"]), false, Some("one")));
        // A Turn that the provider starts is not a message of the user.
        assert!(!held.follow(&ids(&["b"]), false, None));
        assert_eq!(held.ids, ["a", "b"]);
        assert!(held.follow(&ids(&["b"]), false, Some("two")));
        assert_eq!(held.ids, ["b"]);
        // The open list shows it at work, and then how it ended.
        assert!(!held.follow(&ids(&["b"]), true, Some("two")));
        assert!(!held.follow(&[], false, Some("two")));
        assert_eq!(held.ids, ["b"]);
        assert!(held.follow(&[], true, Some("two")));
        assert!(held.ids.is_empty());
    }

    #[test]
    fn a_wide_fan_out_keeps_the_newest() {
        let many: Vec<_> = (0..HELD + 2).map(|n| n.to_string()).collect();
        let mut held = Held::default();
        held.follow(&many[..HELD], false, None);
        assert!(held.follow(&many[HELD..], false, None));
        assert_eq!(held.ids, many[2..]);
    }

    #[test]
    fn children_stand_in_launch_order_without_a_superseded_task() {
        let position = |id: &str| match id {
            "first" => Some(1),
            "second" => Some(2),
            "third" => Some(3),
            _ => None,
        };
        let (working, held) = (ids(&["second"]), ids(&["third", "old", "second", "first"]));
        assert_eq!(
            on_notch(&working, &held, position),
            ["first", "second", "third"]
        );
    }

    #[test]
    fn a_failed_read_says_what_is_still_known() {
        let states = ids(&["Queue: running", "Docs: failed"]);
        let all = "Subagents. Queue: running, Docs: failed";
        assert_eq!(spoken(note(false, false), &states), all);
        let stale = format!("Subagents. {STALE} Queue: running, Docs: failed");
        assert_eq!(spoken(note(true, false), &states), stale);
        let unread = format!("Subagents. {UNREAD}");
        assert_eq!(spoken(note(true, true), &[]), unread);
    }
}

#[cfg(all(test, feature = "driver", target_os = "macos"))]
mod window {
    use super::{Followed, held, shown, standing};
    use crate::desktop::conversation::notices::states::item;
    use crate::desktop::test_window::{Shown, on_a_window};
    use ::core::prelude::v1::test;
    use bytebite_code_native::inspector::marks::Badge;
    use gpui::{
        AnyWindowHandle, Bounds, Focusable as _, MouseButton, MouseDownEvent, MouseMoveEvent,
        MouseUpEvent, Pixels, PlatformInput, Point, point, px,
    };
    use serde_json::json;

    fn child(shown: &mut Shown, state: &str) {
        let mut row = item("child", "subagent", "");
        row["position"] = json!(2);
        row["completed"] = json!(state != "running");
        row["subagent"] =
            json!({"state":state,"title":"Queue","startedAtMs":1.78e12,"provider":"codex"});
        shown.event(json!({"kind":"itemChanged","sessionId":"one","item":row}));
    }

    fn notch(view: &mut Shown) -> Vec<(String, Badge)> {
        view.read(|this, cx| {
            let h = this.tabs[&this.state(cx).active].read(cx).history.as_ref();
            let h = h.unwrap();
            let ids = shown(h, cx).into_iter();
            ids.map(|id| (id.to_owned(), standing(h, id).unwrap().badge))
                .collect()
        })
    }

    fn press(shown: &mut Shown, position: Point<Pixels>) {
        let events = [
            PlatformInput::MouseMove(MouseMoveEvent {
                position,
                ..Default::default()
            }),
            PlatformInput::MouseDown(MouseDownEvent {
                button: MouseButton::Left,
                position,
                click_count: 1,
                ..Default::default()
            }),
            PlatformInput::MouseUp(MouseUpEvent {
                button: MouseButton::Left,
                position,
                click_count: 1,
                ..Default::default()
            }),
        ];
        for event in events {
            AnyWindowHandle::from(shown.window)
                .update(&mut shown.cx, |_, window, cx| {
                    window.dispatch_event(event, cx);
                })
                .unwrap();
        }
        shown.settle();
    }

    fn opened(shown: &mut Shown) -> bool {
        shown.read(|this, cx| {
            this.show_inspector && this.inspector.read(cx).shown_subagents() == Some("one")
        })
    }

    #[test]
    fn a_press_on_the_notch_opens_the_subagents_and_clears_the_one_that_ended() {
        let name = "desktop::composer::subagent_notch::window::a_press_on_the_notch_opens_the_subagents_and_clears_the_one_that_ended";
        on_a_window(name, |view| {
            view.work(4_000_000_000_000);
            assert!(!view.read(|_, cx| cx.has_global::<Followed>()));
            view.act(|this, window, cx| this.focus_editor(window, cx));
            let focused = |view: &mut Shown| {
                let tab = view.read(|this, cx| this.tabs[&this.state(cx).active].clone());
                AnyWindowHandle::from(view.window)
                    .update(&mut view.cx, |_, window, cx| {
                        let field = tab.read(cx).writing_field().focus_handle(cx);
                        field.is_focused(window)
                    })
                    .unwrap()
            };
            child(view, "running");
            assert_eq!(notch(view), [("child".to_owned(), Badge::Running)]);
            child(view, "completed");
            assert_eq!(notch(view), [("child".to_owned(), Badge::Done)]);
            assert!(focused(view), "a child took the caret");

            // Down from the end of the transcript, along the notch.
            let area: Bounds<Pixels> = view.read(|this, cx| {
                let tab = this.tabs[&this.state(cx).active].read(cx);
                tab.list.viewport_bounds()
            });
            // The column is centered, 12px wider on each side than the text.
            let width = area
                .size
                .width
                .min(px(crate::desktop::conversation::COLUMN + 24.));
            let x = area.center().x - width / 2. + px(12. + super::INSET + 16.);
            let found = (0..16).any(|step| {
                press(view, point(x, area.bottom() + px(3. * step as f32)));
                opened(view)
            });
            assert!(found, "no notch above the message frame");
            assert!(notch(view).is_empty());
            let cleared = view.read(|this, cx| {
                let tab = this.tabs[&this.state(cx).active].read(cx);
                held(tab.history.as_ref().unwrap(), cx).is_empty()
            });
            assert!(cleared);
        });
    }
}
