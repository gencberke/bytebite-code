import assert from 'node:assert/strict'
import { test } from 'node:test'
import { RealUsageHistory } from '../../apps/desktop/src/real-source/usage-history-source.ts'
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

test('Claude subagent writes are part of the period totals and never added twice', () => {
  const claudeSubagents = {
    responses: 8,
    cacheWriteTokens: 75,
    resumedResponses: 2,
    resumedCacheWriteTokens: 60,
    largestResumedCacheWriteTokens: 50
  }
  const view = usageHistoryView({ ...history, claudeSubagents })
  assert.deepEqual(view.claudeSubagents, claudeSubagents)
  assert.equal(view.tokens.cacheWrite, 100)
  assert.equal(view.tokens.total, 1000)
})

test('providers without usage leave the summary and chart; buckets split by the providers shown', () => {
  const view = usageHistoryView(history)
  assert.equal(view.scannedAtMs, history.scannedAtMs)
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

test('an unpriced day has no cost even when the same provider had priced models on other days', () => {
  const bucket = history.buckets[1]
  const view = usageHistoryView({
    ...history,
    buckets: [{ ...bucket, costUsd: 0, providers: [{ ...bucket.providers[0], costUsd: null }] }, bucket]
  })
  assert.deepEqual(
    view.buckets.map((day) => day.costByProvider),
    [[undefined], [3]]
  )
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

test('switching Usage periods during a scan reads only the last choice and keeps results with their period', async () => {
  const requests = []
  const source = new RealUsageHistory(
    ({ period }) => new Promise((resolve, reject) => requests.push({ period, resolve, reject }))
  )
  const panel = () => usageHistoryPanelView(source.read())
  const tick = () => new Promise((resolve) => setImmediate(resolve))
  source.open()
  source.choosePeriod('past24Hours')
  source.choosePeriod('past7Days')
  source.choosePeriod('past90Days')
  source.refresh()
  assert.deepEqual(
    requests.map(({ period }) => period),
    ['past30Days']
  )
  assert.equal(panel().period, 'past90Days')
  assert.equal(panel().reading, true)
  requests[0].resolve({ ...history, period: 'past30Days' })
  await tick()
  assert.deepEqual(
    requests.map(({ period }) => period),
    ['past30Days', 'past90Days']
  )
  assert.equal(panel().history, undefined, 'the 30-day result is not shown for 90 days')
  requests[1].reject(new Error('Could not read history'))
  await tick()
  assert.equal(panel().reading, false)
  assert.equal(panel().error, 'Could not read history')
  source.choosePeriod('past30Days')
  assert.equal(panel().history.sessions, 4, 'the earlier period is available during its refresh')
  assert.equal(panel().error, undefined)
  source.choosePeriod('past7Days')
  source.close()
  requests[2].resolve({ ...history, period: 'past30Days' })
  await tick()
  assert.equal(requests.length, 3, 'closing discards the queued period')
})

test('leaving Usage drops a waiting scan and reopening reads the selected period', async () => {
  const requests = []
  const source = new RealUsageHistory(({ period }) => new Promise((resolve) => requests.push({ period, resolve })))
  const leave = source.subscribe(() => {})
  source.open()
  source.choosePeriod('past90Days')
  leave()
  requests[0].resolve(history)
  await new Promise((resolve) => setImmediate(resolve))
  assert.deepEqual(
    requests.map((request) => request.period),
    ['past30Days']
  )
  source.subscribe(() => {})
  source.open()
  assert.deepEqual(
    requests.map((request) => request.period),
    ['past30Days', 'past90Days']
  )
  requests[1].resolve({ ...history, period: 'past90Days' })
  await new Promise((resolve) => setImmediate(resolve))
  source.close()
})

test('unpriced ACP prompt totals retain their own provider, tokens and missing price', () => {
  const view = usageHistoryView({
    ...history,
    providers: ['Antigravity', 'OpenCode'].map((provider) => ({
      provider,
      sessions: 1,
      sources: [],
      totals: totals(tokens(100, 200, 0, 100), 0, 400)
    }))
  })
  assert.deepEqual(
    view.providers.map((entry) => [entry.provider.name, entry.unpricedTokens]),
    [
      ['Antigravity', 400],
      ['OpenCode', 400]
    ]
  )
})

test('missing local prompt totals remain visible even without a complete session', () => {
  const view = usageHistoryView({
    ...history,
    providers: [{ ...history.providers[0], provider: 'Antigravity', sources: [], skippedPromptTurns: 2 }]
  })
  assert.deepEqual(
    view.sources.map(({ provider, state }) => [provider.name, state]),
    [['Antigravity', { kind: 'skippedPromptTurns', count: 2 }]]
  )
})

test('configured providers without complete reports remain visible outside the chart series', () => {
  const view = usageHistoryPanelView(
    {
      period: history.period,
      reading: false,
      history: {
        ...history,
        providers: [
          ...history.providers,
          {
            provider: 'OpenCode',
            sessions: 0,
            totals: totals(tokens(0, 0, 0, 0), 0),
            sources: [],
            skippedPromptTurns: 2
          }
        ]
      }
    },
    ['Claude', 'Claude', 'Antigravity', 'OpenCode']
  ).history
  assert.deepEqual(
    view.inactiveProviders.map((provider) => provider.name),
    ['Antigravity', 'OpenCode']
  )
  assert.deepEqual(
    view.providers.map((entry) => entry.provider.name),
    ['Claude']
  )
  assert.deepEqual(view.sources.at(-1).state, { kind: 'skippedPromptTurns', count: 2 })
  assert.equal(view.sessions, 4)
})
