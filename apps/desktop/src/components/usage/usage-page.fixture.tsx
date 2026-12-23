import { useState } from 'react'
import { defineFixture } from '@/fixtures/define-fixture'
import { SettingsPage } from '@/components/settings/settings-page'
import { UsagePage } from './usage-page'
import type { UsageHistoryPanelView, UsageHistoryView, UsageTab } from './usage-page-view'
import {
  emptyHistory,
  loadingPanel,
  partialHistory,
  readyPanel,
  sampleHistory,
  sampleLimits,
  unpricedHistory
} from './usage-samples'

// The Settings Usage page (GEN-210) in the Settings window at its largest size.
function Frame({ history, tab }: { history: UsageHistoryPanelView; tab: UsageTab }) {
  const [period, setPeriod] = useState(history.period)
  return (
    <div className="h-168 overflow-hidden rounded-xl border">
      <SettingsPage pageId="usage" onPageChange={() => undefined} onClose={() => undefined}>
        <UsagePage
          history={{ ...history, period }}
          limits={sampleLimits}
          onPeriodChange={setPeriod}
          onRefreshHistory={() => undefined}
          onRefreshLimits={() => undefined}
          defaultTab={tab}
        />
      </SettingsPage>
    </div>
  )
}

const ready = (history: UsageHistoryView): UsageHistoryPanelView => ({ ...readyPanel, history })

export const cost = defineFixture({ width: 960, render: () => <Frame history={readyPanel} tab="cost" /> })

export const tokens = defineFixture({ width: 960, render: () => <Frame history={readyPanel} tab="tokens" /> })

/** Four configured providers, two with reports in this period. */
const mixedHistory: UsageHistoryView = {
  ...sampleHistory,
  inactiveProviders: [
    { name: 'Antigravity', mark: 'antigravity' },
    { name: 'OpenCode', mark: 'opencode' }
  ]
}

export const mixedCost = defineFixture({ width: 960, render: () => <Frame history={ready(mixedHistory)} tab="cost" /> })
export const mixedTokens = defineFixture({
  width: 960,
  render: () => <Frame history={ready(mixedHistory)} tab="tokens" />
})

export const subagentTokens = defineFixture({
  width: 960,
  render: () => (
    <Frame
      history={ready({
        ...sampleHistory,
        claudeSubagents: {
          responses: 2,
          cacheWriteTokens: 10000,
          resumedResponses: 1,
          resumedCacheWriteTokens: 8000,
          largestResumedCacheWriteTokens: 8000
        }
      })}
      tab="tokens"
    />
  )
})

export const limits = defineFixture({ width: 960, render: () => <Frame history={readyPanel} tab="limits" /> })

/** Claude's history was read only in part and a Codex profile has none: the page says so above the figures. */
export const partialSource = defineFixture({
  width: 960,
  render: () => <Frame history={ready(partialHistory)} tab="cost" />
})

/** A model with no list price shows Unpriced; the estimate's tooltip names its tokens. */
export const unpricedModel = defineFixture({
  width: 960,
  render: () => <Frame history={ready(unpricedHistory)} tab="cost" />
})

export const emptyPeriod = defineFixture({
  width: 960,
  render: () => <Frame history={{ ...ready(emptyHistory), period: 'past7Days' }} tab="cost" />
})

export const loading = defineFixture({ width: 960, render: () => <Frame history={loadingPanel} tab="cost" /> })

export const refreshing = defineFixture({
  width: 960,
  render: () => <Frame history={{ ...readyPanel, reading: true }} tab="tokens" />
})

export const readFailed = defineFixture({
  width: 960,
  render: () => (
    <Frame history={{ period: 'past30Days', reading: false, error: 'The engine is not running.' }} tab="cost" />
  )
})
