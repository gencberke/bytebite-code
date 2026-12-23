import assert from 'node:assert/strict'
import test from 'node:test'
import { JSDOM } from 'jsdom'

test('Ask in chat follows the passage across file links and reply padding and stays on screen', async () => {
  const { window } = new JSDOM(
    `
    <main></main>
    <article data-slot="assistant-message" data-quotable>
      <p data-slot="chat-markdown">See <button data-slot="chat-file-link">file.ts</button></p>
    </article>
    <article data-slot="assistant-message" data-quotable><p data-slot="chat-markdown">Other</p></article>
    <textarea aria-label="Message"></textarea>
  `,
    { pretendToBeVisual: true }
  )
  const saved = new Map<string, PropertyDescriptor | undefined>()
  for (const name of [
    'window',
    'document',
    'navigator',
    'Element',
    'Node',
    'HTMLElement',
    'innerWidth',
    'innerHeight',
    'requestAnimationFrame',
    'cancelAnimationFrame',
    'Document',
    'DocumentFragment',
    'HTMLInputElement',
    'NodeFilter',
    'DOMRect',
    'CustomEvent',
    'MutationObserver',
    'getComputedStyle',
    'IS_REACT_ACT_ENVIRONMENT'
  ]) {
    saved.set(name, Object.getOwnPropertyDescriptor(globalThis, name))
    const value = name === 'IS_REACT_ACT_ENVIRONMENT' ? true : Reflect.get(window, name)
    Object.defineProperty(globalThis, name, { configurable: true, writable: true, value })
  }
  const React = await import('react')
  const { createRoot } = await import('react-dom/client')
  const { ReplyQuote } = await import('../src/components/session-timeline/reply-quote')
  const { TooltipProvider } = await import('../src/components/ui/tooltip')
  const root = createRoot(document.querySelector('main')!)
  const quotes: { quote: string; comment: string }[] = []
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
    await React.act(async () =>
      root.render(
        <TooltipProvider>
          <ReplyQuote
            save={(entry) => {
              quotes.push(entry)
              return true
            }}
          />
        </TooltipProvider>
      )
    )
    await release(link)
    assert.equal(quote(), null)
    for (const target of [link, article]) {
      document.querySelector('textarea')!.blur()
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
      const editor = document.querySelector<HTMLTextAreaElement>('textarea[aria-label="Quote comment"]')!
      assert.equal(document.querySelector('blockquote')?.textContent, 'See file.ts')
      assert.ok(editor)
      await React.act(async () => {
        editor.dispatchEvent(
          new window.KeyboardEvent('keydown', { key: 'Escape', bubbles: true, cancelable: true, isComposing: true })
        )
      })
      assert.ok(editor.isConnected)
      assert.equal(document.activeElement, editor)
      const enter = (init: KeyboardEventInit = {}) =>
        React.act(async () => {
          editor.dispatchEvent(
            new window.KeyboardEvent('keydown', { key: 'Enter', bubbles: true, cancelable: true, ...init })
          )
        })
      const before = quotes.length
      // The Enter that opened the editor, an input method's Enter and a new line are not submissions.
      for (const init of [{ repeat: true }, { isComposing: true }, { shiftKey: true }]) await enter(init)
      assert.equal(quotes.length, before)
      if (target === link) {
        await React.act(async () => {
          Object.getOwnPropertyDescriptor(window.HTMLTextAreaElement.prototype, 'value')!.set!.call(
            editor,
            'Check this'
          )
          editor.dispatchEvent(new window.Event('input', { bubbles: true }))
        })
      }
      if (target === link) await enter()
      else {
        const add = document.querySelector<HTMLButtonElement>('button[aria-label="Add to draft"]')!
        await React.act(async () => add.click())
      }
      await React.act(async () => {
        await new Promise((resolve) => window.setTimeout(resolve, 0))
      })
      assert.equal(document.activeElement?.getAttribute('aria-label'), 'Message')
    }
    assert.deepEqual(quotes, [
      { quote: 'See file.ts', comment: 'Check this' },
      { quote: 'See file.ts', comment: '' }
    ])
    selection.selectAllChildren(document.body)
    await release(article)
    assert.equal(quote(), null)
    const { ReviewCommentPills } = await import('../src/components/composer/review-comment-pills')
    const entry = { quote: 'long passage '.repeat(100), comment: '' }
    const pills = (editQuote?: () => boolean) =>
      React.act(async () =>
        root.render(
          <TooltipProvider>
            <ReviewCommentPills comments={[entry]} editQuote={editQuote} />
          </TooltipProvider>
        )
      )
    await pills(() => true)
    const pill = () => document.querySelector<HTMLButtonElement>('main li button')!
    assert.ok(pill().getAttribute('aria-label')!.length < 110)
    await React.act(async () => pill().click())
    assert.ok(document.querySelector('textarea[aria-label="Quote comment"]'))
    await pills()
    await pills(() => true)
    assert.ok(!document.querySelector('textarea[aria-label="Quote comment"]'))
    await pills()
    await React.act(async () => pill().click())
    assert.ok(document.querySelector('[role="dialog"]')?.textContent?.includes(entry.quote))
  } finally {
    await React.act(async () => root.unmount())
    window.close()
    for (const [name, descriptor] of saved) {
      if (descriptor) Object.defineProperty(globalThis, name, descriptor)
      else Reflect.deleteProperty(globalThis, name)
    }
  }
})
