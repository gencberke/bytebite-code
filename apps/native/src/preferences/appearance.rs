mod colors;
mod previews;
mod scenes;
use super::{
    controls::{actions, button, column},
    *,
};
use bytebite_code_contracts::{
    APPEARANCE_SETTING_KEY, AppearanceMode, CODE_FONT_SIZES, CONVERSATION_FONT_SIZES, CodeFont,
    ColorTheme, ConversationFont, ConversationWidth, InterfaceFont, MotionPreference,
    NewSessionScene, SceneBehindText, SceneMovement, SceneStrength, Translucency, UI_FONT_SIZES,
};
use std::{borrow::Cow, ops::RangeInclusive};

#[derive(Default)]
pub(super) struct Look {
    pub(super) scroll: ScrollHandle,
    pub(super) pinned: bool,
    fields: Option<colors::Fields>,
    field_state: Option<(AppearancePreferences, WindowAppearance)>,
    stills: Vec<Entity<Scene>>,
    stills_settings: Option<(AppearancePreferences, bool)>,
    pub(super) session: bool,
    copied: bool,
    /// A color on show that the settings do not hold yet.
    pub(super) draft: Option<AppearancePreferences>,
    /// The draft changed since the last sync.
    drafted: bool,
    /// A slider of a color picker is held.
    dragging: bool,
}
impl Look {
    /// Forgets what the page showed, and hands back a color on show.
    pub(super) fn leave(&mut self) -> Option<AppearancePreferences> {
        std::mem::take(self).draft
    }
    pub(super) fn take_drafted(&mut self) -> bool {
        std::mem::take(&mut self.drafted)
    }
    pub(super) fn invalidate_stills(&mut self) {
        self.stills_settings = None;
    }
    pub(super) fn needs_fields(&self, value: &AppearancePreferences, window: &Window) -> bool {
        self.field_state
            .as_ref()
            .is_none_or(|(a, mode)| a != value || *mode != window.appearance())
    }
}

const MODES: [(AppearanceMode, &str); 3] = [
    (AppearanceMode::System, "System"),
    (AppearanceMode::Light, "Light"),
    (AppearanceMode::Dark, "Dark"),
];

const THEMES: [(ColorTheme, &str); 8] = [
    (ColorTheme::Neutral, "Neutral"),
    (ColorTheme::Graphite, "Graphite"),
    (ColorTheme::Warm, "Warm"),
    (ColorTheme::Cool, "Cool"),
    (ColorTheme::Midnight, "Midnight"),
    (ColorTheme::Forest, "Forest"),
    (ColorTheme::Ember, "Ember"),
    (ColorTheme::Orchid, "Orchid"),
];

fn preset(value: &mut AppearancePreferences, theme: ColorTheme, dark: bool) {
    value.color_theme = theme;
    if dark {
        value.dark_colors = None;
    } else {
        value.light_colors = None;
    }
}

impl Preferences {
    /// The command palette can edit appearance without ever opening Settings.
    /// Share pending writes and use the live snapshot when the page is hidden.
    pub fn choose_theme(
        &mut self,
        model: &Entity<Model>,
        mode: AppearanceMode,
        cx: &mut Context<Self>,
    ) -> bool {
        let model = model.read(cx);
        self.general_state.observe_changes(model);
        let mut value = self
            .pending_value(APPEARANCE_SETTING_KEY)
            .map(AppearancePreferences::from_setting)
            .unwrap_or_else(|| appearance_from_settings(&model.settings));
        value.mode = mode;
        self.send_to(
            Command::SaveSetting {
                command_id: id(),
                setting: Setting {
                    key: APPEARANCE_SETTING_KEY.into(),
                    value: json!(value),
                },
            },
            None,
            cx,
        )
    }

