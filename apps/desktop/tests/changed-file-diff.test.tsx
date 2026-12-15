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

test('a file change at a Windows path is named by its file name and keeps the whole path', async () => {
  const React = await import('react')
  const { renderToStaticMarkup } = await import('react-dom/server')
  const { FileChangeCard } = await import('../src/components/session-timeline/file-change-card')
  const { OpenFileContext } = await import('../src/components/session-timeline/file-reference')
  const { TooltipProvider } = await import('../src/components/ui/tooltip')
  const { providerFileChange } = await import('../src/screens/timeline-mapping')

  const path = 'C:\\Temp\\sphyrna-C2-file\\work\\updated.txt'
  const file = providerFileChange({ path, change: 'update', diff: '@@ -1 +1 @@\n-old\n+new\n' })
  const row = (open?: () => void) => {
    const card = (
      <TooltipProvider>
        <FileChangeCard file={file} />
      </TooltipProvider>
    )
    const dom = new JSDOM(
      renderToStaticMarkup(
        open ? (
          <OpenFileContext.Provider value={{ destination: 'side-panel', open }}>{card}</OpenFileContext.Provider>
        ) : (
          card
        )
      )
    )
    try {
      const document = dom.window.document
      const card = document.querySelector('[data-slot="file-change-card"]')!
      const name = document.querySelector(open ? 'button[title^="Open "]' : 'span[title]')!
      return {
        filePath: card.getAttribute('data-file-path'),
        name: name.textContent,
        title: name.getAttribute('title'),
        showsFolder: card.textContent!.includes('sphyrna-C2-file')
      }
    } finally {
      dom.window.close()
    }
  }

  assert.deepEqual(row(), { filePath: path, name: 'updated.txt', title: path, showsFolder: false })
  assert.deepEqual(
    row(() => undefined),
    { filePath: path, name: 'updated.txt', title: `Open ${path} in the side panel`, showsFolder: false }
  )
})

test('a history diff prepares rows only for Copy or while its body is mounted', async () => {
  const dom = new JSDOM('<div id="root"></div>', { url: 'http://localhost/', pretendToBeVisual: true })
  const { window } = dom
  class LayoutObserver {
    observe() {}
    disconnect() {}
  }
  const globals = new Map<string, unknown>([
    ['window', window],
    ['document', window.document],
    ['Document', window.Document],
    ['navigator', window.navigator],
    ['Node', window.Node],
    ['Element', window.Element],
    ['HTMLElement', window.HTMLElement],
    ['CustomEvent', window.CustomEvent],
    ['MutationObserver', window.MutationObserver],
    ['ResizeObserver', LayoutObserver],
    ['IntersectionObserver', LayoutObserver],
    ['requestAnimationFrame', window.requestAnimationFrame.bind(window)],
    ['cancelAnimationFrame', window.cancelAnimationFrame.bind(window)],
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
    assert.equal('hunks' in file, false, 'an accepted provider diff keeps no projected line rows')
    const readHunks = file.readHunks
    let projections = 0
    file.readHunks = () => {
      projections++
      return readHunks()
    }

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
    const disclosure = () => container.querySelector<HTMLButtonElement>('button[aria-expanded]')!
    const body = () => container.querySelector('[data-slot="diff-lines"]')

    try {
      await render(true)
      assert.equal(copyButton().disabled, true)
      assert.equal(projections, 0, 'stale diff rows are not prepared')
      await React.act(async () => copyButton().click())
      assert.deepEqual(copied, [])

      await render(false)
      assert.equal(copyButton().disabled, false)
      assert.ok(container.querySelector('button[aria-expanded="false"]'))
      assert.equal(projections, 0, 'folded diff rows are not prepared')
      await React.act(async () => {
        copyButton().click()
        assert.equal(copied.length, 1, 'the clipboard write starts synchronously in the click handler')
      })
      assert.equal(projections, 1)
      assert.equal(copied[0], `${firstHunk}\n...\n${secondHunk}`)
      assert.ok(container.querySelector('button[aria-label="Copied"]'))

      await React.act(async () => disclosure().click())
      const opened = body()
      assert.ok(opened)
      assert.equal(projections, 2)
      await render(true)
      assert.equal(body(), opened, 'the accepted open body stays mounted during refresh')
      assert.equal(projections, 2)
      await React.act(async () => disclosure().click())
      assert.equal(body(), null)
      assert.equal(projections, 2)
      await React.act(async () => disclosure().click())
      assert.ok(body())
      assert.notEqual(body(), opened)
      assert.equal(projections, 3, 'reopening projects fresh rows after the old body unmounted')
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
