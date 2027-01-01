//! Provider forms and the error log open over their page, as in the beta. The
//! page keeps the state; one dialog shows whatever is open and closes with it.
use super::{controls::button, *};
use gpui_component::{Icon, WindowExt, dialog::DialogId, scroll::ScrollableElement};

pub(super) type Open = Option<(DialogId, Topic)>;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Topic {
    Provider,
    Log,
}

struct Flow {
    owner: WeakEntity<Preferences>,
    topic: Topic,
    height: std::rc::Rc<std::cell::Cell<Pixels>>,
    _watch: Subscription,
}

impl Render for Flow {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = Palette::current(cx);
        let height = window.viewport_size().height * (11. / 12.) - px(48.);
        let topic = self.topic;
        let (body, log) = self
            .owner
            .update(cx, |view, cx| {
                (view.dialog_body(topic, cx), view.arrived_log())
            })
            .unwrap_or_default();
        if let Some(log) = log {
            window.focus(&log, cx);
        }
        // What was asked is gone before the dialog has faded, so it keeps its size.
        let Some(body) = body else {
            return div().h(self.height.get());
        };
        let shown = self.height.clone();
        let content = div()
            // The bar stands in the dialog's own padding.
            .mr(px(-16.))
            .pr(px(16.))
            .max_h(height)
            .text_size(px(p.ui_size))
            .line_height(px(p.ui_size + 6.))
            .font_weight(FontWeight::NORMAL)
            .text_color(p.foreground)
            .child(body)
            .overflow_y_scrollbar();
        div()
            .flex()
            .flex_col()
            .on_children_prepainted(move |bounds, _, _| {
                if let Some(bounds) = bounds.first() {
                    shown.set(bounds.size.height);
                }
            })
            .child(content)
    }
}

/// An approved glyph by its name.
pub(super) fn glyph(name: &str) -> Icon {
    Icon::empty().path(format!("icons/{name}.svg"))
}

impl Preferences {
    fn topic(&self) -> Option<Topic> {
        if !self.visible {
            None
        } else if self.profile_form.is_some() {
            Some(Topic::Provider)
        } else {
            self.general_state.log_open().then_some(Topic::Log)
        }
    }

    /// The page's own dialog is open, so a message belongs in it.
    pub(super) fn in_dialog(&self) -> bool {
        self.dialog.is_some()
    }

    /// Opens the dialog after the frame in which something needs one.
    pub(super) fn sync_dialog(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.topic().is_none() || self.dialog.is_some() {
            return;
        }
        let view = cx.entity();
        window.defer(cx, move |window, cx| {
            view.update(cx, |view, cx| view.open_flow(window, cx));
        });
    }

    fn open_flow(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(topic) = self.topic() else {
            return;
        };
        if self.dialog.is_some() || window.has_active_prompt() {
            return;
        }
        let owner = cx.entity();
        let flow = cx.new(|cx| Flow {
            owner: owner.downgrade(),
            topic,
            height: Default::default(),
            _watch: cx.observe_in(&owner, window, |this: &mut Flow, owner, window, cx| {
                cx.notify();
                let topic = this.topic;
                owner.update(cx, |view, cx| {
                    if view.topic() != Some(topic)
                        && let Some((id, _)) = view.dialog.take_if(|(_, open)| *open == topic)
                    {
                        window.close_dialog_by_id(id, cx);
                    }
                });
            }),
        });
        let owner = owner.downgrade();
        let first = match &self.profile_form {
            Some(form) => form.first_field(),
            None => None,
        };
        let focus = std::cell::Cell::new(true);
        let id = window.open_dialog(cx, move |dialog, window, cx| {
            let p = Palette::current(cx);
            if focus.replace(false)
                && let Some(field) = &first
            {
                field.update(cx, |input, cx| input.focus(window, cx));
            }
            let (submit, cancel, close) = (owner.clone(), owner.clone(), owner.clone());
            dialog
                .centered()
                .w(px(if topic == Topic::Log { 672. } else { 512. }))
                .bg(p.popover)
                .p(px(24.))
                .rounded(px(16.))
                .on_ok(move |_, _, cx| {
                    let _ = submit.update(cx, |view, cx| view.submit_form(cx));
                    false
                })
                // A change that was sent must answer before its form can go.
                .on_cancel(move |_, _, cx| {
                    cancel
                        .read_with(cx, |view, _| topic == Topic::Log || view.can_close())
                        .unwrap_or(true)
                })
                .on_close(move |_, window, cx| {
                    let _ = close.update(cx, |view, cx| {
                        if view.dialog.take().is_some() {
                            view.dismiss_dialog(topic, window, cx);
                        }
                    });
                })
                .child(flow.clone())
        });
        self.dialog = Some((id, topic));
    }

