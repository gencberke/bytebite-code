//! Beta desktop appearance tokens for the native shell.
//!
//! Mirrors the beta's stylesheet and color derivation at `v0.4.1-beta.1`:
//! `apps/desktop/src/styles/main.css`, `apps/desktop/src/lib/color-theme.ts` and
//! `apps/desktop/src/lib/color-themes.json`, with preferences read through
//! `bytebite_code_contracts::AppearancePreferences`.
//!
//! Every color is either a literal token from `main.css` or computed with the same
//! sRGB, OKLab and contrast formulas as `colorTokens`/`sidebarColor` in
//! `color-theme.ts`. Border, state washes and inset wells keep the alpha the beta
//! uses so one value reads the same on every surface.

use bytebite_code_contracts::{
    APPEARANCE_SETTING_KEY, AppearanceMode, AppearancePreferences, CodeFont, ColorTheme,
    ConversationFont, InterfaceFont, MotionPreference, SettingsSnapshot, ThemeColors,
};
use gpui::{BoxShadow, Hsla, Rgba, black, px};

/// Default interface size in pixels (`--ui-font-size`).
pub const DEFAULT_UI_FONT_SIZE: f32 = 14.0;
/// Default conversation size in pixels (`--conversation-font-size`).
pub const DEFAULT_CHAT_FONT_SIZE: f32 = 14.0;
/// Default code size in pixels (`--code-font-size`).
pub const DEFAULT_CODE_FONT_SIZE: f32 = 12.0;
/// Default contrast (`--theme-*` mixes at Contrast 50), a whole number in `0..=100`.
pub const DEFAULT_CONTRAST: u8 = 50;

/// Resolved appearance tokens for the native chrome.
///
/// Field sources in `main.css` (light / dark blocks) unless noted:
///
/// | Field | Token |
/// | --- | --- |
/// | `background`, `panel` | `--background`, `--panel` (`--chat-canvas` is `--background` at mix 0%) |
/// | `sidebar` | `--sidebar`; a custom sidebar color replaces it |
/// | `foreground` | `--foreground` (`--theme-text`) |
/// | `muted` | `--muted-foreground` |
/// | `border` | `--border` |
/// | `hover` | `--accent` (the general hover/current wash) |
/// | `selected` | `--sidebar-row-current` (the persistent current-row wash) |
/// | `accent`, `accent_text` | `--primary`/`--theme-accent`, `--primary-foreground`/`--theme-on-accent` |
/// | `ring` | `--theme-ring`, with text as the low-contrast fallback |
/// | `input` | `--input` (`--border` in light, 15% foreground in dark) |
/// | `success`, `danger`, `warning` | `--status-success`, `--destructive`, `--status-warning` |
/// | `user_message` | `--chat-user-surface` (`--theme-bubble` or the foreground wash) |
/// | `code` | `--chat-code-surface` (`--inset` well behind code) |
///
/// The sidebar's own text overrides (`--theme-sidebar-text`), the warning text step
/// (`--status-warning-text`) and link colors are not represented in this compact
/// palette; derive them from these tokens when the sidebar or those states are built.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Palette {
    pub background: Hsla,
    pub sidebar: Hsla,
    pub panel: Hsla,
    pub popover: Hsla,
    pub foreground: Hsla,
    pub muted: Hsla,
    pub sidebar_secondary: Hsla,
    pub sidebar_accent: Hsla,
    pub border: Hsla,
    pub hover: Hsla,
    pub pressed: Hsla,
    pub selected: Hsla,
    pub accent: Hsla,
    pub accent_text: Hsla,
    pub ring: Hsla,
    pub input: Hsla,
    pub success: Hsla,
    pub danger: Hsla,
    pub warning: Hsla,
    pub user_message: Hsla,
    pub code: Hsla,
    pub ui_size: f32,
    pub chat_size: f32,
    pub code_size: f32,
    pub motion: MotionPreference,
    pub dark: bool,
}

impl Palette {
    /// The three layers of --elevation-floating, from the hairline to the cast shadow.
    pub fn floating_shadow(self) -> Vec<BoxShadow> {
        let layers = if self.dark {
            [
                (0., 0., 1., 0.4),
                (4., 10., -2., 0.35),
                (12., 32., -12., 0.45),
            ]
        } else {
            [
                (0., 0., 1., 0.02),
                (2., 6., -1., 0.06),
                (14., 36., -6., 0.16),
            ]
        };
        layers
            .into_iter()
            .map(|(y, blur, spread, opacity)| {
                BoxShadow::new(px(0.), px(y), black().opacity(opacity))
                    .blur_radius(px(blur))
                    .spread_radius(px(spread))
            })
            .collect()
    }

    /// Keyboard focus, as `focus-ring-inset`. A shadow takes no room, so the
    /// content of a focused control does not move as it did with a border.
    pub fn focus_ring(self) -> Vec<BoxShadow> {
        vec![
            BoxShadow::new(px(0.), px(0.), self.ring)
                .spread_radius(px(2.))
                .inset(),
        ]
    }

