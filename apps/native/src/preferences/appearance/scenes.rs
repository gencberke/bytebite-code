//! Preview controls use the same scene renderer as the application. The
//! thumbnails are stationary and share the host's validated catalog.
use super::*;

impl Preferences {
    pub(in crate::preferences) fn enter_scene(&mut self, cx: &mut Context<Self>) {
        if self.page == Page::Scene && self.visible && !self.onboarding {
            self.scene.update(cx, |scene, cx| scene.refresh_custom(cx));
        }
    }

    fn scene_options(&self, cx: &Context<Self>) -> Vec<(NewSessionScene, String)> {
        use NewSessionScene::*;
        let mut options = vec![
            (None, "None".into()),
            (Ocean, "Ocean".into()),
            (Orbit, "Orbit".into()),
            (KoiPond, "Koi pond".into()),
            (Meadow, "Meadow".into()),
            (Migration, "Migration".into()),
            (WormRoad, "Worm Road".into()),
        ];
        options.extend(
            self.scene
                .read(cx)
                .custom_scenes()
                .iter()
                .map(|(file, label)| (Custom(file.clone()), label.clone())),
        );
        options
    }

    pub(in crate::preferences) fn ensure_stills(&mut self, cx: &mut Context<Self>) {
        if self
            .look
            .stills_settings
            .as_ref()
            .is_some_and(|(a, dark)| a == &self.appearance && *dark == Palette::current(cx).dark)
        {
            return;
        }
        let source = self.scene.clone();
        let options = self.scene_options(cx);
        self.look.stills.truncate(options.len() - 1);
        for (index, (choice, _)) in options.into_iter().skip(1).enumerate() {
            if self.look.stills.len() <= index {
                self.look.stills.push(cx.new(Scene::still));
            }
            let mut appearance = self.appearance.clone();
            appearance.new_session_scene = choice;
            appearance.scene_movement = SceneMovement::Still;
            appearance.scene_behind_text = SceneBehindText::Visible;
            let settings = SettingsSnapshot {
                sequence: self.settings.sequence,
                settings: vec![Setting {
                    key: APPEARANCE_SETTING_KEY.into(),
                    value: json!(appearance),
                }],
            };
            self.look.stills[index].update(cx, |still, cx| {
                still.copy_custom_from(source.read(cx));
                still.set_moment(Some(0), cx);
                still.configure(&settings, Palette::current(cx).dark, true, cx);
            });
        }
        self.look.stills_settings = Some((self.appearance.clone(), Palette::current(cx).dark));
    }

