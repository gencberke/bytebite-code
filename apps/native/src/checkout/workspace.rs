//! The draft headline opens a workspace menu. The two branch lists refine its
//! choices without switching Git or creating a worktree while the menu is open.
use super::*;
use gpui_base::FocusTrapElement;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Branches {
    Checkout,
    Base,
}

struct Item {
    id: String,
    title: String,
    detail: String,
    choice: WorkspaceChoice,
}

impl Item {
    fn submenu(&self) -> Option<Branches> {
        match self.choice {
            WorkspaceChoice::Checkout => Some(Branches::Checkout),
            WorkspaceChoice::NewWorktree { .. } => Some(Branches::Base),
            WorkspaceChoice::ExistingWorktree { .. } => None,
        }
    }
}

impl Branches {
    fn index(self) -> usize {
        match self {
            Self::Checkout => 0,
            Self::Base => 1,
        }
    }
}

impl Checkout {
    pub(super) fn choosing_base(&self) -> bool {
        self.submenu == Some(Branches::Base)
    }

    fn open_list(&mut self, next: Option<Branches>, window: &mut Window, cx: &mut Context<Self>) {
        let searchable = next.is_some()
            && self
                .inventory
                .as_ref()
                .is_some_and(|view| view.branches.unavailable.is_none());
        if self.submenu == next {
            // A click after hover can put focus back on the trigger.
            if searchable
                && next.is_some_and(|list| self.menu_focus[list.index()].is_focused(window))
            {
                self.query.update(cx, |input, cx| input.focus(window, cx));
            }
            return;
        }
        let previous = self.submenu;
        self.pressed_row = None;
        self.submenu = next;
        self.results.reset();
        self.query.update(cx, |input, cx| {
            input.set_value("", window, cx);
            if searchable {
                input.focus(window, cx);
            }
        });
        if !searchable && let Some(trigger) = next.or(previous) {
            self.menu_focus[trigger.index()].focus(window, cx);
        }
        cx.notify();
    }

    fn focus_row(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        self.open_list(None, window, cx);
        if !self.menu_focus[index].is_focused(window) {
            self.menu_focus[index].focus(window, cx);
        }
    }

    fn activate(
        &mut self,
        choice: &WorkspaceChoice,
        list: Option<Branches>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if list.is_some()
            && self
                .inventory
                .as_ref()
                .is_some_and(|v| v.binding.choice == *choice)
        {
            // Opening the already selected checkout must preserve a pending branch.
            self.open_list(list, window, cx);
        } else {
            self.choose(choice.clone(), cx);
        }
    }