    /// The same mark around a picture, which would cover one inside its edge.
    pub fn focus_halo(self) -> Vec<BoxShadow> {
        vec![BoxShadow::new(px(0.), px(0.), self.ring).spread_radius(px(2.))]
    }

    /// `--elevation-lifted`, a card that comes forward while it is in use.
    pub fn lifted_shadow(self) -> Vec<BoxShadow> {
        let (edge, blur, cast) = if self.dark {
            (0.4, 32., 0.7)
        } else {
            (0.04, 28., 0.16)
        };
        let drop = if self.dark { 12. } else { 10. };
        vec![
            BoxShadow::new(px(0.), px(1.), black().opacity(edge)).blur_radius(px(2.)),
            BoxShadow::new(px(0.), px(drop), black().opacity(cast))
                .blur_radius(px(blur))
                .spread_radius(px(-10.)),
        ]
    }

    pub fn chat_faint(self) -> Hsla {
        if self.dark {
            self.background.blend(self.muted.opacity(0.83))
        } else {
            self.muted
        }
    }

    /// The reading color of a conversation, between its strong and its faint text.
    pub fn chat_reading(self) -> Hsla {
        self.background.blend(self.foreground.opacity(0.94))
    }

    /// The sizes of a conversation. Reading prose is one pixel larger than
    /// its base step, and code keeps the configured size (main.css).
    pub fn transcript(self) -> Self {
        Self {
            ui_size: self.chat_size,
            chat_size: self.chat_size + 1.,
            ..self
        }
    }

    /// `--chat-link`: the accent where it has a hue and reads as text
    /// (`--theme-link`), otherwise the blue of a note.
    pub fn chat_link(self) -> Hsla {
        let channels = |color: Hsla| {
            let color = Rgba::from(color);
            [color.r, color.g, color.b].map(f64::from)
        };
        let accent = channels(self.accent);
        let inks = contrast_ratio(accent, channels(self.background)) >= 4.5 && is_colorful(accent);
        let note = gpui::rgb(if self.dark { 0x4493f8 } else { 0x0969da });
        let link = if inks { self.accent } else { note.into() };
        self.foreground.blend(link.opacity(0.7))
    }

    /// `--chat-diff-added`, the count of added lines beside other text.
    pub fn diff_added(self) -> Hsla {
        self.diff_text(if self.dark { 0x81b88b } else { 0x587c0c })
    }

    /// `--chat-diff-removed`.
    pub fn diff_removed(self) -> Hsla {
        self.diff_text(if self.dark { 0xc74e39 } else { 0xad0707 })
    }

    fn diff_text(self, decoration: u32) -> Hsla {
        self.foreground.blend(hsla(rgb(decoration), 0.7))
    }

    /// `--git-decoration-added`, and `--diff-added` behind added lines.
    pub fn git_added(self) -> Hsla {
        opaque(rgb(if self.dark { 0x81b88b } else { 0x587c0c }))
    }

    /// `--git-decoration-modified`.
    pub fn git_modified(self) -> Hsla {
        opaque(rgb(if self.dark { 0xe2c08d } else { 0x895503 }))
    }

    /// `--git-decoration-deleted`, and `--diff-removed` behind removed lines.
    pub fn git_deleted(self) -> Hsla {
        opaque(rgb(if self.dark { 0xc74e39 } else { 0xad0707 }))
    }

    /// The line and gutter washes `--diff-added-background` and `--diff-added-gutter`.
    pub fn diff_added_wash(self) -> (Hsla, Hsla) {
        let (line, gutter) = if self.dark {
            (0.16, 0.30)
        } else {
            (0.13, 0.26)
        };
        (
            self.git_added().opacity(line),
            self.git_added().opacity(gutter),
        )
    }

    /// The line and gutter washes `--diff-removed-background` and `--diff-removed-gutter`.
    pub fn diff_removed_wash(self) -> (Hsla, Hsla) {
        let (line, gutter) = if self.dark {
            (0.18, 0.32)
        } else {
            (0.11, 0.22)
        };
        (
            self.git_deleted().opacity(line),
            self.git_deleted().opacity(gutter),
        )
    }

    /// `--selection`, behind selected text and over selected diff lines.
    pub fn diff_selection(self) -> Hsla {
        hsla(
            rgb(if self.dark { 0x4493f8 } else { 0x0969da }),
            if self.dark { 0.34 } else { 0.24 },
        )
    }

    /// `--chat-code-foreground`.
    pub fn code_text(self) -> Hsla {
        self.background.blend(self.foreground.opacity(0.85))
    }

    /// The agent-question token is independent of the theme accent.
    pub fn agent_question(&self) -> Hsla {
        opaque(rgb(if self.dark { 0xff6900 } else { 0xf54900 }))
    }

