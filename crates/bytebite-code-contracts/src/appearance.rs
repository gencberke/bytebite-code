use serde::{Deserialize, Serialize};
use ts_rs::TS;

/// The settings key that stores [`AppearancePreferences`] in the engine's settings store.
pub const APPEARANCE_SETTING_KEY: &str = "appearance";

/// Light or dark, or whatever the system uses.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub enum AppearanceMode {
    #[default]
    System,
    Light,
    Dark,
}

/// The theme: an accent, a background and a text color, in light and in dark (D-102).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub enum ColorTheme {
    #[default]
    Neutral,
    Warm,
    Cool,
    Midnight,
    Forest,
    Graphite,
    Ember,
    Orchid,
}

/// The user's own colors for light or dark, as `#rrggbb`. Every other tone derives from them.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct ThemeColors {
    pub accent: String,
    pub background: String,
    pub text: String,
    /// The sidebar's own color; without one it is a step of the background.
    pub sidebar: Option<String>,
}

fn is_hex_color(color: &str) -> bool {
    color.strip_prefix('#').is_some_and(|digits| {
        digits.len() == 6 && digits.bytes().all(|digit| digit.is_ascii_hexdigit())
    })
}

impl ThemeColors {
    /// The colors that can be drawn. The sidebar can do without its own; the others cannot.
    fn readable(mut self) -> Option<Self> {
        self.sidebar = self.sidebar.filter(|color| is_hex_color(color));
        let drawable = [&self.accent, &self.background, &self.text]
            .into_iter()
            .all(|color| is_hex_color(color));
        drawable.then_some(self)
    }
}

/// How much of the desktop shows through the window over the system's sidebar material (D-66):
/// `Off`, or six transparency levels (`Min` 10%, `Low` 20%, `MediumLow` 30%, `Medium` 40%, `High` 60%,
/// `Max` 80%) for the sidebar, conversation, composer and Settings together. Liquid Glass was retired for GPU cost;
/// legacy `translucent` and `liquidGlass` values migrate to `Medium`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub enum Translucency {
    #[default]
    Off,
    Min,
    Low,
    MediumLow,
    Medium,
    High,
    Max,
}

/// Whether the interface animates: as the system says, always, or as little as possible.
/// `Reduced` keeps state changes but drops movement such as the working shimmer (GEN-47).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub enum MotionPreference {
    System,
    #[default]
    Full,
    Reduced,
}

/// The sans face for the interface. `System` is the platform face (SF Pro on
/// macOS), the default since D-59; `Geist` is the earlier face.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub enum InterfaceFont {
    #[default]
    System,
    Geist,
}

/// The maximum width of an open conversation and its composer.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub enum ConversationWidth {
    Narrow,
    #[default]
    Default,
    Wide,
}

/// The face of the conversation and its composer.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub enum ConversationFont {
    #[default]
    System,
    Geist,
    Serif,
}

/// The face of code, diffs and command output: the system's own, or the one before it
/// (Menlo, Consolas or DejaVu Sans Mono).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub enum CodeFont {
    #[default]
    System,
    Classic,
}

/// What moves behind New session (D-98): nothing, one of the app's scenes, or a file of the user's own.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub enum NewSessionScene {
    None,
    #[default]
    Ocean,
    Orbit,
    KoiPond,
    Meadow,
    Migration,
    WormRoad,
    /// A file name in the scenes folder. The ocean stands in while the file is missing or wrong.
    Custom(String),
}

/// How fast the New session scene moves. Reduced motion holds it still whatever this says.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub enum SceneMovement {
    Still,
    Slow,
    #[default]
    Normal,
    Lively,
}

/// How strongly the New session scene is inked.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub enum SceneStrength {
    Subtle,
    #[default]
    Standard,
    Bold,
}

/// How much of the scene stays drawn behind the text in front of it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub enum SceneBehindText {
    /// The scene gives way to the text, as it always did.
    #[default]
    Clear,
    Faded,
    Visible,
}

/// One file in the user's scenes folder, as text the renderer checks.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct CustomSceneFile {
    pub file: String,
    pub text: String,
    /// Why the file could not be read.
    pub error: Option<String>,
}

/// The user's scenes folder and its files.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct CustomScenes {
    pub folder: String,
    pub files: Vec<CustomSceneFile>,
}

/// The interface type size in pixels: every text size outside the conversation derives from it.
pub const UI_FONT_SIZES: std::ops::RangeInclusive<u8> = 10..=17;
/// The type size of messages, tool lines and the composer in pixels.
pub const CONVERSATION_FONT_SIZES: std::ops::RangeInclusive<u8> = 10..=20;
/// The size of code, diffs and command output in pixels.
pub const CODE_FONT_SIZES: std::ops::RangeInclusive<u8> = 10..=18;
/// How far secondary text and dividers stand out from their surface.
pub const CONTRAST_LEVELS: std::ops::RangeInclusive<u8> = 0..=100;
const DEFAULT_CONTRAST: u8 = 50;
const DEFAULT_UI_FONT_SIZE: u8 = 14;
const DEFAULT_CODE_FONT_SIZE: u8 = 12;

