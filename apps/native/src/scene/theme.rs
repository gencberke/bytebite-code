//! Appearance settings and theme colors for the scene, resolved from `SettingsSnapshot` using the
//! same defaults, palettes and ink strengths as the desktop web app
//! (`scene-backdrop.tsx`, `lib/color-theme.ts`, `lib/color-themes.json`).

use bytebite_code_contracts::{
    APPEARANCE_SETTING_KEY, AppearanceMode, AppearancePreferences, ColorTheme, MotionPreference,
    NewSessionScene, SceneBehindText, SceneMovement, SceneStrength, SettingsSnapshot, ThemeColors,
};

use super::definition::SceneId;

/// What New session should draw for the saved scene choice.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SceneChoice {
    /// No backdrop (`NewSessionScene::None`).
    None,
    /// One of the five data-driven scenes.
    BuiltIn(SceneId),
    WormRoad,
    Custom(String),
}

/// Seconds of scene time per second of wall clock, as in `scene-backdrop.tsx`.
const PACE_SLOW: f64 = 0.5;
const PACE_NORMAL: f64 = 1.0;
const PACE_LIVELY: f64 = 1.75;

/// The share of the standard ink each strength draws with.
fn strength_ink(strength: SceneStrength) -> f32 {
    match strength {
        SceneStrength::Subtle => 0.55,
        SceneStrength::Standard => 1.0,
        SceneStrength::Bold => 1.5,
    }
}

/// The share of the scene's ink that stays behind the text in front of it.
fn kept_share(behind: SceneBehindText) -> f32 {
    match behind {
        SceneBehindText::Clear => 0.0,
        SceneBehindText::Faded => 0.3,
        SceneBehindText::Visible => 0.6,
    }
}

#[derive(Clone, Debug)]
pub struct ResolvedSettings {
    pub choice: SceneChoice,
    /// Seconds of scene time per wall-clock second; 0 when still or motion is reduced.
    pub pace: f64,
    pub kept: f32,
    /// Recheck the system preference when the window refreshes.
    pub follow_system: bool,
    /// Figure and field colors as red, green and blue from 0 to 1.
    pub ink: [f32; 3],
    pub field: [f32; 3],
    pub field_strength: f32,
    pub ink_strength: f32,
}

/// Reads the appearance preferences from a settings snapshot. Missing or unreadable values keep
/// their defaults, exactly as `AppearancePreferences::from_setting` defines.
pub fn appearance_from_snapshot(settings: &SettingsSnapshot) -> AppearancePreferences {
    settings
        .settings
        .iter()
        .rev()
        .find(|setting| setting.key == APPEARANCE_SETTING_KEY)
        .map(|setting| AppearancePreferences::from_setting(&setting.value))
        .unwrap_or_default()
}

pub fn resolve(settings: &SettingsSnapshot, dark: bool) -> ResolvedSettings {
    let prefs = appearance_from_snapshot(settings);
    let choice = match &prefs.new_session_scene {
        NewSessionScene::None => SceneChoice::None,
        NewSessionScene::Ocean => SceneChoice::BuiltIn(SceneId::Ocean),
        NewSessionScene::Orbit => SceneChoice::BuiltIn(SceneId::Orbit),
        NewSessionScene::KoiPond => SceneChoice::BuiltIn(SceneId::KoiPond),
        NewSessionScene::Meadow => SceneChoice::BuiltIn(SceneId::Meadow),
        NewSessionScene::Migration => SceneChoice::BuiltIn(SceneId::Migration),
        NewSessionScene::WormRoad => SceneChoice::WormRoad,
        NewSessionScene::Custom(file) => SceneChoice::Custom(file.clone()),
    };
    let reduced = matches!(prefs.motion, MotionPreference::Reduced);
    let pace = if reduced {
        0.0
    } else {
        match prefs.scene_movement {
            SceneMovement::Still => 0.0,
            SceneMovement::Slow => PACE_SLOW,
            SceneMovement::Normal => PACE_NORMAL,
            SceneMovement::Lively => PACE_LIVELY,
        }
    };
    let mode_dark = match prefs.mode {
        AppearanceMode::System => dark,
        AppearanceMode::Light => false,
        AppearanceMode::Dark => true,
    };
    let custom = if mode_dark {
        prefs.dark_colors.as_ref()
    } else {
        prefs.light_colors.as_ref()
    };
    let palette = palette(prefs.color_theme, mode_dark);
    let colors = custom.unwrap_or(&palette);
    let ink = hex_rgb(&colors.text)
        .unwrap_or_else(|| hex_rgb(&palette.text).unwrap_or([0.04, 0.04, 0.04]));
    let field = hex_rgb(&colors.accent)
        .unwrap_or_else(|| hex_rgb(&palette.accent).unwrap_or([0.09, 0.09, 0.09]));
    // `lookOf` in scene-backdrop.tsx: light ink on white steps the field back further.
    let light_ink = 0.2126 * ink[0] + 0.7152 * ink[1] + 0.0722 * ink[2] > 0.5;
    let base_field = if light_ink { 0.5 } else { 0.4 };
    let base_ink = if light_ink { 0.38 } else { 0.5 };
    let weight = strength_ink(prefs.scene_strength);
    ResolvedSettings {
        choice,
        pace,
        kept: kept_share(prefs.scene_behind_text),
        follow_system: matches!(prefs.motion, MotionPreference::System),
        ink,
        field,
        field_strength: (base_field * weight).min(1.0),
        ink_strength: (base_ink * weight).min(1.0),
    }
}