    /// The Neutral or Warm theme at the default contrast and text sizes.
    ///
    /// `dark` chooses the theme's dark (or light) colors. `warm` selects the built-in
    /// Warm theme rather than Neutral. Other built-in themes (including Cool) come through
    /// [`Palette::from_theme`], [`Palette::from_preferences`] or [`Palette::from_settings`].
    pub fn new(dark: bool, warm: bool) -> Self {
        let theme = if warm {
            ColorTheme::Warm
        } else {
            ColorTheme::Neutral
        };
        Self::from_theme(theme, dark, DEFAULT_CONTRAST)
    }

    /// A built-in theme at the given mode and contrast, with the default text sizes.
    ///
    /// The resulting [`Palette::dark`] follows the background's tone, as `applyColors` does
    /// in the beta: a dark tone selects the dark token block even if it came from a light-mode
    /// custom color.
    pub fn from_theme(theme: ColorTheme, dark: bool, contrast: u8) -> Self {
        let colors = ResolvedColors::from_theme(theme, dark);
        Self::build(
            &colors,
            contrast,
            DEFAULT_UI_FONT_SIZE,
            DEFAULT_CHAT_FONT_SIZE,
            DEFAULT_CODE_FONT_SIZE,
            MotionPreference::System,
        )
    }

    /// The palette for saved or draft appearance preferences, with the system's current
    /// light/dark choice used only when the mode is `System`.
    pub fn from_preferences(preferences: &AppearancePreferences, system_dark: bool) -> Self {
        let mode_dark = match preferences.mode {
            AppearanceMode::System => system_dark,
            AppearanceMode::Light => false,
            AppearanceMode::Dark => true,
        };
        let theme = ResolvedColors::from_theme(preferences.color_theme, mode_dark);
        let custom = if mode_dark {
            preferences.dark_colors.as_ref()
        } else {
            preferences.light_colors.as_ref()
        };
        // `ThemeColors::readable` is private to the contracts; validate here as `color-theme.ts`
        // and `ColorTheme::from_setting` do, falling back to the theme when a color is unreadable.
        let colors = custom
            .and_then(ResolvedColors::from_custom)
            .unwrap_or(theme);
        let mut palette = Self::build(
            &colors,
            preferences.contrast,
            f32::from(preferences.ui_font_size),
            f32::from(preferences.conversation_font_size),
            f32::from(preferences.code_font_size),
            preferences.motion,
        );
        if preferences.translucency != bytebite_code_contracts::Translucency::Off {
            // `--theme-quiet-glass-mix`: text over the window material needs
            // more contrast.
            palette.muted = opaque(quiet(&colors, preferences.contrast, 0.76));
            // An opaque step of the sidebar would be a dark block on the glass.
            palette.sidebar_accent = palette.foreground.opacity(0.08);
        }
        if cfg!(target_os = "macos")
            && matches!(
                preferences.translucency,
                bytebite_code_contracts::Translucency::High
                    | bytebite_code_contracts::Translucency::Max
            )
        {
            palette.sidebar_secondary = palette.sidebar.blend(palette.foreground.opacity(0.95));
        }
        palette
    }

    /// Reads the `appearance` setting from a settings snapshot, as `RealAppearance` does.
    ///
    /// A missing or malformed setting falls back to [`AppearancePreferences::default`].
    pub fn from_settings(settings: &SettingsSnapshot, system_dark: bool) -> Self {
        let preferences = appearance_from_settings(settings);
        Self::from_preferences(&preferences, system_dark)
    }

    fn build(
        colors: &ResolvedColors,
        contrast: u8,
        ui_size: f32,
        chat_size: f32,
        code_size: f32,
        motion: MotionPreference,
    ) -> Self {
        let share = f64::from(contrast.min(100)) / 100.0;
        let dark = colors.tone() == Tone::Dark;
        let foreground = colors.text;
        let background = colors.background;
        let accent = colors.accent;

        // `sidebarColor` in color-theme.ts: a custom color, or foreground 4% over background in
        // light and an OKLab mix of background 74% with black in dark.
        let sidebar = colors.sidebar.unwrap_or_else(|| {
            if dark {
                mix_oklab(background, 0.74, BLACK)
            } else {
                mix_srgb(foreground, 0.04, background)
            }
        });

        // `--theme-line-mix`: 5 + 9 × share on dark surfaces, 8 + 12 × share on light.
        let line = if dark {
            5.0 + 9.0 * share
        } else {
            8.0 + 12.0 * share
        };

        // `inkOn`: whichever of onAccent.light (#141414) and onAccent.dark (#ffffff) has the
        // higher contrast against the accent.
        let accent_text =
            if contrast_ratio(accent, rgb(0x141414)) > contrast_ratio(accent, rgb(0xffffff)) {
                rgb(0x141414)
            } else {
                rgb(0xffffff)
            };

        // `--chat-user-surface`: `--theme-bubble` (accent 13% in OKLab over background) when the
        // accent has a hue, otherwise the foreground wash (4% light / 7% dark in sRGB).
        let user_message = if is_colorful(accent) {
            mix_oklab(accent, 0.13, background)
        } else {
            mix_srgb(foreground, if dark { 0.07 } else { 0.04 }, background)
        };

        let wash = |weight: f32| with_alpha(foreground, weight);

        Self {
            background: opaque(background),
            sidebar: opaque(sidebar),
            sidebar_accent: opaque(mix_oklab(foreground, 0.08, sidebar)),
            sidebar_secondary: opaque(mix_srgb(foreground, 0.8, sidebar)),
            panel: opaque(background),
            popover: opaque(if dark {
                mix_oklab(foreground, 0.09, background)
            } else {
                background
            }),
            foreground: opaque(foreground),
            muted: opaque(quiet(colors, contrast, 0.0)),
            border: wash(line as f32 / 100.0),
            hover: wash(if dark { 0.10 } else { 0.07 }),
            pressed: wash(if dark { 0.15 } else { 0.11 }),
            selected: wash(if dark { 0.10 } else { 0.08 }),
            accent: opaque(accent),
            accent_text: opaque(accent_text),
            ring: opaque(if contrast_ratio(accent, background) >= 3.0 {
                accent
            } else {
                foreground
            }),
            input: if dark {
                wash(0.15)
            } else {
                wash(line as f32 / 100.0)
            },
            success: opaque(rgb(if dark { 0x86efac } else { 0x147638 })),
            danger: opaque(rgb(if dark { 0xff6568 } else { 0xe40014 })),
            warning: opaque(rgb(if dark { 0xeab308 } else { 0xca8a04 })),
            user_message: opaque(user_message),
            code: wash(if dark { 0.05 } else { 0.04 }),
            ui_size,
            chat_size,
            code_size,
            motion,
            dark,
        }
    }
}

