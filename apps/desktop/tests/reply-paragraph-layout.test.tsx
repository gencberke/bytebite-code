import assert from 'node:assert/strict'
import test from 'node:test'
import { setImmediate } from 'node:timers/promises'
import { JSDOM } from 'jsdom'
import { captureReplyParagraphLayout } from '../src/components/session-timeline/reply-paragraph-layout'

test('a font-size change releases settled paragraph heights even at the same width', async () => {
  const dom = new JSDOM(
    `<div id="host"><div data-slot="chat-markdown" style="font-size: 13px">${'<p>Wrapped paragraph</p>'.repeat(128)}</div></div>`
  )
  const { window } = dom
  const root = window.document.documentElement
  const host = window.document.getElementById('host')!
  const markdown = host.firstElementChild as HTMLElement
  const paragraph = markdown.firstElementChild as HTMLElement
  const bindings = {
    HTMLElement: window.HTMLElement,
    MutationObserver: window.MutationObserver,
    getComputedStyle: window.getComputedStyle.bind(window),
    CSS: { supports: () => true },
    ResizeObserver: class {
      observe() {}
      disconnect() {}
    }
  }
  const previous = new Map<string, PropertyDescriptor | undefined>()
  for (const [name, value] of Object.entries(bindings)) {
    previous.set(name, Object.getOwnPropertyDescriptor(globalThis, name))
    Object.defineProperty(globalThis, name, { configurable: true, writable: true, value })
  }
  window.HTMLElement.prototype.getBoundingClientRect = () => window.DOMRect.fromRect({ width: 500, height: 18 })
  let stop: (() => void) | undefined
  try {
    stop = captureReplyParagraphLayout(host)?.()
    assert.equal(paragraph.style.contentVisibility, 'auto')
    root.style.setProperty('--unchanged-layout-color', 'black')
    await setImmediate()
    assert.equal(paragraph.style.contentVisibility, 'auto', 'an unrelated root style preserves the height')

    markdown.style.fontSize = '18px'
    root.style.setProperty('--ui-font-size', '18px')
    await setImmediate()
    assert.equal(markdown.getBoundingClientRect().width, 500)
    assert.equal(paragraph.style.contentVisibility, '')
    assert.equal(paragraph.style.containIntrinsicBlockSize, '')
  } finally {
    stop?.()
    for (const [name, descriptor] of previous) {
      if (descriptor) Object.defineProperty(globalThis, name, descriptor)
      else Reflect.deleteProperty(globalThis, name)
    }
    window.close()
  }
})