/// The theme's three colors for `dark` or light, from the desktop app's `color-themes.json`.
fn palette(theme: ColorTheme, dark: bool) -> ThemeColors {
    let (light_accent, light_text, dark_accent, dark_text) = match theme {
        ColorTheme::Neutral => ("#171717", "#0a0a0a", "#e5e5e5", "#f0f0f0"),
        ColorTheme::Warm => ("#8a5a2b", "#1c1611", "#d9b48a", "#f3ede7"),
        ColorTheme::Cool => ("#1a669e", "#0f1620", "#6bb3e6", "#eaf0f6"),
        ColorTheme::Midnight => ("#2f5fd0", "#0d1526", "#7aa8ff", "#e8edf8"),
        ColorTheme::Forest => ("#2c7a4b", "#0e1a13", "#7cc796", "#e8f1eb"),
        ColorTheme::Graphite => ("#000000", "#000000", "#ffffff", "#ffffff"),
        ColorTheme::Ember => ("#c2491d", "#21130d", "#ff8a5c", "#f7ebe5"),
        ColorTheme::Orchid => ("#7a3fd0", "#180f24", "#c79bff", "#f0eaf8"),
    };
    let (accent, text) = if dark {
        (dark_accent, dark_text)
    } else {
        (light_accent, light_text)
    };
    ThemeColors {
        accent: accent.to_string(),
        background: if dark { "#1b1b1b" } else { "#ffffff" }.to_string(),
        text: text.to_string(),
        sidebar: None,
    }
}

/// Parses `#rrggbb` (or without the hash) into channels from 0 to 1.
pub fn hex_rgb(hex: &str) -> Option<[f32; 3]> {
    let digits = hex.trim().strip_prefix('#').unwrap_or(hex.trim());
    if digits.len() != 6 || !digits.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return None;
    }
    let channel = |at: usize| -> Option<f32> {
        u8::from_str_radix(&digits[at..at + 2], 16)
            .ok()
            .map(|value| value as f32 / 255.0)
    };
    Some([channel(0)?, channel(2)?, channel(4)?])
}

pub fn moves(pace: f64, follow_system: bool, reduced: bool) -> bool {
    pace > 0.0 && !(follow_system && reduced)
}

#[cfg(test)]
mod tests {
    use super::*;
    use bytebite_code_contracts::Setting;
    fn resolve_choice(
        choice: NewSessionScene,
        motion: MotionPreference,
        movement: SceneMovement,
    ) -> ResolvedSettings {
        let prefs = AppearancePreferences {
            new_session_scene: choice,
            motion,
            scene_movement: movement,
            ..Default::default()
        };
        let settings = SettingsSnapshot {
            sequence: 1,
            settings: vec![Setting {
                key: APPEARANCE_SETTING_KEY.into(),
                value: serde_json::to_value(prefs).unwrap(),
            }],
        };
        resolve(&settings, false)
    }

    #[test]
    fn saved_scene_identity_survives_still_and_system_motion_changes() {
        let road = resolve_choice(
            NewSessionScene::WormRoad,
            MotionPreference::System,
            SceneMovement::Lively,
        );
        assert_eq!(road.choice, SceneChoice::WormRoad);
        assert!(moves(road.pace, road.follow_system, false));
        assert!(!moves(road.pace, road.follow_system, true));
        for (motion, speed) in [
            (MotionPreference::Full, SceneMovement::Still),
            (MotionPreference::Reduced, SceneMovement::Normal),
        ] {
            let choice = resolve_choice(NewSessionScene::Custom("reef.json".into()), motion, speed);
            assert_eq!(choice.choice, SceneChoice::Custom("reef.json".into()));
            assert!(!moves(choice.pace, choice.follow_system, false));
        }
    }
}