    fn item(
        &self,
        index: usize,
        primary_count: usize,
        item: Item,
        selected: bool,
        cx: &Context<Self>,
    ) -> Stateful<Div> {
        let p = self.palette;
        let list = item.submenu();
        let checkout = list == Some(Branches::Checkout);
        let open = list.is_some() && self.submenu == list;
        let glyph = |name: &'static str, color| {
            svg()
                .path(format!("icons/{name}.svg"))
                .size(px(16.))
                .flex_shrink_0()
                .mt(px(2.))
                .text_color(color)
        };
        let click = item.choice.clone();
        let multiline = item.detail.contains('\n');
        let row = div()
            .id(item.id)
            .role(Role::MenuItemRadio)
            .aria_label(item.title.clone())
            .aria_description(item.detail.clone())
            .aria_toggled(selected.into())
            .when(list.is_some(), |row| row.aria_expanded(open))
            .tab_index(0)
            .flex()
            .items_start()
            .w_full()
            .flex_shrink_0()
            .px(px(8.))
            .py(px(6.))
            .gap(px(8.))
            .rounded(px(8.))
            .track_focus(&self.menu_focus[index])
            .when(open, |row| row.bg(p.hover))
            .focus(move |row| row.bg(p.hover))
            .on_mouse_move(cx.listener(move |this, _, window, cx| {
                if this.query.read(cx).is_composing() || !this.query.read(cx).value().is_empty() {
                    return;
                }
                if list.is_some() {
                    this.open_list(list, window, cx);
                } else {
                    this.focus_row(index, window, cx);
                }
            }))
            .on_click(cx.listener(move |this, _, window, cx| {
                cx.stop_propagation();
                this.activate(&click, list, window, cx);
            }))
            .on_key_down(cx.listener(move |this, event: &KeyDownEvent, window, cx| {
                if !event.is_held {
                    this.pressed_row = None;
                }
                match event.keystroke.key.as_str() {
                    "right" if list.is_some() => this.open_list(list, window, cx),
                    "left" if this.submenu.is_some() => this.open_list(None, window, cx),
                    key @ ("down" | "up" | "home" | "end") => {
                        let count = this.menu_focus.len();
                        let next = match key {
                            "down" => (index + 1) % count,
                            "up" => (index + count - 1) % count,
                            "home" => 0,
                            _ => count - 1,
                        };
                        this.focus_row(next, window, cx);
                        // The separator and label are scroll children, but not menu items.
                        this.menu_scroll.scroll_to_item(if next < primary_count {
                            next
                        } else {
                            next + 2
                        });
                        cx.notify();
                    }
                    key @ ("enter" | "space") => {
                        if !event.is_held && !event.keystroke.modifiers.modified() {
                            this.pressed_row = Some((index, key == "enter"));
                        }
                    }
                    _ => return,
                }
                cx.stop_propagation();
            }))
            .on_key_up(cx.listener(move |this, event: &KeyUpEvent, window, cx| {
                let key = event.keystroke.key.as_str();
                if matches!(key, "enter" | "space") {
                    cx.stop_propagation();
                    // Keep repeated keys in the picker until their release.
                    if this.pressed_row.take() == Some((index, key == "enter"))
                        && !event.keystroke.modifiers.modified()
                    {
                        this.activate(&item.choice, list, window, cx);
                    }
                }
            }))
            .child(glyph(
                if checkout { "branch" } else { "folder-git-2" },
                p.muted,
            ))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_w_0()
                    .gap(px(2.))
                    .child(div().truncate().line_height(px(20.)).child(item.title))
                    .child(
                        div()
                            .text_size(px((p.ui_size - 2.).max(10.)))
                            .line_height(px(16.))
                            .text_color(p.muted)
                            .when(list != Some(Branches::Base) && !multiline, |detail| {
                                detail.truncate()
                            })
                            .when(list.is_none(), |detail| detail.font_family("monospace"))
                            .child(item.detail),
                    ),
            )
            .child(glyph("check", p.foreground).when(!selected, |icon| icon.opacity(0.)));
        if list.is_some() {
            row.child(glyph("chevron-right", p.muted))
        } else {
            row.child(div().size(px(16.)).flex_shrink_0())
        }
    }

    pub(super) fn workspace_menu(&mut self, window: &Window, cx: &Context<Self>) -> Div {
        let p = self.palette;
        let panel = |width| {
            div()
                .w(px(width))
                .flex()
                .flex_col()
                .bg(p.popover)
                .border_1()
                .border_color(p.border)
                .rounded(px(12.))
                .p(px(4.))
                .shadow(p.floating_shadow())
                .text_color(p.foreground)
                .text_size(px(p.ui_size))
        };
        let root = panel(320.);
        let Some(view) = &self.inventory else {
            let message = self
                .error
                .clone()
                .unwrap_or_else(|| "Loading branches…".into());
            return root.child(
                div()
                    .child(
                        self.note(message.clone())
                            .p_2()
                            .id("workspace-loading")
                            .role(Role::Status)
                            .aria_label(message)
                            .tab_index(0)
                            .track_focus(&self.menu_focus[0]),
                    )
                    .focus_trap("workspace-loading-trap", &self.menu_trap),
            );
        };
        let current = view.branches.current.as_deref().unwrap_or("HEAD");
        let selected = &view.binding.choice;
        let mut menu = div()
            .id("workspace-choices")
            .track_scroll(&self.menu_scroll)
            .role(Role::Menu)
            .max_h(px(
                (window.viewport_size().height.as_f32() - 26.).clamp(48., 420.)
            ))
            .overflow_y_scroll()
            .flex()
            .flex_col();
        let mut rows = vec![Item {
            id: "current-checkout".into(),
            title: "Current checkout".into(),
            detail: format!("Work on {current} in the project folder."),
            choice: WorkspaceChoice::Checkout,
        }];
        let unavailable = view
            .binding
            .unavailable
            .as_ref()
            .or_else(|| view.trees.as_ref()?.unavailable.as_ref());
        if unavailable.is_none() && view.branches.unavailable.is_none() {
            let base = match selected {
                WorkspaceChoice::NewWorktree { base } => base.as_str(),
                _ => current,
            };
            rows.push(Item {
                id: "new-worktree".into(),
                title: "New worktree".into(),
                detail: format!("A separate folder on a new branch from {base}."),
                choice: WorkspaceChoice::NewWorktree {
                    base: base.to_owned(),
                },
            });
        }
        let primary_count = rows.len();
        let existing_count = view
            .trees
            .as_ref()
            .filter(|_| unavailable.is_none())
            .map_or(0, |trees| trees.worktrees.len());
        self.menu_focus
            .resize_with(primary_count + existing_count, || cx.focus_handle());
        for (index, item) in rows.into_iter().enumerate() {
            let marked = selected == &item.choice;
            let open = self.submenu == item.submenu();
            let mut slot = div().relative().flex_shrink_0().child(self.item(
                index,
                primary_count,
                item,
                marked,
                cx,
            ));
            if open {
                let body = self.branches(view, cx);
                let submenu = panel(if self.choosing_base() { 256. } else { 288. })
                    .occlude()
                    .capture_key_down(cx.listener(|this, event: &KeyDownEvent, window, cx| {
                        if event.keystroke.key == "left"
                            && this.query.read(cx).value().is_empty()
                            && !this.query.read(cx).is_composing()
                        {
                            this.open_list(None, window, cx);
                            cx.stop_propagation();
                        }
                    }))
                    .child(body.px(px(4.)).py(px(4.)));
                // A local anchor follows its static layout position. Pin that
                // position to the row origin, independent of wrapped detail text.
                slot = slot.child(
                    div().absolute().top_0().left_0().child(deferred(
                        anchored()
                            .position_mode(AnchoredPositionMode::Local)
                            .attach(
                                Bounds::new(point(px(0.), px(0.)), size(px(310.), px(0.))),
                                Anchor::TopRight,
                            )
                            .offset(point(px(6.), px(0.)))
                            .snap_to_window_with_margin(px(8.))
                            .child(submenu.focus_trap("branch-list-trap", &self.list_trap)),
                    )),
                );
            }
            menu = menu.child(slot);
        }
        if let Some(reason) = unavailable {
            menu = menu.child(self.note(reason.clone()).p_2());
        } else if let Some(trees) = &view.trees {
            if !trees.worktrees.is_empty() {
                menu = menu
                    .child(div().h(px(1.)).bg(p.border).my(px(4.)).flex_shrink_0())
                    .child(
                        self.note("Existing worktrees")
                            .px(px(8.))
                            .py(px(4.))
                            .flex_shrink_0(),
                    );
            }
            let mut counts = std::collections::HashMap::new();
            for tree in &trees.worktrees {
                *counts.entry(&tree.name).or_insert(0usize) += 1;
            }
            for (index, tree) in trees.worktrees.iter().enumerate() {
                let choice = WorkspaceChoice::ExistingWorktree {
                    path: tree.path.clone(),
                };
                let marked = selected == &choice;
                let mut detail = tree
                    .branch
                    .clone()
                    .unwrap_or_else(|| format!("detached at {}", tree.commit));
                if tree.locked {
                    detail.push_str(" · Locked");
                }
                if counts[&tree.name] > 1 {
                    detail.push('\n');
                    detail.push_str(&tree.path);
                }
                menu = menu.child(self.item(
                    primary_count + index,
                    primary_count,
                    Item {
                        id: format!("worktree-{index}"),
                        title: tree.name.clone(),
                        detail,
                        choice,
                    },
                    marked,
                    cx,
                ));
            }
            if let WorkspaceChoice::ExistingWorktree { path } = selected
                && !trees.worktrees.iter().any(|tree| &tree.path == path)
            {
                menu = menu.child(
                    self.note(format!("Selected worktree is unavailable: {path}"))
                        .text_color(p.warning),
                );
            }
        }
        root.child(menu.focus_trap("workspace-choices", &self.menu_trap))
    }
}
