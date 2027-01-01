//! The same appearance preferences drive the frame, input controls and the
//! document renderer. Resolve platform fonts only when the choices change.
use crate::theme::{self, Palette};
use bytebite_code_contracts::{
    AppearancePreferences, CodeFont, ConversationFont, InterfaceFont, Translucency,
};
use gpui::*;
use gpui_component::Theme;
use std::borrow::Cow;
use std::time::Duration;

pub struct Appearance {
    pub palette: Palette,
    pub preferences: AppearancePreferences,
    pub conversation: SharedString,
    pub system: SharedString,
    pub mono: SharedString,
    pub surface_opacity: f32,
    pub sidebar_opacity: f32,
    pub composer_opacity: f32,
    installed: bool,
    dark: Option<bool>,
}

impl Global for Appearance {}

impl Palette {
    pub fn current(cx: &App) -> Self {
        cx.global::<Appearance>().palette
    }
}

impl Appearance {
    pub fn new(palette: Palette, cx: &App) -> Self {
        let current = Theme::global(cx);
        Self {
            palette,
            preferences: AppearancePreferences::default(),
            conversation: current.font_family.clone(),
            system: current.font_family.clone(),
            mono: current.mono_font_family.clone(),
            surface_opacity: 1.,
            sidebar_opacity: 1.,
            composer_opacity: 1.,
            installed: false,
            dark: None,
        }
    }

    pub fn sync(
        &mut self,
        value: AppearancePreferences,
        p: Palette,
        window: &Window,
        cx: &mut App,
    ) {
        if self.palette == p && self.dark.is_some() && value == self.preferences {
            return;
        }
        if !self.installed
            && (value.font == InterfaceFont::Geist
                || value.conversation_font == ConversationFont::Geist)
        {
            // Packaged from the same four @fontsource/geist weights as the beta.
            let fonts: Vec<Cow<'static, [u8]>> = vec![
                Cow::Borrowed(include_bytes!("../assets/fonts/Geist-400.ttf")),
                Cow::Borrowed(include_bytes!("../assets/fonts/Geist-500.ttf")),
                Cow::Borrowed(include_bytes!("../assets/fonts/Geist-600.ttf")),
                Cow::Borrowed(include_bytes!("../assets/fonts/Geist-700.ttf")),
            ];
            self.installed = cx.text_system().add_fonts(fonts).is_ok();
        }
        let fonts = theme::Fonts::new(&value);
        // CoreText keeps the system's own monospaced face out of its list.
        let listed_mono = !cfg!(target_os = "macos") || value.code_font == CodeFont::Classic;
        let names = if value.conversation_font == ConversationFont::Serif || listed_mono {
            cx.text_system().all_font_names()
        } else {
            vec![]
        };
        let face = |stack: theme::FontStack, default: &SharedString| {
            stack
                .families
                .iter()
                .find(|family| {
                    names
                        .iter()
                        .any(|candidate| candidate.eq_ignore_ascii_case(family))
                })
                .map_or_else(|| default.clone(), |name| (*name).into())
        };
        let ui = match value.font {
            InterfaceFont::Geist if self.installed => "Geist".into(),
            _ => self.system.clone(),
        };
        self.conversation = match value.conversation_font {
            ConversationFont::Geist if self.installed => "Geist".into(),
            ConversationFont::Serif => face(fonts.conversation, &self.system),
            _ => self.system.clone(),
        };
        let mono = match value.code_font {
            CodeFont::System if cfg!(target_os = "macos") => ".AppleSystemUIFontMonospaced".into(),
            _ => face(fonts.code, &self.mono),
        };
        Theme::update(cx, |t| {
            // Keep the idle caret visible without repainting the window twice a second.
            t.cursor_blink = t.cursor_blink.with_idle_timeout(Duration::from_secs(5));
            t.font_family = ui;
            t.mono_font_family = mono;
            t.mono_font_size = px(p.code_size);
            t.colors.background = p.background;
            t.colors.foreground = p.foreground;
            t.colors.muted_foreground = p.muted;
            t.colors.border = p.border;
            t.colors.primary = p.accent;
            t.colors.ring = p.ring;
            t.colors.primary_foreground = p.accent_text;
            t.colors.popover = p.panel;
            t.colors.popover_foreground = p.foreground;
            t.colors.input = p.input;
            // The beta scrim behind dialogs and sheets.
            t.colors.overlay = black().opacity(if p.dark { 0.56 } else { 0.36 });
        });
        let material = if value.translucency == Translucency::Off {
            WindowBackgroundAppearance::Opaque
        } else if cfg!(target_os = "macos") {
            WindowBackgroundAppearance::Blurred
        } else {
            WindowBackgroundAppearance::Transparent
        };
        if self.dark.is_none() || self.preferences.translucency != value.translucency {
            window.set_background_appearance(material);
        }
        (
            self.sidebar_opacity,
            self.surface_opacity,
            self.composer_opacity,
        ) = opacity(value.translucency, cfg!(target_os = "macos"));
        self.palette = p;
        cx.refresh_windows();
        self.dark = Some(p.dark);
        self.preferences = value;
    }
}

// The conversation is a second layer over a sidebar-colored window.
fn opacity(level: Translucency, material: bool) -> (f32, f32, f32) {
    use Translucency::*;
    let (shell, main, composer) = match (level, material) {
        (Off, _) => (1., 1., 1.),
        (Min, true) => (0.90, 0.40, 0.92),
        (Low, true) => (0.80, 0.40, 0.84),
        (MediumLow, true) => (0.70, 0.40, 0.75),
        (Medium, true) => (0.60, 0.375, 0.66),
        (High, true) => (0.40, 0.333, 0.50),
        (Max, true) => (0.20, 0.3125, 0.40),
        (Min | Low, false) => (0.95, 0.40, 0.96),
        (MediumLow | Medium, false) => (0.90, 0.40, 0.92),
        (High, false) => (0.85, 0.40, 0.88),
        (Max, false) => (0.80, 0.40, 0.84),
    };
    (shell, shell + (1. - shell) * main, composer)
}
