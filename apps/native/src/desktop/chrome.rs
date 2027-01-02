//! The native frame keeps controls, panes and transient surfaces in one
//! dispatch tree. Child views keep their own focus and text input contexts.
use super::*;
use crate::scene::SceneBackdrop;
use crate::{
    ActivityView, Back, CloseTab, Find, Forward, KeyboardShortcuts, NewSession, NewTab,
    NextSession, NextTab, PreviousSession, PreviousTab, ProjectsView, Quit, Search, Settings,
    Split, TogglePanel, ToggleSidebar, Waiting,
};

use bytebite_code_native::window_frame;
use fading_line::fading_line;
use gpui_component::WindowExt;
use navigation::{Pane, Placement, TabDrag};
use sidebar::StatusPosition;

/// The focused input can also be a question, quote, search or a side chat.
/// Let GPUI resolve ownership and discard registrations from removed views.
pub(super) fn composing(window: &mut Window, cx: &mut App) -> bool {
    use gpui_component::input::AnyInputState;
    match window.focused_input(cx) {
        Some(AnyInputState::Input(input)) => input.read(cx).is_composing(),
        Some(AnyInputState::Textarea(input)) => input.read(cx).is_composing(),
        Some(AnyInputState::Editor(input)) => input.read(cx).is_composing(),
        Some(AnyInputState::Otp(_)) | None => false,
    }
}

pub(super) enum EscapePress {
    Up,
    Down,
    Preedit,
    Repeated,
}

impl Desktop {
    // A menu can consume the first Escape as an action and move focus before
    // the editor sees a repeat. Observe the physical sequence before either
    // action dispatch or raw handlers. Leave dispatch to the focused control.
    pub(super) fn watch_stop_keys(window: &Window, cx: &mut Cx) -> gpui::Subscription {
        let weak = cx.weak_entity();
        let owner = window.window_handle();
        cx.intercept_keystrokes(move |event, window, cx| {
            if window.window_handle() != owner {
                return;
            }
            let Some(desktop) = weak.upgrade() else {
                return;
            };
            if event.keystroke.key == "escape" {
                if window.has_active_prompt()
                    || window.has_active_dialog(cx)
                    || desktop.read(cx).question.is_some()
                {
                    desktop.update(cx, Self::disarm_stop);
                    return;
                }
                desktop.update(cx, |this, cx| {
                    // GPUI's input Escape action clears marked text and
                    // propagates. Sample it before dispatch, while it exists.
                    this.escape_press = match this.escape_press {
                        EscapePress::Up if composing(window, cx) => {
                            this.disarm_stop(cx);
                            EscapePress::Preedit
                        }
                        EscapePress::Up => EscapePress::Down,
                        _ => EscapePress::Repeated,
                    };
                });
            } else if desktop.read(cx).escape.is_some() {
                desktop.update(cx, Self::disarm_stop);
            }
        })
    }
}

// Only the next Escape in the same focused turn can confirm a stop.
pub(super) struct StopConfirmation {
    pub(super) tab: TabId,
    turn: String,
    at: Instant,
    _expiry: Task<()>,
}

impl StopConfirmation {
    const TIMEOUT: Duration = Duration::from_secs(2);

    pub(super) fn arm(tab: TabId, turn: String, cx: &mut Cx) -> Self {
        let at = Instant::now();
        let expiry = cx.spawn(async move |this, cx| {
            cx.background_executor().timer(Self::TIMEOUT).await;
            let _ = this.update(cx, |this, cx| {
                if this.escape.as_ref().is_some_and(|armed| armed.at == at) {
                    this.escape = None;
                    cx.notify();
                }
            });
        });
        Self {
            tab,
            turn,
            at,
            _expiry: expiry,
        }
    }

    pub(super) fn matches(&self, tab: TabId, turn: &str) -> bool {
        self.armed_turn(tab) == Some(turn)
    }

    pub(super) fn armed_turn(&self, tab: TabId) -> Option<&str> {
        (self.tab == tab && self.at.elapsed() < Self::TIMEOUT).then_some(self.turn.as_str())
    }
}

#[derive(Clone, Copy)]
pub(super) struct Resize {
    slot: Option<usize>,
    start: f32,
    width: f32,
    max: f32,
    last: f32,
}

pub(super) fn tab_drag(
    _: &TabDrag,
    _: Point<Pixels>,
    _: &mut Window,
    cx: &mut App,
) -> Entity<Empty> {
    cx.new(|_| Empty)
}

/// Where a dragged tab would land. It takes no room in the strip.
fn insert_mark(p: Palette) -> Div {
    div()
        .absolute()
        .top_0()
        .bottom_0()
        .w(px(2.))
        .bg(p.foreground)
}

fn edge(bounds: Bounds<Pixels>, point: Point<Pixels>) -> Placement {
    Placement::edge(
        (point.x - bounds.left()).as_f32() / bounds.size.width.as_f32().max(1.),
        (point.y - bounds.top()).as_f32() / bounds.size.height.as_f32().max(1.),
    )
}

fn insertion(pane: &Pane, dragged: TabId, x: Pixels) -> Option<TabId> {
    pane.tabs.iter().enumerate().find_map(|(index, key)| {
        let center = pane.strip.bounds_for_item(index)?.center().x + pane.strip.offset().x;
        (*key != dragged && x < center).then_some(*key)
    })
}

/// The bar at the top of the sidebar, or before the tabs without one.
#[derive(PartialEq)]
pub(super) struct Bar {
    /// Zero without a sidebar.
    sidebar: f32,
    back: bool,
    forward: bool,
}

#[derive(PartialEq)]
pub(super) struct Strip {
    slot: usize,
    width: f32,
    split: bool,
    /// Of two panes, the one that gets the keys.
    focused: bool,
}

pub(super) struct TabStrip {
    pub(super) region: Entity<Region<Desktop, Strip>>,
    /// The next time one of its marks expires.
    refresh: std::cell::Cell<i64>,
    drag: region::DragArea,
    /// The empty header of the panel beside its conversation.
    panel: region::DragArea,
    /// The tab that is being dragged, while the window has a drag.
    dragged: std::rc::Rc<std::cell::Cell<Option<TabId>>>,
}

impl TabStrip {
    pub(super) fn new(cx: &mut Cx) -> Self {
        Self {
            region: Region::new(cx, Desktop::draw_strip),
            refresh: std::cell::Cell::new(i64::MAX),
            drag: Default::default(),
            panel: Default::default(),
            dragged: Default::default(),
        }
    }

    #[cfg(all(test, feature = "driver", target_os = "macos"))]
    pub(super) fn deadline(&self) -> i64 {
        self.refresh.get()
    }
}

pub(super) type ShownPanel = Option<(EntityId, Option<pages::FileCard>)>;

pub(super) const BAR: f32 = 36.;
/// The width of the navigation bar without a sidebar.
const COLLAPSED_BAR: f32 = if cfg!(target_os = "macos") {
    186.
} else {
    104.
};
const MIN_CHAT: f32 = 240.;
pub(super) const MIN_PANEL: f32 = 320.;

impl Desktop {
    pub(super) fn close_settings(&mut self, w: &mut Window, cx: &mut Cx) {
        if !self.preferences.read(cx).can_close() {
            return;
        }
        self.window_state
            .update(cx, |state, _| state.layout.settings_slot = None);
        self.hide_settings(w, cx);
    }

    fn hide_settings(&mut self, w: &mut Window, cx: &mut Cx) {
        if self.state(cx).settings {
            self.supersede_traversal();
            self.window_state
                .update(cx, |state, _| state.settings = false);
            self.sync_surface(w, cx);
            self.focus_editor(w, cx);
        }
        cx.notify();
    }

    fn focus_tab(&mut self, key: TabId, w: &mut Window, cx: &mut Cx) {
        if self.state(cx).settings && !self.preferences.read(cx).can_close() || !self.dismiss(cx) {
            return;
        }
        self.reveal_tab(cx);
        self.activate(key, w, cx);
        self.focus_editor(w, cx);
    }

    fn navigation_bar(&self, sidebar: f32, window: &Window, cx: &App) -> AnyElement {
        // Several checks behind these change without an event.
        let bar = Bar {
            sidebar,
            back: self.can_go_back(cx),
            forward: self.navigation_target(false, cx).is_some(),
        };
        let width = if sidebar > 0. { sidebar } else { COLLAPSED_BAR };
        let style = StyleRefinement::default()
            .w(px(width))
            .h(px(BAR))
            .flex_shrink_0();
        Region::mount(&self.bar, bar, style, window, cx)
    }

    pub(super) fn draw_bar(&mut self, bar: &Bar, _: &mut Window, cx: &mut Cx) -> AnyElement {
        let p = Palette {
            muted: Palette::current(cx).sidebar_secondary,
            ..Palette::current(cx)
        };
        let inset = if cfg!(target_os = "macos") { 90. } else { 8. };
        let shown = bar.sidebar > 0.;
        let mut navigation = row()
            .size_full()
            .pl(px(inset))
            .pr(px(8.))
            .gap(px(2.))
            .when(shown, |el| {
                el.bg(p.sidebar.opacity(cx.global::<Appearance>().sidebar_opacity))
            })
            .relative()
            .child(
                div()
                    .absolute()
                    .left_0()
                    .top_0()
                    .w(px(inset))
                    .h_full()
                    .child(self.title_drag.edge.fixed()),
            )
            .child(
                icon_with_shortcut(
                    (
                        "toggle-sidebar",
                        if shown {
                            "Hide sidebar"
                        } else {
                            "Show sidebar"
                        },
                        "panel-left",
                    ),
                    "b",
                    p,
                    cx,
                    |s, window, cx| {
                        s.toggle_sidebar(window, cx);
                    },
                )
                .track_focus(&self.sidebar_toggle),
            );
        if shown {
            navigation = navigation.child(self.bar_drag.place());
        }
        navigation
            .child(
                icon_with_shortcut(
                    ("back", "Back", "arrow-left"),
                    "[",
                    p,
                    cx,
                    Self::navigate_back,
                )
                .when(!bar.back, |el| el.tab_stop(false).opacity(0.5)),
            )
            .child(
                icon_with_shortcut(
                    ("forward", "Forward", "arrow-right"),
                    "]",
                    p,
                    cx,
                    |s, w, cx| s.navigate(false, w, cx),
                )
                .when(!bar.forward, |el| el.tab_stop(false).opacity(0.5)),
            )
            .into_any_element()
    }

