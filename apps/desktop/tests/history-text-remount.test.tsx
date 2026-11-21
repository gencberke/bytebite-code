import assert from 'node:assert/strict'
import test from 'node:test'
import { setImmediate } from 'node:timers/promises'
import { JSDOM } from 'jsdom'
import type { HistoryItem, HistoryTextChunk, HistoryTextRef } from '../src/generated/contracts'
import type { HistoryReader } from '../src/app-source/history-reader'

/**
 * When a Turn settles, its final message leaves the work rows for the answer slot, so React
 * mounts it again in its new place (GEN-178). The text it already shows must stay on screen:
 * no loading status in between and no second read of the whole body.
 */
test('a long message that moves to another slot keeps its text without reading it again', async () => {
  const dom = new JSDOM('<!doctype html><div id="root"></div>', { url: 'http://localhost/', pretendToBeVisual: true })
  const window = dom.window
  window.document.documentElement.dataset.motion = 'reduced'
  const globals = new Map<string, unknown>([
    ['window', window],
    ['document', window.document],
    ['navigator', window.navigator],
    ['HTMLElement', window.HTMLElement],
    ['customElements', window.customElements],
    ['MutationObserver', window.MutationObserver],
    ['getComputedStyle', window.getComputedStyle.bind(window)],
    ['requestAnimationFrame', (callback: FrameRequestCallback) => setTimeout(() => callback(0), 0)],
    ['cancelAnimationFrame', (id: number) => clearTimeout(id)],
    ['IS_REACT_ACT_ENVIRONMENT', true]
  ])
  const saved = new Map<string, PropertyDescriptor | undefined>()
  for (const [name, value] of globals) {
    saved.set(name, Object.getOwnPropertyDescriptor(globalThis, name))
    Object.defineProperty(globalThis, name, { configurable: true, writable: true, value })
  }

  const React = await import('react')
  const { createRoot } = await import('react-dom/client')
  const { HistoryMessage } = await import('../src/screens/history-messages')
  const { SessionHistoryState } = await import('../src/app/session-history-state')
  const { HistoryCacheBudget, HistoryReadPool } = await import('../src/app/history-cache-budget')

  // Longer than the inline preview, so the body is read and held by a lease.
  const body = Array.from({ length: 40 }, (_, index) => `Paragraph ${index} of the finished reply.`).join('\n\n')
  const textRef: HistoryTextRef = { id: 'answer:text', revision: 'durable:1' }
  let textReads = 0
  const reader = {
    async text(sessionId: string, ref: HistoryTextRef): Promise<HistoryTextChunk> {
      textReads++
      await setImmediate()
      return {
        epoch: 'epoch',
        sequence: 1,
        sessionId,
        textRef: ref,
        startByte: '0',
        endByte: String(body.length),
        totalBytes: String(body.length),
        text: body,
        beforeCursor: null,
        afterCursor: null,
        hasEarlier: false,
        hasLater: false
      }
    }
  } as unknown as HistoryReader
  const history = new SessionHistoryState(
    reader,
    'epoch',
    'session',
    new HistoryCacheBudget(),
    new HistoryReadPool(),
    () => {},
    () => {},
    () => {}
  )
  const item: HistoryItem = {
    id: 'answer',
    sessionId: 'session',
    turnId: 'turn',
    position: 1,
    kind: 'assistantMessage',
    completed: true,
    createdAtMs: 1,
    text: { preview: body.slice(0, 512), complete: false, byteLength: String(body.length), textRef },
    work: null
  }
  // Two different parents, like the work rows and the answer slot.
  const Turn = ({ place }: { place: 'work' | 'answer' }) => {
    const message = <HistoryMessage history={history} item={item} sequence={1} active={false} />
    return (
      <>
        <section data-place="work">{place === 'work' ? message : null}</section>
        <section data-place="answer">{place === 'answer' ? message : null}</section>
      </>
    )
  }

  const container = window.document.getElementById('root')!
  const root = createRoot(container)
  try {
    await React.act(async () => root.render(<Turn place="work" />))
    for (let round = 0; round < 10; round++) await React.act(() => setImmediate())
    const shown = (place: string) => container.querySelector(`[data-place="${place}"]`)?.textContent ?? ''
    assert.match(shown('work'), /Paragraph 39 of the finished reply\./, 'the message first shows its whole body')
    assert.equal(textReads, 1)

    const loading: string[] = []
    const observer = new window.MutationObserver((records) => {
      for (const record of records)
        for (const node of record.addedNodes)
          if (node instanceof window.HTMLElement && node.matches('[data-slot="history-content"]'))
            loading.push(node.textContent ?? '')
    })
    observer.observe(container, { childList: true, subtree: true })
    await React.act(async () => root.render(<Turn place="answer" />))
    for (let round = 0; round < 10; round++) await React.act(() => setImmediate())
    observer.disconnect()

    assert.equal(shown('work'), '')
    assert.match(shown('answer'), /Paragraph 39 of the finished reply\./, 'the moved message shows its whole body')
    assert.deepEqual(loading, [], 'the moved message never shows a loading status')
    assert.equal(textReads, 1, 'the moved message does not read its body again')
  } finally {
    await React.act(async () => root.unmount())
    history.close()
    for (const [name, descriptor] of saved) {
      if (descriptor) Object.defineProperty(globalThis, name, descriptor)
      else Reflect.deleteProperty(globalThis, name)
    }
    window.close()
  }
})
