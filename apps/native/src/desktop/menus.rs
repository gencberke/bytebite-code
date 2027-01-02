use super::*;
use bytebite_code_contracts::{
    KEEP_AWAKE_SETTING_KEY, KeepAwakeMode, KeepAwakeState, KeepAwakeStatus,
};
pub(super) mod choice_row;
mod shortcuts;
use choice_row::{ChoiceRow, choice_menu};

fn awake_label(mode: KeepAwakeMode) -> &'static str {
    match mode {
        KeepAwakeMode::On => "On",
        KeepAwakeMode::Agent => "Agent",
        KeepAwakeMode::Off => "Off",
    }
}

pub(super) fn awake_status(status: &KeepAwakeStatus) -> String {
    let state = match status.state {
        KeepAwakeState::Held => "Active",
        KeepAwakeState::Failed => "Failed",
        KeepAwakeState::Inactive => "Inactive",
    };
    format!("{} · {state}", awake_label(status.mode))
}

impl Desktop {
    fn awake_menu(&self, p: Palette, window: &mut Window, cx: &mut Cx) -> Div {
        const TITLE: &str = "Keep computer awake";
        const OPTIONS: [(KeepAwakeMode, &str, &str); 3] = [
            (
                KeepAwakeMode::On,
                "on",
                "Keep this computer awake continuously",
            ),
            (
                KeepAwakeMode::Agent,
                "agent",
                "Stay awake while an agent is working",
            ),
            (
                KeepAwakeMode::Off,
                "off",
                "Allow normal system sleep behavior",
            ),
        ];
        let status = self.awake.status();
        let mut header = column().flex_none().line_height(px(p.ui_size + 2.)).child(
            row()
                .justify_between()
                .px(px(8.))
                .py(px(5.))
                .child(caption(TITLE, p).font_weight(FontWeight::MEDIUM))
                .child(
                    caption(awake_status(&status), p)
                        .when(status.state == KeepAwakeState::Failed, |el| {
                            el.text_color(p.warning)
                        }),
                ),
        );
        if let Some(reason) = status.reason {
            header = header.child(
                column()
                    .px(px(8.))
                    .pb(px(6.))
                    .gap(px(2.))
                    .child(caption("Could not keep this computer awake", p).text_color(p.foreground))
                    .child(caption(format!("{reason} ByteBite Code tries again when the mode or the running work changes."), p)),
            );
        }
        let rows = OPTIONS
            .into_iter()
            .map(|(mode, value, description)| ChoiceRow {
                id: format!("awake-{value}"),
                label: awake_label(mode).into(),
                description: description.into(),
                icon: None,
                warning: false,
                checked: Some(mode == status.mode),
            })
            .collect();
        let header = header.child(separator(p).mx(px(-4.)).my(px(4.)));
        choice_menu(
            TITLE,
            Some(header),
            rows,
            p,
            window,
            cx,
            |this, index, _, cx| {
                this.save_setting(KEEP_AWAKE_SETTING_KEY, OPTIONS[index].1.into(), cx);
            },
        )
    }

    /// Whether the open menu is a dialog, which the window waits for.
    pub(super) fn menu_is_dialog(&self, cx: &App) -> bool {
        match &self.state(cx).popover {
            Some(Popover::Shortcuts) => true,
            Some(Popover::Session(_)) => self.sidebar.read(cx).editing_session(),
            Some(Popover::Project(_)) => self.sidebar.read(cx).editing_project(),
            _ => false,
        }
    }

    /// A menu of plain rows, which reads no keys itself.
    fn menu_has_rows(&self, cx: &App) -> bool {
        match &self.state(cx).popover {
            Some(Popover::Project(_)) => !self.sidebar.read(cx).editing_project(),
            Some(
                Popover::Activity
                | Popover::PeerSession(_)
                | Popover::ReaderSession(..)
                | Popover::ArchiveIds(_)
                | Popover::Environment
                | Popover::Awake,
            ) => true,
            _ => false,
        }
    }

    pub(super) fn leave_filter(&mut self, window: &mut Window, cx: &mut Cx) -> bool {
        if !matches!(
            &self.state(cx).popover,
            Some(Popover::Activity | Popover::Project(_))
        ) || !self.sidebar.update(cx, |rail, cx| rail.close_filter(cx))
        {
            return false;
        }
        if let Some((parent, _)) = self
            .window_state
            .update(cx, |state, _| state.filter_focus.take())
        {
            parent.focus(window, cx);
        }
        true
    }