    pub(super) fn draw_strip(
        &mut self,
        strip: &Strip,
        window: &mut Window,
        cx: &mut Cx,
    ) -> AnyElement {
        let &Strip {
            slot,
            width,
            split,
            focused,
        } = strip;
        let keys = self
            .state(cx)
            .layout
            .panes
            .iter()
            .find(|pane| pane.slot == slot)
            .map_or_else(Vec::new, |pane| pane.tabs.clone());
        let hovered: Vec<_> = keys
            .iter()
            .map(|key| {
                window.use_keyed_state(format!("tab-hover-{key}"), cx, |_, cx| {
                    (false, cx.focus_handle())
                })
            })
            .collect();
        // A reused strip keeps the deadline of its marks.
        let refresh = &self.strips[slot].refresh;
        refresh.set(i64::MAX);
        let Some(pane) = self
            .state(cx)
            .layout
            .panes
            .iter()
            .find(|pane| pane.slot == slot)
        else {
            return Empty.into_any_element();
        };
        let p = Palette::current(cx);
        let current = pane.current;
        let session_tools = !self.state(cx).library
            && !self.state(cx).settings
            && self.summary(current, cx).is_some();
        let (tasks, children) = self
            .tab(current, cx)
            .filter(|tab| session_tools && !tab.loading.behind)
            .and_then(|tab| tab.history.as_ref())
            .map(|h| h.background_counts())
            .unwrap_or_default();
        let running = tasks + children;
        let detail_width = if running == 0 {
            28.
        } else {
            38. + (running.ilog10() + 1) as f32 * 9.
        };
        let settings_tab = self.state(cx).layout.settings_slot == Some(slot);
        let slots = (pane.tabs.len() + usize::from(settings_tab)).max(1) as f32;
        let limit = (width
            - if session_tools {
                91. + detail_width
            } else {
                55.
            }
            - if split { 32. } else { 0. })
        .max(48.);
        let tab_width = (limit / slots - 4.).clamp(96., 224.);
        let marker = self
            .state(cx)
            .layout
            .preview
            .filter(|(s, _)| *s == slot)
            .map(|(_, drop)| drop);
        let mut tabs = row()
            .id(format!("tabs-{slot}"))
            .h_full()
            .overflow_x_scroll()
            .track_scroll(&pane.strip)
            .gap(px(4.))
            .max_w(px(limit));
        let now = chrono::Utc::now().timestamp_millis();
        let local = self.sidebar.read(cx).sidebar_state.this_computer().0;
        let has_remote = keys.iter().any(|key| self.readers.contains(*key));
        let mut owners = HashMap::new();
        let faces = keys
            .iter()
            .map(|&key| {
                let session = self.summary(key, cx);
                let remote = self.reader_face(key, cx);
                let title = remote
                    .as_ref()
                    .map(|face| face.title.clone())
                    .or_else(|| session.map(|s| s.title.clone()))
                    .or_else(|| {
                        self.tab(key, cx)?
                            .archive
                            .as_ref()
                            .map(|a| a.details.title.clone())
                    })
                    .filter(|s| !s.is_empty())
                    .unwrap_or_else(|| "New session".into());
                let owner = remote
                    .as_ref()
                    .map(|r| r.computer.as_str())
                    .or(local.as_deref());
                if has_remote {
                    owners
                        .entry(title.clone())
                        .and_modify(|prior: &mut Option<String>| {
                            if prior.as_deref() != Some(owner.unwrap_or_default()) {
                                *prior = None;
                            }
                        })
                        .or_insert_with(|| Some(owner.unwrap_or_default().to_owned()));
                }
                (key, session, remote, title)
            })
            .collect::<Vec<_>>();
        for ((key, session, remote, title), hover) in faces.into_iter().zip(hovered) {
            let selected = key == current && !self.state(cx).library && !self.state(cx).settings;
            let status = session.and_then(|s| {
                let background = self
                    .model
                    .read(cx)
                    .snapshot
                    .background_task_sessions
                    .as_ref()
                    .is_some_and(|ids| ids.contains(&s.id));
                sidebar::Indicator::for_session(s, background, now, &self.model.read(cx).reads, p)
            });
            if let Some(at) = status.and_then(|mark| mark.expires) {
                refresh.set(refresh.get().min(at));
            }
            let trigger = format!("tab-actions-{key}");
            let menu = session
                .map(|s| Popover::Session(s.id.clone()))
                .or_else(|| remote.as_ref()?.actions.clone());
            let menu_open = self.state(cx).menu_trigger.as_deref() == Some(trigger.as_str())
                && menu.is_some()
                && self.state(cx).popover == menu;
            let dragged = self.strips[slot].dragged.clone();
            if !cx.has_active_drag() {
                dragged.set(None);
            }
            let moving = dragged.get() == Some(key);
            let (pointed, focus) = hover.read(cx);
            let actions = *pointed
                || menu_open
                || (window.last_input_was_keyboard() && focus.contains_focused(window, cx));
            let mut tab = action(
                format!("tab-{key}"),
                match &remote {
                    Some(face) => format!("On {}: {title}", face.computer),
                    None => title.clone(),
                },
                Palette {
                    hover: if selected { p.selected } else { p.hover },
                    ..p
                },
                cx,
                move |this, w, cx| this.focus_tab(key, w, cx),
            )
            .tooltip({
                let title = SharedString::from(match &remote {
                    Some(face) => format!("{title} · {}", face.computer),
                    None => title.clone(),
                });
                move |w, cx| bytebite_code_native::tooltip::Tooltip::new(title.clone()).build(w, cx)
            })
            .on_drag(TabDrag::Tab(key), move |drag, at, window, cx| {
                dragged.set(Some(key));
                tab_drag(drag, at, window, cx)
            })
            .when(moving, |tab| tab.opacity(0.55))
            .track_focus(focus)
            .relative()
            .when_some(status, |tab, mark| tab.aria_description(mark.label))
            .w(px(tab_width))
            .pl(px(9.))
            .pr(px(4.))
            .gap(px(8.))
            .text_size(px(p.ui_size))
            .text_color(if selected { p.foreground } else { p.muted })
            .when(selected || menu_open, |el| el.bg(p.selected))
            .when(marker == Some(Placement::Strip(Some(key))), |el| {
                el.child(insert_mark(p).left(px(-2.)))
            })
            .when(
                marker == Some(Placement::Strip(None)) && pane.tabs.last() == Some(&key),
                |el| el.child(insert_mark(p).right(px(-2.))),
            )
            .when(focused && selected, |el| {
                el.child(
                    div()
                        .absolute()
                        .bottom_0()
                        .left_0()
                        .right_0()
                        .h(px(2.))
                        .bg(p.foreground),
                )
            });
            let provider = session
                .map(|s| &s.provider)
                .or_else(|| remote.as_ref()?.provider.as_ref());
            if let Some(provider) = provider {
                tab = tab.child(sidebar::provider_mark(
                    provider,
                    cx.global::<Appearance>().preferences.provider_colors,
                    p,
                ));
            } else {
                tab = tab.child(mark(
                    "square-pen",
                    15.,
                    if selected { p.foreground } else { p.muted },
                ));
            }
            if let Some(face) = &remote {
                let glyph = if face.laptop { "laptop" } else { "desktop" };
                let hint = if face.offline {
                    format!("{} · Offline", face.computer)
                } else {
                    face.computer.clone()
                };
                tab = tab.child(
                    div()
                        .id(format!("computer-{key}"))
                        .flex_none()
                        .tooltip(move |w, cx| {
                            bytebite_code_native::tooltip::Tooltip::new(hint.clone()).build(w, cx)
                        })
                        .child(mark(glyph, 14., p.muted).when(face.offline, |el| el.opacity(0.5))),
                );
            }
            if matches!(owners.get(&title), Some(None))
                && let Some(owner) = remote
                    .as_ref()
                    .map(|r| r.computer.as_str())
                    .or(local.as_deref())
            {
                tab = tab.child(
                    caption(owner.to_owned(), p)
                        .max_w(px(tab_width * 0.4))
                        .truncate(),
                );
            }
            // The title makes room for the buttons only while they show.
            let room = if actions && menu.is_some() {
                44.
            } else if actions || status.is_some() {
                28.
            } else {
                4.
            };
            tab = tab
                .on_hover(move |hovered, _, cx| {
                    hover.update(cx, |state, cx| {
                        state.0 = *hovered;
                        cx.notify();
                    });
                })
                .child(
                    div()
                        .min_w_0()
                        .flex_1()
                        .pr(px(room))
                        .child(fading_line(title.clone())),
                );
            if let Some(indicator) = status.filter(|_| !actions) {
                tab = tab.child(
                    div()
                        .absolute()
                        .right(px(8.))
                        .top(px(6.))
                        .size(px(16.))
                        .child(indicator.render()),
                );
            }
            if let Some(target) = menu {
                let label = format!("Session actions: {title}");
                tab = tab.child(
                    menu_glyph(trigger, label, "ellipsis", p, cx, move |this, w, cx| {
                        this.session_actions(target.clone(), w, cx);
                    })
                    .tooltip(|w, cx| {
                        bytebite_code_native::tooltip::Tooltip::new("Session actions").build(w, cx)
                    })
                    .absolute()
                    .right(px(28.))
                    .top(px(4.))
                    .size(px(20.))
                    .when(menu_open, |button| button.bg(p.hover))
                    .opacity(if actions { 1. } else { 0. })
                    .focus_visible(|s| s.opacity(1.)),
                );
            }
            if pane.tabs.len() > 1
                || self.readers.contains(key)
                || session.is_some()
                || self.tab(key, cx).is_some_and(|t| t.archive.is_some())
            {
                tab = tab
                    .on_aux_click(cx.listener(move |this, event: &ClickEvent, w, cx| {
                        if event.is_middle_click() {
                            cx.stop_propagation();
                            this.close_tab(key, w, cx);
                        }
                    }))
                    .child(
                        icon(
                            format!("tab-close-{key}"),
                            "Close tab",
                            "x",
                            p,
                            cx,
                            move |this, w, cx| this.close_tab(key, w, cx),
                        )
                        .map(|button| {
                            #[cfg(feature = "driver")]
                            let button = button.when(self.state(cx).focused_tab() == key, |b| {
                                b.key_context("DriverCurrentClose")
                            });
                            button
                        })
                        .absolute()
                        .right(px(4.))
                        .top(px(4.))
                        .size(px(20.))
                        .opacity(if actions { 1. } else { 0. })
                        .focus_visible(|s| s.opacity(1.).bg(p.background).shadow(p.focus_ring())),
                    );
            }
            tabs = tabs.child(tab);
        }
        if settings_tab {
            tabs = tabs.child(
                action("section-Settings", "Settings", p, cx, |this, w, cx| {
                    this.show_settings(false, w, cx)
                })
                .on_aux_click(cx.listener(|this, event: &ClickEvent, w, cx| {
                    if event.is_middle_click() {
                        cx.stop_propagation();
                        this.close_settings(w, cx);
                    }
                }))
                // The tab opens a window page. Do not select its pane's
                // editor on mouse-down before the Settings click runs.
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .w(px(tab_width))
                .pl(px(9.))
                .pr(px(4.))
                .gap(px(8.))
                .text_size(px(p.ui_size))
                .when(self.state(cx).settings, |el| el.bg(p.selected))
                .child(mark("settings", 15., p.foreground))
                .child(div().flex_1().truncate().child("Settings"))
                .child(
                    icon(
                        "section-close-Settings",
                        "Close settings",
                        "x",
                        p,
                        cx,
                        Self::close_settings,
                    )
                    .size(px(20.)),
                ),
            );
        }
        let strip = row()
            .flex_1()
            .h_full()
            .gap(px(4.))
            .child(tabs)
            .when(self.can_add_tab(current, cx), |strip| {
                strip.child(icon(
                    format!("add-tab-{slot}"),
                    "New session tab",
                    "plus",
                    p,
                    cx,
                    move |this, w, cx| this.draft_beside(current, w, cx),
                ))
            })
            .child(self.strips[slot].drag.place())
            .on_drag_move(
                cx.listener(move |this, event: &DragMoveEvent<TabDrag>, _, cx| {
                    let pos = event.event.position;
                    if !event.bounds.contains(&pos) {
                        return;
                    }
                    let Some(id) = this.drag_key(event.drag(cx), cx) else {
                        return;
                    };
                    let Some(pane) = this.state(cx).layout.shown(slot, current) else {
                        return;
                    };
                    let strip = &pane.strip;
                    let bounds = strip.bounds();
                    let delta = if pos.x < bounds.left() + px(20.) {
                        16.
                    } else if pos.x > bounds.right() - px(20.) {
                        -16.
                    } else {
                        0.
                    };
                    if delta != 0. {
                        strip.set_offset(point(strip.offset().x + px(delta), px(0.)));
                    }
                    let drop = Placement::Strip(insertion(pane, id, pos.x));
                    this.window_state
                        .update(cx, |state, _| state.layout.preview = Some((slot, drop)));
                    cx.notify();
                }),
            )
            .on_drop(cx.listener(move |this, drag: &TabDrag, w, cx| {
                let Some(id) = this.drag_key(drag, cx) else {
                    return;
                };
                let Some(pane) = this.state(cx).layout.shown(slot, current) else {
                    return;
                };
                let drop = Placement::Strip(insertion(pane, id, w.mouse_position().x));
                this.place_tab(drag, slot, drop, w, cx);
            }));
        let mut controls = row().size_full().px(px(8.)).gap(px(4.)).child(strip);
        if session_tools {
            let details_open = self.state(cx).focused_tab() == current && self.state(cx).details;
            controls = controls
                .child(
                    action(
                        format!("detail-{slot}"),
                        details::trigger_label(tasks, children),
                        p,
                        cx,
                        move |s, w, cx| {
                            if s.state(cx).focused_tab() != current {
                                s.activate(current, w, cx);
                                // An open card comes along.
                                if s.state(cx).details {
                                    return;
                                }
                            }
                            s.toggle_details(w, cx);
                        },
                    )
                    .aria_expanded(details_open)
                    .w(px(detail_width))
                    .justify_center()
                    .text_color(p.muted)
                    .tooltip(|w, cx| {
                        bytebite_code_native::tooltip::Tooltip::new("Session details").build(w, cx)
                    })
                    .map(|el| {
                        if running == 0 {
                            el.child(mark("sliders-horizontal", 16., p.muted))
                        } else {
                            el.child(mark("record", 16., p.muted))
                                .child(running.to_string())
                        }
                    })
                    .when(details_open, |el| el.bg(p.hover)),
                )
                .child({
                    let panel_open =
                        self.panel_for(current, cx).is_some() || self.side_shown(current, cx);
                    icon(
                        format!("side-panel-{slot}"),
                        if self.side_needs_answer(current, cx) {
                            "Side chat needs your answer"
                        } else {
                            "Toggle side panel"
                        },
                        if self.side_needs_answer(current, cx) {
                            "chats"
                        } else {
                            "panel-right"
                        },
                        Palette {
                            muted: if panel_open { p.foreground } else { p.muted },
                            ..p
                        },
                        cx,
                        move |s, w, cx| {
                            if s.state(cx).focused_tab() != current {
                                s.activate(current, w, cx);
                            }
                            if !s.side_shown(current, cx) && s.side_needs_answer(current, cx) {
                                s.open_side(current, w, cx);
                            } else {
                                s.toggle_panel(w, cx);
                            }
                        },
                    )
                    .when(panel_open, |el| el.bg(p.selected))
                });
        }
        if split {
            controls = controls.child(
                icon(
                    format!("close-pane-{slot}"),
                    "Close pane",
                    "x",
                    p,
                    cx,
                    move |s, w, cx| s.close_pane(current, w, cx),
                )
                .map(|button| {
                    #[cfg(feature = "driver")]
                    let button = button.when(self.state(cx).focused_tab() == current, |b| {
                        b.key_context("DriverCurrentPaneClose")
                    });
                    button
                }),
            );
        }
        controls.into_any_element()
    }