/// The owner's appearance choices. Missing or unknown fields fall back to their defaults, so a
/// value saved by another version never blocks startup.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase", default)]
pub struct AppearancePreferences {
    pub mode: AppearanceMode,
    pub color_theme: ColorTheme,
    /// In place of the theme's own colors in light.
    pub light_colors: Option<ThemeColors>,
    /// In place of the theme's own colors in dark.
    pub dark_colors: Option<ThemeColors>,
    pub provider_colors: bool,
    /// One of [`CONTRAST_LEVELS`].
    pub contrast: u8,
    pub translucency: Translucency,
    pub motion: MotionPreference,
    pub new_session_scene: NewSessionScene,
    pub scene_movement: SceneMovement,
    pub scene_strength: SceneStrength,
    pub scene_behind_text: SceneBehindText,
    /// Whether the scene also plays, beside an open Session's conversation.
    pub scene_in_sessions: bool,
    pub font: InterfaceFont,
    /// One of [`UI_FONT_SIZES`].
    pub ui_font_size: u8,
    pub conversation_width: ConversationWidth,
    pub conversation_font: ConversationFont,
    /// One of [`CONVERSATION_FONT_SIZES`].
    pub conversation_font_size: u8,
    pub code_font: CodeFont,
    /// One of [`CODE_FONT_SIZES`].
    pub code_font_size: u8,
}

impl Default for AppearancePreferences {
    fn default() -> Self {
        Self {
            mode: AppearanceMode::default(),
            color_theme: ColorTheme::default(),
            light_colors: None,
            dark_colors: None,
            provider_colors: true,
            contrast: DEFAULT_CONTRAST,
            translucency: Translucency::default(),
            motion: MotionPreference::default(),
            new_session_scene: NewSessionScene::default(),
            scene_movement: SceneMovement::default(),
            scene_strength: SceneStrength::default(),
            scene_behind_text: SceneBehindText::default(),
            scene_in_sessions: false,
            font: InterfaceFont::default(),
            ui_font_size: DEFAULT_UI_FONT_SIZE,
            conversation_width: ConversationWidth::default(),
            conversation_font: ConversationFont::default(),
            conversation_font_size: DEFAULT_UI_FONT_SIZE,
            code_font: CodeFont::default(),
            code_font_size: DEFAULT_CODE_FONT_SIZE,
        }
    }
}

