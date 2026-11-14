import assert from 'node:assert/strict'
import { test } from 'node:test'
import {
  parseFileHref,
  parsePathWithLine,
  fileReferenceLabel
} from '../../apps/desktop/src/components/session-timeline/file-reference.ts'

test('editor references preserve the full file, line and column target', () => {
  const target = { path: '/mock/ledger-api/src/main.rs', line: 42, column: 7 }
  assert.deepEqual(parsePathWithLine('/mock/ledger-api/src/main.rs:42:7'), target)
  assert.deepEqual(parseFileHref('src/main.rs:42:7'), { ...target, path: 'src/main.rs' })
  assert.equal(fileReferenceLabel(target), '/mock/ledger-api/src/main.rs, line 42, column 7')
  assert.deepEqual(parseFileHref('notes%20today.md#L3'), { path: 'notes today.md', line: 3 })
  assert.equal(parseFileHref('https://example.com/file.rs:42'), undefined)
  assert.equal(parsePathWithLine('ordinary code'), undefined)
})

test('malformed encoded file links do not crash the conversation renderer', () => {
  assert.equal(parseFileHref('notes%ZZ.md:3'), undefined)
  assert.equal(parseFileHref('notes%FF.md#L3'), undefined)
})

test('encoded spaces in a file target retain line and column separately', () => {
  assert.deepEqual(parseFileHref('/mock/project%20files/src/main.rs:42:7'), {
    path: '/mock/project files/src/main.rs',
    line: 42,
    column: 7
  })
  assert.deepEqual(parseFileHref('notes%20today.md:3'), { path: 'notes today.md', line: 3 })
  assert.equal(parsePathWithLine('https://example.com/file.rs:42'), undefined)
})
