import type { ProviderView } from '@/components/session-list/session-list-view'

/**
 * One account's (or one model's) share of a window, as T3 Code's compact Limits view shows it.
 * Shares are what is left, 0 to 1; labels arrive formatted.
 */
export type UsageMeterView = {
  /** Stable account and window identity for live readings. */
  id?: string
  /** Names the account or model when a window holds more than one, e.g. "Work" or "Opus". */
  label?: string
  stale?: boolean
  /** True when the window's reset time has passed and the next provider read has not confirmed the new balance yet. */
  awaitingRefresh?: boolean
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
  /** What is left, pooled across accounts of the account-wide scope (or of the only scope). */
  left: number
  /** The least left on any meter: a nearly spent model-only limit still turns the card red. */
  lowest: number
  meters: UsageMeterView[]
}

/** One provider's plan limits. */
export type ProviderUsageView = {
  provider: ProviderView
  /** The account's plan as the provider names it. */
  plan?: string
  windows: UsageWindowView[]
  /** Account notices, including a failed refresh with earlier meters still shown. */
  unavailable?: string
}

/** The plan limits of the providers ByteBite Code runs (GEN-113, from the engine's usage limits). */
export type UsageView = {
  providers: ProviderUsageView[]
  /** "Updated 2 min ago", or "Updating" while a read runs. */
  updatedLabel?: string
  /** First future reset, including a full meter whose refill label is still visible. */
  nextResetAtMs?: number
}