impl AppearancePreferences {
    /// Reads a stored value leniently: a field that does not decode keeps its default.
    pub fn from_setting(value: &serde_json::Value) -> Self {
        let mut preferences = Self::default();
        let Some(object) = value.as_object() else {
            return preferences;
        };
        let field = |name: &str| object.get(name).cloned();
        if let Some(Ok(mode)) = field("mode").map(serde_json::from_value) {
            preferences.mode = mode;
        }
        if let Some(Ok(theme)) = field("colorTheme").map(serde_json::from_value) {
            preferences.color_theme = theme;
        }
        if let Some(Ok(colors)) = field("providerColors").map(serde_json::from_value) {
            preferences.provider_colors = colors;
        }
        let colors = |name: &str| {
            field(name)
                .and_then(|value| serde_json::from_value::<ThemeColors>(value).ok())
                .and_then(ThemeColors::readable)
        };
        preferences.light_colors = colors("lightColors");
        preferences.dark_colors = colors("darkColors");
        // Contrast was a switch (D-59) before it was an amount.
        if field("contrast") == Some("high".into()) {
            preferences.contrast = *CONTRAST_LEVELS.end();
        } else if let Some(contrast) = number(object, "contrast", CONTRAST_LEVELS) {
            preferences.contrast = contrast;
        }
        preferences.translucency = match field("translucency") {
            Some(value) => match serde_json::from_value::<Translucency>(value.clone()) {
                Ok(translucency) => translucency,
                // D-59 saved `translucent` or `liquidGlass`; both become `Medium` (40%), the level
                // closest to them. Any other unknown value keeps the default.
                Err(_) if matches!(value.as_str(), Some("translucent" | "liquidGlass")) => {
                    Translucency::Medium
                }
                Err(_) => Translucency::Off,
            },
            // Before D-59 each surface had its own switch and an optional `transparency` preset.
            None => {
                let on = |name: &str| field(name) == Some(serde_json::Value::Bool(true));
                if !(on("translucentSidebar")
                    || on("translucentConversation")
                    || on("translucentComposer"))
                {
                    Translucency::Off
                } else {
                    match field("transparency")
                        .and_then(|v| v.as_str().map(String::from))
                        .as_deref()
                    {
                        Some("high") => Translucency::High,
                        _ => Translucency::Medium,
                    }
                }
            }
        };
        if let Some(Ok(motion)) = field("motion").map(serde_json::from_value) {
            preferences.motion = motion;
        }
        if let Some(Ok(scene)) = field("newSessionScene").map(serde_json::from_value) {
            preferences.new_session_scene = scene;
        }
        if let Some(Ok(movement)) = field("sceneMovement").map(serde_json::from_value) {
            preferences.scene_movement = movement;
        }
        if let Some(Ok(strength)) = field("sceneStrength").map(serde_json::from_value) {
            preferences.scene_strength = strength;
        }
        if let Some(Ok(behind)) = field("sceneBehindText").map(serde_json::from_value) {
            preferences.scene_behind_text = behind;
        }
        if let Some(Ok(shown)) = field("sceneInSessions").map(serde_json::from_value) {
            preferences.scene_in_sessions = shown;
        }
        if let Some(Ok(font)) = field("font").map(serde_json::from_value) {
            preferences.font = font;
        }
        if let Some(size) = number(object, "uiFontSize", UI_FONT_SIZES) {
            preferences.ui_font_size = size;
        }
        if let Some(Ok(width)) = field("conversationWidth").map(serde_json::from_value) {
            preferences.conversation_width = width;
        }
        // The conversation had the interface's type before it had its own.
        match field("conversationFont") {
            Some(font) => {
                preferences.conversation_font = serde_json::from_value(font).unwrap_or_default();
            }
            None if preferences.font == InterfaceFont::Geist => {
                preferences.conversation_font = ConversationFont::Geist;
            }
            None => {}
        }
        if field("conversationFontSize").is_none() {
            preferences.conversation_font_size = preferences.ui_font_size;
        } else if let Some(size) = number(object, "conversationFontSize", CONVERSATION_FONT_SIZES) {
            preferences.conversation_font_size = size;
        }
        if let Some(Ok(font)) = field("codeFont").map(serde_json::from_value) {
            preferences.code_font = font;
        }
        if let Some(size) = number(object, "codeFontSize", CODE_FONT_SIZES) {
            preferences.code_font_size = size;
        }
        preferences
    }

    /// Whether the window lets the desktop through.
    pub fn translucent(&self) -> bool {
        self.translucency != Translucency::Off
    }
}

