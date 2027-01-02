//! One transient preview per mounted Session list. The row owns the focus
//! subscription. The list owns the read and paints outside its scroll clip.
use super::{
    Indicator, age_with_deadline,
    state::{BackgroundWork, SessionState, session_state},
};
use crate::{remote::Peer, theme::Palette};
use bytebite_code_contracts::{SessionSummary, TurnStatus};
use bytebite_code_native_client::session_preview::{Excerpt, Request};
use gpui::{prelude::*, *};
use gpui_component::WindowExt;
use std::{cell::Cell, rc::Rc, time::Duration};

pub struct Key {
    /// Location is a lookup hint. Focus follows a Session when the list reorders.
    pub slot: Cell<usize>,
    pub session: String,
    pub epoch: String,
    pub peer: Option<Peer>,
    pub activity: bool,
}

pub struct Row<'a> {
    pub session: &'a SessionSummary,
    pub background: BackgroundWork,
    pub sequence: u32,
    pub palette: Palette,
}

pub trait List: Sized + 'static {
    fn preview(&mut self) -> &mut Option<Preview>;
    fn row<'a>(&'a self, key: &Key, w: &mut Window, cx: &'a mut Context<Self>) -> Option<Row<'a>>;
    fn request(&self, key: &Key, row: &Row<'_>) -> Request;
}

pub struct Trigger {
    key: Key,
    focus: FocusHandle,
    bounds: Cell<Bounds<Pixels>>,
}

/// The menu belongs to the exact mounted row, including its original Peer.
/// A reused list position or a later visit cannot take over an old action.
#[derive(Clone)]
pub struct PeerRow(Rc<Trigger>);

impl PartialEq for PeerRow {
    fn eq(&self, other: &Self) -> bool {
        Rc::ptr_eq(&self.0, &other.0)
    }
}
impl Eq for PeerRow {}

impl PeerRow {
    pub fn matches(&self, peer: &Peer, epoch: &str, session: &str) -> bool {
        let key = &self.0.key;
        key.peer.as_ref() == Some(peer) && key.epoch == epoch && key.session == session
    }

    pub fn current<V: List>(&self, list: &V, w: &mut Window, cx: &mut Context<V>) -> bool {
        self.0.key.peer.is_some()
            && mounted(&self.0, w, cx)
            && list.row(&self.0.key, w, cx).is_some()
    }

    pub fn copy_id<V: List>(
        &self,
        list: &V,
        w: &mut Window,
        cx: &mut Context<V>,
    ) -> Result<(), String> {
        if !self.current(list, w, cx) {
            return Err("Session unavailable. Reopen the menu to try again.".into());
        }
        let id = &self.0.key.session;
        crate::clipboard::CopyIntent::begin(cx)
            .write(id.clone(), cx)
            .map_err(|_| format!("Could not copy the ID to the clipboard. ID: {id}"))
    }
}

struct Intent {
    row: Rc<Trigger>,
    keyboard: bool,
}

pub struct Preview {
    intent: Rc<Intent>,
    opened: Option<(f64, TurnStatus, SessionState)>,
    excerpt: Excerpt,
    _read: Task<()>,
    #[cfg(feature = "driver")]
    painted: Rc<Cell<bool>>,
}

impl Preview {
    /// The card is on screen, and not only waiting for its hover delay.
    pub fn opened(&self) -> bool {
        self.opened.is_some()
    }
}

#[cfg(feature = "driver")]
impl Preview {
    pub fn painted_excerpt(&self) -> Option<(&str, &str)> {
        self.painted
            .get()
            .then_some((&self.excerpt.prompt, &self.excerpt.reply))
    }
}

impl Row<'_> {
    fn revision(&self) -> (f64, TurnStatus, SessionState) {
        (
            self.session
                .latest_turn_started_at_ms
                .unwrap_or(self.session.last_activity_at_ms),
            self.session.latest_turn_status,
            session_state(self.session, self.background),
        )
    }
}

pub fn check_grant<V: List>(
    list: &mut V,
    directory: Option<&crate::remote::Directory>,
    cx: &mut Context<V>,
) {
    if list
        .preview()
        .as_ref()
        .and_then(|p| p.intent.row.key.peer.as_ref())
        .is_some_and(|peer| !directory.is_some_and(|d| d.lists(peer)))
    {
        dismiss(list, cx);
    }
}

pub fn dismiss<V: List>(list: &mut V, cx: &mut Context<V>) -> bool {
    let Some(preview) = list.preview().take() else {
        return false;
    };
    if preview.opened.is_some() {
        cx.notify();
    }
    // Cancel even during the hover delay. Only a visible card owns Escape.
    preview.opened.is_some()
}

fn end<V: List>(list: &mut V, row: &Rc<Trigger>, keyboard: bool, cx: &mut Context<V>) {
    if list
        .preview()
        .as_ref()
        .is_some_and(|p| Rc::ptr_eq(row, &p.intent.row) && p.intent.keyboard == keyboard)
    {
        dismiss(list, cx);
    }
}