/// Reads the saved appearance preferences from a settings snapshot.
///
/// Uses the lenient [`AppearancePreferences::from_setting`] decoder and returns defaults
/// when the setting is absent.
pub fn appearance_from_settings(settings: &SettingsSnapshot) -> AppearancePreferences {
    settings
        .settings
        .iter()
        .find(|setting| setting.key.as_str() == APPEARANCE_SETTING_KEY)
        .map(|setting| AppearancePreferences::from_setting(&setting.value))
        .unwrap_or_default()
}

/// Whether motion is reduced right now, mirroring `motionReduced()` in the beta: an explicit
/// `Full` or `Reduced` preference wins; `System` follows the platform's reduced-motion signal.
pub fn motion_reduced(preference: MotionPreference, system_reduced: bool) -> bool {
    match preference {
        MotionPreference::System => system_reduced,
        MotionPreference::Full => false,
        MotionPreference::Reduced => true,
    }
}

/// Whether motion is reduced for the saved appearance in `settings`.
pub fn motion_reduced_from_settings(settings: &SettingsSnapshot, system_reduced: bool) -> bool {
    motion_reduced(appearance_from_settings(settings).motion, system_reduced)
}

/// Motion durations in milliseconds (`--motion-fast`, `--motion-base`, `--motion-slow`).
pub const MOTION_FAST_MS: u64 = 120;
pub const MOTION_BASE_MS: u64 = 160;
pub const MOTION_SLOW_MS: u64 = 240;

/// Motion curves as cubic-bezier control points (`--motion-ease`, `--motion-ease-out`,
/// `--motion-ease-settle`).
pub const MOTION_EASE: [f32; 4] = [0.2, 0.0, 0.0, 1.0];
pub const MOTION_EASE_OUT: [f32; 4] = [0.16, 1.0, 0.3, 1.0];
pub const MOTION_EASE_SETTLE: [f32; 4] = [0.34, 1.4, 0.64, 1.0];

/// A font stack from the beta stylesheet: the exact CSS value and its families in order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FontStack {
    /// The `font-family` value as written in `main.css`.
    pub css: &'static str,
    /// The same families as names, for GPUI's primary family and fallback list.
    /// CSS-only keywords such as `sans-serif` and `system-ui` are kept in place.
    pub families: &'static [&'static str],
}

const SYSTEM_SANS_FAMILIES: &[&str] = &[
    "-apple-system",
    "BlinkMacSystemFont",
    "SF Pro Text",
    "system-ui",
    "Segoe UI",
    "sans-serif",
];
const GEIST_SANS_FAMILIES: &[&str] = &[
    "Geist",
    "-apple-system",
    "BlinkMacSystemFont",
    "Segoe UI",
    "sans-serif",
];
const SERIF_FAMILIES: &[&str] = &[
    "New York",
    "ui-serif",
    "Charter",
    "Georgia",
    "Noto Serif",
    "serif",
];
const SYSTEM_MONO_FAMILIES: &[&str] = &[
    "SF Mono",
    "SFMono-Regular",
    "ui-monospace",
    "Cascadia Code",
    "Menlo",
    "Consolas",
    "Liberation Mono",
    "monospace",
];
const CLASSIC_MONO_FAMILIES: &[&str] = &[
    "Menlo",
    "Consolas",
    "DejaVu Sans Mono",
    "Liberation Mono",
    "monospace",
];

