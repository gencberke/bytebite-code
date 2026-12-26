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

test('Markdown file targets decode once after splitting the position from the literal path', () => {
  assert.deepEqual(parseFileHref('/mock/project%20files/route%3Aold%23L13%2520.md%20:7:2'), {
    path: '/mock/project files/route:old#L13%20.md ',
    line: 7,
    column: 2
  })
  assert.deepEqual(parseFileHref('notes%3A42'), { path: 'notes:42' })
  assert.deepEqual(parseFileHref('README.md:17'), { path: 'README.md', line: 17 })
  assert.deepEqual(parsePathWithLine('./report%20draft.md:19'), { path: './report%20draft.md', line: 19 })
  assert.equal(parsePathWithLine('https://example.com/file.rs:42'), undefined)
})

test('conversation links preserve inclusive line ranges and reject invalid positions', () => {
  const range = { path: 'src/app.ts', line: 18, endLine: 20 }
  for (const suffix of ['#L18-L20', '#L18-20']) assert.deepEqual(parseFileHref('src/app.ts' + suffix), range)
  assert.equal(fileReferenceLabel(range), 'src/app.ts, lines 18–20')
  for (const suffix of [':0', ':4294967296', '#L0', '#L20-L10', '#L18-L0', '#L18-L', '#L18-4294967296']) {
    assert.equal(parseFileHref('src/app.ts' + suffix), undefined, suffix)
  }
})

test('Windows drive paths parse with raw or encoded separators, anchors and without line suffixes', () => {
  assert.deepEqual(parseFileHref('C:\\repo\\README.md'), { path: 'C:\\repo\\README.md' })
  assert.deepEqual(parseFileHref('C:%5Crepo%5CREADME.md'), { path: 'C:\\repo\\README.md' })
  assert.deepEqual(parseFileHref('C:/repo/file.ts#L10'), { path: 'C:/repo/file.ts', line: 10 })
  assert.deepEqual(parseFileHref('C:%5Crepo%5Cfile.ts#L10-L20'), {
    path: 'C:\\repo\\file.ts',
    line: 10,
    endLine: 20
  })
  assert.deepEqual(parseFileHref('D:/work/notes.md:14:3'), {
    path: 'D:/work/notes.md',
    line: 14,
    column: 3
  })
  assert.equal(parseFileHref('C:relative.md'), undefined)
  assert.equal(parseFileHref('C:\\repo\\bad%ZZ.md'), undefined)
})

test('file URLs name an absolute path unless they name a host', () => {
  assert.deepEqual(parseFileHref('file:///C:/work/my%20take.mp3'), { path: 'C:/work/my take.mp3' })
  assert.deepEqual(parseFileHref('file:///c%3A/work/a.md#L4'), { path: 'c:/work/a.md', line: 4 })
  assert.deepEqual(parseFileHref('file:///C:%5Cwork%5Ca.mp3'), { path: 'C:\\work\\a.mp3' })
  assert.deepEqual(parseFileHref('file:///C%3A%2Fwork%2Fa.md#L4'), { path: 'C:/work/a.md', line: 4 })
  assert.deepEqual(parseFileHref('file:///home/me/a.md:4:2'), { path: '/home/me/a.md', line: 4, column: 2 })
  for (const href of ['file://server/share/a.md', 'file:////server/a.md', 'file:///%5C%5Cserver/a.md', 'file:///']) {
    assert.equal(parseFileHref(href), undefined, href)
  }
})

test('malformed links and non-file schemes stay out of file handling', () => {
  for (const href of [
    'notes%ZZ.md:3',
    'notes%FF.md#L3',
    '#L18',
    'https://example.invalid/file.ts#L18',
    'mailto:example@test.invalid',
    'javascript:alert(1)',
    'javascript:42',
    'data:text/html;base64,test',
    '//example.invalid/test.md:4'
  ]) {
    assert.equal(parseFileHref(href), undefined, href)
  }
})
