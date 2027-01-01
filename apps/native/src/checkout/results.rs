//! Search keeps keyboard focus in the input. Mouse and keyboard share the same
//! bounded projection, including the detached HEAD and create-branch choices.
use super::*;
use gpui_component::input::{MoveDown, MoveUp};

#[derive(Default)]
pub(super) struct Selection {
    cursor: Option<usize>,
    pressed: Option<(String, bool)>,
    scroll: ScrollHandle,
}

impl Selection {
    pub fn reset(&mut self) {
        self.cursor = None;
        self.cancel();
        self.scroll.scroll_to_item(0);
    }

    pub fn cancel(&mut self) {
        self.pressed = None;
    }
}

struct Row<'a> {
    name: &'a str,
    current: bool,
    create: bool,
    taken: Option<&'a str>,
}

struct Results<'a> {
    rows: Vec<Row<'a>>,
    more: usize,
    base: bool,
}

impl<'a> Results<'a> {
    fn new(branches: &'a BranchList, name: &'a str, base: bool) -> Self {
        let (shown, more, exact) = projection::search(&branches.branches, name);
        let mut rows = Vec::new();
        if base && branches.current.is_none() && "head".contains(&name.to_lowercase()) {
            rows.push(Row {
                name: "HEAD",
                current: true,
                create: false,
                taken: None,
            });
        }
        rows.extend(shown.into_iter().map(|entry| Row {
            name: &entry.name,
            current: entry.current,
            create: false,
            taken: if base {
                None
            } else {
                entry.worktree.as_deref()
            },
        }));
        if !base && !exact && !name.is_empty() {
            rows.push(Row {
                name,
                current: false,
                create: true,
                taken: None,
            });
        }
        Self { rows, more, base }
    }

    fn active(&self, cursor: Option<usize>) -> Option<usize> {
        cursor
            .filter(|&i| self.rows.get(i).is_some_and(|row| row.taken.is_none()))
            .or_else(|| self.rows.iter().position(|row| row.taken.is_none()))
    }

    fn step(&self, cursor: Option<usize>, up: bool) -> Option<usize> {
        let current = self.active(cursor)?;
        let mut available = self
            .rows
            .iter()
            .enumerate()
            .filter_map(|(i, row)| row.taken.is_none().then_some(i));
        let next = if up {
            available.clone().rev().find(|&i| i < current)
        } else {
            available.clone().find(|&i| i > current)
        };
        // The checkout list loops. The base list stops at its first and last entries.
        next.or_else(|| {
            if self.base {
                Some(current)
            } else if up {
                available.next_back()
            } else {
                available.next()
            }
        })
    }

    fn choice(&self, cursor: Option<usize>) -> Option<(String, bool)> {
        let row = &self.rows[self.active(cursor)?];
        Some((row.name.to_owned(), row.create))
    }
}

impl Checkout {
    fn move_result(&mut self, up: bool, cx: &mut Context<Self>) {
        if self.query.read(cx).is_composing() {
            return;
        }
        cx.stop_propagation();
        let Some(view) = &self.inventory else { return };
        let query = self.query.read(cx).value();
        let rows = Results::new(&view.branches, query.trim(), self.choosing_base());
        self.results.cancel();
        if let Some(next) = rows.step(self.results.cursor, up) {
            self.results.cursor = Some(next);
            self.results.scroll.scroll_to_item(next);
            cx.notify();
        }
    }

    fn active_result(&self, cx: &App) -> Option<(String, bool)> {
        let input = self.query.read(cx);
        if input.is_composing() || self.preparing.is_some() {
            return None;
        }
        let query = input.value();
        Results::new(
            &self.inventory.as_ref()?.branches,
            query.trim(),
            self.choosing_base(),
        )
        .choice(self.results.cursor)
    }

