use super::*;
use crate::tooltip::Tooltip;
use gpui::{
    Anchor, ClickEvent, Div, KeyDownEvent, MouseButton, Render, Role, Stateful, div, px, svg,
};
use gpui_component::{
    Icon, Sizable,
    button::{Button, ButtonVariants},
    input::{Input, InputEvent},
    menu::{ContextMenuExt, DropdownMenu, PopupMenuItem},
    scroll::ScrollableElement,
};

pub(in crate::inspector) fn glyph(name: &'static str, size: f32, color: gpui::Hsla) -> gpui::Svg {
    svg()
        .path(format!("icons/{name}.svg"))
        .size(px(size))
        .flex_none()
        .text_color(color)
}

pub(in crate::inspector) fn control(
    id: impl Into<gpui::ElementId>,
    label: impl Into<gpui::SharedString>,
    p: Palette,
    cx: &Context<Inspector>,
    handler: impl Fn(&ClickEvent, &mut Inspector, &mut Window, &mut Context<Inspector>) + 'static,
) -> Stateful<Div> {
    div()
        .id(id)
        .role(Role::Button)
        .aria_label(label.into())
        .tab_index(0)
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .cursor_pointer()
        .rounded(px(8.))
        .hover(move |style| style.bg(p.hover))
        .focus_visible(move |style| style.shadow(p.focus_ring()))
        .on_click(cx.listener(move |this, event: &ClickEvent, w, cx| {
            cx.stop_propagation();
            handler(event, this, w, cx)
        }))
}

impl Key {
    fn glyph(&self) -> Option<&'static str> {
        Some(match self {
            Self::Tool(Tab::New) => return None,
            Self::Tool(Tab::Changes) => "compare",
            Self::Tool(Tab::Files) => "folders",
            Self::Tool(Tab::Session) => "robot",
            Self::SideChat => "chats",
            Self::File(path) => names::file_glyph(path),
        })
    }
}

struct DragTab {
    owner: gpui::EntityId,
    generation: u64,
    key: Key,
}
struct DragTitle(String);
impl Render for DragTitle {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
            .px_2()
            .py_1()
            .max_w(px(240.))
            .truncate()
            .child(self.0.clone())
    }
}

impl Inspector {
    pub(in crate::inspector) fn file_limit_reached(&self) -> bool {
        self.tabs.deck.limited
    }
    fn move_tab(&mut self, from: usize, to: usize, cx: &mut Context<Self>) {
        if to >= self.tabs.deck.order.len() || from == to {
            return;
        }
        self.tabs.deck.reorder(from, to);
        self.tabs.strip.scroll_to_item(to);
        self.panel_changed(cx);
        cx.notify();
    }
    fn focus_tab_at(&mut self, index: usize, w: &mut Window, cx: &mut Context<Self>) {
        let Some(key) = self.tabs.deck.order.get(index).cloned() else {
            return;
        };
        self.focus_tab(&key, w, cx);
        self.tabs.strip.scroll_to_item(index);
    }
    fn tab_key(&mut self, event: &KeyDownEvent, w: &mut Window, cx: &mut Context<Self>) {
        // The nested close button owns its keyboard click. Use the actually
        // focused tab rather than a remembered strip position.
        if !self.visible
            || w.context_stack()
                .iter()
                .any(|c| c.contains("PanelTabClose"))
        {
            return;
        }
        let Some(at) = self.tabs.deck.order.iter().position(|key| {
            self.tabs
                .focus
                .get(key)
                .is_some_and(|handle| handle.is_focused(w))
        }) else {
            return;
        };
        let last = self.tabs.deck.order.len() - 1;
        let mods = &event.keystroke.modifiers;
        let key_name = event.keystroke.key.as_str();
        let moving = mods.alt
            && mods.shift
            && !mods.control
            && !mods.platform
            && !mods.function
            && matches!(key_name, "left" | "right");
        if mods.modified() && !moving {
            return;
        }
        if moving {
            let to = match key_name {
                "left" => at.saturating_sub(1),
                "right" => (at + 1).min(last),
                _ => return,
            };
            self.move_tab(at, to, cx);
            cx.stop_propagation();
            return;
        }
        match key_name {
            "left" => {
                let to = if at == 0 { last } else { at - 1 };
                self.focus_tab_at(to, w, cx);
            }
            "right" => {
                let to = if at == last { 0 } else { at + 1 };
                self.focus_tab_at(to, w, cx);
            }
            "home" => self.focus_tab_at(0, w, cx),
            "end" => self.focus_tab_at(last, w, cx),
            "delete" => {
                let key = self.tabs.deck.order[at].clone();
                if !event.is_held && key != Key::SideChat {
                    self.close_tab(key, true, w, cx);
                }
            }
            _ => return,
        }
        cx.stop_propagation();
    }
    pub fn tabs(&mut self, cx: &mut Context<Self>) -> Div {
        self.tab_strip(None, cx)
    }

