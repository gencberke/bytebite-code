import type { FileTransferActions } from '../src/components/remote-tools/tool-actions'
import type { RemotePeer } from '../src/remote-source/peer'
import type { RemoteIoCall } from '../src/generated/contracts'
import assert from 'node:assert/strict'
import test from 'node:test'
import { JSDOM } from 'jsdom'
import type { TurnChanges } from '../src/generated/contracts'

// Radix decides at import whether layout effects run, so the document exists before the line loads.
const dom = new JSDOM('<div id="root"></div>', { url: 'http://localhost/' })
const window = dom.window
class ResizeObserverStub {
  observe() {}
  unobserve() {}
  disconnect() {}
}
const browser = [
  'navigator',
  'Node',
  'NodeFilter',
  'HTMLInputElement',
  'MutationObserver',
  'sessionStorage',
  'Element',
  'HTMLElement',
  'Event',
  'CustomEvent',
  'DOMRect',
  'getComputedStyle',
  'requestAnimationFrame',
  'cancelAnimationFrame'
] as const
const globals: Record<string, unknown> = {
  ...Object.fromEntries(browser.map((name) => [name, (window as unknown as Record<string, unknown>)[name]])),
  window,
  document: window.document,
  ResizeObserver: ResizeObserverStub,
  IS_REACT_ACT_ENVIRONMENT: true
}
const previous = Object.keys(globals).map((key) => [key, Object.getOwnPropertyDescriptor(globalThis, key)] as const)
for (const [key, value] of Object.entries(globals)) {
  Object.defineProperty(globalThis, key, { configurable: true, writable: true, value })
}
test.after(() => {
  window.close()
  for (const [key, descriptor] of previous) {
    if (descriptor) Object.defineProperty(globalThis, key, descriptor)
    else Reflect.deleteProperty(globalThis, key)
  }
})

const React = await import('react')
const { renderToStaticMarkup } = await import('react-dom/server')
const { TurnChangesLine } = await import('../src/components/session-timeline/turn-changes-line')
const { TooltipProvider } = await import('../src/components/ui/tooltip')
const { TurnFiles } = await import('../src/components/session-timeline/turn-files')
const { OpenFileContext } = await import('../src/components/session-timeline/file-reference')
const { turnChangesView, turnFilesView } = await import('../src/screens/turn-changes-mapping')

const edited = {
  status: 'measured',
  kind: 'edited',
  fileCount: 1,
  singlePath: 'a folder/[report] → draft.txt',
  additions: 42,
  deletions: 11
} as const

/** The counts describe the Turn; activating the line opens the workspace as it is now (GEN-286). */
const destination = 'Open current workspace changes'

const markup = (changes: TurnChanges | undefined) =>
  renderToStaticMarkup(
    <TooltipProvider>
      <TurnChangesLine changes={turnChangesView(changes)} onOpen={() => {}} />
    </TooltipProvider>
  )

test('Turn changes renders literal paths, grouped counts and only positive sides', () => {
  const cases: [TurnChanges, string, string][] = [
    [edited, `Edited ${edited.singlePath}+42−11`, `Edited ${edited.singlePath}, 42 added, 11 removed`],
    [
      { ...edited, kind: 'added', fileCount: 1234, singlePath: undefined, additions: 12000, deletions: 0 },
      'Created 1,234 files+12,000',
      'Created 1,234 files, 12,000 added'
    ],
    [
      { ...edited, kind: 'deleted', additions: 0 },
      `Deleted ${edited.singlePath}−11`,
      `Deleted ${edited.singlePath}, 11 removed`
    ],
    [{ ...edited, additions: 0, deletions: 0 }, `Edited ${edited.singlePath}`, `Edited ${edited.singlePath}`]
  ]
  for (const [changes, text, spoken] of cases) {
    const rendered = new JSDOM(markup(changes))
    try {
      const button = rendered.window.document.querySelector('button')
      assert.ok(button)
      assert.equal(button.textContent, text)
      assert.equal(button.getAttribute('aria-label'), `${spoken}. ${destination}`)
    } finally {
      rendered.window.close()
    }
  }
})

test('Turn changes omits the row unless a nonzero measurement is saved', () => {
  const cases: (TurnChanges | undefined)[] = [
    undefined,
    { status: 'measured', fileCount: 0, additions: 0, deletions: 0 },
    { status: 'pending' },
    { status: 'unavailable', reason: 'nonGit' },
    { status: 'ambiguous' }
  ]
  for (const changes of cases) assert.equal(markup(changes), '')
})

