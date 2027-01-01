use super::*;
use bytebite_code_contracts::ThemeColors;
use gpui_component::{
    color_picker::{ColorPicker, ColorPickerEvent, ColorPickerState},
    input::InputEvent,
    slider::{Slider, SliderEvent, SliderState},
};

#[derive(Clone, Copy)]
enum Color {
    Accent,
    Background,
    Sidebar,
    Text,
}
const COLORS: [Color; 4] = [
    Color::Accent,
    Color::Background,
    Color::Sidebar,
    Color::Text,
];
impl Color {
    fn label(self) -> &'static str {
        match self {
            Self::Accent => "Accent",
            Self::Background => "Background",
            Self::Sidebar => "Sidebar",
            Self::Text => "Text",
        }
    }
    fn value(self, p: Palette) -> Hsla {
        match self {
            Self::Accent => p.accent,
            Self::Background => p.background,
            Self::Sidebar => p.sidebar,
            Self::Text => p.foreground,
        }
    }
    fn description(self, own_sidebar: bool) -> &'static str {
        match self {
            Self::Accent => "Buttons, links, focus and the scene’s light.",
            Self::Background => "The conversation. Cards and menus are steps of it.",
            Self::Sidebar if own_sidebar => "Its text turns light or dark to stay readable.",
            Self::Sidebar => "Follows the background until you choose one.",
            Self::Text => "Words, icons and the scene’s figures.",
        }
    }
}

struct Field {
    kind: Color,
    picker: Entity<ColorPickerState>,
    input: Entity<InputState>,
}
pub(in crate::preferences) struct Fields {
    dark: bool,
    colors: Vec<Field>,
    contrast: Entity<SliderState>,
}

fn hex(color: Hsla) -> String {
    let rgb = color.to_rgb();
    let channel = |v: f32| (v * 255.).round() as u8;
    format!(
        "#{:02X}{:02X}{:02X}",
        channel(rgb.r),
        channel(rgb.g),
        channel(rgb.b)
    )
}
fn parse(text: &str) -> Option<String> {
    let trimmed = text.trim();
    let digits = trimmed.strip_prefix('#').unwrap_or(trimmed);
    if !digits.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    match digits.len() {
        3 => Some(format!(
            "#{}",
            digits
                .chars()
                .flat_map(|c| [c, c])
                .collect::<String>()
                .to_ascii_uppercase()
        )),
        6 => Some(format!("#{}", digits.to_ascii_uppercase())),
        _ => None,
    }
}
fn own(a: &mut AppearancePreferences, dark: bool) -> &mut Option<ThemeColors> {
    if dark {
        &mut a.dark_colors
    } else {
        &mut a.light_colors
    }
}

fn recolor(a: &mut AppearancePreferences, dark: bool, kind: Color, value: String) {
    let p = Palette::from_theme(a.color_theme, dark, a.contrast);
    let colors = own(a, dark).get_or_insert_with(|| ThemeColors {
        accent: hex(p.accent),
        background: hex(p.background),
        sidebar: None,
        text: hex(p.foreground),
    });
    match kind {
        Color::Accent => colors.accent = value,
        Color::Background => colors.background = value,
        Color::Sidebar => colors.sidebar = Some(value),
        Color::Text => colors.text = value,
    }
}
fn ratio(left: Hsla, right: Hsla) -> f32 {
    let luminance = |color: Hsla| {
        let c = color.to_rgb();
        let linear = |x: f32| {
            if x <= 0.04045 {
                x / 12.92
            } else {
                ((x + 0.055) / 1.055).powf(2.4)
            }
        };
        0.2126 * linear(c.r) + 0.7152 * linear(c.g) + 0.0722 * linear(c.b)
    };
    let a = luminance(left);
    let b = luminance(right);
    (a.max(b) + 0.05) / (a.min(b) + 0.05)
}

