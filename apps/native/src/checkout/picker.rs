use super::*;

impl Checkout {
    fn note(&self, text: impl Into<SharedString>) -> Div {
        div()
            .text_size(px((self.palette.ui_size - 1.).max(11.)))
            .text_color(self.palette.muted)
            .child(text.into())
    }

    fn workspace_button(
        &self,
        key: String,
        label: String,
        choice: WorkspaceChoice,
        cx: &Context<Self>,
    ) -> Button {
        let selected = self
            .inventory
            .as_ref()
            .is_some_and(|v| v.binding.choice == choice);
        Button::new(key)
            .small()
            .ghost()
            .label(label)
            .selected(selected)
            .on_click(cx.listener(move |this, _, _, cx| this.choose(choice.clone(), cx)))
    }

    fn workspace_menu(&self, view: &Inventory, cx: &Context<Self>) -> Div {
        let mut menu = div().flex().flex_col().gap_1();
        let current = view.branches.current.as_deref().unwrap_or("HEAD");
        menu = menu.child(self.workspace_button(
            "current-checkout".into(),
            format!("Current checkout · {current}"),
            WorkspaceChoice::Checkout,
            cx,
        ));
        if let Some(message) = view
            .binding
            .unavailable
            .as_ref()
            .or_else(|| view.trees.as_ref()?.unavailable.as_ref())
        {
            return menu.child(self.note(message.clone()));
        }
        let Some(trees) = &view.trees else {
            return menu;
        };
        let chosen = match &view.binding.choice {
            WorkspaceChoice::NewWorktree { base } => Some(base.as_str()),
            _ => None,
        };
        if view.branches.unavailable.is_none() {
            let base = chosen.unwrap_or(current);
            menu = menu.child(
                Button::new("new-worktree")
                    .small()
                    .ghost()
                    .label(format!("New worktree from {base}…"))
                    .selected(chosen.is_some())
                    .on_click(cx.listener(|this, _, window, cx| {
                        this.choosing_base = true;
                        this.query
                            .update(cx, |input, cx| input.set_value("", window, cx));
                        cx.notify();
                    })),
            );
        }
        if !trees.worktrees.is_empty() {
            menu = menu.child(self.note("Existing worktrees").mt_2());
        }
        for (i, tree) in trees.worktrees.iter().enumerate() {
            let branch = tree
                .branch
                .clone()
                .unwrap_or_else(|| format!("detached at {}", tree.commit));
            let label = format!(
                "{} · {branch}{}",
                tree.name,
                if tree.locked { " · Locked" } else { "" }
            );
            menu = menu
                .child(self.workspace_button(
                    format!("worktree-{i}"),
                    label,
                    WorkspaceChoice::ExistingWorktree {
                        path: tree.path.clone(),
                    },
                    cx,
                ))
                .child(self.note(tree.path.clone()).px_2());
        }
        if let WorkspaceChoice::ExistingWorktree { path } = &view.binding.choice
            && !trees.worktrees.iter().any(|t| &t.path == path)
        {
            menu = menu.child(
                self.note(format!("Selected worktree is unavailable: {path}"))
                    .text_color(self.palette.warning),
            );
        }
        menu
    }

    fn branches(&self, view: &Inventory, cx: &Context<Self>) -> Div {
        let mut body = div().flex().flex_col().gap_1();
        if let Some(reason) = &view.branches.unavailable {
            return body.child(self.note(reason.clone()));
        }
        if self.choosing_base {
            body = body.child(self.note(
                "Choose a base. The worktree will be created when you send your first message.",
            ));
        } else if self.target == BranchTarget::Draft {
            body = body.child(self.note("The branch changes when you send your first message."));
        }
        if view.dirty {
            body=body.child(self.note("This checkout has local changes. Git may refuse to switch if files would be overwritten.")
                .text_color(self.palette.warning));
        }
        body = body.child(Input::new(&self.query).small());
        let query = self.query.read(cx).value();
        let name = query.trim();
        let (rows, more, exact) = projection::search(&view.branches.branches, name);
        let detached = self.choosing_base
            && view.branches.current.is_none()
            && "head".contains(&name.to_lowercase());
        if detached {
            body = body.child(self.workspace_button(
                "detached-head".into(),
                "HEAD · current commit".into(),
                WorkspaceChoice::NewWorktree {
                    base: "HEAD".into(),
                },
                cx,
            ));
        }
        if rows.is_empty() && !detached && (self.choosing_base || name.is_empty()) {
            body = body.child(self.note(if name.is_empty() {
                "No branches"
            } else {
                "No matching branches"
            }));
        }
        for (i, branch) in rows.into_iter().enumerate() {
            let branch_name = branch.name.clone();
            let taken = branch.worktree.is_some() && !self.choosing_base;
            let marked = if self.choosing_base {
                matches!(&view.binding.choice,WorkspaceChoice::NewWorktree {base} if base==&branch_name)
            } else {
                branch.current
            };
            let row = Button::new(format!("branch-{i}"))
                .small()
                .ghost()
                .selected(marked)
                .disabled(taken)
                .label(branch_name.clone())
                .on_click(
                    cx.listener(move |this, _, _, cx| this.pick(branch_name.clone(), false, cx)),
                );
            body = body.child(row);
            if !self.choosing_base
                && let Some(path) = &branch.worktree
            {
                body = body.child(self.note(format!("Checked out in {path}")).px_2());
            }
        }
        if more > 0 {
            body =
                body.child(self.note(format!("{more} more matches. Search to narrow the list.")));
        }
        if !self.choosing_base && !exact && !name.is_empty() {
            let branch = name.to_owned();
            body = body.child(
                Button::new("create-branch")
                    .small()
                    .label(format!("Create branch {branch}"))
                    .on_click(
                        cx.listener(move |this, _, _, cx| this.pick(branch.clone(), true, cx)),
                    ),
            );
        }
        body
    }

