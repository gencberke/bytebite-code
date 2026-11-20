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
  motion: 'system'
}

const choices = {
  mode: ['system', 'light', 'dark'],
  colorTheme: ['neutral', 'warm', 'cool'],
  transparency: ['low', 'medium', 'high'],
  material: ['frosted', 'liquidGlass'],
  motion: ['system', 'full', 'reduced']
} as const

/**
 * Reads a stored value leniently, like `AppearancePreferences::from_setting` in the contracts:
 * a field that does not decode keeps its default.
 */
export function appearanceFromSetting(value: unknown): AppearancePreferences {
  const result = { ...defaultAppearance }
  if (!value || typeof value !== 'object' || Array.isArray(value)) return result
  const stored = value as Record<string, unknown>
  for (const key of ['mode', 'colorTheme', 'transparency', 'material', 'motion'] as const) {
    const field = stored[key]
    if ((choices[key] as readonly unknown[]).includes(field)) Object.assign(result, { [key]: field })
  }
  for (const key of ['translucentSidebar', 'translucentConversation', 'translucentComposer'] as const) {
    if (typeof stored[key] === 'boolean') result[key] = stored[key]
  }
  return result
}