impl Preferences {
    pub(in crate::preferences) fn sync_fields(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.page != Page::Appearance || self.onboarding {
            self.look.fields = None;
            return;
        }
        self.look.field_state = Some((self.appearance.clone(), window.appearance()));
        let dark = match self.appearance.mode {
            AppearanceMode::Dark => true,
            AppearanceMode::Light => false,
            AppearanceMode::System => matches!(
                window.appearance(),
                WindowAppearance::Dark | WindowAppearance::VibrantDark
            ),
        };
        let p = Palette::current(cx);
        // The pickers that replace these never see the end of a drag.
        if self.look.fields.as_ref().is_some_and(|f| f.dark != dark) {
            self.finish_color_drag(cx);
        }
        if let Some(fields) = &self.look.fields
            && fields.dark == dark
        {
            for field in &fields.colors {
                let color = field.kind.value(p);
                // A held slider is ahead of the rounded color on show.
                if !self.look.dragging && field.picker.read(cx).value() != Some(color) {
                    field
                        .picker
                        .update(cx, |picker, cx| picker.set_value(color, window, cx));
                }
                if !field.input.focus_handle(cx).is_focused(window)
                    && field.input.read(cx).value().as_str() != hex(color)
                {
                    field
                        .input
                        .update(cx, |input, cx| input.set_value(hex(color), window, cx));
                }
            }
            let contrast = self.appearance.contrast as f32;
            if fields.contrast.read(cx).value().start() != contrast {
                fields
                    .contrast
                    .update(cx, |slider, cx| slider.set_value(contrast, window, cx));
            }
            return;
        }
        let mut colors = Vec::new();
        for kind in COLORS {
            let color = kind.value(p);
            let picker = cx.new(|cx| ColorPickerState::new(window, cx).default_value(color));
            let input = cx.new(|cx| InputState::new(window, cx).default_value(hex(color)));
            cx.subscribe(&picker, move |this, _, event: &ColorPickerEvent, cx| {
                if let ColorPickerEvent::Change(Some(next)) = event
                    && this.page == Page::Appearance
                    && this.visible
                {
                    this.pick_color(dark, kind, hex(*next), cx);
                }
            })
            .detach();
            let sliders = picker.read(cx).sliders().clone();
            for slider in [
                sliders.hue(),
                sliders.saturation(),
                sliders.lightness(),
                sliders.alpha(),
            ] {
                // This runs before the picker reports the color of the event.
                cx.subscribe(slider, |this, _, event: &SliderEvent, _| {
                    this.look.dragging = matches!(event, SliderEvent::Change(_));
                })
                .detach();
            }
            cx.observe(&picker, |this, picker, cx| {
                if !picker.read(cx).is_open() {
                    this.finish_color_drag(cx);
                }
            })
            .detach();
            cx.subscribe_in(
                &input,
                window,
                move |this, input, event: &InputEvent, window, cx| {
                    if !this.visible
                        || this.page != Page::Appearance
                        || this
                            .look
                            .fields
                            .as_ref()
                            .is_none_or(|fields| fields.dark != dark)
                    {
                        return;
                    }
                    let text = input.read(cx).value();
                    let commit = matches!(event, InputEvent::PressEnter { .. } | InputEvent::Blur);
                    if !commit
                        && (!matches!(event, InputEvent::Change)
                            || !input.focus_handle(cx).is_focused(window)
                            || text.trim().len() < 6)
                    {
                        return;
                    }
                    let Some(next) = parse(text.as_ref()) else {
                        if commit {
                            this.notice = Some("Use a six-digit hex color.".into());
                            cx.notify();
                        }
                        return;
                    };
                    if next != hex(kind.value(Palette::current(cx))) {
                        this.appearance_change(cx, |a| recolor(a, dark, kind, next.clone()));
                    }
                    if commit && text.as_str() != next {
                        input.update(cx, |input, cx| input.set_value(next, window, cx));
                    }
                },
            )
            .detach();
            colors.push(Field {
                kind,
                picker,
                input,
            });
        }
        let contrast = cx.new(|_| {
            SliderState::new()
                .min(0.)
                .max(100.)
                .step(5.)
                .default_value(self.appearance.contrast as f32)
        });
        cx.subscribe(&contrast, |this, _, event: &SliderEvent, cx| {
            if !this.visible || this.page != Page::Appearance {
                return;
            }
            match event {
                SliderEvent::Release(value) => {
                    this.appearance_change(cx, |a| a.contrast = value.start() as u8)
                }
                SliderEvent::Change(_) => cx.notify(),
            }
        })
        .detach();
        self.look.fields = Some(Fields {
            dark,
            colors,
            contrast,
        });
    }