    fn resize(&mut self, drag: Resize, x: f32, window: &Window, cx: &mut Cx) {
        let split = self.state(cx).layout.split();
        let (min, delta) = match drag.slot {
            None => (220., x - drag.start),
            Some(_) => (if split { 200. } else { MIN_PANEL }, drag.start - x),
        };
        let width = (drag.width + delta).clamp(min, drag.max.max(min));
        if drag.last == width {
            return;
        }
        if let Some(active) = &mut self.drag {
            active.last = width;
        }
        match drag.slot {
            None => self
                .window_state
                .update(cx, |state, _| state.sidebar_width = width),
            Some(slot) if split => self.window_state.update(cx, |state, _| {
                if let Some(pane) = state.layout.panes.iter_mut().find(|p| p.slot == slot) {
                    pane.panel_width = Some(width);
                }
            }),
            Some(_) => self.panel_width = width,
        }
        self.schedule_layout(window, cx);
        cx.notify();
    }

    fn resize_bar(&self, slot: Option<usize>, width: f32, max: f32, cx: &Cx) -> Div {
        let p = Palette::current(cx);
        let resizing = self.drag.is_some_and(|drag| drag.slot == slot);
        let handle = Resize {
            slot,
            width,
            max,
            start: 0.,
            last: width,
        };
        div()
            .absolute()
            .top_0()
            .bottom_0()
            .w(px(8.))
            .group("resize")
            .cursor_col_resize()
            .child(
                div()
                    .id(format!("resize-{slot:?}"))
                    .role(Role::Splitter)
                    .aria_label(if slot.is_some() {
                        "Resize panel"
                    } else {
                        "Resize sidebar"
                    })
                    .tab_index(0)
                    .absolute()
                    .top_0()
                    .bottom_0()
                    .left(px(4.))
                    .w(px(1.))
                    .when(resizing, |line| line.bg(p.ring))
                    .when(!resizing, |line| {
                        line.group_hover("resize", move |line| line.bg(p.ring.opacity(0.5)))
                    })
                    .focus_visible(move |line| line.bg(p.ring))
                    .on_key_down(cx.listener(move |this, event: &KeyDownEvent, w, cx| {
                        let delta = match event.keystroke.key.as_str() {
                            "left" => -16.,
                            "right" => 16.,
                            _ => return,
                        };
                        w.prevent_default();
                        cx.stop_propagation();
                        this.resize(handle, delta, w, cx);
                    })),
            )
            .when(slot.is_some(), |el| el.right(px(width - 4.)))
            .when(slot.is_none(), |el| el.left(px(width - 4.)).top(px(BAR)))
            .occlude()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, event: &MouseDownEvent, w, cx| {
                    this.drag = Some(Resize {
                        start: event.position.x.as_f32(),
                        ..handle
                    });
                    w.prevent_default();
                    App::notify(cx, this.frame.entity_id());
                    cx.stop_propagation();
                }),
            )
    }

    fn pane_body(
        &mut self,
        pane: &Pane,
        width: f32,
        status: bool,
        window: &mut Window,
        cx: &mut Cx,
        header: impl Fn(&Self, f32, &Window, &App) -> Div,
    ) -> Div {
        let p = Palette::current(cx);
        let key = pane.current;
        let slot = pane.slot;
        let split = self.state(cx).layout.split();
        let panel = self.panel_for(key, cx);
        let side = self.side_shown(key, cx);
        let replaces = Self::replaces_chat(width, split, panel.is_some(), side);
        if replaces && self.pages.read(cx).active() {
            self.pages.update(cx, |pages, _| pages.cover_replies(key));
        }
        let panel_shown = panel.is_some();
        let right = if panel.is_none() && !side {
            0.
        } else if replaces {
            width
        } else if split {
            pane.panel_width
                .unwrap_or((width * 0.4).round().max(240.))
                .min(width - 200.)
        } else {
            self.panel_width.min(width - MIN_CHAT).max(MIN_PANEL)
        };
        let position =
            status.then(|| StatusPosition::collapsed(if replaces { width } else { width - right }));
        let rail = StatusPosition::reserved(position);
        // Keep the existing minimum chat width when shrinking a docked panel.
        let right = if replaces {
            width - rail
        } else if rail > 0. && right > 0. && !split {
            right.min((width - rail - MIN_CHAT).max(MIN_PANEL))
        } else if rail > 0. && split {
            right.min((width - rail - 200.).max(0.))
        } else {
            right
        };
        let mut body = row()
            .items_stretch()
            .relative()
            .w_full()
            .flex_1()
            .min_h_0()
            .overflow_hidden()
            .when(key != self.state(cx).focused_tab(), |el| {
                el.on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, _, w, cx| {
                        if this.can_select_tab(cx) && this.dismiss(cx) {
                            this.activate(key, w, cx);
                        }
                    }),
                )
            });
        if key == self.state(cx).active {
            let shown = !replaces && !self.state(cx).conversation_replaced();
            self.follow_details(shown, window, cx);
        }
        let limit = conversation::column_limit(cx);
        let card = (self.details.is_some() && key == self.state(cx).active).then(|| {
            // The body was measured with the last frame.
            let body = pane.body.bounds().size.height.as_f32();
            let body = if body > 0. {
                body
            } else {
                window.viewport_size().height.as_f32() - BAR
            };
            let width = width - right - rail;
            details::Card {
                key,
                width,
                height: body - 10.,
                beside: details::stands_beside(width, limit),
            }
        });
        let mut find = (self.search.clone())
            .filter(|_| key == self.state(cx).focused_tab() && self.visible_find(cx))
            .map(|find| {
                row()
                    .flex_shrink_0()
                    .justify_end()
                    .px(px(12.))
                    .pt(px(8.))
                    .child(find)
            });
        if !replaces {
            let session = self.tab(key, cx).is_some_and(|t| t.session.is_some());
            let beside = card.is_some_and(|card| card.beside);
            let (before, after) = card.map_or((0., 0.), |card| details::margins(card.width, limit));
            let room = width - right - rail - before - after;
            // The scene counts the middle of the text from the pane's left edge.
            let scene_room = room + before * 2.;
            let scene = session && cx.global::<Appearance>().preferences.scene_in_sessions;
            let active_pane = key == self.state(cx).focused_tab();
            let view = if let Some(reader) = self.reader_for(key) {
                fill().min_h_0().size_full().child(reader.clone())
            } else if self.readers.contains(key) {
                column()
                    .size_full()
                    .items_center()
                    .justify_center()
                    .gap_2()
                    .child(caption("This computer is unavailable.", p))
                    .child(button(
                        format!("retry-reader-{key}"),
                        "Try again",
                        p,
                        cx,
                        move |s, w, cx| s.focus_reader(key, w, cx),
                    ))
            } else if session {
                self.conversation(key, room, window, cx)
            } else {
                self.welcome(key, width - right - rail, window, cx)
            };
            let bounds = pane.body.clone();
            let chat = column()
                .id(format!("pane-{key}"))
                .h_full()
                .flex_1()
                .min_h_0()
                .relative()
                .overflow_hidden()
                .track_scroll(&bounds)
                .font_family(cx.global::<Appearance>().conversation.clone())
                .when(scene, |el| {
                    el.child(
                        SceneBackdrop::new(
                            &self.scene,
                            conversation::pane_scene_place(true, scene_room, beside, limit),
                        )
                        .in_use(active_pane),
                    )
                })
                .on_drag_move(cx.listener(move |this, e: &DragMoveEvent<TabDrag>, _, cx| {
                    if this.state(cx).layout.shown(slot, key).is_none()
                        || !e.bounds.contains(&e.event.position)
                    {
                        return;
                    }
                    let drag = e.drag(cx);
                    let Some(id) = this.drag_key(drag, cx) else {
                        return;
                    };
                    let drop = edge(e.bounds, e.event.position);
                    let Some((next, _)) = this.state(cx).layout.placed(
                        id,
                        slot,
                        drop,
                        matches!(drag, TabDrag::Sidebar(_)),
                        this.state(cx).focused_tab(),
                    ) else {
                        return;
                    };
                    let landing = if next.vertical {
                        if next.panes[0].tabs.contains(&id) {
                            Placement::Top
                        } else {
                            Placement::Bottom
                        }
                    } else if next.panes[0].tabs.contains(&id) {
                        Placement::Left
                    } else {
                        Placement::Right
                    };
                    this.window_state
                        .update(cx, |state, _| state.layout.preview = Some((slot, landing)));
                    cx.notify();
                }))
                .on_drop(cx.listener(move |this, drag: &TabDrag, w, cx| {
                    if this.state(cx).layout.shown(slot, key).is_some() {
                        this.place_tab(
                            drag,
                            slot,
                            edge(bounds.bounds(), w.mouse_position()),
                            w,
                            cx,
                        );
                    }
                }))
                // The scene goes on behind the card. Only the conversation moves aside.
                .child(
                    column()
                        .flex_1()
                        .min_h_0()
                        .ml(px(before))
                        .mr(px(after))
                        .child(view),
                );
            // Only a single pane shares its title bar with the panel.
            body = body.child(
                column()
                    .h_full()
                    .flex_1()
                    .min_w_0()
                    .overflow_hidden()
                    .when(!split, |el| {
                        el.child(header(self, width - right, window, cx))
                    })
                    .children(find.take())
                    .child(
                        column()
                            .relative()
                            .flex_1()
                            .min_h_0()
                            .child(self.status_body(chat.min_h_0().flex_1(), position, window, cx))
                            .children(card.map(|card| self.mount_details(card, window, cx))),
                    ),
            );
        }
        if let Some(panel) = self.strip_for(key, cx) {
            let docked = (panel_shown || side) && !split && !replaces;
            let online = self.submissions.read(cx).online;
            let room = if docked && online {
                window_frame::room(window)
            } else {
                0.
            };
            if panel.read(cx).header_room != room {
                // A notice in the middle of a frame would be lost.
                cx.defer(move |cx| {
                    panel.update(cx, |panel, cx| {
                        panel.header_room = room;
                        cx.notify();
                    });
                });
            }
        }
        let max_panel = (width - rail - if split { 200. } else { MIN_CHAT }).min(900.);
        if side {
            body = body.child(
                div()
                    .h_full()
                    .w(px(right))
                    .flex_shrink_0()
                    .min_h_0()
                    .overflow_hidden()
                    .border_l_1()
                    .border_color(p.border)
                    .child(self.side_card(key, right, window, cx)),
            );
            if let Some(panel) = self.strip_for(key, cx) {
                body = body.child(self.panel_drag(slot, &panel, cx));
            }
            if !replaces {
                body = body.child(self.resize_bar(Some(slot), right, max_panel, cx));
            }
        } else if let Some(panel) = panel {
            let drag = self.panel_drag(slot, &panel, cx);
            let panel = self.right_panel(slot, &panel, window, cx);
            body = body
                .child(div().h_full().flex_shrink_0().w(px(right)).child(panel))
                .child(drag);
            if !replaces {
                body = body.child(self.resize_bar(Some(slot), right, max_panel, cx));
            }
        }
        if let Some(toast) = self.side_undo_toast(key, p, cx) {
            body = body.child(toast);
        }
        if replaces {
            // Without its chat, the panel carries the Find bar.
            column()
                .size_full()
                .child(header(self, width, window, cx))
                .children(find)
                .child(self.status_body(body, position, window, cx))
        } else if split {
            column()
                .size_full()
                .child(header(self, width, window, cx))
                .child(body)
        } else {
            body
        }
    }

    fn panel_drag(
        &self,
        slot: usize,
        panel: &Entity<Inspector>,
        cx: &App,
    ) -> impl IntoElement + use<> {
        let area = panel.read(cx).blank_header.clone();
        self.strips[slot].panel.mount_over(area)
    }

    /// The panel notifies what it changes itself, but the window owns the page
    /// that runs in it.
    fn right_panel(
        &self,
        slot: usize,
        panel: &Entity<Inspector>,
        window: &Window,
        cx: &App,
    ) -> AnyElement {
        let page = panel
            .read(cx)
            .html_id()
            .and_then(|id| self.pages.read(cx).file_card(id));
        let shown = Some((panel.entity_id(), page));
        let keep = self.panel_pages.borrow()[slot] == shown;
        self.panel_pages.borrow_mut()[slot] = shown;
        let style = StyleRefinement::default().size_full();
        region::show(panel, style, keep, window)
    }

    fn notice_text(message: &str) -> Stateful<Div> {
        let text = SharedString::from(message.to_owned());
        fill()
            .id("notice-text")
            .role(Role::Status)
            .aria_label(text.clone())
            .truncate()
            .child(text.clone())
            .tooltip(move |w, cx| {
                bytebite_code_native::tooltip::Tooltip::new(text.clone()).build(w, cx)
            })
    }

    fn connection_bar(&self, window: &Window, cx: &Cx) -> Div {
        let p = Palette::current(cx);
        let bar = row()
            .w_full()
            .h(px(BAR))
            .flex_shrink_0()
            .pr(px(8. + window_frame::room(window)))
            .gap(px(8.))
            .bg(p.panel)
            .border_b_1()
            .border_color(p.border)
            .child(
                div()
                    .w(px(if cfg!(target_os = "macos") { 90. } else { 24. }))
                    .h_full()
                    .flex_shrink_0()
                    .child(self.title_drag.connection.fixed()),
            )
            .child(
                fill()
                    .h_full()
                    .relative()
                    .flex()
                    .items_center()
                    .child(Self::notice_text("Disconnected. Retrying automatically."))
                    .child(
                        div()
                            .absolute()
                            .inset_0()
                            .child(self.title_drag.notice.fixed()),
                    ),
            );
        if self.recovery.connecting() {
            bar.child(div().flex_shrink_0().child("Reconnecting…"))
        } else {
            bar.child(button("reconnect", "Reconnect", p, cx, Self::reconnect))
        }
    }

    fn sidebar_limit(&self, total: f32, sessions: bool, split: bool, cx: &App) -> f32 {
        let single_panel = !split
            && sessions
            && !self.state(cx).on_remote_tab()
            && (self.panel_for(self.state(cx).active, cx).is_some()
                || self.side_shown(self.state(cx).active, cx));
        let min = if !sessions {
            400.
        } else if single_panel {
            MIN_CHAT + MIN_PANEL
        } else {
            MIN_CHAT
        };
        (total - min).min(500.)
    }

    fn sidebar_extent(&self, total: f32, sessions: bool, split: bool, cx: &App) -> f32 {
        let limit = self.sidebar_limit(total, sessions, split, cx);
        if self.state(cx).sidebar && limit >= 220. {
            self.state(cx).sidebar_width.min(limit)
        } else {
            0.
        }
    }

    fn pane_width(frame: f32, split: bool, stacked: bool) -> f32 {
        if split {
            (frame / if stacked { 1. } else { 2. }).max(320.)
        } else {
            frame
        }
    }

    fn replaces_chat(width: f32, split: bool, panel: bool, side: bool) -> bool {
        (panel || side) && split && width < 400. || side && !split && width < MIN_CHAT + MIN_PANEL
    }

    // A hidden editor cannot receive the next shortcut. Use the same
    // geometry as the frame, including the sidebar and stacked panes.
    pub(super) fn panel_covers_editor(&self, window: &Window, cx: &App) -> bool {
        self.panel_covers_chat(self.state(cx).active, window, cx)
    }

    pub(super) fn panel_covers_chat(&self, key: TabId, window: &Window, cx: &App) -> bool {
        let panel = self.panel_for(key, cx).is_some();
        let side = self.side_shown(key, cx);
        if !panel && !side {
            return false;
        }
        let split = self.state(cx).layout.split();
        let total = window.viewport_size().width.as_f32();
        let width = Self::pane_width(
            total - self.sidebar_extent(total, true, split, cx),
            split,
            self.state(cx).layout.vertical,
        );
        Self::replaces_chat(width, split, panel, side)
    }

    fn workbench(&mut self, window: &mut Window, cx: &mut Cx) -> Div {
        if !cx.has_active_drag() && self.state(cx).layout.preview.is_some() {
            self.window_state
                .update(cx, |state, _| state.layout.preview = None);
        }
        let total = window.viewport_size().width.as_f32();
        let p = Palette::current(cx);
        let sessions = !self.state(cx).library && !self.state(cx).settings;
        let split = sessions && self.state(cx).layout.split();
        let stacked = split && self.state(cx).layout.vertical;
        let sidebar = self.sidebar_extent(total, sessions, split, cx);
        let collapsed = sidebar == 0.;
        let listing = sidebar > 0. || self.state(cx).peeking();
        let observe = listing && self.usage_watch.visible && window.is_visible();
        let mut refresh = i64::MAX;
        if !listing {
            self.sidebar
                .read(cx)
                .sidebar_state
                .row_refresh
                .set(i64::MAX);
        }
        if listing && self.sidebar.read(cx).activity {
            if self.sidebar.read(cx).sidebar_state.refresh <= chrono::Utc::now().timestamp_millis()
            {
                self.rebuild_sidebar(cx);
                // A scene tick may reach the grouping deadline before the
                // clock notifies the desktop. Refresh those rows as well.
                let rows = self.sidebar.read(cx).session_rows.entity_id();
                cx.defer(move |cx| cx.notify(rows));
            }
            refresh = self.sidebar.read(cx).sidebar_state.refresh;
        }
        let surface = bytebite_code_native::appearance::surface(cx);
        let mut main = row()
            .w_full()
            .flex_1()
            .min_h_0()
            .items_stretch()
            .overflow_hidden();
        if sidebar > 0. {
            main = main.child(
                column()
                    .w(px(sidebar))
                    .h_full()
                    .flex_shrink_0()
                    .child(self.navigation_bar(sidebar, window, cx))
                    .child(self.bar_drag.mount())
                    .child(div().min_h_0().flex_1().child(sidebar::frame(
                        self.sidebar.read(cx).frame.clone(),
                        self.status_bar(StatusPosition::Sidebar, window, cx),
                        cx,
                    ))),
            );
        }
        let frame_width = total - sidebar;
        // Only the row at the very top meets the window's buttons.
        let controls = if self.submissions.read(cx).online {
            window_frame::room(window)
        } else {
            0.
        };
        let mounted = std::cell::Cell::new([false; 2]);
        let header = |this: &Self,
                      pane: Option<&Pane>,
                      first: bool,
                      end: f32,
                      width: f32,
                      window: &Window,
                      cx: &App| {
            let inset = first && sidebar == 0.;
            let room = if inset { COLLAPSED_BAR } else { 0. };
            let mut bar = row().w_full().h(px(BAR)).flex_shrink_0();
            if inset {
                bar = bar.child(this.navigation_bar(0., window, cx));
            }
            if let Some(pane) = pane {
                let mut slots = mounted.get();
                slots[pane.slot] = true;
                mounted.set(slots);
                let strip = &this.strips[pane.slot];
                bar = bar.child(Region::mount(
                    &strip.region,
                    Strip {
                        slot: pane.slot,
                        width: width - room - end,
                        split,
                        focused: split && this.state(cx).focused_tab() == pane.current,
                    },
                    StyleRefinement::default().flex_1().min_w_0().h(px(BAR)),
                    window,
                    cx,
                ));
                bar = bar.child(strip.drag.mount());
            } else {
                bar = bar.child(fill().h_full().child(this.title_drag.empty.fixed()));
            }
            if end > 0. {
                let beside = div().w(px(end)).h_full().flex_shrink_0();
                bar = bar.child(beside.child(this.title_drag.controls.fixed()));
            }
            bar
        };
        if !sessions || self.state(cx).layout.panes.is_empty() {
            let pane = if self.state(cx).library {
                None
            } else if self.state(cx).settings {
                self.state(cx)
                    .layout
                    .panes
                    .iter()
                    .find(|pane| Some(pane.slot) == self.state(cx).layout.settings_slot)
            } else {
                self.state(cx).layout.pane(self.state(cx).active)
            };
            let mut frame = column().flex_1().h_full().bg(surface).child(header(
                self,
                pane,
                true,
                controls,
                frame_width,
                window,
                cx,
            ));
            let position = collapsed.then(|| StatusPosition::collapsed(frame_width));
            let page = if self.state(cx).settings {
                fill().min_h_0().child(self.preferences.clone())
            } else if self.state(cx).library {
                self.extensions.update(cx, |view, cx| {
                    view.set_panel_width(frame_width - StatusPosition::reserved(position), cx)
                });
                fill().min_h_0().child(self.extensions.clone())
            } else {
                column()
                    .flex_1()
                    .items_center()
                    .justify_center()
                    .child(button(
                        "recover-draft",
                        "Retry opening draft",
                        p,
                        cx,
                        |s, w, cx| s.open(None, false, w, cx),
                    ))
            };
            frame = frame.child(self.status_body(page, position, window, cx));
            main = main.child(frame);
        } else {
            let columns = if split && !stacked { 2. } else { 1. };
            let width = Self::pane_width(frame_width, split, stacked);
            // Panes too narrow for the window's buttons start below them. Otherwise the row
            // would scroll under the buttons, and a click on Close pane could close the window.
            let below = split && controls > 0. && width < 320. + controls;
            let corner = if stacked { 0. } else { columns - 1. } as usize;
            let mut groups = div()
                .flex()
                .relative()
                .size_full()
                .when(stacked, |el| el.flex_col())
                .when(split, |el| {
                    el.min_w(px(320. * columns))
                        .min_h(px(if stacked { 560. } else { 280. }))
                });
            for (i, pane) in self.state(cx).layout.panes.clone().iter().enumerate() {
                let frame = column()
                    .flex_1()
                    .min_h_0()
                    .overflow_hidden()
                    .bg(surface)
                    .when(i > 0 && stacked, |el| {
                        el.border_t_1().border_color(p.border)
                    })
                    .when(i > 0 && !stacked, |el| {
                        el.border_l_1().border_color(p.border)
                    })
                    .child(self.pane_body(
                        pane,
                        width,
                        collapsed && i == usize::from(stacked),
                        window,
                        cx,
                        |this, available, window, cx| {
                            // A panel beside the conversation has the corner then.
                            let ends = i == corner && !below && available == width;
                            let end = if ends { controls } else { 0. };
                            header(this, Some(pane), i == 0, end, available, window, cx)
                        },
                    ));
                groups = groups.child(frame);
            }
            if let Some((_, landing)) = self.state(cx).layout.preview
                && !matches!(landing, Placement::Strip(_))
            {
                groups = groups.child(
                    div()
                        .absolute()
                        .inset_0()
                        .bg(p.foreground.opacity(0.12))
                        .rounded(px(12.))
                        .border_2()
                        .border_color(p.ring)
                        .when(landing == Placement::Left, |el| el.right(relative(0.5)))
                        .when(landing == Placement::Right, |el| el.left(relative(0.5)))
                        .when(landing == Placement::Top, |el| el.bottom(relative(0.5)))
                        .when(landing == Placement::Bottom, |el| el.top(relative(0.5))),
                );
            }
            main = main.child(
                column()
                    .flex_1()
                    .h_full()
                    .when(below, |el| {
                        let above = div().h(px(BAR)).flex_shrink_0().bg(surface);
                        el.child(above.child(self.title_drag.above_panes.fixed()))
                    })
                    .child(
                        fill()
                            .w_full()
                            .min_h_0()
                            .id("pane-layout")
                            .overflow_scroll()
                            .child(groups),
                    ),
            );
        }
        // The virtual list builds its rows during layout, and the strips draw
        // after it. Collect their deadlines before arming one wakeup for rows,
        // tabs and grouping.
        let mounted = mounted.get();
        cx.defer_in(window, move |this, window, cx| {
            // A page can cover a strip, which then keeps a deadline that only
            // drawing it would move. It has no mark to refresh.
            let strips = this.strips.iter().zip(mounted);
            let refresh = strips
                .filter(|(_, mounted)| *mounted)
                .map(|(strip, _)| strip.refresh.get())
                .fold(refresh, i64::min);
            let visible = this.usage_watch.visible && window.is_visible();
            let observe = observe && !this.closing();
            Sidebar::settle_frame(&this.sidebar, listing, observe, visible, refresh, cx);
        });
        let mut area = column()
            .size_full()
            .relative()
            .overflow_hidden()
            .on_drag_move(cx.listener(|this, _: &DragMoveEvent<TabDrag>, window, cx| {
                if cx.active_drag_cursor_style() != Some(CursorStyle::ClosedHand) {
                    cx.set_active_drag_cursor_style(CursorStyle::ClosedHand, window);
                }
                if this
                    .window_state
                    .update(cx, |state, _| state.layout.preview.take())
                    .is_some()
                {
                    cx.notify();
                }
            }))
            .when(!self.submissions.read(cx).online, |el| {
                el.child(self.connection_bar(window, cx))
            })
            .child(main);
        if sidebar > 0. {
            area = area.child(
                self.resize_bar(
                    None,
                    sidebar,
                    self.sidebar_limit(total, sessions, split, cx),
                    cx,
                )
                .when(!self.submissions.read(cx).online, |el| el.top(px(2. * BAR))),
            );
        }
        if self.upgrade_notice
            && !self.state(cx).covered()
            && !self.state(cx).onboarding()
            && !self.closing()
        {
            area = area.child(
                panel(p)
                    .absolute()
                    .left(px(12.))
                    // Keep the archive tray and its short-lived Undo reachable.
                    .bottom(px(if sidebar > 0. { 128. } else { 48. }))
                    .occlude()
                    .child(
                        row()
                            .gap_1()
                            .child(
                                caption(concat!("Updated to ", env!("CARGO_PKG_VERSION")), p)
                                    .id("upgrade-status")
                                    .role(Role::Status),
                            )
                            .child(
                                button(
                                    "upgrade-notes",
                                    "What's New?",
                                    p,
                                    cx,
                                    |this, window, cx| {
                                        this.upgrade_notice = false;
                                        this.focus_editor(window, cx);
                                        Preferences::open_release_notes(
                                            Palette::current(cx),
                                            window,
                                            cx,
                                        );
                                        cx.notify();
                                    },
                                )
                                .text_color(p.accent),
                            )
                            .child(icon(
                                "dismiss-upgrade",
                                "Dismiss",
                                "x",
                                p,
                                cx,
                                |this, window, cx| {
                                    this.upgrade_notice = false;
                                    this.focus_editor(window, cx);
                                    cx.notify();
                                },
                            )),
                    ),
            );
        }
        if collapsed && !self.state(cx).sidebar {
            // One footer moves between the frame and the card.
            let footer = if self.state(cx).peeking() {
                self.status_bar(StatusPosition::Sidebar, window, cx)
            } else {
                Empty.into_any_element()
            };
            area = self
                .sidebar
                .update(cx, |s, cx| s.sidebar_edge(area, footer, window, cx));
        }
        if listing {
            area = area.children(
                self.sidebar
                    .update(cx, |s, cx| activity::preview::overlay(s, window, cx)),
            );
        }
        if let Some(search) = &self.search
            && !search.read(cx).is_find()
        {
            area = area
                .child(
                    div()
                        .absolute()
                        .inset_0()
                        .bg(black().opacity(if p.dark { 0.56 } else { 0.36 }))
                        .occlude()
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(|this, _, w, cx| {
                                this.close_search(w, cx);
                                cx.stop_propagation();
                            }),
                        ),
                )
                .child(
                    row()
                        .absolute()
                        .top(px(96.))
                        .w_full()
                        .justify_center()
                        .child(search.clone()),
                );
        }
        // Find is non-modal. A menu opened from the still-visible workspace
        // must paint above it, including its outside-click dismissal layer.
        if (self.search.is_none() || self.visible_find(cx))
            && let Some(menu) = self.menu(window, cx)
        {
            // A press outside a menu closes it and still reaches what it hit.
            // A dialog keeps the window behind it, and the control that
            // opened the menu would open it again.
            let modal = self.menu_is_dialog(cx);
            // A menu of a right click has no such control. Its outside press
            // must not act on the row under it.
            let held = modal || self.state(cx).menu_trigger.is_none();
            area = area
                .child(
                    div()
                        .absolute()
                        .inset_0()
                        .when(modal, |el| {
                            el.bg(black().opacity(if p.dark { 0.56 } else { 0.36 }))
                        })
                        .when(held, |el| el.occlude())
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(move |this, event: &MouseDownEvent, w, cx| {
                                let opener = this.state(cx).menu_anchor.contains(&event.position);
                                this.dismiss_menu(w, cx);
                                if held || opener {
                                    cx.stop_propagation();
                                }
                            }),
                        ),
                )
                .child(menu);
        }
        area
    }

    fn disarm_stop(&mut self, cx: &mut Cx) {
        if self.escape.take().is_some() {
            cx.notify();
        }
    }

    pub(super) fn dismiss_picker(
        &mut self,
        _: &gpui_component::input::Escape,
        window: &mut Window,
        cx: &mut Cx,
    ) {
        // The input clears marked text on the first press. Its key repeats
        // must not dismiss the picker after the marked text is gone.
        if matches!(self.escape_press, EscapePress::Preedit) || composing(window, cx) {
            return;
        }
        if !matches!(self.escape_press, EscapePress::Repeated) && self.dismiss(cx) {
            self.focus_editor(window, cx);
        }
        cx.stop_propagation();
    }

    fn capture(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Cx) {
        let key = event.keystroke.key.as_str();
        // Replayed downs can lack the repeat flag. Ignore them for Stop but
        // let the focused control (for example the terminal) handle them.
        if key == "escape"
            && (event.is_held
                || matches!(
                    self.escape_press,
                    EscapePress::Preedit | EscapePress::Repeated
                ))
        {
            return;
        }
        let armed = self.escape.take();
        if armed.is_some() {
            cx.notify();
        }
        if self.question_key(event, window, cx) {
            return;
        }
        // The prompt or dialog owns keys until it closes. In particular,
        // Escape must not cancel an edit or arm Stop behind it.
        if window.has_active_prompt() || window.has_active_dialog(cx) {
            return;
        }
        if let Some(media) = self.visible_gallery(cx) {
            media
                .clone()
                .update(cx, |view, cx| view.gallery_key(event, window, cx));
            return;
        }
        if self.import_key(event, window, cx) || self.attachment_key(event, window, cx) {
            return;
        }
        #[cfg(target_os = "linux")]
        if self.pages.read(cx).receives_keys(window) {
            self.escape = None;
            return;
        }
        if event.keystroke.key == "escape" && cx.stop_active_drag(window) {
            self.window_state
                .update(cx, |state, _| state.layout.preview = None);
            self.sidebar
                .update(cx, |rail, cx| rail.close_sidebar_peek(window, cx));
            cx.stop_propagation();
            return;
        }
        if matches!(key, "left" | "escape")
            && !event.keystroke.modifiers.modified()
            && self.leave_filter(window, cx)
        {
            window.prevent_default();
            cx.stop_propagation();
            return;
        }
        if self.state(cx).popover.is_some()
            && !event.keystroke.modifiers.modified()
            && event.keystroke.key == "escape"
        {
            self.dismiss_menu(window, cx);
            cx.stop_propagation();
            return;
        }
        if self.menu_key(event, window, cx) {
            window.prevent_default();
            cx.stop_propagation();
            return;
        }
        // An expanded preview owns Escape. A hidden Find bar, queue edit
        // or Stop shortcut must not act on the same key.
        if key == "escape" && self.expanded_preview(cx) {
            if !event.keystroke.modifiers.modified() && self.escape_file_viewer(window, cx) {
                cx.stop_propagation();
            }
            return;
        }
        if key == "escape"
            && !event.keystroke.modifiers.modified()
            && self
                .sidebar
                .update(cx, |rail, cx| rail.dismiss_session_preview(cx))
        {
            window.prevent_default();
            cx.stop_propagation();
            return;
        }
        if key == "escape" && self.state(cx).peeking() && self.state(cx).popover.is_none() {
            self.sidebar
                .update(cx, |rail, cx| rail.close_sidebar_peek(window, cx));
            window.prevent_default();
            cx.stop_propagation();
            return;
        }
        // A click on a transcript control moves focus out of Find. Escape
        // still belongs to the bar, ahead of queue edits and the Stop shortcut.
        if key == "escape"
            && !event.keystroke.modifiers.modified()
            && self.visible_find(cx)
            && !self.suggestions.read(cx).is_open()
        {
            self.close_search(window, cx);
            cx.stop_propagation();
            return;
        }
        if self.state(cx).library
            && key == "escape"
            && !event.keystroke.modifiers.modified()
            && window.focused_input(cx).is_none()
        {
            self.close_surface(window, cx);
            cx.stop_propagation();
            return;
        }
        if self.state(cx).covered() || event.keystroke.modifiers.modified() {
            return;
        }
        let target =
            if self.side_replaces(self.state(cx).active, cx) || self.side_focused(window, cx) {
                let Some(side) = self.side_of(self.state(cx).active, cx) else {
                    return;
                };
                side
            } else {
                self.state(cx).active
            };
        if key == "escape"
            && let Some(view) = self.tabs.get(&target)
            && view.update(cx, |tab, cx| tab.escape_queue_edit(window, cx))
        {
            return;
        }
        if let Some(tab) = self.tab(target, cx)
            && tab.input.read(cx).is_composing()
        {
            return;
        }
        let view = self.tabs.get(&target).cloned();
        if let Some(view) = &view
            && view.update(cx, |tab, cx| tab.suggestion_key(key, window, cx))
        {
            return;
        }
        if key != "escape" {
            return;
        }
        if self.return_from_page(window, cx) {
            cx.stop_propagation();
            return;
        }
        if target == self.state(cx).active
            && view.is_some_and(|view| view.update(cx, |tab, cx| tab.escape_passage(window, cx)))
        {
            cx.stop_propagation();
            return;
        }
        // The card comes before Stop.
        if self.details.is_some() && self.close_details(window, cx) {
            cx.stop_propagation();
            return;
        }
        if let Some(tab) = self.tab(target, cx)
            && tab.input.focus_handle(cx).is_focused(window)
            && let Some(turn) = (if tab.is_side(cx) {
                tab.side_stop_turn(cx)
            } else {
                tab.active_turn()
            })
            .filter(|turn| turn.status == TurnStatus::Working)
            .map(|turn| turn.id.clone())
        {
            if armed.is_some_and(|a| a.matches(target, &turn)) {
                self.stop_turn(target, &turn, cx);
            } else {
                self.escape = Some(StopConfirmation::arm(target, turn, cx));
            }
        } else {
            return;
        }
        cx.stop_propagation();
        cx.notify();
    }

    pub(super) fn can_select_tab(&self, cx: &Cx) -> bool {
        self.external.is_none()
            && !self.state(cx).onboarding()
            && !self.attachment_open(cx)
            && (self.search.is_none() || self.visible_find(cx))
            && !self.expanded_preview(cx)
            && !self.state(cx).switching_peer
            && (!self.state(cx).settings || self.preferences.read(cx).can_close())
    }

    fn step_session(&mut self, direction: i8, w: &mut Window, cx: &mut Cx) {
        // A focused empty composer still owns plain Up (recall), but the
        // modified arrows navigate. Never move a caret or abandon IME text.
        if direction != 0
            && let Some(field) = w.focused_input(cx)
            && !matches!(field, gpui_component::input::AnyInputState::Textarea(ref input)
                if self.tabs.values().map(|view|view.read(cx)).any(|tab| tab.input == *input)
                    && input.read(cx).text().len() == 0
                    && !input.read(cx).is_composing())
        {
            cx.propagate();
            return;
        }
        if self.can_select_tab(cx) {
            self.sidebar
                .update(cx, |rail, cx| rail.step_sidebar(direction, w, cx));
        }
    }

    fn ready_for_navigation(&mut self, cx: &mut Cx) -> bool {
        !self.state(cx).covered()
            && !self.attachment_open(cx)
            && !self.expanded_preview(cx)
            && self.dismiss(cx)
    }

    fn ready_for_shell_shortcut(&mut self, cx: &mut Cx) -> bool {
        if self.state(cx).settings {
            self.can_select_tab(cx) && self.search.is_none()
        } else {
            self.ready_for_window_navigation(cx)
        }
    }

    fn ready_for_window_navigation(&mut self, cx: &mut Cx) -> bool {
        if self.state(cx).library || self.state(cx).on_remote_tab() {
            self.can_select_tab(cx) && self.search.is_none() && self.dismiss(cx)
        } else {
            self.ready_for_navigation(cx)
        }
    }

    pub(super) fn can_go_back(&self, cx: &App) -> bool {
        self.state(cx).settings
            || self.state(cx).library
            || self.search.is_some()
            || self.navigation_target(true, cx).is_some()
    }

    fn navigate_back(&mut self, window: &mut Window, cx: &mut Cx) {
        if self.state(cx).settings && self.search.is_none() && self.state(cx).popover.is_none() {
            if self.can_select_tab(cx) && !self.modal_blocks_input(window, cx) {
                self.hide_settings(window, cx);
            }
        } else if self.state(cx).settings || self.state(cx).library || self.search.is_some() {
            self.close_surface(window, cx);
        } else {
            self.navigate(true, window, cx);
        }
    }

    fn close_surface(&mut self, window: &mut Window, cx: &mut Cx) {
        if self
            .focused_peer(cx)
            .is_some_and(|peer| peer.update(cx, |view, cx| view.dismiss_import(window, cx)))
        {
            return;
        }
        if self.external.is_some() {
            if !self.importing() {
                self.end_import(window, cx);
            }
            return;
        }
        if self.dismiss_attachment(cx) {
            self.focus_editor(window, cx);
            return;
        }
        if self.state(cx).onboarding() {
            return;
        }
        if self.return_from_page(window, cx) {
            return;
        }
        if self.state(cx).popover.is_some() {
            self.dismiss_menu(window, cx);
            return;
        }
        if self.search.is_some() {
            self.close_search(window, cx);
            return;
        } else if self.state(cx).library {
            self.supersede_traversal();
            if self.extensions.update(cx, |view, cx| view.back(window, cx)) {
                return;
            }
            self.window_state
                .update(cx, |state, _| state.library = false);
        } else if self.state(cx).settings {
            self.close_settings(window, cx);
            return;
        } else if self.state(cx).on_remote_tab() {
            if self.state(cx).layout.keys().len() == 1 {
                self.request_close(false, window, cx);
                return;
            }
            self.close_tab(self.state(cx).focused_tab(), window, cx);
            return;
        } else if self.side_focused(window, cx) {
            self.hide_side(self.state(cx).active, window, cx);
            return;
        } else if self.state(cx).layout.keys().len() == 1 {
            // Only the window command closes the last tab's window. Clicking
            // the tab's close button still leaves the New session draft.
            self.request_close(false, window, cx);
            return;
        } else {
            self.close_tab(self.state(cx).active, window, cx);
            return;
        }
        self.sync_surface(window, cx);
        self.focus_editor(window, cx);
    }
}

