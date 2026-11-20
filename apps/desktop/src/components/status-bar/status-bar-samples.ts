// Fixed data for status bar fixtures.
import { providers } from '@/components/session-list/session-list-samples'
import type { ResourceUsageView, UsageView } from './status-bar-view'

export const resourceUsage: ResourceUsageView = {
  cpuLabel: '14%',
  memoryLabel: '1.2 GB',
  sessions: [
    { id: 'engine-ipc', title: 'Engine IPC sketch', provider: providers.codex, cpuLabel: '9%', memoryLabel: '512 MB' },
    {
      id: 'design-reference',
      title: 'Design reference HTML',
      provider: providers.claude,
      cpuLabel: '4%',
      memoryLabel: '388 MB'
    },
    {
      id: 'ledger-migrations',
      title: 'Ledger migration plan with a title long enough to truncate',
      provider: providers.claude,
      cpuLabel: '1%',
      memoryLabel: '201 MB'
    }
  ]
}

export const idleUsage: ResourceUsageView = { cpuLabel: '1%', memoryLabel: '146 MB', sessions: [] }

/** Every limit has room. */
export const providerUsage: UsageView = {
  updatedLabel: 'Updated 2 min ago',
  providers: [
    {
      provider: providers.codex,
      plan: 'Pro',
      limits: [
        { label: '5-hour limit', fraction: 0.62, resetLabel: 'Resets in 2 h 14 min' },
        { label: 'Weekly limit', fraction: 0.31, resetLabel: 'Resets Monday 09:00' }
      ]
    },
    {
      provider: providers.claude,
      plan: 'Max',
      limits: [
        { label: '5-hour limit', fraction: 0.78, resetLabel: 'Resets in 41 min' },
        { label: 'Weekly limit', fraction: 0.47, resetLabel: 'Resets Thursday 18:00' }
      ]
    }
  ]
}

/** Claude Code's 5-hour limit is nearly spent: the icon and its bar turn red. */
export const nearLimitUsage: UsageView = {
  ...providerUsage,
  providers: providerUsage.providers.map((entry) =>
    entry.provider === providers.claude
      ? { ...entry, limits: entry.limits.map((limit, index) => (index === 0 ? { ...limit, fraction: 0.93 } : limit)) }
      : entry
  )
}