test('the Changes line says what it opens on keyboard focus and activates by click, Enter and Space', async () => {
  const { createRoot } = await import('react-dom/client')
  const container = window.document.getElementById('root')!
  const root = createRoot(container)
  let opened = 0
  try {
    await React.act(async () =>
      root.render(
        <TooltipProvider>
          <TurnChangesLine changes={turnChangesView(edited)} onOpen={() => opened++} />
        </TooltipProvider>
      )
    )
    const button = container.querySelector('button')!
    // The open tooltip describes its trigger.
    const tooltip = () => window.document.getElementById(button.getAttribute('aria-describedby') ?? '')?.textContent
    await React.act(async () => button.focus())
    assert.equal(tooltip(), destination, 'keyboard focus names the destination')
    await React.act(async () => button.click())
    assert.equal(opened, 1)
    for (const [key, expected] of [
      ['Enter', 2],
      [' ', 3]
    ] as const) {
      // jsdom does not perform native button keyboard activation.
      const init = { key, bubbles: true, cancelable: true }
      const down = button.dispatchEvent(new window.KeyboardEvent('keydown', init))
      const up = button.dispatchEvent(new window.KeyboardEvent('keyup', init))
      if (key === 'Enter' ? down : down && up) await React.act(async () => button.click())
      assert.equal(opened, expected)
      assert.equal(window.document.activeElement, button)
    }
  } finally {
    await React.act(async () => root.unmount())
  }
})

test('files a Turn made open by path, fold past four and leave the changes line to the rest', async () => {
  const { createRoot } = await import('react-dom/client')
  const container = window.document.createElement('div')
  window.document.body.append(container)
  const root = createRoot(container)
  const names = ['deck.pptx', 'a.pdf', 'b.xlsx', 'c.png', 'd.mp4']
  const changes: TurnChanges = {
    status: 'measured',
    fileCount: 0,
    additions: 0,
    deletions: 0,
    files: names.map((name) => ({ path: `out/${name}`, size: 2048 }))
  }
  const opened: string[] = []
  try {
    await React.act(async () =>
      root.render(
        <OpenFileContext.Provider value={{ destination: 'side-panel', open: ({ path }) => opened.push(path) }}>
          <TurnFiles files={turnFilesView(changes)} />
        </OpenFileContext.Provider>
      )
    )
    const cards = () => [...container.querySelectorAll<HTMLButtonElement>('li button')]
    assert.equal(cards().length, 4)
    assert.equal(cards()[0]!.textContent, 'deck.pptxPowerPoint · 2 KB')
    assert.equal(cards()[0]!.getAttribute('aria-label'), 'Open deck.pptx in the side panel, PowerPoint · 2 KB')
    await React.act(async () => cards()[0]!.click())
    assert.deepEqual(opened, ['out/deck.pptx'])
    const all = [...container.querySelectorAll('button')].find((button) => button.textContent === 'Show all 5 files')!
    await React.act(async () => all.click())
    assert.equal(cards().length, 5)
    assert.equal(markup(changes), '')
    assert.deepEqual(turnFilesView(edited), [], 'older records name no files')
  } finally {
    await React.act(async () => root.unmount())
    container.remove()
  }
})

test('a remote PDF offers a verified transfer without reading the file until confirmed', async () => {
  const { createRoot } = await import('react-dom/client')
  const { RemoteToolActions } = await import('../src/components/remote-tools/tool-actions')
  const container = window.document.createElement('div')
  window.document.body.append(container)
  const root = createRoot(container)
  const calls: RemoteIoCall[] = []
  const peer: RemotePeer = {
    accountId: 'account',
    hostId: 'host',
    deviceId: 'peer',
    grantId: 'pair',
    label: 'Workstation',
    online: true,
    cursor: '1',
    scopes: ['read', 'fileRead'],
    agent: async () => {
      throw Error('no messages expected')
    },
    io: async (call) => {
      calls.push(call)
      throw Error('Stopped by the scripted host.')
    }
  }
  const ref = React.createRef<FileTransferActions>()
  const opened: string[] = []
  try {
    await React.act(async () =>
      root.render(
        <TooltipProvider>
          <RemoteToolActions peer={peer} sessionId="remote" filesRef={ref} />
          <OpenFileContext.Provider
            value={{
              destination: 'side-panel',
              open: ({ path }) => opened.push(path),
              offerDownload: (path) => ref.current?.offerDownload(path)
            }}
          >
            <TurnFiles
              files={[
                { path: 'out/doc.pdf', detail: 'PDF' },
                { path: 'out/data.csv', detail: 'CSV' }
              ]}
            />
          </OpenFileContext.Provider>
        </TooltipProvider>
      )
    )
    const cards = [...container.querySelectorAll<HTMLButtonElement>('li button')]
    await React.act(async () => cards[1]!.click())
    assert.deepEqual(opened, ['out/data.csv'])
    await React.act(async () => cards[0]!.click())
    assert.deepEqual(opened, ['out/data.csv'])
    assert.deepEqual(calls, [])
    const dialog = document.querySelector('[role="dialog"]')
    assert.ok(dialog?.textContent?.includes('out/doc.pdf'))
    const download = [...dialog!.querySelectorAll('button')].find((b) => b.textContent === 'Download')
    assert.ok(download)
    await React.act(async () => download.click())
    assert.deepEqual(calls, [{ kind: 'downloadStart', sessionId: 'remote', path: 'out/doc.pdf' }])
    assert.match(dialog!.textContent ?? '', /Stopped by the scripted host/)
  } finally {
    await React.act(async () => root.unmount())
    container.remove()
  }
})
