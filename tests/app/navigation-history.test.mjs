import assert from 'node:assert/strict'
import { test } from 'node:test'
import { startHistory, step, visit } from '../../apps/desktop/src/components/app-shell/navigation-history.ts'

const all = () => true

test('opening a place after going back drops the places ahead', () => {
  const history = visit(visit(startHistory('a'), 'b'), 'c')
  const back = step(history, -1, all)
  const branched = visit(back.history, 'd')
  assert.deepEqual(branched.places, ['a', 'b', 'd'])
  assert.equal(step(branched, 1, all), undefined)
})

test('a deleted Session is skipped and reselecting the current place adds nothing', () => {
  const history = visit(visit(visit(startHistory('a'), 'b'), 'c'), 'c')
  assert.deepEqual(history.places, ['a', 'b', 'c'])
  assert.equal(step(history, -1, (id) => id !== 'b')?.place, 'a')
  assert.equal(
    step(history, -1, () => false),
    undefined,
    'no surviving Session before it'
  )
})