    /// The arrow keys walk the rows of such a menu, from wherever the keyboard
    /// was when it opened.
    pub(super) fn menu_key(&self, event: &KeyDownEvent, window: &mut Window, cx: &mut Cx) -> bool {
        let key = event.keystroke.key.as_str();
        if !self.menu_has_rows(cx)
            || event.keystroke.modifiers.modified()
            || !matches!(key, "up" | "down")
        {
            return false;
        }
        if !self.menu_focus.contains_focused(window, cx) {
            self.menu_focus.focus(window, cx);
        }
        let before = window.focused(cx);
        if key == "down" {
            window.focus_next(cx);
        } else {
            window.focus_prev(cx);
        }
        // The first and the last row hold it.
        if !self.menu_focus.contains_focused(window, cx)
            && let Some(before) = before
        {
            before.focus(window, cx);
        }
        true
    }

    pub(super) fn menu(&mut self, window: &mut Window, cx: &mut Cx) -> Option<Div> {
        if self.sidebar.read(cx).renames_in_row(cx) {
            return None;
        }
        let which = &self.state(cx).popover.clone()?;
        let p = Palette::current(cx);
        let mut target = self.state(cx).menu_anchor;
        let position = target.origin;
        let width = window.viewport_size().width.as_f32();
        let height = window.viewport_size().height.as_f32();
        let mut slot = column()
            .absolute()
            .max_h(px((height - 16.).max(36.)))
            .occlude();
        let mut attachment = None;
        let mut offset_x = 0.;
        let body = match which {
            Popover::Usage | Popover::Updates | Popover::Resources => {
                let kind = match which {
                    Popover::Usage => usage::Panel::Usage,
                    Popover::Updates => usage::Panel::Updates,
                    _ => usage::Panel::Resources,
                };
                let width = if kind == usage::Panel::Usage {
                    336.
                } else {
                    320.
                };
                attachment = Some(if kind == usage::Panel::Updates {
                    (Anchor::TopLeft, Anchor::BottomLeft, -6.)
                } else {
                    (Anchor::TopRight, Anchor::BottomRight, -6.)
                });
                let content = usage::panel(
                    kind,
                    self.usage_watch.awaiting_sample,
                    self.model.read(cx),
                    p,
                    &self.status_requests,
                    cx,
                    |id, title| {
                        let session = id.to_owned();
                        let epoch = self.model.read(cx).snapshot.epoch.clone();
                        action(
                            format!("resources-session-{id}"),
                            title.to_owned(),
                            p,
                            cx,
                            move |this, window, cx| {
                                if this.state(cx).popover == Some(Popover::Resources)
                                    && this.model.read(cx).snapshot.epoch == epoch
                                    && !this.closing()
                                {
                                    this.open(Some(session.clone()), false, window, cx);
                                }
                            },
                        )
                    },
                );
                panel(p).p_0().w(px(width)).overflow_hidden().child(
                    column()
                        .id("status-scroll")
                        .when(kind == usage::Panel::Updates, |list| {
                            list.child(self.app_update_row(p, cx))
                        })
                        .max_h(px((height - 64.).clamp(60., 530.)))
                        .overflow_y_scroll()
                        .child(content),
                )
            }
            Popover::Environment => {
                attachment = Some((Anchor::BottomCenter, Anchor::TopCenter, 6.));
                self.environment_menu(p, cx)
            }
            Popover::ReaderSession(key, _, id) => {
                attachment = Some((Anchor::BottomRight, Anchor::TopRight, 4.));
                let (key, target, id) = (*key, which.clone(), id.clone());
                panel(p).w(px(214.)).child(
                    menu_item(
                        "copy-reader-id",
                        "Copy session ID",
                        "copy",
                        p,
                        cx,
                        move |this, _, cx| {
                            if this.reader_actions(key).as_ref() != Some(&target)
                                || this.preferences.read(cx).signing_out()
                            {
                                this.notices.show(
                                    "Session unavailable. Reopen the menu to try again.".into(),
                                    cx,
                                );
                            } else if crate::clipboard::CopyIntent::begin(cx)
                                .write(id.clone(), cx)
                                .is_err()
                            {
                                this.notices.show(
                                    format!("Could not copy the ID to the clipboard. ID: {id}"),
                                    cx,
                                );
                            }
                        },
                    )
                    .track_focus(&self.sidebar.read(cx).session_menu_rename),
                )
            }
            Popover::PeerSession(row) => {
                attachment = Some((Anchor::BottomRight, Anchor::TopRight, 4.));
                self.sidebar
                    .update(cx, |rail, cx| rail.peer_session_menu(row, p, window, cx))
            }
            Popover::ArchiveIds(target) => {
                attachment = Some((Anchor::TopLeft, Anchor::TopLeft, 0.));
                self.sidebar
                    .update(cx, |rail, cx| rail.archived_ids_menu(target, p, cx))
            }
            Popover::Awake => {
                attachment = Some((Anchor::TopRight, Anchor::BottomRight, -6.));
                self.awake_menu(p, window, cx)
            }
            Popover::Activity => {
                attachment = Some((Anchor::BottomRight, Anchor::TopRight, 6.));
                self.sidebar
                    .update(cx, |rail, cx| rail.activity_menu(p, cx))
            }
            Popover::Session(target) if self.sidebar.read(cx).editing_session() => {
                slot = column()
                    .absolute()
                    .inset_0()
                    .items_center()
                    .justify_center();
                column().child(
                    column()
                        .id("session-dialog")
                        .max_h(px(height - 24.))
                        .overflow_y_scroll()
                        .child(self.session_menu(target, p, window, cx).flex_shrink_0()),
                )
            }
            Popover::Project(project) if self.sidebar.read(cx).editing_project() => {
                slot = column()
                    .absolute()
                    .inset_0()
                    .items_center()
                    .justify_center();
                self.sidebar
                    .update(cx, |rail, cx| rail.project_menu(project, p, cx))
            }
            Popover::Project(project) if self.state(cx).menu_trigger.is_some() => {
                attachment = Some((Anchor::BottomRight, Anchor::TopRight, 6.));
                self.sidebar
                    .update(cx, |rail, cx| rail.project_menu(project, p, cx))
            }
            Popover::Session(session) if self.state(cx).menu_trigger.is_some() => {
                attachment = Some((Anchor::BottomRight, Anchor::TopRight, 6.));
                self.session_menu(session, p, window, cx)
                    .max_w(px((width - 16.).max(1.)))
                    .flex_shrink_0()
            }
            Popover::Project(target) | Popover::Session(target) => {
                let is_project = matches!(which, Popover::Project(_));
                slot = slot
                    .left(px(position.x.as_f32().clamp(10., (width - 316.).max(10.))))
                    .top(px(position.y.as_f32().clamp(
                        40.,
                        (height - if is_project { 426. } else { 360. }).max(40.),
                    )));
                if is_project {
                    self.sidebar
                        .update(cx, |rail, cx| rail.project_menu(target, p, cx))
                } else {
                    self.session_menu(target, p, window, cx)
                }
            }
            Popover::Checkout
                if matches!(
                    self.state(cx).menu_trigger.as_deref(),
                    Some("select-branch" | "details-branch")
                ) =>
            {
                let center = target.center().x.as_f32();
                let margin = 320. / 2. + 8.;
                offset_x = center.clamp(margin, (width - margin).max(margin)) - center;
                attachment = Some((Anchor::BottomCenter, Anchor::TopCenter, 6.));
                column().w(px(320.)).child(self.checkout.clone()?)
            }
            Popover::Checkout => {
                slot = slot.top(px(58.)).left(px((width - 344.) / 2.));
                column().w(px(344.)).child(self.checkout.clone()?)
            }
            Popover::Shortcuts => return Some(shortcuts::overview(p, window, cx)),
            Popover::Model(key) | Popover::Permissions(key) | Popover::Workspace(key) => {
                self.tab(*key, cx)?;
                attachment = Some(if matches!(which, Popover::Workspace(_)) {
                    (Anchor::BottomCenter, Anchor::TopCenter, 6.)
                } else {
                    (Anchor::TopLeft, Anchor::BottomLeft, -6.)
                });
                match which {
                    Popover::Model(_) => {
                        let default = self
                            .launch
                            .update(cx, |launch, cx| launch.project_default(p, cx));
                        let escape = cx.listener(Self::dismiss_picker);
                        self.model_picker.clone()?.update(cx, |picker, cx| {
                            target = picker.stand(target);
                            picker.contents(default, escape, p, window, cx)
                        })
                    }
                    Popover::Permissions(_) => self.permission_picker(*key, p, window, cx),
                    _ => {
                        let escape = cx.listener(Self::dismiss_picker);
                        self.launch
                            .update(cx, |launch, cx| launch.workspace_picker(escape, p, cx))
                    }
                }
            }
        };
        let body = body.when(
            self.menu_has_rows(cx) || matches!(which, Popover::Usage),
            |menu| menu.track_focus(&self.menu_focus),
        );
        // Another menu, or the dialog that follows one, arrives on its own.
        let arrival = ElementId::Name(
            format!(
                "menu-{:?}-{}",
                std::mem::discriminant(which),
                self.menu_is_dialog(cx)
            )
            .into(),
        );
        if let Some((corner, anchor, offset)) = attachment {
            let below = offset >= 0.;
            Some(
                div().absolute().inset_0().child(
                    anchored()
                        .attach(target, corner)
                        .anchor(anchor)
                        .offset(point(px(offset_x), px(offset)))
                        .snap_to_window_with_margin(px(8.))
                        .child(motion::floating(
                            arrival,
                            body.occlude(),
                            below,
                            p.motion,
                            cx,
                        )),
                ),
            )
        } else {
            let body = if self.menu_is_dialog(cx) {
                motion::dialog(arrival, body.occlude(), p.motion, cx)
            } else {
                motion::floating(arrival, body, true, p.motion, cx)
            };
            Some(slot.child(body))
        }
    }
}