    fn dismiss_dialog(&mut self, topic: Topic, window: &mut Window, cx: &mut Context<Self>) {
        match topic {
            Topic::Provider => {
                self.profile_form = None;
                self.notice = None;
            }
            Topic::Log => {
                self.dismiss_general(window, cx);
            }
        }
        cx.notify();
    }

    fn dialog_body(&mut self, topic: Topic, cx: &mut Context<Self>) -> Option<Div> {
        match topic {
            Topic::Log => self.log_body(cx),
            Topic::Provider => {
                let form = self.profile_form.as_ref()?;
                Some(
                    self.profile_page(form, cx)
                        .children(self.notice.clone().map(|notice| self.row_error(notice, cx))),
                )
            }
        }
    }

    pub(super) fn dialog_head(
        &self,
        title: impl Into<SharedString>,
        about: impl Into<SharedString>,
        cx: &App,
    ) -> Div {
        let about: SharedString = about.into();
        div()
            .flex()
            .flex_col()
            .gap(px(6.))
            .pr(px(24.))
            .child(div().font_weight(FontWeight::MEDIUM).child(title.into()))
            .children(
                (!about.is_empty())
                    .then(|| div().text_color(Palette::current(cx).muted).child(about)),
            )
    }

    pub(super) fn field(&self, label: &'static str, input: impl IntoElement) -> Div {
        div()
            .flex()
            .flex_col()
            .gap(px(6.))
            .child(div().font_weight(FontWeight::MEDIUM).child(label))
            .child(input)
    }

    /// Why an action did not happen, beside what it was about.
    pub(super) fn row_error(&self, text: impl Into<SharedString>, cx: &App) -> Div {
        let p = Palette::current(cx);
        self.note("", cx)
            .flex()
            .gap(px(6.))
            .text_color(p.foreground)
            .child(
                glyph("exclamation-mark-circle")
                    .size(px(14.))
                    .mt(px(1.))
                    .flex_shrink_0()
                    .text_color(p.danger),
            )
            .child(div().flex_1().min_w_0().child(text.into()))
    }

    /// A line that opens what is under it, closed at first.
    pub(super) fn disclosure(
        &self,
        key: String,
        label: impl Into<SharedString>,
        contents: impl FnOnce() -> AnyElement,
        cx: &Context<Self>,
    ) -> Div {
        let p = Palette::current(cx);
        let open = self.disclosed.contains(&key);
        let label: SharedString = label.into();
        let id = SharedString::from(format!("disclose-{key}"));
        self.note("", cx)
            .flex()
            .flex_col()
            .items_start()
            .gap(px(8.))
            .child(
                div()
                    .id(id)
                    .role(Role::Button)
                    .aria_label(label.clone())
                    .aria_expanded(open)
                    .tab_index(0)
                    .flex()
                    .items_center()
                    .gap(px(4.))
                    .rounded(px(4.))
                    .cursor_default()
                    .hover(move |line| line.text_color(p.foreground))
                    .focus_visible(move |line| line.shadow(p.focus_ring()))
                    .child(
                        glyph(if open {
                            "chevron-down-md"
                        } else {
                            "chevron-right-md"
                        })
                        .size(px(12.))
                        .text_color(p.muted),
                    )
                    .child(label)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if !this.disclosed.remove(&key) {
                            this.disclosed.insert(key.clone());
                        }
                        cx.notify();
                    })),
            )
            .children(open.then(contents))
    }

    /// A terminal command that the user runs. The app only copies it.
    pub(super) fn command_to_copy(
        &self,
        key: String,
        command: SharedString,
        label: String,
        current: impl Fn(&Self) -> bool + 'static,
        cx: &Context<Self>,
    ) -> Div {
        let p = Palette::current(cx);
        div()
            .flex()
            .items_center()
            .w_full()
            .min_w_0()
            .gap(px(4.))
            .py(px(2.))
            .pr(px(2.))
            .pl(px(12.))
            .rounded(px(12.))
            .bg(p.code)
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .font_family(crate::scene::mono_font_family(cx))
                    .text_color(p.foreground)
                    .child(command.clone()),
            )
            .child(
                button(key, "Copy", cx, move |this, _, cx| {
                    if current(this) {
                        crate::clipboard::write(command.to_string(), cx);
                    }
                })
                .xsmall()
                .ghost()
                .disabled(self.setup_read_only)
                .accessibility_label(label),
            )
    }
}
