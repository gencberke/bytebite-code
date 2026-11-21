import assert from 'node:assert/strict'
import test from 'node:test'
import { JSDOM } from 'jsdom'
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

test('a folded history diff formats the full diff only when Copy is used', async () => {
  const dom = new JSDOM('<div id="root"></div>', { url: 'http://localhost/' })
  const { window } = dom
  const globals = new Map<string, unknown>([
    ['window', window],
    ['document', window.document],
    ['navigator', window.navigator],
    ['Node', window.Node],
    ['Element', window.Element],
    ['HTMLElement', window.HTMLElement],
    ['CustomEvent', window.CustomEvent],
    ['MutationObserver', window.MutationObserver],
    ['getComputedStyle', window.getComputedStyle.bind(window)],
    ['IS_REACT_ACT_ENVIRONMENT', true]
  ])
  const previous = new Map<string, PropertyDescriptor | undefined>()
  for (const [name, value] of globals) {
    previous.set(name, Object.getOwnPropertyDescriptor(globalThis, name))
    Object.defineProperty(globalThis, name, { configurable: true, writable: true, value })
  }

  try {
    const React = await import('react')
    const { createRoot } = await import('react-dom/client')
    const { FileChangeCard } = await import('../src/components/session-timeline/file-change-card')
    const { TooltipProvider } = await import('../src/components/ui/tooltip')
    const { providerFileChange } = await import('../src/screens/timeline-mapping')

    const oldLine = '-' + 'old '.repeat(128)
    const newLine = '+' + 'new '.repeat(128)
    const firstHunk = Array.from({ length: 2048 }, () => `${oldLine}\n${newLine}`).join('\n')
    const secondHunk = ' unchanged\n---- literal\n++++ literal  '
    const file = providerFileChange({
      path: 'src/large-file.ts',
      change: 'update',
      diff: `--- a/src/large-file.ts\n+++ b/src/large-file.ts\n@@ -1,2048 +1,2048 @@\n${firstHunk}\n@@ -2100,2 +2100,2 @@\n${secondHunk}\n`
    })
    assert.equal(file.additions, 2049)
    assert.equal(file.deletions, 2049)
    let textReads = 0
    file.hunks = file.hunks.map((hunk) =>
      hunk.map((line) => ({
        ...line,
        get text() {
          textReads++
          return line.text
        }
      }))
    )

    const copied: string[] = []
    Object.defineProperty(window.navigator, 'clipboard', {
      value: { writeText: async (text: string) => void copied.push(text) }
    })
    const container = document.getElementById('root')!
    const root = createRoot(container)
    const render = (copyDisabled: boolean) =>
      React.act(async () =>
        root.render(
          <TooltipProvider>
            <FileChangeCard file={file} copyDisabled={copyDisabled} />
          </TooltipProvider>
        )
      )
    const copyButton = () => container.querySelector<HTMLButtonElement>('button[aria-label="Copy diff"]')!

    try {
      await render(true)
      assert.equal(copyButton().disabled, true)
      assert.equal(textReads, 0, 'stale diff text is not prepared')
      await React.act(async () => copyButton().click())
      assert.deepEqual(copied, [])

      await render(false)
      assert.equal(copyButton().disabled, false)
      assert.ok(container.querySelector('button[aria-expanded="false"]'))
      assert.equal(textReads, 0, 'folded diff text is not prepared')
      await React.act(async () => {
        copyButton().click()
        assert.equal(copied.length, 1, 'the clipboard write starts synchronously in the click handler')
      })
      assert.equal(textReads, 4099)
      assert.equal(copied[0], `${firstHunk}\n...\n${secondHunk}`)
      assert.ok(container.querySelector('button[aria-label="Copied"]'))
    } finally {
      await React.act(async () => root.unmount())
    }
  } finally {
    window.close()
    for (const [name, descriptor] of previous) {
      if (descriptor) Object.defineProperty(globalThis, name, descriptor)
      else Reflect.deleteProperty(globalThis, name)
    }
  }
})