/// A whole number within `range`, or nothing.
fn number(
    object: &serde_json::Map<String, serde_json::Value>,
    name: &str,
    range: std::ops::RangeInclusive<u8>,
) -> Option<u8> {
    serde_json::from_value(object.get(name)?.clone())
        .ok()
        .filter(|value| range.contains(value))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn conversation_width_survives_saving_and_defaults_independently() {
        for (stored, width) in [
            ("narrow", ConversationWidth::Narrow),
            ("wide", ConversationWidth::Wide),
            ("unknown", ConversationWidth::Default),
        ] {
            let prefs = AppearancePreferences::from_setting(&json!({
                "conversationWidth": stored, "motion": "reduced"
            }));
            assert_eq!(prefs.conversation_width, width);
            assert_eq!(prefs.motion, MotionPreference::Reduced);
            assert_eq!(AppearancePreferences::from_setting(&json!(prefs)), prefs);
        }
    }

    #[test]
    fn unreadable_fields_keep_their_defaults_and_the_rest_is_used() {
        let stored = json!({"mode": "dark", "colorTheme": "sepia", "contrast": "high", "providerColors": false, "translucency": "high", "motion": "reduced", "newSessionScene": "koiPond", "sceneMovement": "slow", "sceneStrength": "loud", "sceneBehindText": "visible", "sceneInSessions": true});
        assert_eq!(
            AppearancePreferences::from_setting(&stored),
            AppearancePreferences {
                mode: AppearanceMode::Dark,
                contrast: 100,
                provider_colors: false,
                translucency: Translucency::High,
                motion: MotionPreference::Reduced,
                new_session_scene: NewSessionScene::KoiPond,
                scene_movement: SceneMovement::Slow,
                scene_behind_text: SceneBehindText::Visible,
                scene_in_sessions: true,
                ..AppearancePreferences::default()
            }
        );
        assert_eq!(
            AppearancePreferences::from_setting(&json!({"translucency": "mica"})).translucency,
            Translucency::Off
        );
        assert_eq!(
            AppearancePreferences::from_setting(&json!({"motion": "slow"})).motion,
            MotionPreference::Full
        );
        assert_eq!(
            AppearancePreferences::from_setting(&json!({"newSessionScene": "volcano"}))
                .new_session_scene,
            NewSessionScene::Ocean
        );
        let custom = json!({"newSessionScene": {"custom": "dragon.json"}});
        assert_eq!(
            AppearancePreferences::from_setting(&custom).new_session_scene,
            NewSessionScene::Custom("dragon.json".into())
        );
        assert_eq!(
            AppearancePreferences::from_setting(&json!("dark")),
            AppearancePreferences::default()
        );
    }

    #[test]
    fn legacy_translucency_and_pre_d59_switches_migrate_to_levels() {
        let read = |value| AppearancePreferences::from_setting(&value).translucency;
        assert_eq!(
            read(json!({"translucency": "translucent"})),
            Translucency::Medium
        );
        assert_eq!(
            read(json!({"translucency": "liquidGlass"})),
            Translucency::Medium
        );
        assert_eq!(read(json!({"translucency": "min"})), Translucency::Min);
        assert_eq!(read(json!({"translucency": "low"})), Translucency::Low);
        assert_eq!(
            read(json!({"translucency": "mediumLow"})),
            Translucency::MediumLow
        );
        assert_eq!(
            read(json!({"translucency": "medium"})),
            Translucency::Medium
        );
        assert_eq!(read(json!({"translucency": "high"})), Translucency::High);
        assert_eq!(read(json!({"translucency": "max"})), Translucency::Max);
        assert_eq!(
            read(json!({"translucentSidebar": false, "material": "liquidGlass"})),
            Translucency::Off
        );
        assert_eq!(
            read(json!({"translucentComposer": true, "transparency": "high"})),
            Translucency::High
        );
        assert_eq!(
            read(json!({"translucentSidebar": true, "transparency": "low"})),
            Translucency::Medium
        );
        assert_eq!(
            read(json!({"translucentConversation": true, "material": "liquidGlass"})),
            Translucency::Medium
        );
        assert_eq!(
            read(json!({"translucency": "off", "translucentSidebar": true})),
            Translucency::Off,
            "an explicit translucency value wins over leftover switches"
        );
    }

    #[test]
    fn type_sizes_outside_their_range_keep_the_default() {
        let stored = json!({"font": "geist", "uiFontSize": 16, "codeFontSize": 20});
        let preferences = AppearancePreferences::from_setting(&stored);
        assert_eq!(preferences.font, InterfaceFont::Geist);
        assert_eq!(preferences.ui_font_size, 16);
        assert_eq!(
            (
                preferences.conversation_font,
                preferences.conversation_font_size
            ),
            (ConversationFont::Geist, 16),
            "a value saved before the conversation had its own type keeps its look"
        );
        assert_eq!(preferences.code_font_size, 12);
        let ui_size = |size: u8| {
            AppearancePreferences::from_setting(&json!({"uiFontSize": size})).ui_font_size
        };
        assert_eq!((ui_size(10), ui_size(9)), (10, 14));
        let defaults = AppearancePreferences::from_setting(&json!({"uiFontSize": 9.5}));
        assert_eq!(
            (defaults.font, defaults.ui_font_size),
            (InterfaceFont::System, 14)
        );
    }

    #[test]
    fn full_motion_is_the_default_and_a_saved_system_choice_is_preserved() {
        assert_eq!(
            AppearancePreferences::from_setting(&json!({"mode": "dark"})).motion,
            MotionPreference::Full
        );
        assert_eq!(
            AppearancePreferences::from_setting(&json!({"motion": "system"})).motion,
            MotionPreference::System
        );
    }

    #[test]
    fn own_colors_and_contrast_are_read_only_when_they_can_be_drawn() {
        let stored = json!({
            "colorTheme": "ember",
            "darkColors": {"accent": "#ff5fa2", "background": "#101014", "text": "#EEEEF2", "sidebar": "#2b1d3a"},
            "lightColors": {"accent": "red", "background": "#ffffff", "text": "#000000"},
            "contrast": 80,
            "conversationFont": "serif",
            "conversationFontSize": 18
        });
        let preferences = AppearancePreferences::from_setting(&stored);
        assert_eq!(preferences.color_theme, ColorTheme::Ember);
        let dark = preferences.dark_colors.unwrap();
        assert_eq!(
            (dark.text.as_str(), dark.sidebar.as_deref()),
            ("#EEEEF2", Some("#2b1d3a"))
        );
        assert_eq!(preferences.light_colors, None);
        assert_eq!(preferences.contrast, 80);
        assert_eq!(preferences.conversation_font, ConversationFont::Serif);
        assert_eq!(preferences.conversation_font_size, 18);
        let contrast =
            |value| AppearancePreferences::from_setting(&json!({ "contrast": value })).contrast;
        assert_eq!(
            [
                contrast(json!("standard")),
                contrast(json!("high")),
                contrast(json!(101))
            ],
            [50, 100, 50]
        );
    }
}
