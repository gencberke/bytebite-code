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
  translucentSidebar: false,
  translucentConversation: false,
  translucentComposer: false,
  transparency: 'medium',
  material: 'frosted',
  motion: 'full',
  font: 'system',
  uiFontSize: 14,
  codeFontSize: 12
}

/** Interface and code type sizes in pixels, as `UI_FONT_SIZES` and `CODE_FONT_SIZES` in the contracts. */
export const uiFontSizes = [13, 14, 15, 16] as const
export const codeFontSizes = [12, 13, 14] as const

const choices = {
  mode: ['system', 'light', 'dark'],
  colorTheme: ['neutral', 'warm', 'cool'],
  transparency: ['low', 'medium', 'high'],
  material: ['frosted', 'liquidGlass'],
  motion: ['system', 'full', 'reduced'],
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
    'transparency',
    'material',
    'motion',
    'font',
    'uiFontSize',
    'codeFontSize'
  ] as const) {
    const field = stored[key]
    if ((choices[key] as readonly unknown[]).includes(field)) Object.assign(result, { [key]: field })
  }
  for (const key of ['translucentSidebar', 'translucentConversation', 'translucentComposer'] as const) {
    if (typeof stored[key] === 'boolean') result[key] = stored[key]
  }
  return result
}
