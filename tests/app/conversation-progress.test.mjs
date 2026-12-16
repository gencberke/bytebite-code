import assert from 'node:assert/strict'
import { test } from 'node:test'
import {
  observedTurnProgress,
  contextUsageView,
  turnTaskList,
  turnTokensLabel
} from '../../apps/desktop/src/screens/conversation-mapping.ts'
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

test('observed progress advances on work, excludes children and never claims success on Stop or failure', () => {
  const start = observedTurnProgress('working', [])
  assert.deepEqual(
    start?.tasks.map((t) => t.status),
    ['in-progress', 'pending']
  )
  /** @type {Parameters<typeof observedTurnProgress>[1][number]} */
  const row = { kind: 'commandExecution', work: { status: 'running' } }
  /** @type {Parameters<typeof observedTurnProgress>[1]} */
  const rows = [row, { kind: 'fileChange', work: { status: 'succeeded' }, childItemId: 'child' }]
  const live = observedTurnProgress('working', rows)
  assert.deepEqual(
    live.tasks.map((t) => t.status),
    ['done', 'in-progress', 'pending']
  )
  row.work.status = 'succeeded'
  assert.deepEqual(
    observedTurnProgress('working', rows).tasks.map((t) => t.status),
    ['done', 'done', 'in-progress']
  )
  assert.deepEqual(
    observedTurnProgress('completed', rows).tasks.map((t) => t.status),
    ['done', 'done', 'done']
  )
  row.work.status = 'failed'
  assert.equal(observedTurnProgress('completed', rows).tasks.length, 2)
  assert.equal(observedTurnProgress('failed', rows), undefined)
  assert.equal(observedTurnProgress('interrupted', rows), undefined)
})

test('a provider asking first advances progress even without any tool or message', () => {
  assert.deepEqual(
    observedTurnProgress('working', [], 'pending').tasks.map((t) => t.status),
    ['done', 'in-progress', 'pending']
  )
  assert.deepEqual(
    observedTurnProgress('working', [], 'closed').tasks.map((t) => t.status),
    ['done', 'done', 'in-progress']
  )
  assert.deepEqual(
    observedTurnProgress('completed', [], 'closed').tasks.map((t) => t.status),
    ['done', 'done', 'done']
  )
})

test('observed progress groups MCP calls without action metadata as connected tools', () => {
  const list = observedTurnProgress('working', [
    { kind: 'mcpToolCall', work: { status: 'running' } },
    { kind: 'tool', work: { status: 'succeeded' } }
  ])
  assert.deepEqual(
    list?.tasks.slice(1, 3).map((task) => task.text),
    ['Use connected tools', 'Use tools']
  )
})
