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

/// The theme: background tone, text and a restrained accent, in light and in dark (D-59).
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
}

/// How strongly text and dividers stand out from their surface (D-59).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub enum Contrast {
    #[default]
    Standard,
    High,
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

/// The sans face for the interface and the conversation. `System` is the platform face (SF Pro on
/// macOS), the default since D-59; `Geist` is the earlier face.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub enum InterfaceFont {
    #[default]
    System,
    Geist,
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

/// The interface type size in pixels: every text size derives from it (D-59).
pub const UI_FONT_SIZES: std::ops::RangeInclusive<u8> = 10..=16;
/// The size of code, diffs and command output in pixels.
pub const CODE_FONT_SIZES: std::ops::RangeInclusive<u8> = 12..=14;
const DEFAULT_UI_FONT_SIZE: u8 = 14;
const DEFAULT_CODE_FONT_SIZE: u8 = 12;

/// The owner's appearance choices. Missing or unknown fields fall back to their defaults, so a
/// value saved by another version never blocks startup.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase", default)]
pub struct AppearancePreferences {
    pub mode: AppearanceMode,
    pub color_theme: ColorTheme,
    pub provider_colors: bool,
    pub contrast: Contrast,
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
    /// One of [`CODE_FONT_SIZES`].
    pub code_font_size: u8,
}

impl Default for AppearancePreferences {
    fn default() -> Self {
        Self {
            mode: AppearanceMode::default(),
            color_theme: ColorTheme::default(),
            provider_colors: true,
            contrast: Contrast::default(),
            translucency: Translucency::default(),
            motion: MotionPreference::default(),
            new_session_scene: NewSessionScene::default(),
            scene_movement: SceneMovement::default(),
            scene_strength: SceneStrength::default(),
            scene_behind_text: SceneBehindText::default(),
            scene_in_sessions: false,
            font: InterfaceFont::default(),
            ui_font_size: DEFAULT_UI_FONT_SIZE,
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
        if let Some(Ok(contrast)) = field("contrast").map(serde_json::from_value) {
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
        if let Some(size) = field("uiFontSize")
            .and_then(|value| serde_json::from_value::<u8>(value).ok())
            .filter(|size| UI_FONT_SIZES.contains(size))
        {
            preferences.ui_font_size = size;
        }
        if let Some(size) = field("codeFontSize")
            .and_then(|value| serde_json::from_value::<u8>(value).ok())
            .filter(|size| CODE_FONT_SIZES.contains(size))
        {
            preferences.code_font_size = size;
        }
        preferences
    }

    /// Whether the window lets the desktop through.
    pub fn translucent(&self) -> bool {
        self.translucency != Translucency::Off
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn unreadable_fields_keep_their_defaults_and_the_rest_is_used() {
        let stored = json!({"mode": "dark", "colorTheme": "sepia", "contrast": "high", "providerColors": false, "translucency": "high", "motion": "reduced", "newSessionScene": "koiPond", "sceneMovement": "slow", "sceneStrength": "loud", "sceneBehindText": "visible", "sceneInSessions": true});
        assert_eq!(
            AppearancePreferences::from_setting(&stored),
            AppearancePreferences {
                mode: AppearanceMode::Dark,
                contrast: Contrast::High,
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
}