    /// With the window, a tab also shows its close button while it has focus.
    pub(in crate::inspector) fn tab_strip(
        &mut self,
        window: Option<&Window>,
        cx: &mut Context<Self>,
    ) -> Div {
        let p = Palette::current(cx);
        let generation = self.generation;
        self.tabs.sync_focus(cx);
        let deck = &self.tabs.deck;
        let mut strip = div()
            .id("panel-tabs")
            .key_context("PanelTabs")
            .role(Role::TabList)
            .aria_label("Panel tabs")
            .flex()
            .items_center()
            .gap(px(2.))
            .h_full()
            .min_w_0()
            .overflow_x_scroll()
            .track_scroll(&self.tabs.strip)
            .on_key_down(cx.listener(Self::tab_key));
        if self.visible {
            for (i, key) in deck.order.iter().enumerate() {
                let active = key == &deck.current;
                let focus = &self.tabs.focus[key];
                let title = if key == &Key::SideChat && self.tabs.side_status == "Needs reply" {
                    "Side chat · Needs reply".to_owned()
                } else {
                    key.title().to_owned()
                };
                let (folder, label) = match key {
                    Key::File(path) => names::split_path(path),
                    _ => ("", title.as_str()),
                };
                // Files of the same name show the folder that tells them apart.
                let duplicate = matches!(key, Key::File(_)) && deck.order.iter().any(|other| {
                    other != key
                        && matches!(other, Key::File(path) if names::split_path(path).1 == label)
                });
                let parent = folder
                    .trim_end_matches(['/', '\\'])
                    .rsplit(['/', '\\'])
                    .next()
                    .filter(|parent| duplicate && !parent.is_empty())
                    .map(str::to_owned);
                let label = label.to_owned();
                let hover = gpui::SharedString::from(format!("panel-tab-{i}"));
                // A read that failed vouches for no count.
                let changed = deck
                    .changed
                    .filter(|(count, _)| {
                        key == &Key::Tool(Tab::Changes)
                            && *count > 0
                            && !(active && self.error.is_some())
                    })
                    .map(|(count, cut)| format!("{count}{}", if cut { "+" } else { "" }));
                let spoken = match (&changed, &deck.summary) {
                    (Some(_), Some(summary)) => format!("{title}, {summary}"),
                    _ => title.clone(),
                };
                let close_tip = if key == &Key::SideChat {
                    "Discard side chat"
                } else {
                    "Close tab"
                };
                let select = key.clone();
                let close = key.clone();
                let middle = key.clone();
                let menu_tab = key.clone();
                let count = deck.order.len();
                let weak = cx.weak_entity();
                let drag = DragTab {
                    owner: cx.entity_id(),
                    generation,
                    key: key.clone(),
                };
                let tab = div()
                    .id(focus)
                    .group(hover.clone())
                    .relative()
                    .track_focus(focus)
                    .role(Role::Tab)
                    .aria_selected(active)
                    .flex()
                    .h(px(28.))
                    .min_w(px(64.))
                    .rounded(px(8.))
                    .flex_none()
                    .items_center()
                    .gap(px(6.))
                    .pl(px(8.))
                    // Room for the close button stays, so tabs do not shift when it shows.
                    .pr(px(24.))
                    .max_w(px(176.))
                    .cursor_pointer()
                    .aria_label(spoken)
                    .text_color(if active { p.foreground } else { p.muted })
                    .when(active, |tab| tab.bg(p.code))
                    .focus_visible(move |style| style.shadow(p.focus_ring()))
                    .when(!active, |tab| {
                        tab.hover(move |tab| tab.bg(p.hover).text_color(p.foreground))
                    })
                    .when_some(key.glyph(), |tab, name| {
                        tab.child(glyph(name, 14., p.muted))
                    })
                    .child(if matches!(key, Key::File(_)) {
                        names::file_name(&label)
                    } else {
                        div().min_w_0().truncate().child(label.clone())
                    })
                    .children(parent.map(|parent| {
                        div()
                            .flex_none()
                            .max_w(px(56.))
                            .truncate()
                            .text_size(px((p.ui_size - 2.).max(10.)))
                            .text_color(p.muted)
                            .child(parent)
                    }))
                    .children(changed.map(|count| {
                        div()
                            .flex_none()
                            .text_size(px((p.ui_size - 2.).max(10.)))
                            .text_color(p.muted)
                            .child(count)
                    }))
                    .child(
                        control(
                            "close-inspector-tab",
                            format!("Close {title}"),
                            p,
                            cx,
                            move |click, this, w, cx| {
                                if this.generation == generation {
                                    this.close_tab(close.clone(), click.is_keyboard(), w, cx);
                                }
                            },
                        )
                        .key_context("PanelTabClose")
                        .tab_stop(active)
                        .absolute()
                        .top(px(4.))
                        .right(px(4.))
                        .size(px(20.))
                        .when(
                            !active && !window.is_some_and(|w| focus.is_focused(w)),
                            |close| {
                                close
                                    .opacity(0.)
                                    .group_hover(hover, |close| close.opacity(1.))
                            },
                        )
                        .child(glyph("x", 14., p.muted))
                        .tooltip(move |w, cx| Tooltip::new(close_tip).build(w, cx)),
                    )
                    .tooltip(move |w, cx| Tooltip::new(title.clone()).build(w, cx))
                    .on_click(cx.listener(move |this, _, w, cx| {
                        if this.generation == generation {
                            this.switch_tab(select.clone(), w, cx);
                        }
                    }))
                    .on_mouse_down(
                        MouseButton::Middle,
                        cx.listener(move |this, _, w, cx| {
                            cx.stop_propagation();
                            if this.generation == generation {
                                this.close_tab(middle.clone(), false, w, cx);
                            }
                        }),
                    )
                    .on_drag(drag, move |_, _, _, cx| {
                        cx.new(|_| DragTitle(label.clone()))
                    })
                    .on_drop(cx.listener(move |this, drag: &DragTab, _, cx| {
                        if drag.owner == cx.entity_id()
                            && this.generation == generation
                            && drag.generation == generation
                            && let Some(from) =
                                this.tabs.deck.order.iter().position(|key| key == &drag.key)
                        {
                            this.move_tab(from, i, cx);
                        }
                    }));
                #[cfg(feature = "driver")]
                let tab = tab.key_context("DriverPanelTab");
                let tab = tab.context_menu(move |menu, _, cx| {
                    let _ = weak.update(cx, |this, cx| this.close_html(cx));
                    let close = if menu_tab == Key::SideChat {
                        "Discard side chat"
                    } else {
                        "Close"
                    };
                    let owner = weak.clone();
                    let key = menu_tab.clone();
                    let mut menu =
                        menu.item(PopupMenuItem::new(close).on_click(move |_, w, cx| {
                            let _ = owner.update(cx, |this, cx| {
                                if this.generation == generation {
                                    this.close_tab(key.clone(), true, w, cx)
                                }
                            });
                        }));
                    for (label, delta) in [("Move left", -1), ("Move right", 1)] {
                        let owner = weak.clone();
                        let key = menu_tab.clone();
                        let to = i.checked_add_signed(delta).filter(|&at| at < count);
                        menu =
                            menu.item(PopupMenuItem::new(label).disabled(to.is_none()).on_click(
                                move |_, w, cx| {
                                    let _ = owner.update(cx, |this, cx| {
                                        if this.visible
                                            && this.generation == generation
                                            && let Some(to) = to
                                            && this.tabs.deck.order.get(i) == Some(&key)
                                            && to < this.tabs.deck.order.len()
                                        {
                                            this.move_tab(i, to, cx);
                                            this.focus_tab(&key, w, cx);
                                        }
                                    });
                                },
                            ));
                    }
                    menu
                });
                strip = strip.child(tab);
            }
        }
        // A cut tab at a scrolled edge fades, so it reads as more to reach.
        let page = crate::appearance::page(cx);
        let scrolled = -self.tabs.strip.offset().x;
        let hidden = [
            scrolled > px(1.),
            self.tabs.strip.max_offset().x - scrolled > px(1.),
        ];
        let strip = div()
            .relative()
            .flex()
            .h_full()
            .min_w_0()
            .child(strip)
            .children(
                [false, true]
                    .into_iter()
                    .filter(|end| hidden[usize::from(*end)])
                    .map(|end| {
                        let fade = div().absolute().top_0().bottom_0().w(gpui::relative(0.1));
                        let (fade, angle) = if end {
                            (fade.right_0(), 90.)
                        } else {
                            (fade.left_0(), 270.)
                        };
                        fade.bg(gpui::linear_gradient(
                            angle,
                            gpui::linear_color_stop(page.opacity(0.), 0.),
                            gpui::linear_color_stop(page, 1.),
                        ))
                    }),
            );
        let picker = self.visible && self.tabs.overflow && deck.order.len() > 1;
        let strip_scroll = self.tabs.strip.clone();
        let owner = cx.weak_entity();
        let multiple = self.visible && deck.order.len() > 1;
        let blank = |area: &std::rc::Rc<std::cell::Cell<_>>| {
            let area = area.clone();
            div().flex_1().min_w_0().h_full().child(
                gpui::canvas(move |bounds, _, _| area.set(Some(bounds)), |_, _, _, _| ())
                    .size_full(),
            )
        };
        let mut header = div()
            .on_children_prepainted(move |children, w, cx| {
                // Measure without the picker's own footprint, even while it is shown.
                let reserved = if picker {
                    children.get(2).map_or(px(0.), |b| b.size.width + px(4.))
                } else {
                    px(0.)
                };
                let overflow = multiple && strip_scroll.max_offset().x > reserved + px(1.);
                if overflow != picker {
                    let owner = owner.clone();
                    w.defer(cx, move |_, cx| {
                        let _ = owner.update(cx, |this, cx| {
                            if this.generation == generation && this.tabs.overflow != overflow {
                                this.tabs.overflow = overflow;
                                this.tabs.strip.scroll_to_item(this.tabs.active_index());
                                cx.notify();
                            }
                        });
                    });
                }
            })
            .flex()
            .items_center()
            .w_full()
            .h(px(36.))
            .text_size(px(p.ui_size))
            .line_height(px(20.))
            .flex_none()
            .pl(px(4.))
            .pr(px(6.))
            .gap(px(4.))
            .child(strip);
        if self.visible {
            header = header.child(
                control(
                    "new-inspector-tab",
                    "New tab",
                    p,
                    cx,
                    move |_, this, w, cx| {
                        if this.generation == generation {
                            this.select(Tab::New, w, cx);
                        }
                    },
                )
                .size(px(28.))
                .map(|button| {
                    #[cfg(feature = "driver")]
                    let button = button.key_context("DriverNewPanel");
                    button
                })
                .child(glyph("plus", 16., p.muted))
                .tooltip(|w, cx| Tooltip::new("New tab").build(w, cx)),
            );
            if picker {
                let weak = cx.weak_entity();
                let entries = deck.order.clone();
                let selected = deck.current.clone();
                header = header.child(
                    Button::new("pick-panel-tab")
                        .ghost()
                        .small()
                        .icon(
                            Icon::empty()
                                .path("icons/chevron-down-md.svg")
                                .size(px(16.))
                                .text_color(p.muted),
                        )
                        .tooltip("Show open tabs")
                        .dropdown_menu_with_anchor(Anchor::TopRight, move |mut menu, _, cx| {
                            let _ = weak.update(cx, |this, cx| this.close_html(cx));
                            menu = menu.max_h(px(320.)).scrollable(true);
                            for key in &entries {
                                let weak = weak.clone();
                                let target = key.clone();
                                menu = menu.item(
                                    PopupMenuItem::new(key.title().to_owned())
                                        .checked(key == &selected)
                                        .on_click(move |click, w, cx| {
                                            let _ = weak.update(cx, |this, cx| {
                                                if this.generation == generation {
                                                    this.switch_tab(target.clone(), w, cx);
                                                    if click.is_keyboard()
                                                        && target != Key::SideChat
                                                        && this.tabs.deck.current == target
                                                    {
                                                        this.focus_current_tab(w, cx);
                                                    }
                                                }
                                            });
                                        }),
                                );
                            }
                            menu
                        }),
                );
            }
            header = header.child(blank(&self.blank_header));
            if deck.current == Key::Tool(Tab::Changes) {
                // A busy refresh keeps its place and ignores another press.
                let busy = self.loading;
                header = header.child(
                    control(
                        "refresh",
                        "Refresh changes",
                        p,
                        cx,
                        move |_, this, w, cx| {
                            if this.generation == generation && !this.loading {
                                this.reload(w, cx)
                            }
                        },
                    )
                    .size(px(28.))
                    .child(glyph(
                        if busy { "clock" } else { "arrow-rotate-cw" },
                        16.,
                        p.muted,
                    ))
                    .tooltip(|w, cx| Tooltip::new("Refresh changes").build(w, cx)),
                );
            }
        }
        header
            .when(!self.visible, |header| {
                header.child(blank(&self.blank_header))
            })
            .child(
                control("close", "Close side panel", p, cx, |_, _, _, cx| {
                    cx.emit(InspectorEvent::Close)
                })
                .size(px(28.))
                .child(glyph("x", 16., p.muted))
                .tooltip(|w, cx| Tooltip::new("Close side panel").build(w, cx)),
            )
    }