// A command chosen from the system menu can arrive without a key or a mouse
// event in this window. It also interrupts a pair of Escape presses.
fn frame_action<A: gpui::Action>(
    cx: &Cx,
    handle: impl Fn(&mut Desktop, &A, &mut Window, &mut Cx) + 'static,
) -> impl Fn(&A, &mut Window, &mut App) + 'static {
    cx.listener(move |this, action, window, cx| {
        this.disarm_stop(cx);
        if !this.modal_blocks_input(window, cx)
            && this.state(cx).popover.is_none()
            && (this.search.is_none() || this.visible_find(cx))
        {
            handle(this, action, window, cx);
        }
    })
}

impl Desktop {
    /// Closes what the coming frame may no longer show. These read the frame's
    /// own facts: window visibility and width, an active drag, a dialog, focus.
    /// Most of them change without an event, and a cover that misses one leaves
    /// a page or a viewer over the wrong Session.
    fn settle_frame(&mut self, window: &mut Window, cx: &mut Cx) {
        self.start_when_visible(window, cx);
        self.sync_attachments(window, cx);
        self.sync_file_viewer(window, cx);
        self.rest_scene(window, cx);
        self.sync_file_drag(window, cx);
        self.settle_side_width(window, cx);
        let moved = self.sync_selection(cx);
        if self.state(cx).peeking()
            && !self
                .sidebar
                .update(cx, |rail, cx| rail.can_peek(window, cx))
        {
            self.sidebar
                .update(cx, |rail, cx| rail.retire_sidebar_peek(window, cx));
        }
        let covered = self.pages_covered(window, cx);
        // The viewer over the window covers every page but its own.
        let pages_gone = covered && (!self.file_viewer.is_open() || self.page_obscured(window, cx));
        if pages_gone && self.pages.read(cx).active() {
            self.pages.update(cx, |pages, _| pages.cover());
        }
        // A conversation mounts and drops its pages while it is drawn.
        let uncovered = std::mem::replace(&mut self.covered_pages, covered) != covered;
        if !std::mem::take(&mut self.refreshed) && (moved || uncovered) {
            let desktop = cx.entity_id();
            cx.defer(move |cx| cx.notify(desktop));
        }
        if self.pages.read(cx).active() {
            self.pages.update(cx, |pages, cx| {
                pages.retain_current(&self.tabs, self.model.read(cx), cx)
            });
        }
        self.prune_file_pages(cx);
    }
}

