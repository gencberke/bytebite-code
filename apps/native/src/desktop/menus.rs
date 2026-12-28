use super::*;
use bytebite_code_contracts::{
    KEEP_AWAKE_SETTING_KEY, KeepAwakeMode, KeepAwakeState, KeepAwakeStatus,
};
pub(super) mod choice_row;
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
    fn archive_menu(&self, p: Palette, cx: &Cx) -> Div {
        let mut body = panel(p)
            .w(px(356.))
            .child(caption("Archived sessions", p).p(px(6.)));
        let Some(page) = &self.archives else {
            return body.child(caption("Loading…", p).p(px(8.)));
        };
        if page.sessions.is_empty() {
            return body.child(caption("No archived sessions", p).p(px(8.)));
        }
        let mut list = column()
            .id("archive-list")
            .overflow_y_scroll()
            .max_h(px(368.));
        for entry in &page.sessions {
            let target = entry.session_id.clone();
            let workspace = entry
                .project_name
                .clone()
                .unwrap_or_else(|| folder(&entry.workspace));
            list = list.child(
                row()
                    .gap(px(6.))
                    .px(px(6.))
                    .py(px(4.))
                    .child(
                        column()
                            .flex_1()
                            .child(div().truncate().child(entry.title.clone()))
                            .child(caption(workspace, p).truncate()),
                    )
                    .child(icon(
                        format!("restore-{target}"),
                        "Restore session",
                        "archive-restore",
                        p,
                        cx,
                        move |s, _, cx| {
                            s.dismiss(cx);
                            s.send(
                                Command::RestoreSession {
                                    command_id: id(),
                                    session_id: target.clone(),
                                },
                                cx,
                            );
                        },
                    )),
            );
        }
        if let Some(next) = page.next_cursor.clone() {
            list = list.child(button(
                "archive-more",
                "Show more",
                p,
                cx,
                move |s, w, cx| s.open_archive(Some(next.clone()), w, cx),
            ));
        }
        body = body.child(list);
        body
    }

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

    fn shortcuts(&self, p: Palette) -> Div {
        let mut menu = panel(p)
            .w(px(292.))
            .child(caption("Keyboard shortcuts", p).p(px(6.)));
        for (label, key) in [
            ("New session", "N"),
            ("Close tab", "W"),
            ("Toggle sidebar", "B"),
            ("Search sessions", "K"),
            ("Find in session", "F"),
            ("Split view", "\\"),
            ("Settings", ","),
            ("Quit", "Q"),
        ] {
            menu = menu.child(
                row()
                    .justify_between()
                    .px(px(8.))
                    .py(px(5.))
                    .child(label)
                    .child(caption(shortcut(key), p)),
            );
        }
        menu.child(
            row()
                .justify_between()
                .px(px(8.))
                .py(px(5.))
                .child("Stop response")
                .child(caption("Esc twice", p)),
        )
    }

    pub(super) fn menu(&mut self, window: &mut Window, cx: &mut Cx) -> Option<Div> {
        self.sync_model_picker(window, cx);
        let which = self.popover.as_ref()?;
        let p = self.palette;
        let target = self.menu_anchor;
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
                let content = usage::panel(kind, &self.model, p, self.dispatch.clone(), window, cx);
                panel(p).p_0().w(px(width)).overflow_hidden().child(
                    column()
                        .id("status-scroll")
                        .when(kind == usage::Panel::Updates, |list| {
                            list.child(
                                column()
                                    .flex_shrink_0()
                                    .px_3()
                                    .py_1p5()
                                    .gap_1()
                                    .border_b_1()
                                    .border_color(p.border)
                                    .child(
                                        row()
                                            .h(px(26.))
                                            .gap_2()
                                            .text_size(px((p.ui_size - 2.).max(10.)))
                                            .child(
                                                div()
                                                    .font_weight(FontWeight::MEDIUM)
                                                    .child("ByteBite Code"),
                                            )
                                            .child(caption(env!("CARGO_PKG_VERSION"), p)),
                                    )
                                    .child(
                                        button(
                                            "whats-new",
                                            "What's New?",
                                            p,
                                            cx,
                                            |this, window, cx| {
                                                if this.dismiss(cx) {
                                                    Preferences::open_release_notes(
                                                        this.palette,
                                                        window,
                                                        cx,
                                                    );
                                                }
                                            },
                                        )
                                        .px_3()
                                        .text_color(p.accent)
                                        .font_weight(FontWeight::MEDIUM),
                                    ),
                            )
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
            Popover::Archive => {
                attachment = Some((Anchor::TopLeft, Anchor::BottomLeft, -6.));
                self.archive_menu(p, cx)
            }
            Popover::Awake => {
                attachment = Some((Anchor::TopRight, Anchor::BottomRight, -6.));
                self.awake_menu(p, window, cx)
            }
            Popover::Activity => {
                attachment = Some((Anchor::BottomRight, Anchor::TopRight, 6.));
                self.activity_menu(p, cx)
            }
            Popover::Session(target) if self.editing_session() => {
                let top = ((height - 360.) / 2.).max(40.);
                slot = slot.left(px(((width - 420.) / 2.).max(8.))).top(px(top));
                column().child(
                    column()
                        .id("session-dialog")
                        .max_h(px((height - top - 12.).max(80.)))
                        .overflow_y_scroll()
                        .child(self.session_menu(target, p, cx).flex_shrink_0()),
                )
            }
            Popover::Session(session)
                if self
                    .menu_trigger
                    .as_ref()
                    .is_some_and(|id| id.starts_with("tab-actions-")) =>
            {
                attachment = Some((Anchor::BottomRight, Anchor::TopRight, 6.));
                let available = (height - target.bottom().as_f32() - 14.).max(28.);
                let menu = self
                    .session_menu(session, p, cx)
                    .max_w(px((width - 16.).max(1.)))
                    .flex_shrink_0();
                // Keep the shadow outside the scroll clip when all ten possible rows fit.
                if available >= 10. * 28. + 28. {
                    menu
                } else {
                    column().child(
                        column()
                            .id("session-tab-actions")
                            .max_h(px(available))
                            .overflow_y_scroll()
                            .child(menu),
                    )
                }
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
                    self.project_menu(target, p, cx)
                } else {
                    self.session_menu(target, p, cx)
                }
            }
            Popover::Checkout if self.menu_trigger.as_deref() == Some("select-branch") => {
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
            Popover::Shortcuts => {
                slot = slot.top(px(38.)).right(px(12.));
                self.shortcuts(p)
            }
            Popover::Detail => {
                attachment = Some((Anchor::BottomRight, Anchor::TopRight, 6.));
                self.detail_menu(p, width, height, cx)
            }
            Popover::Model(key) | Popover::Permissions(key) | Popover::Workspace(key) => {
                self.tabs.get(key)?;
                attachment = Some(if matches!(which, Popover::Workspace(_)) {
                    (Anchor::BottomCenter, Anchor::TopCenter, 6.)
                } else {
                    (Anchor::TopLeft, Anchor::BottomLeft, -6.)
                });
                match which {
                    Popover::Model(_) => self.model_picker(*key, p, cx),
                    Popover::Permissions(_) => self.permission_picker(*key, p, window, cx),
                    _ => self.workspace_picker(p, cx),
                }
            }
        };
        if let Some((corner, anchor, offset)) = attachment {
            Some(
                div().absolute().inset_0().child(
                    anchored()
                        .attach(target, corner)
                        .anchor(anchor)
                        .offset(point(px(offset_x), px(offset)))
                        .snap_to_window_with_margin(px(8.))
                        .child(body.occlude()),
                ),
            )
        } else {
            Some(slot.child(body))
        }
    }
}
