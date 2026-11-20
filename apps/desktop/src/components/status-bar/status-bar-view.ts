import type { ProviderView } from '@/components/session-list/session-list-view'

/** One live Session's share of the resources Sphyrna uses. Labels arrive formatted. */
export type SessionUsageView = {
  id: string
  title: string
  provider: ProviderView
  cpuLabel: string
  memoryLabel: string
}

/** What Sphyrna and the provider processes it runs use right now (orca-screens.md, answer 15). */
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

/** The usage limits of the providers Sphyrna runs. Pending design: no engine reads them yet. */
export type UsageView = {
  providers: ProviderUsageView[]
  updatedLabel: string
}
