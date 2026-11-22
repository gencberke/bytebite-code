import type { ProviderView } from '@/components/session-list/session-list-view'

export type SettingsPageId = 'general' | 'appearance' | 'session-view' | 'notifications' | 'providers' | 'usage'

/** A provider instance as detection sees it (P2, P4). Install and sign-in stay the user's (P5 is later). */
export type ProviderStatusView = {
  id: string
  provider: ProviderView
  /** Shown when the user has more than one instance of the provider. */
  name?: string
  /** The command ByteBite Code runs, e.g. "claude". */
  command: string
  status: 'ready' | 'not-found' | 'signed-out'
  version?: string
  /** What to do about a problem, in the user's terms. */
  hint?: string
}

export type ChoiceView<T extends string> = { value: T; label: string }
