import assert from 'node:assert/strict'
import { test } from 'node:test'
import { usageHistoryPanelView, usageHistoryView } from '../../apps/desktop/src/screens/usage-history-mapping.ts'

const tokens = (input, cacheRead, cacheWrite, output) => ({
  inputTokens: input,
  cacheReadTokens: cacheRead,
  cacheWriteTokens: cacheWrite,
  outputTokens: output,
  reasoningTokens: 0,
  totalTokens: input + cacheRead + cacheWrite + output
})
const cost = (usd) => ({ inputUsd: usd / 4, cacheReadUsd: usd / 4, cacheWriteUsd: usd / 4, outputUsd: usd / 4 })
const totals = (tokenTotals, usd, unpriced = 0) => ({
  tokens: tokenTotals,
  costUsd: usd,
  costByType: cost(usd),
  cacheSavingsUsd: usd * 2,
  unpricedTokens: unpriced
})
const source = (state) => ({ directory: '~/.claude/projects', providerInstances: ['claude'], state, files: 3 })

/** @type {import('../../apps/desktop/src/generated/contracts.ts').UsageHistory} */
const history = {
  period: 'past7Days',
  sinceMs: 0,
  untilMs: 2 * 86_400_000,
  bucketSize: 'day',
  scannedAtMs: 2 * 86_400_000,
  totals: totals(tokens(100, 600, 100, 200), 3, 400),
  providers: [
    {
      provider: 'Codex',
      sessions: 0,
      totals: totals(tokens(0, 0, 0, 0), 0),
      sources: [{ ...source({ kind: 'missing' }), directory: '~/.codex/sessions' }]
    },
    {
      provider: 'Claude',
      sessions: 4,
      totals: totals(tokens(100, 600, 100, 200), 3, 400),
      sources: [source({ kind: 'partial', unreadableFiles: 1, malformedRecords: 2 }), source({ kind: 'complete' })]
    }
  ],
  buckets: [
    { startMs: 0, day: '2026-11-21', tokens: tokens(0, 0, 0, 0), costUsd: 0, providers: [] },
    {
      startMs: 86_400_000,
      day: '2026-11-22',
      tokens: tokens(100, 600, 100, 200),
      costUsd: 3,
      providers: [{ provider: 'Claude', tokens: tokens(100, 600, 100, 200), costUsd: 3 }]
    }
  ],
  models: [
    {
      provider: 'Claude',
      model: 'claude-opus-5-5',
      sessions: 3,
      tokens: tokens(50, 400, 50, 100),
      costUsd: 3,
      costByType: cost(3),
      cacheSavingsUsd: 6
    },
    {
      provider: 'Claude',
      model: 'sonnet',
      sessions: 1,
      tokens: tokens(50, 200, 50, 100),
      costUsd: null,
      costByType: null,
      cacheSavingsUsd: 0
    }
  ]
}

test('providers without usage leave the summary and chart; buckets split by the providers shown', () => {
  const view = usageHistoryView(history)
  assert.deepEqual(
    view.providers.map((entry) => [entry.provider.name, entry.sessions, entry.costShare, entry.tokenShare]),
    [['Claude', 4, 1, 1]]
  )
  assert.equal(view.sessions, 4)
  assert.deepEqual(
    view.buckets.map((bucket) => [bucket.tokens, bucket.costByProvider, bucket.tokensByProvider]),
    [
      [0, [0], [0]],
      [1000, [3], [1000]]
    ],
    'every bucket stays, an empty one at zero'
  )
  assert.deepEqual(view.tokens, { total: 1000, input: 100, cacheRead: 600, cacheWrite: 100, output: 200 })
  assert.equal(view.unpricedTokens, 400)
})

test('an unpriced model keeps its tokens and has no cost or cost share', () => {
  const [priced, unpriced] = usageHistoryView(history).models
  assert.deepEqual([priced.costUsd, priced.costShare, priced.tokenShare], [3, 1, 0.6])
  assert.equal(unpriced.costUsd, undefined)
  assert.equal(unpriced.costShare, undefined)
  assert.equal(unpriced.tokens, 400)
})

test('only sources not read completely are listed, with what went wrong', () => {
  assert.deepEqual(
    usageHistoryView(history).sources.map((entry) => [entry.provider.name, entry.directory, entry.state]),
    [
      ['Codex', '~/.codex/sessions', { kind: 'missing' }],
      ['Claude', '~/.claude/projects', { kind: 'partial', unreadableFiles: 1, malformedRecords: 2 }]
    ]
  )
})

test('the panel shows nothing invented before the first read and keeps the last result on failure', () => {
  assert.deepEqual(usageHistoryPanelView({ period: 'past30Days', reading: true }), {
    period: 'past30Days',
    history: undefined,
    reading: true,
    error: undefined
  })
  const failed = usageHistoryPanelView({ period: 'past7Days', history, reading: false, error: 'engine stopped' })
  assert.equal(failed.error, 'engine stopped')
  assert.equal(failed.history.costUsd, 3)
})
