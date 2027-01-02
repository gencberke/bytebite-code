import type { AppearancePreferences, ThemeColors } from '../generated/contracts'
import { colorThemeIds, isHexColor } from '../lib/color-theme.ts'
import { fontSizes } from '../lib/font-sizes.ts'

/** Saved appearance choices; `draft` is what the window shows while a save is pending or failed. */
export type AppearanceState = {
  draft: AppearancePreferences
  committed: AppearancePreferences
  status: 'saved' | 'saving' | 'error'
  error: string | null
}

/** Appearance owns its state, outside the shared session controller. */
export interface AppearanceSource {
  read(): AppearanceState
  subscribe(listener: () => void): () => void
  update(patch: Partial<AppearancePreferences>): void
  retry(): void
}

export const defaultAppearance: AppearancePreferences = {
  mode: 'system',
  colorTheme: 'neutral',
  lightColors: null,
  darkColors: null,
  providerColors: true,
  contrast: 50,
  translucency: 'off',
  motion: 'full',
  newSessionScene: 'ocean',
  sceneMovement: 'normal',
  sceneStrength: 'standard',
  sceneBehindText: 'clear',
  sceneInSessions: false,
  font: 'system',
  uiFontSize: 14,
  conversationWidth: 'default',
  conversationFont: 'system',
  conversationFontSize: 14,
  codeFont: 'system',
  codeFontSize: 12
}

const choices = {
  mode: ['system', 'light', 'dark'],
  colorTheme: colorThemeIds,
  providerColors: [true, false],
  translucency: ['off', 'min', 'low', 'mediumLow', 'medium', 'high', 'max'],
  motion: ['system', 'full', 'reduced'],
  newSessionScene: ['none', 'ocean', 'orbit', 'koiPond', 'meadow', 'migration', 'wormRoad'],
  sceneMovement: ['still', 'slow', 'normal', 'lively'],
  sceneStrength: ['subtle', 'standard', 'bold'],
  sceneBehindText: ['clear', 'faded', 'visible'],
  sceneInSessions: [true, false],
  font: ['system', 'geist'],
  conversationWidth: ['narrow', 'default', 'wide'],
  conversationFont: ['system', 'geist', 'serif'],
  codeFont: ['system', 'classic']
} as const

const wholeNumber = (value: unknown, [min, max]: readonly [number, number]): value is number =>
  Number.isInteger(value) && (value as number) >= min && (value as number) <= max

function readColors(value: unknown): ThemeColors | null {
  if (!value || typeof value !== 'object') return null
  const { accent, background, text, sidebar } = value as Record<string, unknown>
  if (!isHexColor(accent) || !isHexColor(background) || !isHexColor(text)) return null
  return { accent, background, text, sidebar: isHexColor(sidebar) ? sidebar : null }
}

/**
 * Reads a stored value leniently, like `AppearancePreferences::from_setting` in the contracts:
 * a field that does not decode keeps its default.
 */
export function appearanceFromSetting(value: unknown): AppearancePreferences {
  const result = { ...defaultAppearance }
  if (!value || typeof value !== 'object' || Array.isArray(value)) return result
  const stored = value as Record<string, unknown>
  for (const key of [
    'mode',
    'colorTheme',
    'providerColors',
    'translucency',
    'motion',
    'newSessionScene',
    'sceneMovement',
    'sceneStrength',
    'sceneBehindText',
    'sceneInSessions',
    'font',
    'conversationWidth',
    'conversationFont',
    'codeFont'
  ] as const) {
    const field = stored[key]
    if ((choices[key] as readonly unknown[]).includes(field)) Object.assign(result, { [key]: field })
  }
  result.lightColors = readColors(stored.lightColors)
  result.darkColors = readColors(stored.darkColors)
  // Contrast was a switch before it was an amount.
  if (stored.contrast === 'high') result.contrast = 100
  else if (wholeNumber(stored.contrast, [0, 100])) result.contrast = stored.contrast
  if (wholeNumber(stored.uiFontSize, fontSizes.uiFontSize)) result.uiFontSize = stored.uiFontSize
  if (wholeNumber(stored.codeFontSize, fontSizes.codeFontSize)) result.codeFontSize = stored.codeFontSize
  // The conversation had the interface's type before it had its own.
  if (stored.conversationFont === undefined) result.conversationFont = result.font
  result.conversationFontSize = wholeNumber(stored.conversationFontSize, fontSizes.conversationFontSize)
    ? stored.conversationFontSize
    : stored.conversationFontSize === undefined
      ? result.uiFontSize
      : defaultAppearance.conversationFontSize
  // A scene of the user's own is saved by its file name.
  const scene = stored.newSessionScene
  if (scene && typeof scene === 'object' && 'custom' in scene && typeof scene.custom === 'string')
    result.newSessionScene = { custom: scene.custom }
  if (!choices.translucency.includes(stored.translucency as never)) {
    // D-59 saved `translucent` or `liquidGlass`; both become `medium` (40%), the level closest to them.
    if (['translucent', 'liquidGlass'].includes(stored.translucency as string)) {
      result.translucency = 'medium'
    } else if (stored.translucency === undefined) {
      // Before D-59 each surface had its own switch and an optional transparency preset.
      const on = ['translucentSidebar', 'translucentConversation', 'translucentComposer'].some(
        (key) => stored[key] === true
      )
      if (!on) result.translucency = 'off'
      else if (stored.transparency === 'high') result.translucency = 'high'
      else result.translucency = 'medium'
    }
  }
  return result
}
