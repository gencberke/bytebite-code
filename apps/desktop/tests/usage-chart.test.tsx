import assert from 'node:assert/strict'
import test from 'node:test'
import React from 'react'
import { renderToStaticMarkup } from 'react-dom/server'
import { JSDOM } from 'jsdom'
import { UsageChart } from '../src/components/usage/usage-chart'
import { registerHooks } from 'node:module'
import { emptyHistory, sampleHistory } from '../src/components/usage/usage-samples'
import { TooltipProvider } from '../src/components/ui/tooltip'
import type { UsageHistoryView, UsageMetric } from '../src/components/usage/usage-page-view'

registerHooks({
  load(url, context, nextLoad) {
    if (url.endsWith('.svg')) return { format: 'module', source: 'export default ""', shortCircuit: true }
    return nextLoad(url, context)
  }
})
const { UsagePage } = await import('../src/components/usage/usage-page')
const { DashboardUsage } = await import('../src/components/dashboard/dashboard-usage')

function summaries(history: UsageHistoryView, metric: UsageMetric = 'cost') {
  return new JSDOM(
    renderToStaticMarkup(
      <TooltipProvider>
        <UsagePage
          history={{ history, period: 'past7Days', reading: false }}
          limits={{ providers: [] }}
          defaultTab={metric}
          onPeriodChange={() => {}}
          onRefreshHistory={() => {}}
        />
        <DashboardUsage usage={{ providers: [] }} history={history} retry={() => {}} />
      </TooltipProvider>
    )
  ).window.document
}

test('only Tokens shows how much of the Claude subagent cache write came after idle gaps', () => {
  const history = {
    ...sampleHistory,
    claudeSubagents: {
      responses: 40,
      cacheWriteTokens: 120_000,
      resumedResponses: 2,
      resumedCacheWriteTokens: 90_000,
      largestResumedCacheWriteTokens: 80_000
    }
  }
  const tokens = summaries(history, 'tokens')
  const totals = tokens.querySelector('section[aria-label="Totals"]')!.textContent!
  assert.match(totals, /120K tokens from Claude native subagents across 40 replies/)
  assert.match(totals, /at least 5 minutes.*2 replies.*90K.*75%/)
  assert.match(totals, /up to 80K in one reply/)
  assert.doesNotMatch(summaries(history).body.textContent!, /Claude native subagents/)
  assert.doesNotMatch(summaries(sampleHistory, 'tokens').body.textContent!, /Claude native subagents/)
})

test('no reports never imply a zero bill and a reported zero still counts as a session', () => {
  const missing = summaries(emptyHistory)
  assert.equal(missing.querySelector('[data-slot="usage-total"]')?.textContent, '—')
  assert.doesNotMatch(missing.body.textContent!, /\$0\.00/)
  const zero = summaries({
    ...emptyHistory,
    sources: [],
    sessions: 1,
    providers: [
      {
        provider: { name: 'OpenCode' },
        sessions: 1,
        tokens: 0,
        costUsd: 0,
        unpricedTokens: 0,
        costShare: 0,
        tokenShare: 0
      }
    ]
  })
  assert.doesNotMatch(zero.body.textContent!, /No provider session history/)
  assert.match(zero.body.textContent!, /0 tokens/)
})

test('Dashboard names providers with tokens even when no price is available', () => {
  const doc = summaries({
    ...emptyHistory,
    sources: [],
    sessions: 1,
    tokens: { ...emptyHistory.tokens, total: 570, input: 570 },
    unpricedTokens: 570,
    providers: [
      {
        provider: { name: 'Antigravity' },
        sessions: 1,
        tokens: 570,
        unpricedTokens: 570,
        costUsd: 0,
        costShare: 0,
        tokenShare: 1
      }
    ]
  })
  const dashboard = doc.querySelector('section[aria-label="Usage"]')!
  assert.match(dashboard.textContent!, /Antigravity.*570 tokens/)
  assert.doesNotMatch(dashboard.textContent!, /\$0\.00/)
})

/** The first provider always has a price. The second reports tokens in every bucket. */
function chart(costs: (number | undefined)[], metric: UsageMetric = 'cost') {
  const providers = ['Claude', 'Codex'].map((name) => ({
    provider: { name },
    sessions: 1,
    tokens: costs.length,
    costUsd: name === 'Claude' ? costs.length : costs.reduce<number>((sum, value) => sum + (value ?? 0), 0),
    tokenShare: 0.5,
    costShare: 0
  }))
  const buckets = costs.map((cost, index) => ({
    startMs: index * 3_600_000,
    tokens: 2,
    tokensByProvider: [1, 1],
    costUsd: 1 + (cost ?? 0),
    costByProvider: [1, cost]
  }))
  const { window } = new JSDOM(
    renderToStaticMarkup(
      <UsageChart title="Usage" providers={providers} buckets={buckets} metric={metric} bucketSize="hour" />
    )
  )
  return window.document.querySelector('svg')!
}

test('an unpriced provider leaves the priced line visible and still contributes to the token chart', () => {
  const costs = [undefined, undefined, undefined]
  assert.equal(chart(costs).querySelectorAll('path[fill="none"]').length, 1)
  assert.equal(chart([undefined, 0, 0]).querySelectorAll('path[fill="none"]').length, 1)
  assert.equal(chart(costs, 'tokens').querySelectorAll('path[fill="none"]').length, 2)
})

test('a missing cost breaks the line but a known zero stays connected', () => {
  const strokes = (cost: number | undefined) =>
    [...chart([1, 1, cost, 1, 1]).querySelectorAll('path[fill="none"]')].flatMap(
      (path) => path.getAttribute('d')?.match(/M/g) ?? []
    ).length
  assert.equal(strokes(0), 2, 'two continuous series')
  assert.equal(strokes(undefined), 3, 'the second series has two separate runs')
})

test('one priced hour between unknowns stays visible without inventing adjacent prices', () => {
  const svg = chart([undefined, 1, undefined])
  assert.equal(svg.querySelectorAll('path[fill="none"]').length, 1)
  assert.equal(svg.querySelectorAll('circle').length, 1)
})