pub fn mount<V: List>(
    id: String,
    key: impl FnOnce(&App) -> Key,
    w: &mut Window,
    cx: &mut Context<V>,
) -> Entity<Rc<Trigger>> {
    let owner = cx.weak_entity();
    w.use_keyed_state(id, cx, |w, cx: &mut Context<Rc<Trigger>>| {
        let focus = cx.focus_handle().tab_stop(true);
        let enter = owner.clone();
        cx.on_focus(&focus, w, move |row, w, cx| {
            if w.last_input_was_keyboard() {
                let _ = enter.update(cx, |list, cx| begin(list, row.clone(), true, w, cx));
            }
        })
        .detach();
        cx.on_blur(&focus, w, move |row, _, cx| {
            let _ = owner.update(cx, |list, cx| end(list, row, true, cx));
        })
        .detach();
        Rc::new(Trigger {
            key: key(cx),
            focus,
            bounds: Cell::default(),
        })
    })
}
pub fn trigger<V: List>(
    button: Stateful<Div>,
    anchor: Entity<Rc<Trigger>>,
    cx: &Context<V>,
) -> (Stateful<Div>, PeerRow) {
    let row = anchor.read(cx).clone();
    let measured = row.clone();
    let click = row.clone();
    let scroll = row.clone();
    let handle = PeerRow(row.clone());
    let button = button
        .track_focus(&row.focus)
        .on_any_mouse_down(cx.listener(move |list, _, _, cx| end(list, &click, false, cx)))
        .on_scroll(cx.listener(move |list, _, _, cx| end(list, &scroll, false, cx)))
        .on_mouse_move(cx.listener(move |list, e: &MouseMoveEvent, _, cx| {
            if e.pressed_button.is_some() {
                end(list, &row, false, cx);
            }
        }))
        .on_hover(cx.listener(move |list, over: &bool, w, cx| {
            let row = anchor.read(cx).clone();
            if !*over {
                end(list, &row, false, cx);
            } else if !w.last_input_was_touch() && !cx.has_active_drag() {
                begin(list, row, false, w, cx);
            }
        }))
        .child(
            canvas(
                |_, _, _| (),
                move |bounds, _, w, _| {
                    measured
                        .bounds
                        .set(bounds.intersect(&w.content_mask().bounds));
                },
            )
            .absolute()
            .inset_0()
            .size_full(),
        );
    (button, handle)
}

fn mounted(row: &Trigger, w: &mut Window, cx: &mut App) -> bool {
    w.is_visible()
        && w.is_window_active()
        && !w.has_active_prompt()
        && !w.has_active_dialog(cx)
        && !cx.has_active_drag()
        && row.focus.is_rendered(w)
        && !row.bounds.get().is_empty()
}

fn current<'a, V: List>(
    list: &'a V,
    row: &Trigger,
    keyboard: bool,
    w: &mut Window,
    cx: &'a mut Context<V>,
) -> Option<Row<'a>> {
    if !mounted(row, w, cx)
        || (keyboard && !row.focus.is_focused(w))
        || (!keyboard && !row.bounds.get().contains(&w.mouse_position()))
    {
        return None;
    }
    list.row(&row.key, w, cx)
}

fn begin<V: List>(
    list: &mut V,
    row: Rc<Trigger>,
    keyboard: bool,
    w: &mut Window,
    cx: &mut Context<V>,
) {
    if current(list, &row, keyboard, w, cx).is_none() {
        return;
    }
    let intent = Rc::new(Intent { row, keyboard });
    let pending = intent.clone();
    let job = cx.spawn_in(w, async move |this, cx| {
        if !keyboard {
            cx.background_executor()
                .timer(Duration::from_millis(600))
                .await;
        }
        let key = &pending.row.key;
        let Ok(Some((request, revision))) = this.update_in(cx, |list, w, cx| {
            if !list
                .preview()
                .as_ref()
                .is_some_and(|p| Rc::ptr_eq(&p.intent, &pending))
            {
                return None;
            }
            // Work may settle while the pointer is still. Read the Turn
            // that is current when the card opens.
            let Some(entry) = current(list, &pending.row, keyboard, w, cx) else {
                dismiss(list, cx);
                return None;
            };
            let revision = entry.revision();
            let request = list.request(key, &entry);
            list.preview().as_mut()?.opened = Some(revision);
            cx.notify();
            Some((request, revision))
        }) else {
            return;
        };
        let Some(excerpt) = request.read().await else {
            return;
        };
        let _ = this.update_in(cx, |list, w, cx| {
            if current(list, &pending.row, keyboard, w, cx)
                .is_some_and(|e| e.revision() == revision)
                && let Some(card) = list.preview().as_mut()
                && Rc::ptr_eq(&card.intent, &pending)
            {
                card.excerpt = excerpt;
                cx.notify();
            }
        });
    });
    // A short hover changes no pixels. Remove a previous card immediately,
    // but wait until this intent actually opens before repainting its list.
    let replacing = list.preview().as_ref().is_some_and(|p| p.opened.is_some());
    *list.preview() = Some(Preview {
        intent,
        opened: None,
        excerpt: Excerpt::default(),
        _read: job,
        #[cfg(feature = "driver")]
        painted: Rc::default(),
    });
    if replacing {
        cx.notify();
    }
}

