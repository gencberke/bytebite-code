import type { AppearancePreferences } from '../generated/contracts'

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
  providerColors: true,
  contrast: 'standard',
  translucency: 'off',
  motion: 'full',
  newSessionScene: 'ocean',
  sceneMovement: 'normal',
  sceneStrength: 'standard',
  sceneBehindText: 'clear',
  sceneInSessions: false,
  font: 'system',
  uiFontSize: 14,
  codeFontSize: 12
}

/** Interface and code type sizes in pixels, as `UI_FONT_SIZES` and `CODE_FONT_SIZES` in the contracts. */
export const uiFontSizes = [10, 11, 12, 13, 14, 15, 16] as const
export const codeFontSizes = [12, 13, 14] as const

const choices = {
  mode: ['system', 'light', 'dark'],
  colorTheme: ['neutral', 'warm', 'cool', 'midnight', 'forest', 'graphite'],
  providerColors: [true, false],
  contrast: ['standard', 'high'],
  translucency: ['off', 'min', 'low', 'mediumLow', 'medium', 'high', 'max'],
  motion: ['system', 'full', 'reduced'],
  newSessionScene: ['none', 'ocean', 'orbit', 'koiPond', 'meadow', 'migration', 'wormRoad'],
  sceneMovement: ['still', 'slow', 'normal', 'lively'],
  sceneStrength: ['subtle', 'standard', 'bold'],
  sceneBehindText: ['clear', 'faded', 'visible'],
  sceneInSessions: [true, false],
  font: ['system', 'geist'],
  uiFontSize: uiFontSizes,
  codeFontSize: codeFontSizes
} as const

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
    'contrast',
    'translucency',
    'motion',
    'newSessionScene',
    'sceneMovement',
    'sceneStrength',
    'sceneBehindText',
    'sceneInSessions',
    'font',
    'uiFontSize',
    'codeFontSize'
  ] as const) {
    const field = stored[key]
    if ((choices[key] as readonly unknown[]).includes(field)) Object.assign(result, { [key]: field })
  }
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
