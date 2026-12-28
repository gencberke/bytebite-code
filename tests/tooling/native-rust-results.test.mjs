import assert from 'node:assert/strict'
import test from 'node:test'
import { summarize } from '../native-rust/measurement-results.mjs'

test('a checkpoint after the first app cannot exclude the completed pair later', () => {
  const pair = { number: 1, tauri: { status: 'measured', conditions: { ac: true }, metrics: { cpu: 6 } } }
  const first = summarize([pair])
  assert.deepEqual(first.matched, [])
  assert.deepEqual(
    first.excluded.map((row) => row.pair),
    [1]
  )

  pair.gpui = { status: 'measured', conditions: { ac: false }, metrics: { cpu: 4 } }
  assert.deepEqual(summarize([pair]).matched, [])
  pair.gpui.conditions.ac = true
  const done = summarize([pair])
  assert.deepEqual(done.matched, [1])
  assert.deepEqual(done.excluded, [])
  assert.equal(done.metrics.cpu.difference.median, -2)
})
