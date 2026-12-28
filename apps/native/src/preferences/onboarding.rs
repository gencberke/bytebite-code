use super::{
    controls::{actions, button},
    *,
};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Step {
    Welcome,
    Agents,
    Account,
    Basics,
}

impl Step {
    fn label(self) -> &'static str {
        match self {
            Self::Welcome => "Welcome",
            Self::Agents => "Agents",
            Self::Account => "Account",
            Self::Basics => "Basics",
        }
    }
}

impl Preferences {
    fn advance(&mut self, step: Step, window: &mut Window, cx: &mut Context<Self>) {
        if !self.can_close() {
            return;
        }
        self.step = step;
        self.notice = None;
        self.account.pause();
        self.refresh_account_if_visible(cx);
        window.focus(&self.focus, cx);
        cx.notify();
    }

    fn footer(&self, cx: &Context<Self>) -> Div {
        use Step::*;
        let previous = match self.step {
            Welcome => return div(),
            Agents => Welcome,
            Account => Agents,
            Basics => Account,
        };
        let ready = self.agent_ready();
        let checking = self.checks.iter().any(|check| check.checking);
        let (label, blocked) = match self.step {
            Agents if !ready && !checking => ("Continue without an agent", false),
            Agents => ("Continue", !ready),
            Account if !self.account.signed_in() => ("Skip for now", !self.can_close()),
            Account => ("Continue", !self.can_close()),
            Basics => ("Start using ByteBite Code", false),
            Welcome => unreachable!(),
        };
        let next = button("setup-next", label, cx, |this, window, cx| {
            match this.step {
                Agents => this.advance(Account, window, cx),
                Account => this.advance(Basics, window, cx),
                // Stay on Basics until the engine confirms completion.
                Basics => this.save("firstRun.completed", Value::Bool(true), cx),
                Welcome => {}
            }
        })
        .disabled(blocked);
        let secondary =
            (self.step == Agents && !ready) || (self.step == Account && !self.account.signed_in());
        div()
            .flex()
            .items_center()
            .justify_between()
            .gap_2()
            .px_8()
            .flex_shrink_0()
            .child(
                button("setup-back", "Back", cx, move |this, window, cx| {
                    this.advance(previous, window, cx)
                })
                .ghost()
                .disabled(!self.can_close()),
            )
            .child(if secondary {
                next.secondary()
            } else {
                next.primary()
            })
    }

    pub(super) fn first_run(&self, cx: &Context<Self>) -> Div {
        use Step::*;
        let p = self.palette;
        let mut steps = actions().gap_4().px_8().flex_shrink_0();
        for step in [Welcome, Agents, Account, Basics] {
            steps = steps.child(self.note(step.label()).when(step == self.step, |text| {
                text.text_color(p.foreground)
                    .font_weight(FontWeight::MEDIUM)
            }));
        }
        let (title, description) = match self.step {
            Welcome => (
                "Welcome to ByteBite Code",
                "Direct your coding agents from one window. Setup takes a few short steps.",
            ),
            Agents => (
                "Set up your agents",
                "One ready agent is enough to start. Removing one uninstalls nothing.",
            ),
            Account => self.account.heading(),
            Basics => (
                "Make it yours",
                "You can change all of this later in Settings.",
            ),
        };
        let body = match self.step {
            Welcome => div().flex().child(
                button("get-started", "Get started", cx, |this, window, cx| {
                    this.advance(Agents, window, cx)
                })
                .large()
                .primary()
                .icon(IconName::ArrowRight),
            ),
            Agents => self.providers(cx),
            Account => self.remote_page(cx),
            Basics => self.basics(cx),
        };
        let page = div()
            .id(("setup-step", self.step as usize))
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .px_8()
            .child(
                div()
                    .my_auto()
                    .flex()
                    .flex_col()
                    .flex_shrink_0()
                    .gap_6()
                    .py_2()
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap_1()
                            .child(self.heading(title))
                            .child(div().text_color(p.muted).child(description)),
                    )
                    .child(body),
            );
        div()
            .size_full()
            .flex()
            .overflow_hidden()
            .child(
                div()
                    .w_full()
                    .max_w(px(512.))
                    .h_full()
                    .flex_shrink_0()
                    .flex()
                    .flex_col()
                    .gap_4()
                    .py_8()
                    .child(steps)
                    .child(page)
                    .when(self.step != Welcome, |col| col.child(self.footer(cx))),
            )
            .child(
                div()
                    .min_w_0()
                    .flex_1()
                    .h_full()
                    .overflow_hidden()
                    .child(self.scene.clone()),
            )
    }
}