    fn scene_picture(&self, cx: &Context<Self>) -> Div {
        let p = Palette::current(cx);
        let session = self.look.session;
        let width = (self.content_width() - 24.).max(1.);
        let mut mode = actions()
            .gap_0p5()
            .p_0p5()
            .bg(p.popover)
            .rounded(px(12.))
            .absolute()
            .top_2()
            .right_2();
        for (next, label) in [(false, "New session"), (true, "Session")] {
            mode = mode.child(
                Button::new(label)
                    .ghost()
                    .accessibility_label(label)
                    .h(px(24.))
                    .px(px(if width < 205. { 4. } else { 12. }))
                    .rounded(px(8.))
                    .selected(session == next)
                    .when(session == next, |b| {
                        b.bg(p.foreground.opacity(0.15))
                            .border_1()
                            .border_color(p.border)
                    })
                    .child(
                        self.note(label, cx)
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(if session == next {
                                p.foreground
                            } else {
                                p.muted
                            }),
                    )
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.look.session = next;
                        this.configure_scene(cx);
                        cx.notify();
                    })),
            );
        }
        div()
            .relative()
            .h(px(width * 500. / 1200.))
            .w_full()
            .rounded(px(12.))
            .overflow_hidden()
            .bg(p.background)
            .when(!session || self.appearance.scene_in_sessions, |frame| {
                frame.child(self.scene.clone())
            })
            .child(self.preview_message(width / 1200., !session, false, cx))
            .child(mode)
    }

    fn scene_picker(&self, cx: &Context<Self>) -> Div {
        let p = Palette::current(cx);
        let mut group = div()
            .flex()
            .flex_col()
            .min_w_0()
            .gap(px(2.))
            .p(px(2.))
            .rounded(px(12.))
            .bg(p.code);
        // Keep the final fractional cell on its row. A wrapping row of seven
        // equal percentage widths can overflow by a fraction of a pixel.
        let columns = (((self.content_width() - 26.) / 98.).floor() as usize).max(1);
        let options = self.scene_options(cx);
        for (row, choices) in options.chunks(columns).enumerate() {
            let mut line = div().flex().min_w_0().gap(px(2.));
            for (col, (scene, label)) in choices.iter().enumerate() {
                let index = row * columns + col;
                let active = self.appearance.new_session_scene == *scene;
                let scene = scene.clone();
                let still = index
                    .checked_sub(1)
                    .and_then(|i| self.look.stills.get(i))
                    .cloned();
                let preview = div()
                    .relative()
                    .w_full()
                    .h(px(56.))
                    .overflow_hidden()
                    .rounded(px(8.))
                    .bg(p.background)
                    .when_some(still, |tile, still| tile.child(still));
                let tile = Button::new(("scene-tile", index))
                    .ghost()
                    .w_full()
                    .h(px(92.))
                    .px(px(if active { 6. } else { 7. }))
                    .rounded(px(8.))
                    .selected(active)
                    .when(active, |tile| {
                        tile.bg(p.foreground.opacity(0.15))
                            .border_1()
                            .border_color(p.border)
                    })
                    .accessibility_label(label.clone())
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .w_full()
                            .gap_1p5()
                            .items_center()
                            .child(preview)
                            .child(
                                self.note(label.clone(), cx)
                                    .text_center()
                                    .w_full()
                                    .truncate()
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(if active { p.foreground } else { p.muted }),
                            ),
                    )
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.appearance_change(cx, |a| a.new_session_scene = scene.clone())
                    }));
                line = line.child(div().flex_1().min_w_0().child(tile));
            }
            for _ in choices.len()..columns {
                line = line.child(div().flex_1().min_w_0());
            }
            group = group.child(line);
        }
        group
    }

    fn custom_scenes(&self, cx: &Context<Self>) -> Div {
        let source = self.scene.read(cx);
        let controls = actions()
            .child(button(
                "open-scenes-folder",
                "Open folder",
                cx,
                |this, _, cx| this.scene.update(cx, |scene, cx| scene.open_folder(cx)),
            ))
            .child(button(
                "scene-prompt",
                if self.look.copied {
                    "Copied"
                } else {
                    "Copy prompt"
                },
                cx,
                |this, _, cx| {
                    let folder = this.scene.read(cx).folder().to_string_lossy();
                    let prompt = include_str!("scene-prompt.md").replace("$\u{7B}folder}", &folder);
                    crate::clipboard::write(prompt, cx);
                    this.look.copied = true;
                    cx.notify();
                    cx.spawn(async move |this, cx| {
                        cx.background_executor()
                            .timer(std::time::Duration::from_secs(2))
                            .await;
                        let _ = this.update(cx, |this, cx| {
                            this.look.copied = false;
                            cx.notify();
                        });
                    })
                    .detach();
                },
            ))
            .child(
                Button::new("refresh-scenes")
                    .ghost()
                    .small()
                    .icon(crate::preferences::dialog::glyph("arrow-rotate-cw"))
                    .accessibility_label("Refresh scenes")
                    .tooltip("Refresh scenes")
                    .on_click(cx.listener(|this, _, _, cx| this.enter_scene(cx))),
            );
        let mut card = self.card(cx).child(self.row(
            "Create a scene",
            "Copy the prompt and give it to any coding agent. The scene it draws joins the list.",
            controls,
            cx,
        ));
        if let NewSessionScene::Custom(file) = &self.appearance.new_session_scene
            && !source.custom_scenes().iter().any(|(f, _)| f == file)
        {
            card = card.child(self.note(format!("{file} (unavailable)"), cx).px_4().pb_2());
        }
        for warning in source.problems() {
            card = card.child(self.error(warning.clone(), cx).px_4().pb_2());
        }
        self.described_section("Your scenes", "", card, cx)
    }

    pub(in crate::preferences) fn scene_page(&self, cx: &Context<Self>) -> Div {
        let a = &self.appearance;
        let drawn = a.new_session_scene != NewSessionScene::None;
        let mut card = self.card(cx).child(
            div()
                .flex()
                .flex_col()
                .gap_3()
                .px_3()
                .py_2()
                .child(self.scene_picture(cx))
                .when(drawn && self.look.session && !a.scene_in_sessions, |el| {
                    el.child(self.note("Turn on Show in sessions to see the scene here.", cx))
                })
                .child(self.scene_picker(cx)),
        );
        if drawn {
            card = card
                .child(self.choices(
                    "Scene movement",
                    "The scene also holds still when Motion is reduced.",
                    a.scene_movement,
                    &[
                        (SceneMovement::Still, "Still"),
                        (SceneMovement::Slow, "Slow"),
                        (SceneMovement::Normal, "Normal"),
                        (SceneMovement::Lively, "Lively"),
                    ],
                    cx,
                    |this, v, cx| this.appearance_change(cx, |a| a.scene_movement = v),
                ))
                .child(self.choices(
                    "Scene strength",
                    "",
                    a.scene_strength,
                    &[
                        (SceneStrength::Subtle, "Subtle"),
                        (SceneStrength::Standard, "Standard"),
                        (SceneStrength::Bold, "Bold"),
                    ],
                    cx,
                    |this, v, cx| this.appearance_change(cx, |a| a.scene_strength = v),
                ))
                .child(self.choices(
                    "Behind text",
                    "How much of the scene stays where text passes over it.",
                    a.scene_behind_text,
                    &[
                        (SceneBehindText::Clear, "Clear"),
                        (SceneBehindText::Faded, "Faded"),
                        (SceneBehindText::Visible, "Visible"),
                    ],
                    cx,
                    |this, v, cx| this.appearance_change(cx, |a| a.scene_behind_text = v),
                ))
                .child(self.toggle(
                    "Show in sessions",
                    "Also plays the scene in conversations.",
                    a.scene_in_sessions,
                    cx,
                    |this, v, cx| {
                        this.look.session = true;
                        this.appearance_change(cx, |a| a.scene_in_sessions = v);
                    },
                ));
        }
        column().child(card).child(self.custom_scenes(cx))
    }
}