impl Render for Desktop {
    fn render(&mut self, _: &mut Window, _: &mut Cx) -> impl IntoElement {
        self.frame.clone()
    }
}

impl repaint::Framed for Desktop {
    fn frame(&mut self, window: &mut Window, cx: &mut Cx) -> AnyElement {
        // A system change refreshes GPUI without changing the saved preference.
        if Theme::global(cx).cursor_blink.is_steady() != cx.reduce_motion() {
            let blink = bytebite_code_native::appearance::caret_policy(cx);
            Theme::update(cx, |theme| theme.cursor_blink = blink);
            if cx.reduce_motion() {
                self.settle_reveals(cx);
            }
        }
        let content = self.window_content(window, cx);
        let desktop = cx.weak_entity();
        let close = move |window: &mut Window, cx: &mut App| {
            let _ = desktop.update(cx, |this, cx| this.request_close(false, window, cx));
        };
        window_frame::over(content, Palette::current(cx), close, window)
    }
}

impl Desktop {
    fn window_content(&mut self, window: &mut Window, cx: &mut Cx) -> AnyElement {
        #[cfg(feature = "driver")]
        {
            self.render_count += 1;
            acceptance::visible::start_frame(&self.shown_tabs(cx), window, cx);
        }
        if self.close_phase.finishing() {
            self.sidebar.update(cx, |s, _| s.sidebar_clock = None);
            self.sidebar
                .update(cx, |rail, cx| rail.sync_activity_computers(false, cx));
            // Unmount interactive descendants, including the platform input
            // handler. An overlay alone leaves focused editors accepting paste.
            let p = Palette::current(cx);
            return column()
                .size_full()
                .bg(p.background)
                .text_color(p.foreground)
                .track_focus(&self.focus)
                .items_center()
                .justify_center()
                .child(concat!("Closing ", native_app_name!(), "…"))
                .into_any_element();
        }
        self.settle_frame(window, cx);
        if self.state(cx).workspace_covered() {
            // No pane is drawn that could show the card.
            self.follow_details(false, window, cx);
        }
        let p = Palette::current(cx);
        let mut root =
            crate::clipboard::capture_editor_copies(column())
                .size_full()
                .relative()
                .overflow_hidden()
                .text_color(p.foreground)
                .text_size(px(p.ui_size))
                .line_height(relative(1.4))
                .track_focus(&self.focus)
                .child(self.file_drop_listener(cx))
                .on_drag_move(cx.listener(|s, e: &DragMoveEvent<ExternalPaths>, w, cx| {
                    s.begin_file_drag(e, w, cx)
                }))
                .on_action(cx.listener(|s, _: &Quit, w, cx| {
                    s.disarm_stop(cx);
                    if !w.has_active_prompt() {
                        s.request_close(true, w, cx);
                    }
                }))
                .on_action(frame_action(cx, |s, _: &NewSession, w, cx| {
                    if s.can_select_tab(cx) {
                        s.open(None, false, w, cx);
                    }
                }))
                .on_action(frame_action(cx, |s, _: &NewTab, w, cx| {
                    if s.can_select_tab(cx) {
                        s.open(None, true, w, cx);
                    }
                }))
                .on_action(frame_action(cx, |s, _: &KeyboardShortcuts, w, cx| {
                    if s.can_select_tab(cx) {
                        s.toggle(Popover::Shortcuts, w, cx);
                    }
                }))
                .on_action(frame_action(cx, |s, _: &Waiting, w, cx| {
                    s.step_session(0, w, cx)
                }))
                .on_action(frame_action(cx, |s, _: &NextSession, w, cx| {
                    s.step_session(1, w, cx)
                }))
                .on_action(frame_action(cx, |s, _: &PreviousSession, w, cx| {
                    s.step_session(-1, w, cx)
                }))
                .on_action(frame_action(cx, |s, _: &Back, w, cx| {
                    s.navigate_back(w, cx)
                }))
                .on_action(frame_action(cx, |s, _: &Forward, w, cx| {
                    s.navigate(false, w, cx)
                }))
                .on_action(frame_action(cx, |s, _: &ProjectsView, _, cx| {
                    if s.can_select_tab(cx) {
                        s.sidebar
                            .update(cx, |rail, cx| rail.sidebar_setting(false, None, cx));
                    }
                }))
                .on_action(frame_action(cx, |s, _: &ActivityView, _, cx| {
                    if s.can_select_tab(cx) {
                        s.sidebar
                            .update(cx, |rail, cx| rail.sidebar_setting(true, None, cx));
                    }
                }))
                .on_action(cx.listener(|s, _: &CloseTab, w, cx| {
                    s.disarm_stop(cx);
                    if !s.modal_blocks_input(w, cx) && s.state(cx).popover.is_none() {
                        s.close_surface(w, cx);
                    }
                }))
                .on_action(frame_action(cx, |s, _: &Settings, w, cx| {
                    if s.ready_for_window_navigation(cx) {
                        s.show_settings(false, w, cx);
                    }
                }))
                .on_action(frame_action(cx, |s, _: &ToggleSidebar, window, cx| {
                    if !composing(window, cx) && s.ready_for_shell_shortcut(cx) {
                        s.toggle_sidebar(window, cx);
                    }
                }))
                .on_action(frame_action(cx, |s, _: &TogglePanel, w, cx| {
                    if s.ready_for_navigation(cx) && s.summary(s.state(cx).active, cx).is_some() {
                        s.toggle_changes(w, cx);
                    }
                }))
                .on_action(frame_action(cx, |s, _: &Split, w, cx| {
                    if s.ready_for_window_navigation(cx) {
                        s.toggle_split(w, cx);
                    }
                }))
                .on_action(frame_action(cx, |s, _: &NextTab, w, cx| {
                    if s.ready_for_window_navigation(cx) {
                        s.cycle(false, w, cx);
                    }
                }))
                .on_action(frame_action(cx, |s, _: &PreviousTab, w, cx| {
                    if s.ready_for_window_navigation(cx) {
                        s.cycle(true, w, cx);
                    }
                }))
                .on_action(frame_action(cx, |s, _: &Search, w, cx| {
                    if !composing(w, cx) && s.ready_for_shell_shortcut(cx) {
                        s.show_search(false, w, cx);
                    }
                }))
                .on_action(frame_action(cx, |s, _: &Find, w, cx| {
                    if composing(w, cx) {
                        return;
                    }
                    if s.visible_find(cx)
                        && !s.attachment_open(cx)
                        && s.state(cx).popover.is_none()
                        && let Some(search) = &s.search
                    {
                        search.update(cx, |search, cx| search.select_query(w, cx));
                    } else if s.ready_for_navigation(cx) {
                        s.show_search(true, w, cx);
                    }
                }))
                .capture_action(cx.listener(|this, _: &crate::search::Dismiss, _, cx| {
                    if matches!(
                        this.escape_press,
                        EscapePress::Preedit | EscapePress::Repeated
                    ) {
                        cx.stop_propagation();
                    }
                }))
                .capture_key_down(cx.listener(Self::capture))
                .capture_key_up(cx.listener(|this, event: &gpui::KeyUpEvent, _, _| {
                    if event.keystroke.key == "escape" {
                        this.escape_press = EscapePress::Up;
                    }
                }))
                .capture_any_mouse_down(cx.listener(|this, _, _, cx| this.disarm_stop(cx)))
                .on_mouse_move(cx.listener(|s, event: &MouseMoveEvent, window, cx| {
                    if !event.dragging() {
                        if s.drag.take().is_some() {
                            App::notify(cx, s.frame.entity_id());
                        }
                    } else if let Some(drag) = s.drag {
                        s.resize(drag, event.position.x.as_f32(), window, cx);
                    }
                }))
                .on_mouse_up(
                    MouseButton::Left,
                    cx.listener(|s, _, _, cx| {
                        if s.drag.take().is_some() {
                            App::notify(cx, s.frame.entity_id());
                        }
                    }),
                );
        let standalone = if self.state(cx).onboarding() {
            Some(
                column()
                    .size_full()
                    .bg(p.sidebar)
                    .px(px(8.))
                    .pb(px(8.))
                    .child(
                        div()
                            .w_full()
                            .h(px(BAR))
                            .flex_none()
                            .child(self.title_drag.setup.fixed()),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_h_0()
                            .rounded(px(16.))
                            .overflow_hidden()
                            .child(self.preferences.clone()),
                    ),
            )
        } else {
            self.expanded_page(window, cx)
        };
        self.sync_updated_notice(window, cx);
        if let Some(view) = standalone {
            // No hidden input or command target participates in focus traversal.
            self.sidebar.update(cx, |s, _| s.sidebar_clock = None);
            self.sidebar
                .update(cx, |rail, cx| rail.sync_activity_computers(false, cx));
            root = root.bg(p.background);
            if !self.submissions.read(cx).online {
                root = root
                    .child(self.connection_bar(window, cx))
                    .child(fill().relative().min_h_0().child(view));
            } else {
                root = root.child(view);
            }
        } else {
            root = root.child(self.workbench(window, cx));
        }
        if let Some(problem) = self.storage_notice(cx) {
            root = root.child(problem.when(!self.submissions.read(cx).online, |el| {
                el.top(px(42. + BAR))
            }));
        } else if let Some(notice) = self.notices.read(cx).text.as_deref().or_else(|| {
            if self.preferences.read(cx).showing_notifications() {
                None
            } else {
                self.notifications.save_feedback()
            }
        }) {
            let notification = self.notices.read(cx).text.is_none();
            let find_open = self
                .search
                .as_ref()
                .is_some_and(|search| search.read(cx).is_find());
            root = root.child(
                row()
                    .absolute()
                    .top(px(if self.submissions.read(cx).online {
                        BAR + 16.
                    } else {
                        2. * BAR + 16.
                    }))
                    .when(find_open, |el| el.left(px(16.)))
                    .when(!find_open, |el| el.right(px(16.)))
                    .max_w(px(530.).min(window.viewport_size().width - px(32.)))
                    .occlude()
                    .shadow_lg()
                    .rounded(px(12.))
                    .p(px(10.))
                    .bg(p.panel)
                    .border_1()
                    .border_color(p.border)
                    .gap(px(10.))
                    .child(Self::notice_text(notice))
                    .child(icon(
                        "dismiss-notice",
                        "Dismiss",
                        "x",
                        p,
                        cx,
                        move |s, _, cx| {
                            if notification {
                                s.notifications.dismiss_save_feedback();
                            } else {
                                s.notices.clear(cx);
                            }
                            cx.notify();
                        },
                    )),
            );
        }
        let media = self.visible_gallery(cx).cloned();
        let picture = media.and_then(|media| media.update(cx, |media, cx| media.gallery(cx)));
        root.children(self.passage_overlay(window, cx))
            .children(self.attachment_overlay(window, cx))
            .children(picture)
            .children(self.file_viewer.element())
            .children(self.import_overlay(window, cx))
            .children(self.restart_alert(window, cx))
            .children(self.question_overlay(cx))
            .into_any_element()
    }
}

#[cfg(all(test, feature = "driver", target_os = "macos"))]
mod tests {
    use super::*;
    use ::core::prelude::v1::test;

    #[test]
    fn new_tab_leaves_a_rename_in_progress() {
        test_window::on_a_window(
            "desktop::chrome::tests::new_tab_leaves_a_rename_in_progress",
            |shown| {
                shown.work(1);
                shown.act(|this, window, cx| {
                    this.window_state
                        .update(cx, |state, _| state.sidebar = false);
                    this.toggle(Popover::Session("one".into()), window, cx);
                    this.sidebar
                        .update(cx, |rail, cx| rail.rename_session_input("one", window, cx));
                });
                shown
                    .window
                    .update(&mut shown.cx, |_, window, cx| {
                        window.dispatch_action(Box::new(NewTab), cx)
                    })
                    .unwrap();
                shown.settle();
                assert!(shown.read(|this, cx| this.sidebar.read(cx).renames_in_row(cx)));
                assert_eq!(shown.read(|this, cx| this.state(cx).layout.keys().len()), 1);
            },
        );
    }
}
