import assert from 'node:assert/strict'
import test from 'node:test'
import { JSDOM } from 'jsdom'
import type { OpenedPage } from '../src/components/session-timeline/chat-page'

test('a linked page is read only when opened, runs isolated and is released on close', async (t) => {
  const dom = new JSDOM('<main></main>', { url: 'http://localhost/', pretendToBeVisual: true })
  const { window } = dom
  const saved = new Map<string, PropertyDescriptor | undefined>()
  for (const name of [
    'window',
    'document',
    'navigator',
    'HTMLElement',
    'HTMLInputElement',
    'Node',
    'NodeFilter',
    'Element',
    'MutationObserver',
    'CustomEvent',
    'Event',
    'DocumentFragment',
    'getComputedStyle',
    'requestAnimationFrame',
    'cancelAnimationFrame',
    'IS_REACT_ACT_ENVIRONMENT'
  ]) {
    saved.set(name, Object.getOwnPropertyDescriptor(globalThis, name))
    const value = name === 'IS_REACT_ACT_ENVIRONMENT' ? true : Reflect.get(window, name)
    Object.defineProperty(globalThis, name, { configurable: true, writable: true, value })
  }
  const React = await import('react')
  const { createRoot } = await import('react-dom/client')
  const { ChatMarkdown } = await import('../src/components/session-timeline/chat-markdown')
  const { OpenPageContext } = await import('../src/components/session-timeline/chat-page')
  const { OpenFileContext } = await import('../src/components/session-timeline/file-reference')
  const { TooltipProvider } = await import('../src/components/ui/tooltip')
  const main = document.querySelector('main')!
  const root = createRoot(main)
  t.after(async () => {
    await React.act(async () => root.unmount())
    window.close()
    for (const [name, original] of saved) {
      if (original) Object.defineProperty(globalThis, name, original)
      else Reflect.deleteProperty(globalThis, name)
    }
  })

  const reads: { path: string; answer(page: OpenedPage): void }[] = []
  const sources: string[] = []
  const read = (path: string) => new Promise<OpenedPage>((answer) => reads.push({ path, answer }))
  const render = (text: string, { enhance = true, isolates = true } = {}) =>
    React.act(async () =>
      root.render(
        <TooltipProvider>
          <OpenPageContext.Provider value={isolates ? read : undefined}>
            <OpenFileContext.Provider value={{ destination: 'side-panel', open: ({ path }) => sources.push(path) }}>
              <ChatMarkdown text={text} enhance={enhance} />
            </OpenFileContext.Provider>
          </OpenPageContext.Provider>
        </TooltipProvider>
      )
    )
  const card = () => main.querySelector('[data-slot="chat-page"]')
  const press = (label: string) =>
    React.act(async () =>
      [...card()!.querySelectorAll('button')]
        .find((button) => (button.getAttribute('aria-label') ?? button.textContent) === label)!
        .click()
    )
  const open = () => press('Open preview of my page.html')
  const answer = (page: OpenedPage) => React.act(async () => reads.at(-1)!.answer(page))
  const link = '[**Layouts**](out/my%20page.html)'

  // A reply still arriving, a page named inside a sentence, a line in its source, another kind of
  // file, a website and a window that cannot isolate pages all keep the ordinary link.
  await render(link, { enhance: false })
  assert.ok(!card())
  await render(link, { isolates: false })
  assert.ok(!card())
  for (const text of ['See ' + link, '[a](a.html:4)', '[a](a.md)', '[a](https://example.org/a.html)']) {
    await render(text)
    assert.ok(!card(), text)
  }

  await render(link)
  await press('Open source of my page.html')
  assert.deepEqual([sources, reads.length], [['out/my page.html'], 0], 'the source stays one click away')
  await press('Open out/my page.html as a page')
  await open()
  assert.deepEqual(
    reads.map(({ path }) => path),
    ['out/my page.html'],
    'a second click while reading asks for nothing more'
  )
  await answer({ kind: 'ready', url: 'page-preview://localhost/token' })
  const frame = document.querySelector<HTMLIFrameElement>('[role="dialog"] iframe')!
  assert.equal(frame.getAttribute('sandbox'), 'allow-scripts')
  assert.equal(frame.getAttribute('src'), 'page-preview://localhost/token')
  await React.act(async () => document.querySelector<HTMLElement>('[data-slot="dialog-close"]')!.click())
  assert.ok(!document.querySelector('iframe'))

  // Escape inside the frame arrives as a message, and only from the page that is open.
  await open()
  await answer({ kind: 'ready', url: 'page-preview://localhost/again' })
  const escape = (source: Window) =>
    React.act(async () =>
      window.dispatchEvent(
        new window.MessageEvent('message', { data: 'page-preview:escape', source: source as typeof window })
      )
    )
  await escape(globalThis.window)
  assert.ok(document.querySelector('iframe'))
  await escape(document.querySelector('iframe')!.contentWindow!)
  assert.ok(!document.querySelector('iframe'))

  await open()
  await answer({ kind: 'missing' })
  assert.equal(card()!.querySelector('[role="status"]')!.textContent, 'File not found')
  assert.ok(!document.querySelector('iframe'))

  // Opening a second card while the first is still read shows only the second.
  await render(link + '\n\n[Other](out/other.html)')
  await press('Open preview of my page.html')
  await React.act(async () => main.querySelector<HTMLElement>('[aria-label="Open preview of other.html"]')!.click())
  await React.act(async () => reads.at(-2)!.answer({ kind: 'ready', url: 'page-preview://localhost/first' }))
  assert.ok(!document.querySelector('iframe'))
  await answer({ kind: 'ready', url: 'page-preview://localhost/second' })
  assert.equal(document.querySelector('iframe')!.getAttribute('src'), 'page-preview://localhost/second')
  await React.act(async () => document.querySelector<HTMLElement>('[data-slot="dialog-close"]')!.click())
  await render(link)

  // Leaving the reply before the read ends opens nothing.
  await open()
  await render('Next reply')
  await answer({ kind: 'ready', url: 'page-preview://localhost/late' })
  assert.ok(!document.querySelector('iframe'))
})
