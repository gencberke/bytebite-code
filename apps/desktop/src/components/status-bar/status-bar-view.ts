import type { ProviderView } from '@/components/session-list/session-list-view'

/** One live Session's share of the resources ByteBite Code uses. Labels arrive formatted. */
export type SessionUsageView = {
  id: string
  title: string
  provider: ProviderView
  cpuLabel: string
  memoryLabel: string
}

/** What ByteBite Code and the provider processes it runs use right now (orca-screens.md, answer 15). */
export type ResourceUsageView = {
  cpuLabel: string
  memoryLabel: string
  sessions: SessionUsageView[]
}

/** On: always awake. Agent: awake while a turn runs. Off: normal sleep. */
export type KeepAwakeMode = 'on' | 'agent' | 'off'

export type KeepAwakeView = {
  mode: KeepAwakeMode
  /** Whether the computer is being kept awake at this moment. In Agent mode it follows the working sessions. */
  active: boolean
}

/**
 * One account's (or one model's) share of a window, as T3 Code's compact Limits view shows it.
 * Shares are what is left, 0 to 1; labels arrive formatted.
 */
export type UsageMeterView = {
  /** Names the account or model when a window holds more than one, e.g. "Work" or "Opus". */
  label?: string
  left: number
  /** When the window refills, e.g. "1h 38m". */
  resetLabel?: string
  /** How far the window has run, 0 to 1: a tick on the bar shows the pace. */
  elapsed?: number
}

/** One window of a provider's plan, such as the 5-hour session or the week. */
export type UsageWindowView = {
  /** "Session", "Weekly". */
  label: string
  /** What is left across its meters. */
  left: number
  meters: UsageMeterView[]
}

/** One provider's plan limits. */
export type ProviderUsageView = {
  provider: ProviderView
  /** The account's plan as the provider names it. */
  plan?: string
  windows: UsageWindowView[]
  /** Why the provider reports no limits, such as an API-key account or a failed read. */
  unavailable?: string
}

/** The plan limits of the providers ByteBite Code runs (GEN-113, from the engine's usage limits). */
export type UsageView = {
  providers: ProviderUsageView[]
  /** "Updated 2 min ago", or "Updating" while a read runs. */
  updatedLabel?: string
}

/**
 * Where one provider's update stands (GEN-80, T3 Code's states): a newer version is available,
 * its installer is running, it finished, it failed, or the provider still reports the old
 * version after updating.
 */
export type ProviderUpdateState = 'available' | 'updating' | 'updated' | 'failed' | 'outdated'

/** One provider in the update indicator. Versions arrive formatted. Owner approved (GEN-137). */
export type ProviderUpdateEntryView = {
  instanceId?: string
  provider: ProviderView
  state: ProviderUpdateState
  /** The reported version, or null when the post-install check could not verify one. */
  currentVersion: string | null
  /** The newest version its installer offers. */
  latestVersion: string
  /** The installer's latest line while it runs, or its last output after a failure. */
  output?: string
  /** Set when ByteBite Code cannot run the update itself: the command the user runs instead. */
  manualCommand?: string
  /** An alternative after an updatable install failed. Retry remains available. */
  fallbackCommand?: string
}

/** The providers with something to say about updates; the indicator is absent without one. */
export type ProviderUpdatesView = {
  entries: ProviderUpdateEntryView[]
}
