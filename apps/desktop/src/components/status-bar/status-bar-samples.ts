// Fixed data for status bar fixtures.
import { providers } from '@/components/session-list/session-list-samples'
import type { ProviderUpdateEntryView, ProviderUpdatesView, ResourceUsageView, UsageView } from './status-bar-view'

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

const codexUpdate: ProviderUpdateEntryView = {
  provider: providers.codex,
  state: 'available',
  currentVersion: '0.167.0',
  latestVersion: '0.170.0'
}
const claudeUpdate: ProviderUpdateEntryView = {
  provider: providers.claude,
  state: 'available',
  currentVersion: '2.1.311',
  latestVersion: '2.1.320'
}

/** Both installs can be updated from ByteBite Code. */
export const updatesAvailable: ProviderUpdatesView = { entries: [codexUpdate, claudeUpdate] }

/** Claude Code was installed in a way ByteBite Code cannot update, so it offers the command instead. */
export const updatesWithManual: ProviderUpdatesView = {
  entries: [codexUpdate, { ...claudeUpdate, manualCommand: 'npm install -g @anthropic-ai/claude-code@latest' }]
}

export const updateRunning: ProviderUpdatesView = {
  entries: [{ ...codexUpdate, state: 'updating', output: '==> Upgrading codex 0.167.0 -> 0.170.0' }]
}

export const updateFinished: ProviderUpdatesView = { entries: [{ ...codexUpdate, state: 'updated' }] }

export const updateFailedRun: ProviderUpdatesView = {
  entries: [
    {
      ...codexUpdate,
      state: 'failed',
      output: [
        '==> Upgrading codex 0.167.0 -> 0.170.0',
        '==> Downloading https://github.com/openai/codex/releases/download/rust-v0.170.0/codex-aarch64-apple-darwin.tar.gz',
        'curl: (6) Could not resolve host: github.com',
        'Error: codex: Failed to download resource "codex"'
      ].join('\n'),
      manualCommand: 'brew upgrade --cask codex'
    }
  ]
}

export const updateStillOutdated: ProviderUpdatesView = {
  entries: [{ ...codexUpdate, state: 'outdated', manualCommand: 'brew upgrade --cask codex' }]
}

export const updateFailedWithAvailable: ProviderUpdatesView = {
  entries: [...updateFailedRun.entries, claudeUpdate]
}

export const updateOutdatedNoCommand: ProviderUpdatesView = {
  entries: [{ ...codexUpdate, state: 'outdated' }]
}
