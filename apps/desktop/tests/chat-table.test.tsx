import assert from 'node:assert/strict'
import test from 'node:test'
import { JSDOM } from 'jsdom'

test('settled tables export Markdown and safe CSV, and sorting stays local to the expanded view', async (t) => {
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
  const { default: Markdown } = await import('react-markdown')
  const { default: gfm } = await import('remark-gfm')
  const { TooltipProvider } = await import('../src/components/ui/tooltip')
  const { ChatImageContext, ChatWorkspaceImage } =
    await import('../src/components/session-timeline/chat-workspace-image')
  const { CanvasTable } = await import('../src/components/session-timeline/canvas-table')
  const { ClipboardWriter } = await import('../src/components/session-timeline/copy-button')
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

  const source = [
    '| Name | Count |',
    '| :--- | ---: |',
    '| [a\\|b](https://example.org) | 10 |',
    '| =SUM(1,2) | -3 |',
    '| **"c"** | 2 |'
  ].join('\n')
  const reads: string[] = []
  const images = { subscribe: () => () => {}, read: () => undefined, load: (path: string) => reads.push(path) }
  const copies: string[] = []
  const render = (enhance: boolean, text = source) =>
    React.act(async () => {
      root.render(
        <TooltipProvider>
          <ClipboardWriter
            value={async (value) => {
              copies.push(value)
            }}
          >
            <ChatImageContext.Provider value={images}>
              <Markdown
                remarkPlugins={[gfm]}
                components={{
                  img: ({ src, alt }) => (
                    <ChatWorkspaceImage src={typeof src === 'string' ? src : undefined} alt={alt} />
                  ),
                  table: (props) => <CanvasTable {...props} enhance={enhance} />
                }}
              >
                {text}
              </Markdown>
            </ChatImageContext.Provider>
          </ClipboardWriter>
        </TooltipProvider>
      )
    })
  const click = async (area: ParentNode, label: string) => {
    const button = [...area.querySelectorAll('button')].find(
      (item) => (item.getAttribute('aria-label') ?? item.textContent) === label
    )
    assert.ok(button, label)
    await React.act(async () => button.click())
  }
  await render(false)
  assert.equal(main.querySelector('button'), null)
  await render(true)
  assert.equal(copies.length, 0)
  await click(main, 'Copy as Markdown')
  assert.equal(copies.pop(), source)
  await click(main, 'Copy as CSV')
  assert.equal(copies.pop(), '"Name","Count"\r\n"a|b","10"\r\n"\'=SUM(1,2)","-3"\r\n"""c""","2"')
  await click(main, 'Expand table')
  const dialog = document.querySelector('[role="dialog"]')!
  const counts = (area: ParentNode) => [...area.querySelectorAll('tbody td:last-child')].map((cell) => cell.textContent)
  await click(dialog, 'Sort Count ascending')
  assert.deepEqual(counts(dialog), ['-3', '2', '10'])
  assert.deepEqual(counts(main), ['10', '-3', '2'])
  assert.equal(dialog.querySelector('tbody tr:last-child a')?.getAttribute('href'), 'https://example.org')
  await click(dialog, 'Copy as CSV')
  assert.equal(copies.pop()?.split('\r\n')[1], '"\'=SUM(1,2)","-3"')
  await click(dialog, 'Sort Count descending')
  assert.deepEqual(counts(dialog), ['10', '2', '-3'])
  await click(dialog, 'Reset order')
  assert.deepEqual(counts(dialog), counts(main))
  await click(dialog, 'Close')
  assert.equal(document.querySelector('[role="dialog"]'), null)
  await render(true, '| Image |\n| --- |\n| ![logo](logo.png) |')
  await click(main, 'Expand table')
  assert.equal(document.querySelector('[role="dialog"] tbody td')?.textContent, 'logo')
  assert.deepEqual(reads, ['logo.png'])
})
