import assert from 'node:assert/strict'
import test from 'node:test'
import { JSDOM } from 'jsdom'
import type { OpenedPage } from '../src/components/session-timeline/chat-page'

test('a linked page runs isolated in the reply, expands in place and is released out of view', async (t) => {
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
  // The parts of the browser jsdom leaves out: what is in view, and a modal dialog.
  let inView = (_near: boolean) => {}
  class Observer {
    constructor(notify: (entries: { isIntersecting: boolean }[]) => void) {
      inView = (near) => notify([{ isIntersecting: near }])
    }
    observe() {}
    disconnect() {}
  }
  saved.set('IntersectionObserver', undefined)
  Object.defineProperty(globalThis, 'IntersectionObserver', { configurable: true, value: Observer })
  saved.set('localStorage', Object.getOwnPropertyDescriptor(globalThis, 'localStorage'))
  Object.defineProperty(globalThis, 'localStorage', { configurable: true, value: window.localStorage })
  window.localStorage.setItem('bytebite-code.starting-pages', '["out/froze.html"]')
  Object.assign(window.HTMLDialogElement.prototype, {
    showModal(this: HTMLDialogElement) {
      this.setAttribute('open', '')
    },
    close(this: HTMLDialogElement) {
      this.removeAttribute('open')
      this.dispatchEvent(new window.Event('close'))
    }
  })
  const React = await import('react')
  const { createRoot } = await import('react-dom/client')
  const { ChatMarkdown } = await import('../src/components/session-timeline/chat-markdown')
  const { OpenPageContext, PageScopeContext } = await import('../src/components/session-timeline/chat-page')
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
  const render = (text: string, { enhance = true, isolates = true, scope = '' } = {}) =>
    React.act(async () =>
      root.render(
        <TooltipProvider>
          <OpenPageContext.Provider value={isolates ? read : undefined}>
            <OpenFileContext.Provider value={{ destination: 'side-panel', open: ({ path }) => sources.push(path) }}>
              <PageScopeContext.Provider value={scope}>
                <ChatMarkdown text={text} enhance={enhance} />
              </PageScopeContext.Provider>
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

  const near = (value: boolean) => React.act(async () => inView(value))
  const frame = () => document.querySelector('iframe')
  const starting = () => window.localStorage.getItem('bytebite-code.starting-pages')
  await render(link)
  await press('Open source of my page.html')
  assert.deepEqual([sources, reads.length], [['out/my page.html'], 0], 'nothing is read out of view')

  await near(true)
  assert.deepEqual(
    reads.map(({ path }) => path),
    ['out/my page.html']
  )
  await answer({ kind: 'ready', url: 'page-preview://localhost/token' })
  assert.equal(frame()!.getAttribute('sandbox'), 'allow-scripts')
  assert.equal(frame()!.getAttribute('src'), 'page-preview://localhost/token')
  assert.equal(starting(), '["out/froze.html","out/my page.html"]')

  // Expanding keeps the very same frame, so the page keeps what the reader did in it.
  const running = frame()
  await press('Open out/my page.html in a larger view')
  assert.ok(card()!.querySelector('dialog[open]') && frame() === running)
  assert.ok(card()!.querySelector('[role="dialog"][aria-modal="true"][data-slot="dialog-content"]'))
  await near(false)
  assert.ok(frame() === running, 'an expanded page is in view wherever its reply is')
  const escape = (source: unknown) =>
    React.act(async () =>
      window.dispatchEvent(
        new window.MessageEvent('message', { data: 'page-preview:escape', source: source as typeof window })
      )
    )
  await escape(window)
  assert.ok(card()!.querySelector('dialog[open]'), 'only the page itself can close its view')
  await near(true)
  await escape(running!.contentWindow)
  assert.ok(!card()!.querySelector('dialog[open]') && frame() === running)

  await near(false)
  assert.ok(!frame(), 'out of view releases the page')
  assert.equal(starting(), '["out/froze.html"]')
  await near(true)
  await answer({ kind: 'missing' })
  assert.equal(card()!.querySelector('[role="status"]')!.textContent, 'File not found')
  await near(false)
  await near(true)
  assert.equal(reads.length, 2)
  await press('Retry my page.html')
  assert.equal(reads.length, 3)

  await answer({ kind: 'ready', url: 'page-preview://localhost/retry' })
  const expire = (source: unknown) =>
    React.act(async () => {
      window.dispatchEvent(
        new window.MessageEvent('message', { data: 'page-preview:expired', source: source as typeof window })
      )
    })
  await expire(window)
  assert.ok(frame())
  await expire(frame()!.contentWindow)
  assert.ok(!frame())
  assert.equal(card()!.querySelector('[role="status"]')!.textContent, 'Preview unavailable')
  await press('Retry my page.html')

  // Leaving the reply before the read ends opens nothing.
  await render('Next reply')
  await answer({ kind: 'ready', url: 'page-preview://localhost/late' })
  assert.ok(!frame())

  // A page that was starting when the app last stopped waits for the reader.
  await render('[Froze](out/froze.html)')
  await near(true)
  assert.equal(reads.length, 4)
  await press('Run froze.html')
  assert.equal(reads.at(-1)!.path, 'out/froze.html')
  await near(false)
  assert.equal(starting(), '["out/froze.html"]')
  await near(true)
  await answer({ kind: 'ready', url: 'page-preview://localhost/froze' })
  await render('Next reply')
  assert.equal(starting(), '["out/froze.html"]')

  await render('[Froze](out/froze.html)', { scope: 'a' })
  await near(true)
  await press('Run froze.html')
  await answer({ kind: 'ready', url: 'page-preview://localhost/scoped' })
  assert.deepEqual(JSON.parse(starting()!), ['out/froze.html', JSON.stringify(['a', 'out/froze.html'])])
  await render('Next reply')
  assert.equal(starting(), '["out/froze.html"]')
})
