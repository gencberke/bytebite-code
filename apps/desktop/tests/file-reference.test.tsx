import assert from 'node:assert/strict'
import test from 'node:test'
import { fileReferenceLabel, parseFileHref, parsePathWithLine } from '../src/components/session-timeline/file-reference'

test('conversation links keep inclusive positions and decode the filename once after splitting', () => {
  const range = { path: 'src/app.ts', line: 18, endLine: 20 }
  for (const suffix of ['#L18-L20', '#L18-20']) assert.deepEqual(parseFileHref('src/app.ts' + suffix), range)
  assert.equal(fileReferenceLabel(range), 'src/app.ts, lines 18–20')
  assert.deepEqual(parseFileHref('notes%20v1%3Aphase%23a%2520.md:18:5'), {
    path: 'notes v1:phase#a%20.md',
    line: 18,
    column: 5
  })
  assert.deepEqual(parseFileHref('README.md:42'), { path: 'README.md', line: 42 })
  assert.deepEqual(parsePathWithLine('src/app.ts:18:5'), { path: 'src/app.ts', line: 18, column: 5 })
  for (const suffix of ['#L0', '#L20-L10', '#L18-L0', '#L18-L', '#L18-4294967296']) {
    assert.equal(parseFileHref('src/app.ts' + suffix), undefined)
  }
  for (const url of ['https://example.invalid/file.ts#L18', 'mailto:example@test.invalid', '#L18', '//host/a.png']) {
    assert.equal(parseFileHref(url), undefined)
  }
})
