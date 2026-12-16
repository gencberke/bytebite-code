import assert from 'node:assert/strict'
import test from 'node:test'
import React from 'react'
import { renderToStaticMarkup } from 'react-dom/server'
import { JSDOM } from 'jsdom'
import { UsageChart } from '../src/components/usage/usage-chart'
import type { UsageMetric } from '../src/components/usage/usage-page-view'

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