    fn confirm(
        &self,
        request: &SwitchBranchRequest,
        working: &[String],
        cx: &Context<Self>,
    ) -> Div {
        let message = if working.len() == 1 {
            "This session is working in the same folder. Switching changes the branch under it."
        } else {
            "These sessions are working in the same folder. Switching changes the branch under them."
        };
        let mut body = div()
            .flex()
            .flex_col()
            .gap_3()
            .child(
                div()
                    .font_weight(FontWeight::MEDIUM)
                    .child(format!("Switch to {}?", request.branch)),
            )
            .child(self.note(message));
        let mut sessions = div()
            .id("working-sessions")
            .max_h(px(170.))
            .overflow_y_scroll()
            .rounded_md()
            .bg(self.palette.sidebar)
            .p_2();
        for title in working {
            sessions = sessions.child(div().child(title.clone()));
        }
        body = body.child(sessions);
        let expected = request.clone();
        body.child(
            div()
                .flex()
                .gap_2()
                .justify_end()
                .child(
                    Button::new("cancel")
                        .small()
                        .label("Cancel")
                        .on_click(cx.listener(|this, _, _, cx| {
                            if this.can_close() {
                                this.finish(CheckoutEvent::Close, cx);
                            }
                        })),
                )
                .child(
                    Button::new("confirm-switch")
                        .small()
                        .primary()
                        .label("Switch")
                        .on_click(cx.listener(move |this, _, _, cx| {
                            if this
                                .confirmation
                                .as_ref()
                                .is_some_and(|(r, _)| r == &expected)
                            {
                                this.begin(
                                    SwitchBranchRequest {
                                        confirmed: true,
                                        ..expected.clone()
                                    },
                                    cx,
                                );
                            }
                        })),
                ),
        )
    }
}

impl Render for Checkout {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = self.palette;
        let shell = div()
            .flex()
            .flex_col()
            .min_w_0()
            .w(px(344.))
            .max_h(px(442.))
            .gap_2()
            .p_3()
            .border_1()
            .rounded_lg()
            .bg(p.panel)
            .border_color(p.border)
            .text_color(p.foreground)
            .text_size(px(p.ui_size));
        if self.switching {
            return shell.child(self.note("Switching branch…"));
        }
        if let Some((request, titles)) = &self.confirmation {
            return shell.child(self.confirm(request, titles, cx));
        }
        let heading = if self.choosing_base {
            "New worktree"
        } else if self.target == BranchTarget::Draft {
            "Workspace"
        } else {
            "Switch branch"
        };
        let shell = shell.child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .child(div().font_weight(FontWeight::MEDIUM).child(heading))
                .child(
                    Button::new("close-checkout")
                        .small()
                        .ghost()
                        .label(if self.choosing_base { "Back" } else { "Close" })
                        .on_click(cx.listener(|this, _, window, cx| {
                            if !this.can_close() {
                                return;
                            }
                            if this.choosing_base {
                                this.choosing_base = false;
                                this.query
                                    .update(cx, |input, cx| input.set_value("", window, cx));
                                cx.notify();
                            } else {
                                this.finish(CheckoutEvent::Close, cx);
                            }
                        })),
                ),
        );
        if let Some(error) = &self.error {
            return shell.child(self.note(error.clone()).text_color(p.danger));
        }
        let Some(view) = &self.inventory else {
            return shell.child(self.note("Loading branches…"));
        };
        let mut content = div()
            .id(if self.choosing_base {
                "worktree-bases"
            } else {
                "local-branches"
            })
            .min_h_0()
            .overflow_y_scroll()
            .flex()
            .flex_col()
            .gap_2();
        content = content.child(self.note(view.branches.workspace.clone()).flex_shrink_0());
        if self.target == BranchTarget::Draft && !self.choosing_base {
            content = content.child(self.workspace_menu(view, cx).flex_shrink_0());
        }
        if self.choosing_base || view.binding.choice == WorkspaceChoice::Checkout {
            content = content.child(self.branches(view, cx).flex_shrink_0());
        } else {
            content = content.child(
                self.note("Choose Current checkout to switch its branch.")
                    .flex_shrink_0(),
            );
        }
        shell.child(content)
    }
}