    fn appearance_change(
        &mut self,
        cx: &mut Context<Self>,
        change: impl FnOnce(&mut AppearancePreferences),
    ) {
        let mut value =
            AppearancePreferences::from_setting(self.editing_value(APPEARANCE_SETTING_KEY));
        let before = value.clone();
        change(&mut value);
        if value != before {
            if self.look.draft.is_some() {
                self.show_draft(value.clone(), cx);
            }
            self.save(APPEARANCE_SETTING_KEY, json!(value), cx);
        }
        self.settle_draft(cx);
    }

    /// What the window shows while a color is dragged or on its way to disk.
    pub fn appearance_preview(&self) -> Option<&AppearancePreferences> {
        self.look.draft.as_ref()
    }

    fn show_draft(&mut self, value: AppearancePreferences, cx: &mut Context<Self>) {
        if self.look.draft.as_ref() == Some(&value) {
            return;
        }
        self.appearance = value.clone();
        self.look.draft = Some(value);
        self.look.drafted = true;
        cx.emit(PreferencesEvent::AppearancePreviewed);
    }

    /// The settings take over once nothing is held or being saved. A refused
    /// save gives the last saved color back.
    pub(super) fn settle_draft(&mut self, cx: &mut Context<Self>) {
        if self.look.dragging || self.pending_value(APPEARANCE_SETTING_KEY).is_some() {
            return;
        }
        let Some(draft) = self.look.draft.take() else {
            return;
        };
        self.appearance = appearance_from_settings(&self.settings);
        if self.appearance != draft {
            self.look.drafted = true;
            cx.emit(PreferencesEvent::AppearancePreviewed);
        }
    }

    /// Ends a drag whose release cannot arrive anymore, and keeps its color.
    pub fn finish_color_drag(&mut self, cx: &mut Context<Self>) {
        if !std::mem::take(&mut self.look.dragging) {
            return;
        }
        if let Some(value) = self.look.draft.clone() {
            self.appearance_change(cx, |appearance| *appearance = value);
        }
    }

