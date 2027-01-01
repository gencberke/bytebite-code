//! The same appearance preferences drive the frame, input controls and the
//! document renderer. Resolve platform fonts only when the choices change.
#[cfg(target_os = "macos")]
mod material;
mod transparency;

use crate::theme::{self, Palette};
use bytebite_code_contracts::{
    AppearancePreferences, CodeFont, ConversationFont, InterfaceFont, MotionPreference,
    Translucency,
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
    /// The system asks for no transparency inside the window.
    pub reduced_transparency: bool,
    installed: bool,
    dark: Option<bool>,
    #[cfg(target_os = "macos")]
    material: Option<material::Material>,
}

impl Global for Appearance {}

/// Behind the conversation, its panel and the full pages. The beta lays a thin
/// coat of the panel color over a window tinted like the sidebar. One fill with
/// the same color and opacity saves drawing the window twice.
pub fn surface(cx: &App) -> Hsla {
    let style = cx.global::<Appearance>();
    coats(
        style.palette.sidebar,
        style.sidebar_opacity,
        style.palette.background,
        style.surface_opacity,
    )
}

/// What a page paints on a surface. It repeats an opaque surface, and would
/// hide the window material behind a translucent one.
pub fn page(cx: &App) -> Hsla {
    let style = cx.global::<Appearance>();
    if style.surface_opacity < 1. {
        transparent_black()
    } else {
        style.palette.background
    }
}

/// The color of `top` painted over `tint`, where both together cover `reach`.
fn coats(tint: Hsla, tint_opacity: f32, top: Hsla, reach: f32) -> Hsla {
    if tint_opacity >= 1. || reach >= 1. {
        return top;
    }
    let share = (reach - tint_opacity) / (1. - tint_opacity) / reach;
    let (tint, top) = (tint.to_rgb(), top.to_rgb());
    let mix = |a: f32, b: f32| a * share + b * (1. - share);
    Rgba {
        r: mix(top.r, tint.r),
        g: mix(top.g, tint.g),
        b: mix(top.b, tint.b),
        a: reach,
    }
    .into()
}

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
            reduced_transparency: false,
            installed: false,
            dark: None,
            #[cfg(target_os = "macos")]
            material: None,
        }
    }

    /// Reads what the system asks for again. Returns whether that is new.
    pub fn follow_transparency(&mut self) -> bool {
        let reduced = !cfg!(test) && transparency::is_reduced();
        std::mem::replace(&mut self.reduced_transparency, reduced) != reduced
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
        if self.dark.is_none() || self.preferences.motion != value.motion {
            follow_motion(value.motion, cx);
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
            t.colors.popover = p.popover;
            t.radius = px(8.);
            t.colors.accent = p.hover;
            t.colors.accent_foreground = p.foreground;
            t.colors.button = if p.dark {
                p.input.opacity(0.3)
            } else {
                p.background
            };
            t.colors.button_hover = p.hover;
            t.colors.button_active = p.pressed;
            t.colors.button_foreground = p.foreground;
            t.colors.button_primary = p.accent;
            t.colors.button_primary_hover = p.accent.opacity(0.9);
            t.colors.button_primary_active = p.accent.opacity(0.8);
            t.colors.button_primary_foreground = p.accent_text;
            t.colors.button_danger = p.danger;
            t.colors.button_danger_hover = p.danger.opacity(0.9);
            t.colors.button_danger_active = p.danger.opacity(0.8);
            t.colors.button_danger_foreground =
                rgb(if p.dark { 0x450a0a } else { 0xffffff }).into();
            t.colors.popover_foreground = p.foreground;
            t.colors.input = p.input;
            t.colors.selection = p.diff_selection();
            // The beta scrim behind dialogs and sheets.
            t.colors.overlay = black().opacity(if p.dark { 0.56 } else { 0.36 });
        });
        let translucent = value.translucency != Translucency::Off;
        if self.dark.is_none() || self.preferences.translucency != value.translucency {
            window.set_background_appearance(if translucent {
                WindowBackgroundAppearance::Transparent
            } else {
                WindowBackgroundAppearance::Opaque
            });
        }
        #[cfg(target_os = "macos")]
        {
            if !translucent {
                self.material = None;
            } else if self.material.is_none() {
                self.material = material::Material::new(window);
            }
            if let Some(material) = &self.material {
                material.follow(p.dark);
            }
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

/// The user's choice wins over the system's. Without this the toolkit skips
/// every transition while the system reduces motion.
fn follow_motion(motion: MotionPreference, cx: &mut App) {
    use gpui_base::ReduceMotionPreference;
    let preference = match motion {
        MotionPreference::System => ReduceMotionPreference::System,
        MotionPreference::Full => ReduceMotionPreference::Allow,
        MotionPreference::Reduced => ReduceMotionPreference::Reduce,
    };
    gpui_base::set_reduce_motion_preference(preference, cx);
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

#[cfg(test)]
mod tests {
    // A glob would also import GPUI's own test attribute.
    use super::{MotionPreference, follow_motion};
    use gpui::TestAppContext;

    #[gpui::test]
    fn the_chosen_motion_wins_over_the_system(cx: &mut TestAppContext) {
        cx.update(|cx| {
            cx.set_reduce_motion(true);
            follow_motion(MotionPreference::Full, cx);
            assert!(!cx.reduce_motion());
            follow_motion(MotionPreference::Reduced, cx);
            assert!(cx.reduce_motion());
        });
    }
}
