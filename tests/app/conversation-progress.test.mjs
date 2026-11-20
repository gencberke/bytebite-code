import assert from 'node:assert/strict'
import { test } from 'node:test'
import { contextUsageView, turnTaskList, turnTokensLabel } from '../../apps/desktop/src/screens/conversation-mapping.ts'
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
  assert.equal(turnTokensLabel(usage(20, 5, 'complete')), '25 tokens')
  assert.equal(turnTokensLabel(usage(20, 5)), '25 tokens reported (partial)')
  assert.equal(turnTokensLabel(usage(20, null)), '20 input tokens (partial)')
  assert.equal(turnTokensLabel(usage(null, 0)), '0 output tokens (partial)')
  assert.equal(turnTokensLabel(usage(null, null)), 'Usage not reported')
  assert.equal(turnTokensLabel(undefined), 'Usage not reported')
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