/// The system sans stack (`--app-font-family` and the conversation's System choice).
pub const SYSTEM_SANS: FontStack = FontStack {
    css: "-apple-system, BlinkMacSystemFont, 'SF Pro Text', system-ui, 'Segoe UI', sans-serif",
    families: SYSTEM_SANS_FAMILIES,
};
/// Geist with the same fallbacks (`[data-font='geist']`, `[data-conversation-font='geist']`).
pub const GEIST_SANS: FontStack = FontStack {
    css: "'Geist', -apple-system, BlinkMacSystemFont, 'Segoe UI', sans-serif",
    families: GEIST_SANS_FAMILIES,
};
/// The conversation's Serif choice (`[data-conversation-font='serif']`).
pub const CONVERSATION_SERIF: FontStack = FontStack {
    css: "'New York', ui-serif, Charter, Georgia, 'Noto Serif', serif",
    families: SERIF_FAMILIES,
};
/// The default monospace stack (`--font-mono`).
pub const SYSTEM_MONO: FontStack = FontStack {
    css: "'SF Mono', SFMono-Regular, ui-monospace, 'Cascadia Code', Menlo, Consolas, 'Liberation Mono', monospace",
    families: SYSTEM_MONO_FAMILIES,
};
/// The earlier monospace stack (`[data-code-font='classic']`).
pub const CLASSIC_MONO: FontStack = FontStack {
    css: "Menlo, Consolas, 'DejaVu Sans Mono', 'Liberation Mono', monospace",
    families: CLASSIC_MONO_FAMILIES,
};
/// Extra tracking Geist takes (`--app-letter-spacing`/`--conversation-letter-spacing` 0.01em).
pub const GEIST_TRACKING_EM: f32 = 0.01;

/// The families and tracking the three text areas use.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Fonts {
    /// Sidebar, tabs, menus and settings (`--app-font-family`).
    pub interface: FontStack,
    /// Messages, tool lines and the composer.
    pub conversation: FontStack,
    /// Code blocks, diffs and command output.
    pub code: FontStack,
    /// Interface tracking in em (0 for System, 0.01 for Geist).
    pub interface_tracking_em: f32,
    /// Conversation tracking in em (0.01 for Geist, 0 otherwise).
    pub conversation_tracking_em: f32,
}

impl Fonts {
    /// The default faces: system sans for interface and conversation, system mono for code.
    pub fn system() -> Self {
        Self {
            interface: SYSTEM_SANS,
            conversation: SYSTEM_SANS,
            code: SYSTEM_MONO,
            interface_tracking_em: 0.0,
            conversation_tracking_em: 0.0,
        }
    }

    /// Resolves the interface, conversation and code faces from appearance preferences.
    pub fn new(preferences: &AppearancePreferences) -> Self {
        let (interface, interface_tracking_em) = match preferences.font {
            InterfaceFont::System => (SYSTEM_SANS, 0.0),
            InterfaceFont::Geist => (GEIST_SANS, GEIST_TRACKING_EM),
        };
        let (conversation, conversation_tracking_em) = match preferences.conversation_font {
            ConversationFont::System => (SYSTEM_SANS, 0.0),
            ConversationFont::Geist => (GEIST_SANS, GEIST_TRACKING_EM),
            ConversationFont::Serif => (CONVERSATION_SERIF, 0.0),
        };
        let code = match preferences.code_font {
            CodeFont::System => SYSTEM_MONO,
            CodeFont::Classic => CLASSIC_MONO,
        };
        Self {
            interface,
            conversation,
            code,
            interface_tracking_em,
            conversation_tracking_em,
        }
    }

    /// Resolves the fonts from the saved appearance in `settings`.
    pub fn from_settings(settings: &SettingsSnapshot) -> Self {
        Self::new(&appearance_from_settings(settings))
    }
}

// Color math below follows CSS Color 4 and `color-theme.ts`.

type Rgb = [f64; 3];

const BLACK: Rgb = [0.0, 0.0, 0.0];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Tone {
    Light,
    Dark,
}

#[derive(Clone, Copy, Debug)]
struct ResolvedColors {
    accent: Rgb,
    background: Rgb,
    text: Rgb,
    sidebar: Option<Rgb>,
}

