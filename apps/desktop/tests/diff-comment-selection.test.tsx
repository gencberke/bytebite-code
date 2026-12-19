import assert from 'node:assert/strict'
import test from 'node:test'
import { selectDiffComment } from '../src/components/session-timeline/diff-comment-selection'
import { parseFileChangePatch } from '../src/components/session-timeline/file-change-patch'

const header = 'diff --git a/private.txt b/private.txt\n'
const [file] = parseFileChangePatch(
  header +
    '--- a/private.txt\n+++ b/private.txt\n@@ -10,3 +10,4 @@ private header\n before\n-old\n+new\n+  also new  \n after\n' +
    '@@ -40 +41 @@\n-other old\n+other new\n'
)

test('a comment distinguishes a removed line from its replacement and rejects ambiguous or absent rows', () => {
  assert.ok(file)
  assert.equal(selectDiffComment(file, 0, { start: 11, end: 11 }), null)
  assert.equal(selectDiffComment(file, 0, { start: 11, end: 23, side: 'additions' }), null)
  const old = selectDiffComment(file, 0, { start: 11, end: 11, side: 'deletions' })
  const next = selectDiffComment(file, 0, { start: 11, end: 11, side: 'additions' })
  assert.equal(old?.label, '−11')
  assert.equal(old?.diff, '@@ -11,1 +10,0 @@\n-old')
  assert.equal(next?.label, '+11')
  assert.equal(next?.diff, '@@ -10,0 +11,1 @@\n+new')
})

test('reverse gutter drags keep unified row order and only the selected literal lines', () => {
  assert.ok(file)
  const reverse = selectDiffComment(file, 0, { start: 12, side: 'additions', end: 11, endSide: 'deletions' })
  assert.deepEqual(reverse, {
    sectionIndex: 0,
    startLine: 11,
    endLine: 12,
    startSide: 'deletions',
    endSide: 'additions',
    label: '−11–+12',
    diff: '@@ -11,1 +11,2 @@\n-old\n+new\n+  also new  '
  })
  assert.deepEqual(reverse, selectDiffComment(file, 0, { start: 11, side: 'deletions', end: 12, endSide: 'additions' }))
})

test('context uses new coordinates and a gap never contributes hidden lines', () => {
  assert.ok(file)
  const context = selectDiffComment(file, 0, { start: 13, side: 'additions', end: 13 })
  assert.equal(context?.label, '13')
  assert.equal(context?.diff, '@@ -12,1 +13,1 @@\n after')
  const span = selectDiffComment(file, 0, { start: 13, side: 'additions', end: 40, endSide: 'deletions' })
  assert.equal(span?.diff, '@@ -12,1 +13,1 @@\n after\n@@ -40,1 +40,0 @@\n-other old')
})

test('a type change keeps each comment in its displayed section, including a final line without newline', () => {
  const [removed, added] = parseFileChangePatch(
    header +
      'deleted file mode 100644\n--- a/private.txt\n+++ /dev/null\n@@ -1 +0,0 @@\n-old file\n' +
      header +
      'new file mode 120000\n--- /dev/null\n+++ b/private.txt\n@@ -0,0 +1 @@\n+target\n\\ No newline at end of file\n'
  )
  assert.ok(removed && added)
  const row = { start: 1, end: 1, side: 'additions' } as const
  assert.equal(selectDiffComment(removed, 0, row), null)
  const comment = selectDiffComment(added, 1, row)
  assert.equal(comment?.sectionIndex, 1)
  assert.equal(comment?.diff, '@@ -0,0 +1,1 @@\n+target')
})

test('an insertion or deletion without context retains the adjacent location on the empty side', () => {
  const [insert] = parseFileChangePatch(header + '--- a/private.txt\n+++ b/private.txt\n@@ -51,0 +52 @@\n+new\n')
  const [remove] = parseFileChangePatch(header + '--- a/private.txt\n+++ b/private.txt\n@@ -52 +51,0 @@\n-old\n')
  assert.ok(insert && remove)
  assert.equal(selectDiffComment(insert, 0, { start: 52, end: 52, side: 'additions' })?.diff, '@@ -51,0 +52,1 @@\n+new')
  assert.equal(selectDiffComment(remove, 0, { start: 52, end: 52, side: 'deletions' })?.diff, '@@ -52,1 +51,0 @@\n-old')
})
