import assert from 'node:assert/strict'
import test from 'node:test'
import { JSDOM } from 'jsdom'

test('Quote follows the passage across file links and reply padding and stays on screen', async () => {
  const { window } = new JSDOM(`
    <main></main>
    <article data-slot="assistant-message" data-quotable>
      <p data-slot="chat-markdown">See <button data-slot="chat-file-link">file.ts</button></p>
    </article>
    <article data-slot="assistant-message" data-quotable><p data-slot="chat-markdown">Other</p></article>
    <textarea aria-label="Message"></textarea>
  `, { pretendToBeVisual: true })
  const saved = new Map<string, PropertyDescriptor | undefined>()
  for (const name of ['window', 'document', 'navigator', 'Element', 'Node', 'HTMLElement', 'innerWidth',
    'innerHeight', 'requestAnimationFrame', 'IS_REACT_ACT_ENVIRONMENT']) {
    saved.set(name, Object.getOwnPropertyDescriptor(globalThis, name))
    const value = name === 'IS_REACT_ACT_ENVIRONMENT' ? true : Reflect.get(window, name)
    Object.defineProperty(globalThis, name, { configurable: true, writable: true, value })
  }
  const React = await import('react')
  const { createRoot } = await import('react-dom/client')
  const { ReplyQuote } = await import('../src/components/session-timeline/reply-quote')
  const root = createRoot(document.querySelector('main')!)
  const quotes: string[] = []
  const article = document.querySelector('article')!
  const link = article.querySelector('button')!
  const selection = document.getSelection()!
  const quote = () => document.querySelector<HTMLButtonElement>('body > button')
  async function release(target: Element) {
    await React.act(async () => {
      target.dispatchEvent(new window.Event('pointerup', { bubbles: true }))
    })
  }
  try {
    await React.act(async () => root.render(<ReplyQuote append={(text) => quotes.push(text)} />))
    await release(link)
    assert.equal(quote(), null)
    for (const target of [link, article]) {
      const range = document.createRange()
      range.setStart(article.querySelector('p')!.firstChild!, 0)
      range.setEnd(link.firstChild!, 7)
      range.getBoundingClientRect = () => new window.DOMRect(10, -100, 300, window.innerHeight + 200)
      selection.removeAllRanges()
      selection.addRange(range)
      await release(target)
      const button = quote()
      assert.ok(button)
      const top = Number.parseFloat(button.style.top)
      assert.ok(top >= 8 && top <= window.innerHeight - 40)
      await React.act(async () => button.click())
    }
    assert.deepEqual(quotes, ['> See file.ts\n\n', '> See file.ts\n\n'])
    selection.selectAllChildren(document.body)
    await release(article)
    assert.equal(quote(), null)
  } finally {
    await React.act(async () => root.unmount())
    window.close()
    for (const [name, descriptor] of saved) {
      if (descriptor) Object.defineProperty(globalThis, name, descriptor)
      else Reflect.deleteProperty(globalThis, name)
    }
  }
})