    pub(super) fn start_search(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let input = cx.new(|cx| InputState::new(w, cx).placeholder("Search files"));
        cx.subscribe_in(&input, w, |this, input, event: &InputEvent, w, cx| {
            if this.tabs.search.as_ref() != Some(input) || !this.visible {
                return;
            }
            match event {
                InputEvent::Change => cx.notify(),
                InputEvent::PressEnter { shift: false, .. } => {
                    if !input.read(cx).is_composing()
                        && let Some(path) = this.matches(cx).into_iter().next()
                    {
                        this.open_file(path, w, cx);
                        if matches!(this.screen.location, Location::File { .. }) {
                            this.focus_current_tab(w, cx);
                        }
                    }
                }
                _ => {}
            }
        })
        .detach();
        self.tabs.search = Some(input);
    }
    fn matches(&self, cx: &Context<Self>) -> Vec<String> {
        let Some(search) = &self.tabs.search else {
            return Vec::new();
        };
        let needle = search
            .read(cx)
            .value()
            .trim()
            .replace('\\', "/")
            .to_lowercase();
        if needle.is_empty() {
            return Vec::new();
        }
        let deck = &self.tabs.deck;
        let mut seen = std::collections::HashSet::new();
        deck.order
            .iter()
            .filter_map(|key| match key {
                Key::File(path) if !key.temporary() => Some(path),
                _ => None,
            })
            .chain(deck.changed_paths.iter().map(|(path, _)| path))
            .chain(deck.tree.files.iter().map(|(path, _)| path))
            .filter(|path| {
                path.replace('\\', "/").to_lowercase().contains(&needle)
                    && seen.insert(path.as_str())
            })
            .take(50)
            .cloned()
            .collect()
    }
    pub(in crate::inspector) fn open_page(&self, cx: &mut Context<Self>) -> Div {
        let mut page = div()
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .min_w_0()
            .p(px(16.))
            .gap(px(8.))
            .text_size(px(Palette::current(cx).ui_size))
            .line_height(px(20.));
        let (Some(input), Some(session)) = (&self.tabs.search, &self.session) else {
            return page;
        };
        let generation = self.generation;
        let p = Palette::current(cx);
        let focus = input.clone();
        let escape = input.clone();
        page = page.child(
            div()
                .flex()
                .flex_none()
                .items_center()
                .h(px(36.))
                .gap(px(8.))
                .px(px(12.))
                .rounded(px(8.))
                .bg(p.code)
                .cursor_text()
                .map(|field| {
                    #[cfg(feature = "driver")]
                    let field = field.key_context("DriverPanelSearch");
                    field
                })
                .capture_key_down(cx.listener(move |_, event: &KeyDownEvent, w, cx| {
                    if event.keystroke.key == "escape"
                        && !escape.read(cx).is_composing()
                        && !escape.read(cx).value().is_empty()
                    {
                        escape.update(cx, |input, cx| input.set_value("", w, cx));
                        cx.stop_propagation();
                        cx.notify();
                    }
                }))
                .on_mouse_down(MouseButton::Left, move |_, w, cx| {
                    focus.update(cx, |input, cx| input.focus(w, cx))
                })
                .child(glyph("search", 16., p.muted))
                .child(
                    div().flex_1().min_w_0().child(
                        Input::new(input)
                            .aria_label("Search files")
                            .appearance(false)
                            .bordered(false)
                            .focus_bordered(false)
                            .w_full()
                            .p_0()
                            .text_size(px(p.ui_size)),
                    ),
                ),
        );
        if !input.read(cx).value().trim().is_empty() {
            let paths = self.matches(cx);
            let small = px((p.ui_size - 2.).max(10.));
            let mut list = div()
                .id("inspector-matches")
                .min_w_0()
                .flex_1()
                .min_h_0()
                .overflow_y_scrollbar()
                .child(div().text_size(small).text_color(p.muted).pb(px(4.)).child(
                    if paths.is_empty() && self.loading {
                        "Loading files…"
                    } else if paths.is_empty() {
                        "No matching files"
                    } else {
                        "Matching files"
                    },
                ));
            for (i, path) in paths.into_iter().enumerate() {
                list = list.child(
                    div()
                        .id(("inspector-match", i))
                        .flex()
                        .items_center()
                        .gap(px(8.))
                        .h(px(32.))
                        .px(px(8.))
                        .rounded(px(8.))
                        .cursor_pointer()
                        .truncate()
                        .hover(move |el| el.bg(p.hover))
                        .child(glyph("file-document", 16., p.muted))
                        .child(div().truncate().min_w_0().child(path.clone()))
                        .on_click(cx.listener(move |this, _, w, cx| {
                            if this.generation == generation {
                                this.open_file(path.clone(), w, cx)
                            }
                        })),
                );
            }
            return page.child(list).child(
                div()
                    .text_size(small)
                    .line_height(px(16.))
                    .text_color(p.muted)
                    .child("Search includes opened files, changes and loaded folders."),
            );
        }
        let workspace = session
            .workspace
            .trim_end_matches(['/', '\\'])
            .rsplit(['/', '\\'])
            .next()
            .unwrap_or_default();
        let mut tools = div()
            .id("inspector-open")
            .flex()
            .flex_col()
            .gap(px(4.))
            .min_h_0()
            .overflow_y_scrollbar();
        let overview = &self.tabs.overview;
        for (key, summary) in [
            (Key::Tool(Tab::Changes), self.overview_label()),
            (Key::Tool(Tab::Files), workspace),
            (Key::Tool(Tab::Session), overview.agents.as_str()),
            (Key::SideChat, self.tabs.side_status),
        ] {
            if key == Key::SideChat && (!self.tabs.tools || session.archived) {
                continue;
            }
            let label = key.title().to_owned();
            let icon = key.glyph().unwrap();
            let changes = key == Key::Tool(Tab::Changes);
            let detail = if key == Key::Tool(Tab::Files) {
                session.workspace.clone()
            } else {
                summary.to_owned()
            };
            #[cfg(feature = "driver")]
            let files_launcher = key == Key::Tool(Tab::Files);
            let mut row = control(
                label.clone(),
                label.clone(),
                p,
                cx,
                move |click, this, w, cx| {
                    if this.generation != generation {
                        return;
                    }
                    match &key {
                        Key::Tool(tab) => {
                            let keyboard = click.is_keyboard();
                            this.select(*tab, w, cx);
                            if keyboard {
                                this.focus_current_tab(w, cx);
                            }
                        }
                        Key::SideChat => this.request_side(cx),
                        Key::File(_) => unreachable!(),
                    }
                },
            )
            .h(px(36.))
            .px(px(8.))
            .gap(px(8.))
            .child(glyph(icon, 16., p.muted))
            .child(div().flex_none().child(label))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .text_right()
                    .text_size(px((p.ui_size - 2.).max(10.)))
                    .text_color(p.muted)
                    .child(summary.to_owned()),
            );
            if changes && (overview.additions > 0 || overview.deletions > 0) {
                row = row.child(changes::change_counts(
                    overview.additions,
                    overview.deletions,
                    p,
                ));
            }
            if !detail.is_empty() {
                row = row.tooltip(move |w, cx| Tooltip::new(detail.clone()).build(w, cx));
            }
            #[cfg(feature = "driver")]
            let row = if files_launcher {
                row.key_context("DriverOpenFiles")
            } else {
                row
            };
            tools = tools.child(row);
        }
        page.child(div().flex_1())
            .child(tools)
            .child(div().flex_1())
    }
}
