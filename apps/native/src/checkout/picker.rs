use super::*;
use gpui_base::FocusTrapElement;

impl Checkout {
    pub(super) fn note(&self, text: impl Into<SharedString>) -> Div {
        div()
            .text_size(px((self.palette.ui_size - 1.).max(11.)))
            .text_color(self.palette.muted)
            .child(text.into())
    }

    pub(super) fn branches(&self, view: &Inventory, cx: &Context<Self>) -> Div {
        let mut body = div().flex().flex_col().gap_1();
        if let Some(reason) = &view.branches.unavailable {
            return body.child(self.note(reason.clone()));
        }
        if self.choosing_base() {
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
        body.child(self.branch_results(view, cx))
    }

    fn confirm(
        &self,
        request: &SwitchBranchRequest,
        working: &[String],
        cancel: &FocusHandle,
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
                        .track_focus(cancel)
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
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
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
            let cancel = window.use_keyed_state("cancel-checkout", cx, |w, cx| {
                let focus = cx.focus_handle();
                focus.focus(w, cx);
                focus
            });
            return shell.child(
                self.confirm(request, titles, cancel.read(cx), cx)
                    .focus_trap("confirm-checkout-trap", &self.menu_trap),
            );
        }
        if self.target == BranchTarget::Draft && self.preparing.is_none() {
            return self.workspace_menu(window, cx);
        }
        let heading = if self.target == BranchTarget::Draft {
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
                        .label("Close")
                        .on_click(cx.listener(|this, _, _, cx| {
                            if this.can_close() {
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
        shell.child(
            div()
                .id("local-branches")
                .min_h_0()
                .overflow_y_scroll()
                .flex()
                .flex_col()
                .gap_2()
                .child(self.note(view.branches.workspace.clone()).flex_shrink_0())
                .child(self.branches(view, cx).flex_shrink_0()),
        )
    }
}
