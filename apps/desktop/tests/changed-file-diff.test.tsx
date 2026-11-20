import assert from 'node:assert/strict'
import test from 'node:test'
import { parseFileChangePatch } from '../src/components/session-timeline/file-change-patch'

const path = 'entry '
const header = `diff --git a/${path} b/${path}\n`
const deleted = `${header}deleted file mode 100644\n--- a/${path}\t\n+++ /dev/null\n@@ -1,2 +0,0 @@\n-old file\n---- literal\n`
const added = `${header}new file mode 120000\n--- /dev/null\n+++ b/${path}\t\n@@ -0,0 +1 @@\n+target.txt\n\\ No newline at end of file\n`

test('a file type change retains both sections and literal patch lines', () => {
  const sections = parseFileChangePatch(deleted + added)
  assert.deepEqual(
    sections.map((file) => file.type),
    ['deleted', 'new']
  )
  assert.deepEqual(sections[0]?.deletionLines, ['old file\n', '--- literal\n'])
  assert.deepEqual(sections[1]?.additionLines, ['target.txt'])
})

test('a metadata-only deletion does not hide the new file contents', () => {
  const emptyDeletion = `${header}deleted file mode 100644\nindex e69de29..0000000\n`
  const sections = parseFileChangePatch(emptyDeletion + added)
  assert.deepEqual(
    sections.map((file) => file.additionLines),
    [['target.txt']]
  )
})

test('Git sections for a filename made of spaces still display their lines', () => {
  const sections = parseFileChangePatch((deleted + added).replaceAll(path, ' '))
  assert.deepEqual(
    sections.map((file) => file.type),
    ['deleted', 'new']
  )
})

test('workspace sections for files differing by trailing space do not share a body', () => {
  // Pierre trims whitespace from unquoted names, so these parse to the same display name.
  assert.deepEqual(parseFileChangePatch(deleted + added.replaceAll(path, 'entry')), [])
})