    /// A held slider shows its color at once and saves where it is let go.
    fn pick_color(&mut self, dark: bool, kind: Color, value: String, cx: &mut Context<Self>) {
        if !self.look.dragging {
            self.appearance_change(cx, |a| recolor(a, dark, kind, value));
            return;
        }
        let mut next =
            AppearancePreferences::from_setting(self.editing_value(APPEARANCE_SETTING_KEY));
        recolor(&mut next, dark, kind, value);
        self.show_draft(next, cx);
    }

    #[cfg(feature = "driver")]
    pub fn driver_accent_picker(&self) -> Option<Entity<ColorPickerState>> {
        Some(self.look.fields.as_ref()?.colors.first()?.picker.clone())
    }

    pub(super) fn color_panel(&self, cx: &Context<Self>) -> Div {
        let Some(fields) = &self.look.fields else {
            return div();
        };
        let dark = fields.dark;
        let custom = if dark {
            &self.appearance.dark_colors
        } else {
            &self.appearance.light_colors
        };
        let own_sidebar = custom
            .as_ref()
            .is_some_and(|colors| colors.sidebar.is_some());
        let mut card = self.card(cx);
        for Field {
            kind,
            picker,
            input,
        } in &fields.colors
        {
            let label = kind.label();
            let mut detail = kind.description(own_sidebar).to_owned();
            let contrast = ratio(
                kind.value(Palette::current(cx)),
                Palette::current(cx).background,
            );
            match kind {
                Color::Accent if contrast < 3. => {
                    detail.push_str(" Buttons and switches are hard to see on this background.")
                }
                Color::Text if contrast < 4.5 => {
                    detail.push_str(" Hard to read on this background.")
                }
                _ => {}
            }
            let control = actions()
                .when(matches!(kind, Color::Sidebar) && own_sidebar, |el| {
                    el.child(
                        button(
                            "follow-background",
                            "Follow background",
                            cx,
                            move |this, _, cx| {
                                this.appearance_change(cx, |a| {
                                    if let Some(colors) = own(a, dark) {
                                        colors.sidebar = None;
                                    }
                                })
                            },
                        )
                        .ghost(),
                    )
                })
                .child(
                    ColorPicker::new(picker)
                        .anchor(Anchor::TopRight)
                        .accessibility_label(format!("Choose {label} color")),
                )
                .child(
                    div().w(px(96.)).child(
                        Input::new(input)
                            .small()
                            .aria_label(format!("{label} color value")),
                    ),
                );
            card = card.child(self.row(label, &detail, control, cx));
        }
        card = card
            .child(
                self.row(
                    "Contrast",
                    "Secondary text and dividers.",
                    actions()
                        .child(
                            div().w(px(224.)).child(
                                Slider::new(&fields.contrast).accessibility_label("Contrast"),
                            ),
                        )
                        .child(
                            div()
                                .w(px(32.))
                                .text_right()
                                .text_color(Palette::current(cx).muted)
                                .child(format!("{:.0}", fields.contrast.read(cx).value().start())),
                        ),
                    cx,
                ),
            )
            .child(self.toggle(
                "Provider colors",
                "Brand colors for provider icons and usage charts.",
                self.appearance.provider_colors,
                cx,
                |this, on, cx| this.appearance_change(cx, |a| a.provider_colors = on),
            ));
        self.described_section(
            "Colors",
            if dark {
                "For dark mode. Light mode keeps its own."
            } else {
                "For light mode. Dark mode keeps its own."
            },
            card,
            cx,
        )
    }

    pub(super) fn shown_dark(&self, cx: &App) -> bool {
        self.look
            .fields
            .as_ref()
            .map_or(Palette::current(cx).dark, |fields| fields.dark)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[::core::prelude::v1::test]
    fn a_light_background_in_dark_mode_does_not_redirect_the_next_edit() {
        let mut a = AppearancePreferences::default();
        recolor(&mut a, true, Color::Background, parse("#fff").unwrap());
        recolor(&mut a, true, Color::Text, parse("001122").unwrap());
        assert!(a.light_colors.is_none());
        let dark = a.dark_colors.unwrap();
        assert_eq!(dark.background, "#FFFFFF");
        assert_eq!(dark.text, "#001122");
        assert_eq!(dark.sidebar, None);
        assert!(parse("ff00zz").is_none());
    }
}
