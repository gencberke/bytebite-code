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

/** One usage limit a provider reports for the signed-in account. Labels arrive formatted. */
export type UsageLimitView = {
  /** The limit's window, as the provider names it ("5-hour limit", "Weekly limit"). */
  label: string
  /** The used share of the limit, 0 to 1. */
  fraction: number
  resetLabel: string
}

/** One provider's account usage. */
export type ProviderUsageView = {
  provider: ProviderView
  /** The account's plan as the provider names it. */
  plan?: string
  limits: UsageLimitView[]
  /** Why the provider reports no limits, such as a signed-out account. */
  unavailable?: string
}

/** The usage limits of the providers ByteBite Code runs. Pending design: no engine reads them yet. */
export type UsageView = {
  providers: ProviderUsageView[]
  updatedLabel: string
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
