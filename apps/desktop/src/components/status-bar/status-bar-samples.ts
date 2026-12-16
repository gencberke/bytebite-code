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

// Pending (GEN-44): the resource popover's states beyond the measured and idle ones.

/** The first sample of a watch: memory now, CPU after the next reading. */
export const firstSampleUsage: ResourceUsageView = {
  memoryLabel: '1.2 GB',
  sessions: resourceUsage.sessions.map(({ id, title, provider, memoryLabel }) => ({ id, title, provider, memoryLabel }))
}

/** Two Claude Sessions with their own runtimes and one Codex runtime three Sessions share. */
export const sharedRuntimeUsage: ResourceUsageView = {
  cpuLabel: '22%',
  memoryLabel: '1.9 GB',
  sessions: resourceUsage.sessions.slice(1),
  runtimes: [
    {
      id: 'codex-work',
      provider: providers.codex,
      sessions: [
        { id: 'engine-ipc', title: 'Engine IPC sketch' },
        { id: 'api-cleanup', title: 'API cleanup' },
        { id: 'docs-pass', title: 'Docs pass' }
      ],
      cpuLabel: '17%',
      memoryLabel: '934 MB'
    }
  ]
}

/** A process exited mid-read and another could not be read: the figures leave them out. */
export const partialUsage: ResourceUsageView = { ...resourceUsage, unreadProcesses: 2 }

/** The whole read failed; earlier figures are not shown as current. */
export const readFailedUsage: ResourceUsageView = {
  memoryLabel: '',
  sessions: [],
  readError: 'The process list could not be read (proc_listcoalitions returned EPERM).'
}

/** The window's own processes are outside the app's coalition (probe R1). */
export const windowExcludedUsage: ResourceUsageView = { ...resourceUsage, windowExcluded: true }

/** Pending (GEN-44): the reason the system gave when it refused Keep awake. */
export const keepAwakeRefusal = 'macOS refused the sleep assertion (kIOReturnNotPermitted).'

/** Every limit has room. Two Codex accounts share each window; Claude reports a model's week. */
export const providerUsage: UsageView = {
  updatedLabel: 'Updated 2 min ago',
  providers: [
    {
      provider: providers.codex,
      plan: 'Pro',
      windows: [
        {
          label: 'Session',
          left: 0.52,
          lowest: 0.38,
          meters: [
            { label: 'Personal', left: 0.38, resetLabel: '2h 14m', elapsed: 0.55 },
            { label: 'Work', left: 0.66, resetLabel: '4h 52m', elapsed: 0.03 }
          ]
        },
        {
          label: 'Weekly',
          left: 0.69,
          lowest: 0.69,
          meters: [
            { label: 'Personal', left: 0.69, resetLabel: '6d 12h', elapsed: 0.07 },
            { label: 'Work', left: 0.69, resetLabel: '6d 14h', elapsed: 0.05 }
          ]
        }
      ]
    },
    {
      provider: providers.claude,
      plan: 'Max',
      windows: [
        { label: 'Session', left: 0.22, lowest: 0.22, meters: [{ left: 0.22, resetLabel: '41m', elapsed: 0.86 }] },
        {
          label: 'Weekly',
          left: 0.53,
          lowest: 0.53,
          meters: [
            { label: 'All models', left: 0.53, resetLabel: '3d 9h', elapsed: 0.52 },
            { label: 'Opus', left: 0.71, resetLabel: '3d 9h', elapsed: 0.52 }
          ]
        }
      ]
    }
  ]
}

/** The same two windows either side of a session refill, before the next provider read. */
export function sessionRefillUsage(refilled: boolean): UsageView {
  const left = refilled ? 1 : 0.01
  return {
    updatedLabel: 'Updated just now',
    providers: [
      {
        provider: providers.codex,
        plan: 'Plus',
        windows: [
          {
            label: 'Session',
            left,
            lowest: left,
            meters: [refilled ? { left } : { left, resetLabel: '1m', elapsed: 1 }]
          },
          { label: 'Weekly', left: 0.93, lowest: 0.93, meters: [{ left: 0.93, resetLabel: '3d 9h', elapsed: 0.52 }] }
        ]
      }
    ]
  }
}

/** Claude Code's session is nearly spent: the icon and its meter turn red. */
export const nearLimitUsage: UsageView = {
  ...providerUsage,
  providers: providerUsage.providers.map((entry) =>
    entry.provider === providers.claude
      ? {
          ...entry,
          windows: entry.windows.map((window, index) =>
            index === 0
              ? { ...window, left: 0.07, lowest: 0.07, meters: [{ left: 0.07, resetLabel: '41m', elapsed: 0.86 }] }
              : window
          )
        }
      : entry
  )
}

/** An API-key account has no plan limits. */
export const apiKeyUsage: UsageView = {
  updatedLabel: 'Updated just now',
  providers: [
    providerUsage.providers[1]!,
    { provider: providers.codex, windows: [], unavailable: 'No plan limits for this account (API key).' }
  ]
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

export const updatesIdle: ProviderUpdatesView = { entries: [] }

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
