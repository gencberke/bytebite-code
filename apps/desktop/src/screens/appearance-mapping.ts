import { isOwnScene, type AppearanceSettingsValue } from '@/components/settings/settings-sections'
import type { AppearancePreferences } from '@/generated/contracts'

/** The saved preferences as the Appearance page shows them. */
export function appearanceSettingsValue(value: AppearancePreferences): AppearanceSettingsValue {
  return {
    theme: value.mode,
    palette: value.colorTheme,
    lightColors: value.lightColors,
    darkColors: value.darkColors,
    providerColors: value.providerColors,
    contrast: value.contrast,
    translucency: value.translucency,
    motion: value.motion,
    scene: typeof value.newSessionScene === 'object' ? `file:${value.newSessionScene.custom}` : value.newSessionScene,
    sceneMovement: value.sceneMovement,
    sceneStrength: value.sceneStrength,
    sceneBehindText: value.sceneBehindText,
    sceneInSessions: value.sceneInSessions,
    font: value.font,
    uiFontSize: value.uiFontSize,
    conversationWidth: value.conversationWidth,
    conversationFont: value.conversationFont,
    conversationFontSize: value.conversationFontSize,
    codeFont: value.codeFont,
    codeFontSize: value.codeFontSize
  }
}

/** The Appearance page's value as the preferences to save. */
export function appearanceFromSettings(value: AppearanceSettingsValue): AppearancePreferences {
  return {
    mode: value.theme,
    colorTheme: value.palette,
    lightColors: value.lightColors,
    darkColors: value.darkColors,
    providerColors: value.providerColors,
    contrast: value.contrast,
    translucency: value.translucency,
    motion: value.motion,
    newSessionScene: isOwnScene(value.scene) ? { custom: value.scene.slice('file:'.length) } : value.scene,
    sceneMovement: value.sceneMovement,
    sceneStrength: value.sceneStrength,
    sceneBehindText: value.sceneBehindText,
    sceneInSessions: value.sceneInSessions,
    font: value.font,
    uiFontSize: value.uiFontSize,
    conversationWidth: value.conversationWidth,
    conversationFont: value.conversationFont,
    conversationFontSize: value.conversationFontSize,
    codeFont: value.codeFont,
    codeFontSize: value.codeFontSize
  }
}
