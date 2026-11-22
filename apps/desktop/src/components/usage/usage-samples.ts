// Fixed data for the Usage page fixtures. Figures are invented for the design; the real page shows
// only what the engine reads.
import type { UsageView } from './usage-limits-view'
import type { UsageBucketView, UsageHistoryPanelView, UsageHistoryView } from './usage-page-view'

const codex = { name: 'Codex', mark: 'codex' as const }
const claude = { name: 'Claude', mark: 'claude' as const }

// A deterministic wave, so the chart has shape without randomness.
const wave = (day: number, phase: number, scale: number) =>
  Math.max(0, Math.round((Math.sin(day / 3 + phase) + 1.1) * scale * (day % 7 === 5 ? 0.2 : 1)))

function buckets(count: number): UsageBucketView[] {
  return Array.from({ length: count }, (_, day) => {
    const codexTokens = wave(day, 0, 4_200_000)
    const claudeTokens = wave(day, 2, 2_600_000)
    const codexCost = codexTokens * 0.0000011
    const claudeCost = claudeTokens * 0.0000019
    return {
      startMs: new Date(2026, 9, 24 + day).getTime(),
      costUsd: codexCost + claudeCost,
      tokens: codexTokens + claudeTokens,
      costByProvider: [codexCost, claudeCost],
      tokensByProvider: [codexTokens, claudeTokens]
    }
  })
}

const sampleBuckets = buckets(30)
const sum = (pick: (bucket: UsageBucketView) => number) => sampleBuckets.reduce((total, bucket) => total + pick(bucket), 0)
const codexTokens = sum((bucket) => bucket.tokensByProvider[0] ?? 0)
const claudeTokens = sum((bucket) => bucket.tokensByProvider[1] ?? 0)
const codexCost = sum((bucket) => bucket.costByProvider[0] ?? 0)
const claudeCost = sum((bucket) => bucket.costByProvider[1] ?? 0)
const totalTokens = codexTokens + claudeTokens
const totalCost = codexCost + claudeCost

export const sampleHistory: UsageHistoryView = {
  bucketSize: 'day',
  sessions: 148,
  costUsd: totalCost,
  tokens: {
    total: totalTokens,
    input: Math.round(totalTokens * 0.06),
    cacheRead: Math.round(totalTokens * 0.86),
    cacheWrite: Math.round(totalTokens * 0.05),
    output: totalTokens - Math.round(totalTokens * 0.06) - Math.round(totalTokens * 0.86) - Math.round(totalTokens * 0.05)
  },
  costByType: {
    input: totalCost * 0.32,
    cacheRead: totalCost * 0.21,
    cacheWrite: totalCost * 0.12,
    output: totalCost * 0.35
  },
  cacheSavingsUsd: totalCost * 2.4,
  unpricedTokens: 0,
  providers: [
    {
      provider: codex,
      sessions: 96,
      costUsd: codexCost,
      tokens: codexTokens,
      costShare: codexCost / totalCost,
      tokenShare: codexTokens / totalTokens
    },
    {
      provider: claude,
      sessions: 52,
      costUsd: claudeCost,
      tokens: claudeTokens,
      costShare: claudeCost / totalCost,
      tokenShare: claudeTokens / totalTokens
    }
  ],
  buckets: sampleBuckets,
  models: [
    { provider: codex, model: 'gpt-5.5-codex', share: 0.58, tokenShare: 0.52 },
    { provider: claude, model: 'claude-opus-5-5', share: 0.3, tokenShare: 0.22 },
    { provider: codex, model: 'gpt-5.5-mini', share: 0.07, tokenShare: 0.14 },
    { provider: claude, model: 'claude-haiku-5-5', share: 0.05, tokenShare: 0.12 }
  ].map(({ provider, model, share, tokenShare }) => ({
    provider,
    model,
    tokens: Math.round(totalTokens * tokenShare),
    tokenShare,
    costUsd: totalCost * share,
    costShare: share
  })),
  sources: []
}

/** A model without a list price: its tokens count, its cost is unknown, and the tooltip says so. */
export const unpricedHistory: UsageHistoryView = {
  ...sampleHistory,
  unpricedTokens: 21_400_000,
  models: [
    ...sampleHistory.models,
    { provider: claude, model: 'sonnet', tokens: 21_400_000, tokenShare: 21_400_000 / totalTokens }
  ]
}

/** Claude's history could be read only in part; a second Codex profile has no history yet. */
export const partialHistory: UsageHistoryView = {
  ...sampleHistory,
  sources: [
    { provider: codex, directory: '~/work/.codex/sessions', state: { kind: 'missing' } },
    {
      provider: claude,
      directory: '~/.claude/projects',
      state: { kind: 'partial', unreadableFiles: 2, malformedRecords: 14 }
    }
  ]
}

export const emptyHistory: UsageHistoryView = {
  bucketSize: 'day',
  sessions: 0,
  costUsd: 0,
  tokens: { total: 0, input: 0, cacheRead: 0, cacheWrite: 0, output: 0 },
  costByType: { input: 0, cacheRead: 0, cacheWrite: 0, output: 0 },
  cacheSavingsUsd: 0,
  unpricedTokens: 0,
  providers: [],
  buckets: Array.from({ length: 7 }, (_, day) => ({
    startMs: new Date(2026, 10, 16 + day).getTime(),
    costUsd: 0,
    tokens: 0,
    costByProvider: [],
    tokensByProvider: []
  })),
  models: [],
  sources: [{ provider: claude, directory: '~/.claude/projects', state: { kind: 'missing' } }]
}

export const readyPanel: UsageHistoryPanelView = { period: 'past30Days', history: sampleHistory, reading: false }
export const loadingPanel: UsageHistoryPanelView = { period: 'past30Days', reading: true }

export const sampleLimits: UsageView = {
  updatedLabel: 'Updated 2m ago',
  providers: [
    {
      provider: codex,
      plan: 'Plus',
      windows: [
        { label: 'Session', left: 0.58, lowest: 0.58, meters: [{ left: 0.58, resetLabel: '2h 14m', elapsed: 0.55 }] },
        { label: 'Weekly', left: 0.93, lowest: 0.93, meters: [{ left: 0.93, resetLabel: '5d 3h', elapsed: 0.26 }] }
      ]
    },
    {
      provider: claude,
      plan: 'Max',
      windows: [
        { label: 'Session', left: 0.31, lowest: 0.31, meters: [{ left: 0.31, resetLabel: '1h 38m', elapsed: 0.67 }] },
        {
          label: 'Weekly',
          left: 0.81,
          lowest: 0.67,
          meters: [
            { label: 'All models', left: 0.81, resetLabel: '3d 9h', elapsed: 0.52 },
            { label: 'Opus', left: 0.67, resetLabel: '3d 9h', elapsed: 0.52 }
          ]
        }
      ]
    }
  ]
}