impl ResolvedColors {
    fn from_theme(theme: ColorTheme, dark: bool) -> Self {
        let (accent, background, text) = match (theme, dark) {
            (ColorTheme::Neutral, false) => (0x171717, 0xffffff, 0x0a0a0a),
            (ColorTheme::Neutral, true) => (0xe5e5e5, 0x1b1b1b, 0xf0f0f0),
            (ColorTheme::Graphite, false) => (0x000000, 0xffffff, 0x000000),
            (ColorTheme::Graphite, true) => (0xffffff, 0x131313, 0xffffff),
            (ColorTheme::Warm, false) => (0x8a5a2b, 0xfdfaf6, 0x1c1611),
            (ColorTheme::Warm, true) => (0xd9b48a, 0x1e1a17, 0xf3ede7),
            (ColorTheme::Cool, false) => (0x1a669e, 0xf8fafd, 0x0f1620),
            (ColorTheme::Cool, true) => (0x6bb3e6, 0x181b20, 0xeaf0f6),
            (ColorTheme::Midnight, false) => (0x2f5fd0, 0xf7f9fe, 0x0d1526),
            (ColorTheme::Midnight, true) => (0x7aa8ff, 0x131a2b, 0xe8edf8),
            (ColorTheme::Forest, false) => (0x2c7a4b, 0xf7fbf8, 0x0e1a13),
            (ColorTheme::Forest, true) => (0x7cc796, 0x131c17, 0xe8f1eb),
            (ColorTheme::Ember, false) => (0xc2491d, 0xfffaf7, 0x21130d),
            (ColorTheme::Ember, true) => (0xff8a5c, 0x1d1614, 0xf7ebe5),
            (ColorTheme::Orchid, false) => (0x7a3fd0, 0xfcfaff, 0x180f24),
            (ColorTheme::Orchid, true) => (0xc79bff, 0x1a1622, 0xf0eaf8),
        };
        Self {
            accent: rgb(accent),
            background: rgb(background),
            text: rgb(text),
            sidebar: None,
        }
    }

    fn from_custom(colors: &ThemeColors) -> Option<Self> {
        let sidebar = match colors.sidebar.as_deref() {
            Some(hex) => Some(parse_hex(hex)?),
            None => None,
        };
        Some(Self {
            accent: parse_hex(&colors.accent)?,
            background: parse_hex(&colors.background)?,
            text: parse_hex(&colors.text)?,
            sidebar,
        })
    }

    fn tone(&self) -> Tone {
        // `colorTone`: where white and black stand out equally, from `color-theme.ts`.
        const EVEN: f64 = 0.179_128_78;
        if luminance(self.background) < EVEN {
            Tone::Dark
        } else {
            Tone::Light
        }
    }
}

fn rgb(hex: u32) -> Rgb {
    [
        f64::from((hex >> 16) & 0xff) / 255.0,
        f64::from((hex >> 8) & 0xff) / 255.0,
        f64::from(hex & 0xff) / 255.0,
    ]
}

fn parse_hex(value: &str) -> Option<Rgb> {
    let digits = value.trim().strip_prefix('#')?;
    if digits.len() != 6 || !digits.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return None;
    }
    u32::from_str_radix(digits, 16).ok().map(rgb)
}

fn opaque(color: Rgb) -> Hsla {
    hsla(color, 1.0)
}

fn hsla(color: Rgb, alpha: f32) -> Hsla {
    Hsla::from(Rgba {
        r: color[0].clamp(0.0, 1.0) as f32,
        g: color[1].clamp(0.0, 1.0) as f32,
        b: color[2].clamp(0.0, 1.0) as f32,
        a: alpha.clamp(0.0, 1.0),
    })
}

/// The alpha of `color` (its hue and saturation unchanged), as `color-mix(in srgb, color p%,
/// transparent)` resolves.
fn with_alpha(color: Rgb, weight: f32) -> Hsla {
    hsla(color, weight)
}

/// `color-mix(in srgb, a weight_a, b)` for opaque colors.
fn mix_srgb(a: Rgb, weight_a: f64, b: Rgb) -> Rgb {
    let weight_b = 1.0 - weight_a;
    [
        (a[0] * weight_a + b[0] * weight_b).clamp(0.0, 1.0),
        (a[1] * weight_a + b[1] * weight_b).clamp(0.0, 1.0),
        (a[2] * weight_a + b[2] * weight_b).clamp(0.0, 1.0),
    ]
}

/// Secondary text, `--theme-quiet-mix`: 58 + 30 × share on dark surfaces,
/// 63 + 25 × share³ on light, and no less than `least`.
fn quiet(colors: &ResolvedColors, contrast: u8, least: f64) -> Rgb {
    let share = f64::from(contrast.min(100)) / 100.0;
    let mix = if colors.tone() == Tone::Dark {
        0.58 + 0.3 * share
    } else {
        0.63 + 0.25 * share.powi(3)
    };
    mix_oklab(colors.text, mix.max(least), colors.background)
}

/// `color-mix(in oklab, a weight_a, b)` for opaque colors.
fn mix_oklab(a: Rgb, weight_a: f64, b: Rgb) -> Rgb {
    let a = to_oklab(a);
    let b = to_oklab(b);
    let weight_b = 1.0 - weight_a;
    from_oklab([
        a[0] * weight_a + b[0] * weight_b,
        a[1] * weight_a + b[1] * weight_b,
        a[2] * weight_a + b[2] * weight_b,
    ])
}

fn to_oklab(color: Rgb) -> [f64; 3] {
    let r = to_linear(color[0]);
    let g = to_linear(color[1]);
    let b = to_linear(color[2]);
    let l = (0.412_221_470_8 * r + 0.536_332_536_3 * g + 0.051_445_992_9 * b).cbrt();
    let m = (0.211_903_498_2 * r + 0.680_699_545_1 * g + 0.107_396_956_6 * b).cbrt();
    let s = (0.088_302_461_9 * r + 0.281_718_837_6 * g + 0.629_978_700_5 * b).cbrt();
    [
        0.210_454_255_3 * l + 0.793_617_785_0 * m - 0.004_072_046_8 * s,
        1.977_998_495_1 * l - 2.428_592_205_0 * m + 0.450_593_709_9 * s,
        0.025_904_037_1 * l + 0.782_771_766_2 * m - 0.808_675_766_0 * s,
    ]
}