    /// The settings as the window shows them.
    pub(super) fn shown_settings(&self) -> Cow<'_, SettingsSnapshot> {
        let Some(draft) = &self.look.draft else {
            return Cow::Borrowed(&self.settings);
        };
        let mut settings = self.settings.clone();
        settings
            .settings
            .retain(|item| item.key != APPEARANCE_SETTING_KEY);
        settings.settings.push(Setting {
            key: APPEARANCE_SETTING_KEY.into(),
            value: json!(draft),
        });
        Cow::Owned(settings)
    }

    pub(super) fn basics(&self, cx: &Context<Self>) -> Div {
        // A quick reversal must compare with the latest choice, even
        // before the previous write has reached the settings snapshot.
        let selected =
            AppearancePreferences::from_setting(self.editing_value(APPEARANCE_SETTING_KEY));
        let choices = [
            (ColorTheme::Neutral, "Neutral"),
            (ColorTheme::Warm, "Warm"),
            (ColorTheme::Cool, "Cool"),
        ];
        self.card(cx)
            .child(
                self.choices("Theme", "", selected.mode, &MODES, cx, |this, mode, cx| {
                    this.appearance_change(cx, |a| a.mode = mode)
                }),
            )
            .child(self.choices(
                "Color theme",
                "",
                selected.color_theme,
                &choices,
                cx,
                |this, theme, cx| this.appearance_change(cx, |a| a.color_theme = theme),
            ))
            .child(self.editor(cx))
    }

    fn swatches(&self, cx: &Context<Self>) -> Div {
        let dark = self.shown_dark(cx);
        let custom = if dark {
            self.appearance.dark_colors.is_some()
        } else {
            self.appearance.light_colors.is_some()
        };
        let mut tiles = div().flex().flex_wrap().px_3().py(px(9.));
        for (index, (theme, name)) in THEMES
            .into_iter()
            .map(|(t, n)| (Some(t), n))
            .chain(custom.then_some((None, "Custom")))
            .enumerate()
        {
            let colors = theme.map_or(Palette::current(cx), |t| {
                Palette::from_theme(t, dark, self.appearance.contrast)
            });
            let chosen = theme == (!custom).then_some(self.appearance.color_theme);
            let tile = Button::new(("appearance-preset", index))
                .ghost()
                .w_full()
                .h(px(92.))
                .px(px(7.))
                .rounded(px(8.))
                .selected(chosen)
                .when(chosen, |b| {
                    b.bg(Palette::current(cx).foreground.opacity(0.15))
                        .border_1()
                        .border_color(Palette::current(cx).border)
                })
                .accessibility_label(name)
                .child(
                    div()
                        .w_full()
                        .flex()
                        .flex_col()
                        .items_center()
                        .gap_1p5()
                        .child(previews::swatch(colors))
                        .child(
                            self.note(name, cx)
                                .text_color(if chosen {
                                    Palette::current(cx).foreground
                                } else {
                                    Palette::current(cx).muted
                                })
                                .font_weight(FontWeight::MEDIUM),
                        ),
                )
                .on_click(cx.listener(move |this, _, _, cx| {
                    if let Some(theme) = theme {
                        this.appearance_change(cx, |a| preset(a, theme, dark));
                    }
                }));
            tiles = tiles.child(
                div()
                    .w(relative(if self.panel_width < 576. { 0.5 } else { 0.25 }))
                    .p(px(1.))
                    .child(tile),
            );
        }
        tiles
    }

    #[allow(clippy::too_many_arguments)]
    fn area<T: Copy + PartialEq + 'static>(
        &self,
        title: &'static str,
        detail: &'static str,
        value: &mut AppearancePreferences,
        range: RangeInclusive<u8>,
        size: fn(&mut AppearancePreferences) -> &mut u8,
        font: fn(&mut AppearancePreferences) -> &mut T,
        fonts: &[(T, &str)],
        cx: &Context<Self>,
    ) -> Div {
        let current = *size(value);
        let (min, max) = (*range.start(), *range.end());
        let font_choice = self.select_control(
            title,
            144.,
            *font(value),
            fonts
                .iter()
                .map(|(f, n)| (*f, n.to_string(), true))
                .collect(),
            cx,
            move |this, new, cx| this.appearance_change(cx, |a| *font(a) = new),
        );
        let larger = button((title, 1usize), "+", cx, move |this, _, cx| {
            this.appearance_change(cx, |a| {
                let field = size(a);
                *field = field.saturating_add(1).min(max);
            })
        });
        #[cfg(feature = "driver")]
        let larger = larger.when(title == "Conversation", |b| {
            b.key_context("DriverLargerConversation")
        });
        let control = actions().child(font_choice).child(
            actions()
                .gap_0()
                .bg(Palette::current(cx).code)
                .rounded_md()
                .child(
                    button((title, 0usize), "−", cx, move |this, _, cx| {
                        this.appearance_change(cx, |a| {
                            let field = size(a);
                            *field = field.saturating_sub(1).max(min);
                        })
                    })
                    .ghost()
                    .w(px(28.))
                    .px_0()
                    .disabled(current <= min)
                    .accessibility_label(format!("Smaller {} text", title.to_lowercase())),
                )
                .child(
                    div()
                        .w(px(44.))
                        .text_center()
                        .child(format!("{current} px")),
                )
                .child(
                    larger
                        .ghost()
                        .w(px(28.))
                        .px_0()
                        .disabled(current >= max)
                        .accessibility_label(format!("Larger {} text", title.to_lowercase())),
                ),
        );
        self.row(title, detail, control, cx)
    }

    pub(super) fn appearance_page(&self, cx: &Context<Self>) -> Div {
        use Translucency::*;
        let mac = cfg!(target_os = "macos");
        let opacity = match (mac, self.appearance.translucency) {
            (false, Min) => Low,
            (false, MediumLow) => Medium,
            (_, v) => v,
        };
        let levels = [
            (Off, "Off"),
            (Min, "10%"),
            (Low, "20%"),
            (MediumLow, "30%"),
            (Medium, "40%"),
            (High, "60%"),
            (Max, "80%"),
        ]
        .into_iter()
        .filter(|(v, _)| mac || !matches!(v, Min | MediumLow))
        .collect::<Vec<_>>();
        let theme = self
            .card(cx)
            .child(self.swatches(cx))
            .child(self.choices(
                "Mode",
                "",
                self.appearance.mode,
                &MODES,
                cx,
                |this, mode, cx| this.appearance_change(cx, |a| a.mode = mode),
            ))
            .child(self.choices(
                "Transparency",
                "Shows the desktop through the window. Conversations stay more opaque.",
                opacity,
                &levels,
                cx,
                |this, v, cx| this.appearance_change(cx, |a| a.translucency = v),
            ))
            .child(self.choices(
                "Motion",
                "Reduced stops animations, keeps the cursor steady and shows replies immediately.",
                self.appearance.motion,
                &[
                    (MotionPreference::System, "System"),
                    (MotionPreference::Full, "Full"),
                    (MotionPreference::Reduced, "Reduced"),
                ],
                cx,
                |this, v, cx| this.appearance_change(cx, |a| a.motion = v),
            ));
        // The displayed bounds and successive steps follow the latest admitted edit.
        let mut typography =
            AppearancePreferences::from_setting(self.editing_value(APPEARANCE_SETTING_KEY));
        let text = self
            .card(cx)
            .child(self.area(
                "Sidebar",
                "Sessions, tabs, menus and settings.",
                &mut typography,
                UI_FONT_SIZES,
                |a| &mut a.ui_font_size,
                |a| &mut a.font,
                &[
                    (InterfaceFont::System, "System"),
                    (InterfaceFont::Geist, "Geist"),
                ],
                cx,
            ))
            .child(self.area(
                "Conversation",
                "Messages, tool lines and the composer.",
                &mut typography,
                CONVERSATION_FONT_SIZES,
                |a| &mut a.conversation_font_size,
                |a| &mut a.conversation_font,
                &[
                    (ConversationFont::System, "System"),
                    (ConversationFont::Geist, "Geist"),
                    (ConversationFont::Serif, "Serif"),
                ],
                cx,
            ))
            .child(self.choices(
                "Conversation width",
                "Messages and the composer fit the space in each pane.",
                typography.conversation_width,
                &[
                    (ConversationWidth::Narrow, "Narrow"),
                    (ConversationWidth::Default, "Default"),
                    (ConversationWidth::Wide, "Wide"),
                ],
                cx,
                |this, width, cx| this.appearance_change(cx, |a| a.conversation_width = width),
            ))
            .child(self.area(
                "Code",
                "Code blocks, diffs and command output.",
                &mut typography,
                CODE_FONT_SIZES,
                |a| &mut a.code_font_size,
                |a| &mut a.code_font,
                &[
                    (CodeFont::System, "System mono"),
                    (CodeFont::Classic, "Classic mono"),
                ],
                cx,
            ));
        column()
            .child(if self.look.pinned {
                div()
                    .h(px(500. * self.content_width() / 1240. + 8.))
                    .flex_shrink_0()
            } else {
                self.app_picture(cx)
            })
            .child(self.section("Theme", theme, cx))
            .child(self.color_panel(cx))
            .child(self.section("Text", text, cx))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[::core::prelude::v1::test]
    fn changing_a_dark_preset_keeps_light_customizations_and_scene_preferences() {
        let mut preferences = AppearancePreferences::from_setting(&json!({
            "lightColors": {"accent":"#336699", "background":"#ffffff", "text":"#000000"},
            "darkColors": {"accent":"#996633", "background":"#000000", "text":"#ffffff"},
            "sceneMovement":"slow"
        }));
        let light = preferences.light_colors.clone();
        preset(&mut preferences, ColorTheme::Orchid, true);
        assert!(light.is_some());
        assert_eq!(preferences.light_colors, light);
        assert!(preferences.dark_colors.is_none());
        assert_eq!(preferences.scene_movement, SceneMovement::Slow);
    }
}