pub fn overlay<V: List>(list: &mut V, w: &mut Window, cx: &mut Context<V>) -> Option<Div> {
    let preview = list.preview().as_ref()?;
    let revision = preview.opened?;
    let intent = preview.intent.clone();
    let row = current(list, &intent.row, intent.keyboard, w, cx);
    if row.as_ref().is_none_or(|r| r.revision() != revision) {
        let refresh = row.is_some();
        cx.defer_in(w, move |list, w, cx| {
            if list
                .preview()
                .as_ref()
                .is_some_and(|p| Rc::ptr_eq(&p.intent, &intent))
            {
                dismiss(list, cx);
                if refresh {
                    begin(list, intent.row.clone(), intent.keyboard, w, cx);
                }
            }
        });
        return None;
    }
    let entry = row?;
    let p = entry.palette;
    let now = chrono::Utc::now().timestamp_millis();
    let status = Indicator::for_state(revision.2, None, p);
    let model = entry.session.latest_model_selection.model.clone();
    let age = age_with_deadline(entry.session.last_activity_at_ms, now).0;
    let bounds = intent.row.bounds.get();
    let preview = list.preview().as_ref()?;
    let weak = cx.weak_entity();
    let listener = canvas(
        |_, _, _| (),
        move |_, _, w, _| {
            let down = weak.clone();
            w.on_mouse_event(move |_: &MouseDownEvent, phase, _, cx| {
                if phase == DispatchPhase::Capture {
                    let _ = down.update(cx, dismiss);
                }
            });
            w.on_mouse_event(move |_: &ScrollEvent, phase, _, cx| {
                if phase == DispatchPhase::Capture {
                    let _ = weak.update(cx, dismiss);
                }
            });
        },
    )
    .absolute()
    .size_full();
    let root = div().absolute().inset_0().child(listener);
    let e = &preview.excerpt;
    let model = if e.model.is_empty() {
        model
    } else {
        e.model.clone()
    };
    let screen = w.viewport_size();
    let right = screen.width.as_f32() - bounds.right().as_f32();
    let below = right < 200.;
    let width = if below {
        screen.width.as_f32() - 16.
    } else {
        right - 20.
    }
    .clamp(0., 320.);
    let (edge, offset) = if below {
        (Anchor::BottomLeft, point(px(0.), px(12.)))
    } else {
        (Anchor::TopRight, point(px(12.), px(0.)))
    };
    let header = div()
        .flex()
        .items_center()
        .gap(px(6.))
        .text_color(p.muted)
        .text_size(px((p.ui_size - 2.).max(10.)))
        .children(status.map(Indicator::render))
        .child(status.map_or("Idle", |s| s.label))
        .child(div().flex_1().min_w_0().truncate().child(model))
        .child(age);
    let body = div()
        .flex()
        .flex_col()
        .gap(px(8.))
        .p(px(12.))
        .w(px(width))
        .max_h(px((screen.height.as_f32() - 16.).max(0.)))
        .overflow_hidden()
        .bg(p.popover)
        .rounded(px(8.))
        .shadow_md()
        .text_size(px(p.ui_size))
        .line_height(px(18.))
        .text_color(p.foreground)
        .child(header)
        .when(!e.prompt.is_empty(), |d| {
            d.child(
                div()
                    .line_clamp(2)
                    .text_color(p.muted)
                    .child(e.prompt.clone()),
            )
        })
        .when(!e.reply.is_empty(), |d| {
            d.child(div().line_clamp(3).child(e.reply.clone()))
        });
    // A loading header alone is not a painted Turn preview.
    #[cfg(feature = "driver")]
    let body = body.when(!e.prompt.is_empty() || !e.reply.is_empty(), |body| {
        let painted = preview.painted.clone();
        body.relative().child(
            canvas(
                |_, _, _| (),
                move |bounds, _, window, _| {
                    painted.set(
                        !bounds.is_empty()
                            && window.content_mask().bounds.contains(&bounds.center()),
                    );
                },
            )
            .absolute()
            .inset_0()
            .size_full(),
        )
    });
    Some(
        root.child(
            anchored()
                .attach(bounds, edge)
                .anchor(Anchor::TopLeft)
                .offset(offset)
                .snap_to_window_with_margin(px(8.))
                .child(body),
        ),
    )
}
