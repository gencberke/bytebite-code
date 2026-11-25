import { useState, type ReactNode } from 'react'
import { defineFixture } from '@/fixtures/define-fixture'
import { HammerheadArt } from '@/components/brand/hammerhead-art'
import { SettingsPage } from '@/components/settings/settings-page'
import { UsagePage } from './usage-page'
import type { UsageHistoryPanelView, UsageHistoryView, UsageTab } from './usage-page-view'
import {
  emptyHistory,
  loadingPanel,
  partialHistory,
  readyPanel,
  sampleLimits,
  unpricedHistory
} from './usage-samples'

// Pending design (GEN-210): the Settings Usage page in the Settings window at its largest size.
function Frame({ history, tab, emptyArt }: { history: UsageHistoryPanelView; tab: UsageTab; emptyArt?: ReactNode }) {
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
          emptyArt={emptyArt}
        />
      </SettingsPage>
    </div>
  )
}

const ready = (history: UsageHistoryView): UsageHistoryPanelView => ({ ...readyPanel, history })

export const cost = defineFixture({ width: 960, render: () => <Frame history={readyPanel} tab="cost" /> })

export const tokens = defineFixture({ width: 960, render: () => <Frame history={readyPanel} tab="tokens" /> })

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

// Design (pending, GEN-271): the same empty period with ByteBite's Dive above the line.
export const emptyPeriodWithDrawing = defineFixture({
  width: 960,
  render: () => (
    <Frame
      history={{ ...ready(emptyHistory), period: 'past7Days' }}
      tab="cost"
      emptyArt={<HammerheadArt pose="dive" size="mark" className="self-start" />}
    />
  )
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
