import type { AppearanceSettingsValue } from '@/components/settings/settings-sections'
import type { AppearancePreferences } from '@/generated/contracts'

/** The saved preferences as the Appearance page shows them. */
export function appearanceSettingsValue(value: AppearancePreferences): AppearanceSettingsValue {
  return {
    theme: value.mode,
    palette: value.colorTheme,
    providerColors: value.providerColors,
    contrast: value.contrast,
    translucency: value.translucency,
    motion: value.motion,
    scene: value.newSessionScene,
    font: value.font,
    uiFontSize: value.uiFontSize,
    codeFontSize: value.codeFontSize
  }
}

/** The Appearance page's value as the preferences to save. */
export function appearanceFromSettings(value: AppearanceSettingsValue): AppearancePreferences {
  return {
    mode: value.theme,
    colorTheme: value.palette,
    providerColors: value.providerColors,
    contrast: value.contrast,
    translucency: value.translucency,
    motion: value.motion,
    newSessionScene: value.scene,
    font: value.font,
    uiFontSize: value.uiFontSize,
    codeFontSize: value.codeFontSize
  }
}
