import assert from 'node:assert/strict'
import test from 'node:test'
import { setImmediate } from 'node:timers/promises'
import { JSDOM } from 'jsdom'
import type { HistoryItem, HistoryPage, HistoryWindow } from '../src/generated/contracts'
import type { HistoryReader } from '../src/app-source/history-reader'

/**
 * A reader's first small move up releases the conversation's follow (GEN-262). A live Turn's
 * nested history must not keep following after it: a later update of that history may not read
 * newer pages on the reader's behalf while they look further up.
 * jsdom has no layout: the scroller's geometry is declared, and rows measure as zero boxes.
 */
test('a small upward scroll stops nested history from reading newer pages', async () => {
  const dom = new JSDOM('<!doctype html><div id="root"></div>', { url: 'http://localhost/' })
  const window = dom.window
  class ResizeObserverStub {
    observe() {}
    disconnect() {}
  }
  window.HTMLElement.prototype.scrollTo = function () {}
  const globals = new Map<string, unknown>([
    ['window', window],
    ['document', window.document],
    ['navigator', window.navigator],
    ['HTMLElement', window.HTMLElement],
    ['ResizeObserver', ResizeObserverStub],
    ['IS_REACT_ACT_ENVIRONMENT', true]
  ])
  const previous = new Map<string, PropertyDescriptor | undefined>()
  for (const [name, value] of globals) {
    previous.set(name, Object.getOwnPropertyDescriptor(globalThis, name))
    Object.defineProperty(globalThis, name, { configurable: true, writable: true, value })
  }
  window.document.documentElement.dataset.motion = 'reduced'

  const React = await import('react')
  const { createRoot } = await import('react-dom/client')
  const { SessionView } = await import('../src/components/session-view/session-view')
  const { HistoryCollection } = await import('../src/screens/history-collection')
  const { SessionHistoryState } = await import('../src/app/session-history-state')
  const { HistoryCacheBudget, HistoryReadPool } = await import('../src/app/history-cache-budget')

  const item = (position: number) =>
    ({ id: `item-${position}`, sessionId: 'session', turnId: 'turn', position }) as HistoryItem
  // The live Turn always has more after what is loaded, as while the provider keeps writing.
  const page = (from: number, to: number): HistoryPage<HistoryItem> => ({
    epoch: 'epoch',
    sequence: 1,
    sessionId: 'session',
    parentId: 'turn',
    collectionRevision: null,
    entries: Array.from({ length: to - from }, (_, index) => item(from + index)),
    beforeCursor: `before:${from}`,
    afterCursor: `after:${to}`,
    hasOlder: from > 0,
    hasNewer: true
  })
  const newerReads: Array<() => void> = []
  const reader = {
    async items(_session: string, _turn: string, _collection: string, request: HistoryWindow) {
      await setImmediate()
      if (request.kind === 'latest') return page(0, 3)
      if (request.kind !== 'after') throw new Error(`unexpected ${request.kind} read`)
      const boundary = Number(request.cursor.split(':')[1])
      await new Promise<void>((resolve) => newerReads.push(resolve))
      return page(boundary, boundary + 2)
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
  const items = history.items('turn', 'all')

  const container = window.document.getElementById('root')!
  const root = createRoot(container)
  const settle = async () => {
    for (let round = 0; round < 20; round++)
      await React.act(async () => {
        await setImmediate()
      })
  }
  try {
    await React.act(async () => {
      root.render(
        <SessionView
          composer={null}
          timeline={
            <div data-turn-id="turn">
              <HistoryCollection page={items} first="latest">
                {(rows) => rows.map((row) => <div key={row.id}>{row.id}</div>)}
              </HistoryCollection>
            </div>
          }
        />
      )
    })
    await settle()
    assert.equal(newerReads.length, 1, 'following the end, the live Turn reads its newer page')

    const scroller = container.querySelector<HTMLElement>('[data-slot="history-scroll"]')!
    let top = 600
    Object.defineProperty(scroller, 'scrollHeight', { configurable: true, get: () => 1000 })
    Object.defineProperty(scroller, 'clientHeight', { configurable: true, get: () => 400 })
    Object.defineProperty(scroller, 'scrollTop', {
      configurable: true,
      get: () => top,
      set() {}
    })
    const scrollTo = async (next: number) => {
      top = next
      await React.act(async () => {
        scroller.dispatchEvent(new window.Event('scroll'))
      })
    }
    // The reader rests at the end, then moves up 20px: within the near-end zone, where Jump to
    // latest stays hidden, yet no longer following.
    await scrollTo(600)
    await scrollTo(580)
    assert.doesNotMatch(container.textContent ?? '', /Jump to latest/)

    // The newer page the follow had asked for arrives; the history updates under the reader.
    await React.act(async () => newerReads.shift()!())
    await settle()
    assert.deepEqual(
      items.entries().map((row) => row.id),
      ['item-0', 'item-1', 'item-2', 'item-3', 'item-4']
    )
    assert.equal(newerReads.length, 0, 'no further newer page is read while the reader is up')
    assert.equal(top, 580, 'the reader keeps their place')
  } finally {
    await React.act(async () => root.unmount())
    history.close()
    for (const [name, descriptor] of previous) {
      if (descriptor) Object.defineProperty(globalThis, name, descriptor)
      else Reflect.deleteProperty(globalThis, name)
    }
    window.close()
  }
})