fn from_oklab(lab: [f64; 3]) -> Rgb {
    let l = (lab[0] + 0.396_337_777_4 * lab[1] + 0.215_803_757_3 * lab[2]).powi(3);
    let m = (lab[0] - 0.105_561_345_8 * lab[1] - 0.063_854_172_8 * lab[2]).powi(3);
    let s = (lab[0] - 0.089_484_177_5 * lab[1] - 1.291_485_548_0 * lab[2]).powi(3);
    [
        to_srgb(4.076_741_662_1 * l - 3.307_711_591_3 * m + 0.230_969_929_2 * s),
        to_srgb(-1.268_438_004_6 * l + 2.609_757_401_1 * m - 0.341_319_396_5 * s),
        to_srgb(-0.004_196_086_3 * l - 0.703_418_614_7 * m + 1.707_614_701_0 * s),
    ]
}

fn to_linear(channel: f64) -> f64 {
    if channel <= 0.040_45 {
        channel / 12.92
    } else {
        ((channel + 0.055) / 1.055).powf(2.4)
    }
}

fn to_srgb(channel: f64) -> f64 {
    let channel = channel.clamp(0.0, 1.0);
    if channel <= 0.003_130_8 {
        channel * 12.92
    } else {
        1.055 * channel.powf(1.0 / 2.4) - 0.055
    }
}

/// WCAG relative luminance, as `luminance` in `color-theme.ts`.
fn luminance(color: Rgb) -> f64 {
    0.2126 * to_linear(color[0]) + 0.7152 * to_linear(color[1]) + 0.0722 * to_linear(color[2])
}

pub(crate) fn srgb_contrast(foreground: u32, background: u32) -> f64 {
    contrast_ratio(rgb(foreground), rgb(background))
}

/// WCAG contrast ratio between two opaque colors.
fn contrast_ratio(a: Rgb, b: Rgb) -> f64 {
    let (high, low) = {
        let (la, lb) = (luminance(a), luminance(b));
        if la >= lb { (la, lb) } else { (lb, la) }
    };
    (high + 0.05) / (low + 0.05)
}

/// `colorful` in `color-theme.ts`: whether an accent has enough hue to tint bubbles and links.
fn is_colorful(color: Rgb) -> bool {
    let max = color[0].max(color[1]).max(color[2]);
    let min = color[0].min(color[1]).min(color[2]);
    max - min > 0.12
}

#[cfg(test)]
mod tests {
    use super::*;

    fn assert_rgb(color: Hsla, hex: u32, tolerance: f32) {
        let expected = rgb(hex);
        let rendered = Rgba::from(color);
        for (actual, expected) in [
            (rendered.r, expected[0]),
            (rendered.g, expected[1]),
            (rendered.b, expected[2]),
        ] {
            assert!(
                (actual - expected as f32).abs() <= tolerance,
                "expected #{hex:06x}, got {rendered:?}"
            );
        }
    }

    #[test]
    fn new_selects_neutral_and_warm_at_default_contrast() {
        let light = Palette::new(false, false);
        assert!(!light.dark);
        assert_rgb(light.background, 0xffffff, 0.001);
        assert_rgb(light.accent, 0x171717, 0.001);
        assert_rgb(light.accent_text, 0xffffff, 0.001);
        assert!((light.ui_size - 14.0).abs() < f32::EPSILON);
        assert!((light.chat_size - 14.0).abs() < f32::EPSILON);
        assert!((light.code_size - 12.0).abs() < f32::EPSILON);
        // Light --theme-line-mix at Contrast 50: 8 + 12 × 0.5 = 14%.
        assert!((light.border.a - 0.14).abs() < 1e-4);
        assert!((light.hover.a - 0.07).abs() < 1e-4);
        assert!((light.selected.a - 0.08).abs() < 1e-4);
        assert!((light.code.a - 0.04).abs() < 1e-4);
        assert!((light.input.a - 0.14).abs() < 1e-4);

        let warm = Palette::new(false, true);
        assert_rgb(warm.accent, 0x8a5a2b, 0.001);
        assert_rgb(warm.background, 0xfdfaf6, 0.001);
        assert_rgb(warm.accent_text, 0xffffff, 0.001);

        let dark = Palette::new(true, false);
        assert!(dark.dark);
        assert_rgb(dark.background, 0x1b1b1b, 0.001);
        assert_rgb(dark.accent, 0xe5e5e5, 0.001);
        assert_rgb(dark.accent_text, 0x141414, 0.001);
        assert_rgb(dark.sidebar, 0x0e0e0e, 0.002);
        assert_rgb(dark.success, 0x86efac, 0.001);
        assert_rgb(dark.danger, 0xff6568, 0.001);
        assert_rgb(dark.warning, 0xeab308, 0.001);
        // Dark --theme-line-mix at Contrast 50: 5 + 9 × 0.5 = 9.5%; input is 15%.
        assert!((dark.border.a - 0.095).abs() < 1e-4);
        assert!((dark.input.a - 0.15).abs() < 1e-4);
        assert!((dark.hover.a - 0.10).abs() < 1e-4);
    }

