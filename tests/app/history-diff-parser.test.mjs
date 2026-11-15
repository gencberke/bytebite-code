import assert from 'node:assert/strict'
import { test } from 'node:test'
import { createDiffParser, parseDiffChunk } from '../../apps/desktop/src/app/history-diff-parser.ts'

function scan(kind, chunks) {
  let state = createDiffParser(kind)
  const lines = []
  let current
  let totals
  for (const [index, chunk] of chunks.entries()) {
    const result = parseDiffChunk(state, chunk, index === chunks.length - 1)
    if (index < chunks.length - 1) assert.equal(result.totals, undefined)
    state = result.state
    totals = result.totals
    for (const segment of result.segments) {
      if (!current)
        current = {
          kind: segment.kind,
          hunk: segment.hunk,
          oldNumber: segment.oldNumber,
          newNumber: segment.newNumber,
          text: ''
        }
      current.text += segment.text
      if (segment.endOfLine) {
        lines.push(current)
        current = undefined
      }
    }
  }
  assert.equal(current, undefined)
  return { lines, totals }
}

test('patch context, headers inside hunks, split headers and final unterminated lines', () => {
  const chunks = [
    '--- a\r\n+++ b\r\n@@ -1,',
    '3 +4,3 @@ title\r\n context\r\n--- ',
    'old\n+++ new\n@@ -10 +12 @@\n-old\n+new'
  ]
  assert.deepEqual(scan('patch', chunks), {
    lines: [
      { kind: 'context', hunk: 0, oldNumber: 1, newNumber: 4, text: 'context\r' },
      { kind: 'removed', hunk: 0, oldNumber: 2, newNumber: undefined, text: '-- old' },
      { kind: 'added', hunk: 0, oldNumber: undefined, newNumber: 5, text: '++ new' },
      { kind: 'removed', hunk: 1, oldNumber: 10, newNumber: undefined, text: 'old' },
      { kind: 'added', hunk: 1, oldNumber: undefined, newNumber: 12, text: 'new' }
    ],
    totals: { additions: 2, deletions: 2 }
  })
})

test('added and deleted files retain whole bodies, blank lines and CRLF', () => {
  for (const [kind, lineKind] of [
    ['add', 'added'],
    ['delete', 'removed']
  ]) {
    const result = scan(kind, ['α\r', '\n\nlast', '\n'])
    assert.deepEqual(
      result.lines.map((line) => [line.kind, line.text, line.oldNumber, line.newNumber]),
      [
        [lineKind, 'α\r', kind === 'delete' ? 1 : undefined, kind === 'add' ? 1 : undefined],
        [lineKind, '', kind === 'delete' ? 2 : undefined, kind === 'add' ? 2 : undefined],
        [lineKind, 'last', kind === 'delete' ? 3 : undefined, kind === 'add' ? 3 : undefined]
      ]
    )
    assert.deepEqual(result.totals, { additions: kind === 'add' ? 3 : 0, deletions: kind === 'delete' ? 3 : 0 })
  }
  assert.deepEqual(scan('patch', ['']).lines, [])
  assert.deepEqual(scan('add', ['']).lines, [])
})

test('large line remains bounded and checkpoint resumes exactly', () => {
  let state = createDiffParser('patch')
  const first = parseDiffChunk(state, '@@ -1 +1 @@\n+' + '🙂'.repeat(3000))
  state = first.state
  const checkpoint = structuredClone(state)
  const input = 'ö'.repeat(5000) + '\n'
  const second = parseDiffChunk(state, input, true)
  assert.deepEqual(parseDiffChunk(checkpoint, input, true), second)
  const segments = [...first.segments, ...second.segments]
  assert.ok(segments.every((entry) => new TextEncoder().encode(entry.text).length <= 4096))
  assert.ok(JSON.stringify(state).length < 1000)
  assert.equal(segments.map((entry) => entry.text).join(''), '🙂'.repeat(3000) + 'ö'.repeat(5000))
  assert.ok(segments.every((entry) => entry.lineStartByte === '12' && entry.newNumber === 1))
  assert.equal(segments.filter((entry) => entry.endOfLine).length, 1)
  assert.deepEqual(second.totals, { additions: 1, deletions: 0 })
})

test('a full segment at a checkpoint closes the same logical line on newline or EOF', () => {
  const prefix = '@@ -1 +1 @@\n+'
  const lineStartByte = String(Buffer.byteLength(prefix) - 1)
  const endByte = String(Buffer.byteLength(prefix) + 4096)
  for (const ending of ['\n', '']) {
    const first = parseDiffChunk(createDiffParser('patch'), prefix + '🙂'.repeat(1024))
    const second = parseDiffChunk(structuredClone(first.state), ending, true)
    const segments = [...first.segments, ...second.segments]
    assert.equal(segments.map((segment) => segment.text).join(''), '🙂'.repeat(1024))
    assert.deepEqual(
      segments.map((segment) => segment.endOfLine),
      [false, true]
    )
    assert.equal(segments[0].lineStartByte, lineStartByte)
    assert.equal(segments[1].lineStartByte, lineStartByte)
    assert.equal(segments[1].startByte, endByte)
    assert.equal(segments[1].endByte, endByte)
    assert.equal(segments[1].newNumber, 1)
    assert.deepEqual(second.totals, { additions: 1, deletions: 0 })
  }
})
