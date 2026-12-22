import type { ProviderView } from '@/components/session-list/session-list-view'

/** One live Session's share of the resources ByteBite Code uses. Labels arrive formatted. */
export type SessionUsageView = {
  id: string
  title: string
  provider: ProviderView
  /** Pending (GEN-44): absent until a second reading of its processes exists, never 0%. */
  cpuLabel?: string
  memoryLabel: string
}

/**
 * Pending (GEN-44): a provider runtime several Sessions share (Codex), as one row naming them;
 * its use is never split between them.
 */
export type SharedRuntimeUsageView = {
  id: string
  provider: ProviderView
  sessions: { id: string; title: string }[]
  cpuLabel?: string
  memoryLabel: string
}

/** What ByteBite Code and the provider processes it runs use right now (orca-screens.md, answer 15). */
export type ResourceUsageView = {
  /** Pending (GEN-44): absent on the first sample, until a second reading exists. */
  cpuLabel?: string
  memoryLabel: string
  sessions: SessionUsageView[]
  /** Pending (GEN-44): shared runtimes, after the Sessions with their own. */
  runtimes?: SharedRuntimeUsageView[]
  /** Pending (GEN-44): processes left out of this sample because they could not be read. */
  unreadProcesses?: number
  /** Pending (GEN-44): the whole read failed; earlier figures are not shown as current. */
  readError?: string
  /** Pending (GEN-44, probe R1): the window's own processes are not in the total. */
  windowExcluded?: boolean
}

/** On: always awake. Agent: awake while a turn runs. Off: normal sleep. */
export type KeepAwakeMode = 'on' | 'agent' | 'off'

export type KeepAwakeView = {
  mode: KeepAwakeMode
  /** Whether the computer is being kept awake at this moment. In Agent mode it follows the working sessions. */
  active: boolean
  /** Pending (GEN-44): the system refused the sleep assertion, with its reason; the mode stays. */
  failure?: string
}

export type {
  ProviderUsageView,
  UsageMeterView,
  UsageView,
  UsageWindowView
} from '@/components/usage/usage-limits-view'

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

/** The release check and the installer notices are independent. No notices alone cannot prove currency. */
export type ProviderUpdatesView = {
  entries: ProviderUpdateEntryView[]
  checkState?: 'checking' | 'current' | 'unavailable'
  checksEnabled?: boolean
}

export type AppUpdateView = {
  history: import('@/lib/release-notes').ReleaseNotes[]
  notes?: string
  upgraded?: boolean
  dismissUpgrade?: () => void
  version: string
  channel: 'stable' | 'beta'
  phase: 'idle' | 'checking' | 'available' | 'current' | 'failed' | 'installing'
  latest?: string
  error?: string
  saveError?: boolean
  select: (channel: 'stable' | 'beta') => void
  refresh: () => void
  install: () => void
}