    #[test]
    fn preferences_resolve_mode_theme_contrast_custom_colors_and_sizes() {
        let preferences = AppearancePreferences {
            mode: AppearanceMode::System,
            color_theme: ColorTheme::Cool,
            ui_font_size: 16,
            conversation_font_size: 18,
            code_font_size: 15,
            contrast: 100,
            ..AppearancePreferences::default()
        };

        let light = Palette::from_preferences(&preferences, false);
        assert!(!light.dark);
        assert_rgb(light.accent, 0x1a669e, 0.001);
        assert!((light.ui_size - 16.0).abs() < f32::EPSILON);
        assert!((light.chat_size - 18.0).abs() < f32::EPSILON);
        assert!((light.code_size - 15.0).abs() < f32::EPSILON);
        // Contrast 100: light line mix 20%.
        assert!((light.border.a - 0.20).abs() < 1e-4);

        let dark = Palette::from_preferences(&preferences, true);
        assert!(dark.dark);
        assert_rgb(dark.accent, 0x6bb3e6, 0.001);
        assert_rgb(dark.background, 0x181b20, 0.001);

        // A dark background stored in the light slot still selects the dark token block, as
        // `applyColors` does (`colorTone` follows the background, not the mode).
        let custom_preferences = AppearancePreferences {
            mode: AppearanceMode::Light,
            contrast: 50,
            light_colors: Some(ThemeColors {
                accent: "#d97757".into(),
                background: "#101010".into(),
                text: "#f5f5f5".into(),
                sidebar: Some("#202020".into()),
            }),
            ..AppearancePreferences::default()
        };
        let custom = Palette::from_preferences(&custom_preferences, false);
        assert!(custom.dark);
        assert_rgb(custom.accent, 0xd97757, 0.001);
        assert_rgb(custom.background, 0x101010, 0.001);
        assert_rgb(custom.sidebar, 0x202020, 0.001);
        assert_rgb(custom.foreground, 0xf5f5f5, 0.001);
        assert_rgb(custom.ring, 0xd97757, 0.001);
        let mut low_contrast = custom_preferences;
        low_contrast.light_colors.as_mut().unwrap().accent = "#202020".into();
        let accessible = Palette::from_preferences(&low_contrast, false);
        assert_rgb(accessible.ring, 0xf5f5f5, 0.001);

        // Unreadable custom colors fall back to the chosen theme.
        let unreadable_preferences = AppearancePreferences {
            mode: AppearanceMode::Light,
            color_theme: ColorTheme::Cool,
            light_colors: Some(ThemeColors {
                accent: "not-a-color".into(),
                background: "#ffffff".into(),
                text: "#000000".into(),
                sidebar: None,
            }),
            ..AppearancePreferences::default()
        };
        let fallback = Palette::from_preferences(&unreadable_preferences, false);
        assert!(!fallback.dark);
        assert_rgb(fallback.accent, 0x1a669e, 0.001);
    }

    #[test]
    fn fonts_follow_interface_conversation_and_code_choices() {
        let defaults = Fonts::new(&AppearancePreferences::default());
        assert_eq!(defaults, Fonts::system());
        assert_eq!(defaults.interface, SYSTEM_SANS);
        assert_eq!(defaults.conversation, SYSTEM_SANS);
        assert_eq!(defaults.code, SYSTEM_MONO);
        assert!(defaults.interface_tracking_em.abs() < f32::EPSILON);
        assert!(defaults.conversation_tracking_em.abs() < f32::EPSILON);

        let preferences = AppearancePreferences {
            font: InterfaceFont::Geist,
            conversation_font: ConversationFont::Serif,
            code_font: CodeFont::Classic,
            ..AppearancePreferences::default()
        };
        let chosen = Fonts::new(&preferences);
        assert_eq!(chosen.interface, GEIST_SANS);
        assert!((chosen.interface_tracking_em - GEIST_TRACKING_EM).abs() < f32::EPSILON);
        assert_eq!(chosen.conversation, CONVERSATION_SERIF);
        assert!(chosen.conversation_tracking_em.abs() < f32::EPSILON);
        assert_eq!(chosen.code, CLASSIC_MONO);
    }

    #[test]
    fn motion_preference_overrides_or_follows_the_system() {
        assert!(!motion_reduced(MotionPreference::System, false));
        assert!(motion_reduced(MotionPreference::System, true));
        assert!(!motion_reduced(MotionPreference::Full, true));
        assert!(motion_reduced(MotionPreference::Reduced, false));
    }
}
