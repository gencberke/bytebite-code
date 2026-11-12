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
