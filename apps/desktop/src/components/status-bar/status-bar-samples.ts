// Fixed data for status bar fixtures.
import { providers } from '@/components/session-list/session-list-samples'
import type { ResourceUsageView } from './status-bar-view'

export const resourceUsage: ResourceUsageView = {
  cpuLabel: '14%',
  memoryLabel: '1.2 GB',
  sessions: [
    { id: 'engine-ipc', title: 'Engine IPC sketch', provider: providers.codex, cpuLabel: '9%', memoryLabel: '512 MB' },
    { id: 'design-reference', title: 'Design reference HTML', provider: providers.claude, cpuLabel: '4%', memoryLabel: '388 MB' },
    { id: 'ledger-migrations', title: 'Ledger migration plan with a title long enough to truncate', provider: providers.claude, cpuLabel: '1%', memoryLabel: '201 MB' }
  ]
}

export const idleUsage: ResourceUsageView = { cpuLabel: '1%', memoryLabel: '146 MB', sessions: [] }
