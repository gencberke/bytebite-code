import assert from 'node:assert/strict'
import { test } from 'node:test'
import { contextUsageView, turnTaskList, turnTokens } from '../../apps/desktop/src/screens/conversation-mapping.ts'
/** @import { TurnTask, TurnUsage, TurnUsageCoverage } from '../../apps/desktop/src/generated/contracts.ts' */

/** @type {(inputTokens: number | null, outputTokens: number | null, coverage?: TurnUsageCoverage) => TurnUsage} */
const usage = (inputTokens, outputTokens, coverage = 'partial') => ({
  source: 'codexThreadCounters',
  coverage,
  scope: 'mainAgent',
  counts: {
    inputTokens,
    outputTokens,
    cachedInputTokens: 8,
    cacheCreationInputTokens: 1,
    reasoningOutputTokens: 2
  }
})

test('Turn labels distinguish complete, partial and unavailable reports without counting subsets again', () => {
  assert.equal(turnTokens(usage(20, 5, 'complete')).tokensLabel, '25 tokens')
  assert.equal(turnTokens(usage(20, 5)).tokensLabel, '25 tokens reported (partial)')
  assert.equal(turnTokens(usage(20, null)).tokensLabel, '20 input tokens (partial)')
  assert.equal(turnTokens(usage(null, 0)).tokensLabel, '0 output tokens (partial)')
  assert.equal(turnTokens(usage(null, null)).tokensLabel, 'Usage not reported')
  assert.equal(turnTokens(undefined).tokensLabel, 'Usage not reported')
})

test('large Turn counts are shortened and keep cached input apart from new input', () => {
  const report = usage(900_000, 5440, 'complete')
  report.counts.cachedInputTokens = 861_184
  assert.deepEqual(turnTokens(report), {
    tokensLabel: '905k tokens',
    tokensBreakdown: [
      { label: 'Read from cache', value: '861,184' },
      { label: 'New input', value: '38,816' },
      { label: 'Output', value: '5,440' }
    ]
  })
  assert.equal(turnTokens(usage(999_400, 0, 'complete')).tokensLabel, '999k tokens')
  assert.equal(turnTokens(usage(999_600, 0, 'complete')).tokensLabel, '1M tokens')
  assert.equal(turnTokens(usage(9200, 0, 'complete')).tokensLabel, '9.2k tokens')
  assert.equal(turnTokens(undefined).tokensBreakdown, undefined)
})

test('tasks retain stable IDs and status, and an empty snapshot clears the list', () => {
  /** @type {TurnTask[]} */
  const steps = [
    { id: 'kept', text: 'Inspect', status: 'completed' },
    { id: 'next', text: 'Test', status: 'inProgress' },
    { id: 'later', text: 'Review', status: 'pending' }
  ]
  assert.deepEqual(turnTaskList({ explanation: null, steps }), {
    tasks: [
      { id: 'kept', text: 'Inspect', status: 'done' },
      { id: 'next', text: 'Test', status: 'in-progress' },
      { id: 'later', text: 'Review', status: 'pending' }
    ]
  })
  assert.equal(turnTaskList({ explanation: null, steps: [] }), undefined)
  assert.equal(turnTaskList(null), undefined)
})

test('a context count without a reported maximum has no percentage', () => {
  assert.deepEqual(contextUsageView({ usedTokens: 24, maxTokens: null }), { usedLabel: '24' })
  assert.deepEqual(contextUsageView({ usedTokens: 24, maxTokens: 100 }), {
    usedLabel: '24',
    windowLabel: '100',
    fraction: 0.24
  })
  assert.equal(contextUsageView(null), undefined)
})
