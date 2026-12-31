use super::{
    controls::{actions, button},
    *,
};
use crate::scene::{Place, SceneBackdrop};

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

/// The first-run column beside the scene. It is a view of its own, so that a tick of the scene
/// repaints it instead of building it again. Whatever changes it notifies Preferences.
struct SetupColumn {
    preferences: Entity<Preferences>,
    _changed: Subscription,
}

impl Render for SetupColumn {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.preferences
            .update(cx, |preferences, cx| preferences.setup_column(cx))
    }
}

/// Holds the column while first run is shown, without passing its notifications on.
struct Mounted(Entity<SetupColumn>);

#[derive(IntoElement)]
struct SetupSide(Entity<Preferences>);

impl RenderOnce for SetupSide {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let mounted = window.use_keyed_state("setup-column", cx, |_, cx| {
            Mounted(cx.new(|cx| SetupColumn {
                _changed: cx.observe(&self.0, |_, _, cx| cx.notify()),
                preferences: self.0,
            }))
        });
        mounted.read(cx).0.clone().cached(
            StyleRefinement::default()
                .w_full()
                .max_w(px(512.))
                .h_full()
                .flex_shrink_0(),
        )
    }
}

impl Preferences {
    #[cfg(feature = "driver")]
    pub fn onboarding_step(&self) -> &'static str {
        self.step.label()
    }

    #[cfg(feature = "driver")]
    pub fn setup_heading_focused(&self, window: &Window) -> bool {
        self.step_focus[self.step as usize].is_focused(window)
    }

    fn setup_busy(&self) -> bool {
        self.setup_read_only || self.general_state.saving_settings() || !self.can_close()
    }

    fn advance(&mut self, step: Step, window: &mut Window, cx: &mut Context<Self>) {
        if !self.visible || !self.onboarding || self.setup_busy() {
            return;
        }
        if self.step == Step::Agents
            && step != Step::Agents
            && matches!(
                &self.profile_form,
                Some(super::providers::ProfileForm::Remove { saving: None, .. })
            )
        {
            self.profile_form = None;
        }
        self.step = step;
        self.notice = None;
        self.account.pause();
        self.refresh_account_if_visible(cx);
        window.focus(&self.step_focus[step as usize], cx);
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
            Account if !self.account.signed_in() => ("Skip for now", false),
            Account => ("Continue", false),
            Basics => ("Start using ByteBite Code", false),
            Welcome => unreachable!(),
        };
        let busy = self.setup_busy();
        let step = self.step;
        let next = button("setup-next", label, cx, move |this, window, cx| {
            if !this.visible || !this.onboarding || this.step != step || this.setup_busy() {
                return;
            }
            match this.step {
                Agents => this.advance(Account, window, cx),
                Account => this.advance(Basics, window, cx),
                // Stay on Basics until the engine confirms completion.
                Basics => this.save("firstRun.completed", Value::Bool(true), cx),
                Welcome => {}
            }
        })
        .disabled(blocked || busy);
        let next = next.when(self.step == Basics, |button| {
            button.child(gpui_component::Icon::new(IconName::ArrowRight).size(px(16.)))
        });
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
                    if this.step == step {
                        this.advance(previous, window, cx)
                    }
                })
                .ghost()
                .disabled(busy),
            )
            .child(if secondary {
                next.secondary()
            } else {
                next.primary()
            })
    }

    pub(super) fn first_run(&self, cx: &Context<Self>) -> Div {
        div()
            .size_full()
            .flex()
            .overflow_hidden()
            .child(SetupSide(cx.entity()))
            .child(
                div()
                    .min_w_0()
                    .flex_1()
                    .h_full()
                    .overflow_hidden()
                    // Nothing stands in front of the scene here, so it needs no quiet zone.
                    .child(SceneBackdrop::new(&self.scene, Place::Open)),
            )
    }

    fn setup_column(&self, cx: &Context<Self>) -> Div {
        use Step::*;
        let p = Palette::current(cx);
        let mut steps = actions().gap_4().px_8().flex_shrink_0();
        for step in [Welcome, Agents, Account, Basics] {
            steps = steps.child(self.note(step.label(), cx).when(step == self.step, |text| {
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
                            .child(
                                self.heading(title, cx)
                                    .id(("setup-heading", self.step as usize))
                                    .track_focus(&self.step_focus[self.step as usize])
                                    .tab_stop(false)
                                    .role(Role::Heading)
                                    .aria_level(1)
                                    .aria_label(title),
                            )
                            .child(div().text_color(p.muted).child(description)),
                    )
                    .child(body),
            );
        let notice = self
            .notice
            .clone()
            .filter(|_| !self.setup_read_only)
            .map(|message| self.error(message, cx).px_8().flex_shrink_0());
        div()
            .size_full()
            .flex()
            .flex_col()
            .gap_4()
            .py_8()
            .child(steps)
            .child(page)
            .when_some(notice, |col, notice| col.child(notice))
            .when(self.step != Welcome, |col| col.child(self.footer(cx)))
    }
}