    pub(super) fn branch_results(&self, view: &Inventory, cx: &Context<Self>) -> Div {
        let p = self.palette;
        let query = self.query.read(cx).value();
        let rows = Results::new(&view.branches, query.trim(), self.choosing_base());
        let active = rows.active(self.results.cursor);
        let field = div()
            .capture_action(cx.listener(|this, _: &MoveUp, _, cx| this.move_result(true, cx)))
            .capture_action(cx.listener(|this, _: &MoveDown, _, cx| this.move_result(false, cx)))
            // PressEnter lacks repeat information. Wait for release so holding
            // Return cannot turn into another Return in the restored composer.
            .capture_key_down(cx.listener(|this, event: &KeyDownEvent, _, cx| {
                if event.keystroke.key != "enter" {
                    return;
                }
                cx.stop_propagation();
                if !event.is_held {
                    this.results.pressed = if event.keystroke.modifiers.modified() {
                        None
                    } else {
                        this.active_result(cx)
                    };
                }
            }))
            .capture_key_up(cx.listener(|this, event: &KeyUpEvent, _, cx| {
                if event.keystroke.key != "enter" {
                    return;
                }
                cx.stop_propagation();
                if let Some(pressed) = this.results.pressed.take()
                    && !event.keystroke.modifiers.modified()
                    && this.active_result(cx).as_ref() == Some(&pressed)
                {
                    this.pick(pressed.0, pressed.1, cx);
                }
            }))
            .child(
                Input::new(&self.query)
                    .aria_label("Search branches")
                    .small(),
            );
        let mut list = div()
            .id("workspace-branches")
            .role(Role::ListBox)
            .aria_label("Branches")
            .max_h(px(240.))
            .overflow_y_scroll()
            .track_scroll(&self.results.scroll);
        if rows.rows.is_empty() {
            let message = if rows.base {
                "No branch matches."
            } else {
                "No branches"
            };
            list = list.child(
                self.note(message)
                    .id("no-branches")
                    .role(Role::Status)
                    .aria_label(message)
                    .p_2(),
            );
        }
        for (index, row) in rows.rows.into_iter().enumerate() {
            let marked = if rows.base {
                matches!(&view.binding.choice, WorkspaceChoice::NewWorktree {base} if base == row.name)
            } else {
                row.current
            };
            let label = if row.create {
                format!("Create branch {}", row.name)
            } else {
                row.name.to_owned()
            };
            let mut item = div()
                .id(("branch-result", index))
                .role(Role::ListBoxOption)
                .aria_label(label.clone())
                .aria_selected(active == Some(index))
                .when(active == Some(index), |item| {
                    item.aria_active_descendant().bg(p.hover)
                })
                .flex()
                .flex_col()
                .min_w_0()
                .px(px(8.))
                .py(px(5.))
                .rounded(px(8.))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(8.))
                        .child(
                            svg()
                                .path("icons/branch.svg")
                                .size(px(16.))
                                .flex_shrink_0()
                                .text_color(p.muted),
                        )
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .truncate()
                                .font_family(crate::scene::mono_font_family(cx))
                                .text_size(px(p.code_size))
                                .child(label),
                        )
                        .when(rows.base && row.current, |line| {
                            line.child(self.note("current"))
                        })
                        .when(marked, |line| {
                            line.child(
                                svg()
                                    .path("icons/check.svg")
                                    .size(px(16.))
                                    .flex_shrink_0()
                                    .text_color(p.foreground),
                            )
                        }),
                );
            if let Some(path) = row.taken {
                let reason = format!("Checked out in {path}");
                item = item
                    .aria_description(reason.clone())
                    .text_color(p.muted)
                    .child(self.note(reason));
            } else {
                let name = row.name.to_owned();
                let create = row.create;
                item = item
                    .when(marked, |item| item.aria_description("Selected branch"))
                    .on_mouse_move(cx.listener(move |this, _, _, cx| {
                        if this.results.cursor != Some(index) {
                            this.results.cancel();
                            this.results.cursor = Some(index);
                            cx.notify();
                        }
                    }))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        cx.stop_propagation();
                        if !this.query.read(cx).is_composing() {
                            this.pick(name.clone(), create, cx);
                        }
                    }));
            }
            list = list.child(item);
        }
        if rows.more > 0 {
            list = list.child(
                self.note(format!(
                    "{} more matches. Search to narrow the list.",
                    rows.more
                ))
                .p_2(),
            );
        }
        div().flex().flex_col().gap_1().child(field).child(list)
    }
}

#[cfg(test)]
mod tests {
    use super::Results;
    use bytebite_code_contracts::{BranchEntry, BranchList};

    fn branches() -> BranchList {
        BranchList {
            workspace: "/project".into(),
            current: Some("main".into()),
            unavailable: None,
            branches: ["main", "busy", "topic"]
                .into_iter()
                .map(|name| BranchEntry {
                    name: name.into(),
                    current: name == "main",
                    worktree: (name == "busy").then(|| "/linked".into()),
                })
                .collect(),
        }
    }

    #[test]
    fn checkout_skips_occupied_branches_and_never_recreates_an_exact_match() {
        let list = branches();
        let checkout = Results::new(&list, "", false);
        let topic = checkout.step(None, false);
        assert_eq!(checkout.choice(topic), Some(("topic".into(), false)));
        assert_eq!(
            checkout.choice(checkout.step(topic, false)),
            Some(("main".into(), false))
        );
        assert_eq!(checkout.step(None, true), topic);
        assert_eq!(Results::new(&list, "busy", false).choice(None), None);
        assert_eq!(
            Results::new(&list, "fresh", false).choice(None),
            Some(("fresh".into(), true))
        );
    }

    #[test]
    fn a_base_can_be_in_another_worktree_but_never_creates_a_branch_from_search() {
        let list = branches();
        let base = Results::new(&list, "", true);
        assert_eq!(
            base.choice(base.step(None, false)),
            Some(("busy".into(), false))
        );
        assert_eq!(
            base.choice(base.step(None, true)),
            Some(("main".into(), false))
        );
        let empty = Results::new(&list, "fresh", true);
        assert_eq!(empty.step(None, false), None);
        assert_eq!(empty.choice(None), None);
    }
}
