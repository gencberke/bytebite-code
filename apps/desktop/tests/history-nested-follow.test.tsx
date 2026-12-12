import assert from 'node:assert/strict'
import test, { type TestContext } from 'node:test'
import { setImmediate } from 'node:timers/promises'
import { JSDOM } from 'jsdom'
import type { HistoryItem, HistoryPage, HistoryWindow } from '../src/generated/contracts'
import type { HistoryReader } from '../src/app-source/history-reader'

const item = (position: number) =>
  ({ id: `item-${position}`, sessionId: 'session', turnId: 'turn', position }) as HistoryItem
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

async function nestedView(t: TestContext, read: (window: HistoryWindow) => Promise<HistoryPage<HistoryItem>>) {
  const dom = new JSDOM('<!doctype html><div id="root"></div>', { url: 'http://localhost/' })
  const window = dom.window
  const observers = new Set<() => void>()
  class ResizeObserverStub {
    constructor(private readonly notify: () => void) {}
    observe() {
      observers.add(this.notify)
    }
    disconnect() {
      observers.delete(this.notify)
    }
  }
  const resize = () => {
    for (const notify of [...observers]) notify()
  }
  window.HTMLElement.prototype.scrollTo = function () {}
  const globals = new Map<string, unknown>([
    ['window', window],
    ['document', window.document],
    ['navigator', window.navigator],
    ['HTMLElement', window.HTMLElement],
    ['DOMRect', window.DOMRect],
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

  const reader = { items: (_session, _turn, _collection, request) => read(request) } as HistoryReader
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
  t.after(async () => {
    await React.act(async () => root.unmount())
    history.close()
    for (const [name, descriptor] of previous) {
      if (descriptor) Object.defineProperty(globalThis, name, descriptor)
      else Reflect.deleteProperty(globalThis, name)
    }
    window.close()
  })
  return { React, SessionView, HistoryCollection, root, container, window, items, settle, resize }
}

/**
 * A reader's first small move up releases the conversation's follow (GEN-262). A live Turn's
 * nested history must not keep following after it: a later update of that history may not read
 * newer pages on the reader's behalf while they look further up.
 * jsdom has no layout: the scroller's geometry is declared, and rows measure as zero boxes.
 */
test('a small upward scroll stops nested history from reading newer pages', async (t) => {
  const newerReads: Array<() => void> = []
  const { React, SessionView, HistoryCollection, root, container, window, items, settle } = await nestedView(
    t,
    async (request) => {
      await setImmediate()
      if (request.kind === 'latest') return page(0, 3)
      if (request.kind !== 'after') throw new Error(`unexpected ${request.kind} read`)
      const boundary = Number(request.cursor.split(':')[1])
      await new Promise<void>((resolve) => newerReads.push(resolve))
      return page(boundary, boundary + 2)
    }
  )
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
})

async function earlierRead(t: TestContext) {
  let release!: () => void
  let fail!: () => void
  const { React, SessionView, HistoryCollection, root, container, window, items, settle, resize } = await nestedView(
    t,
    async (request) => {
      if (request.kind === 'latest') return { ...page(3, 8), hasNewer: false }
      assert.equal(request.kind, 'before')
      await new Promise<void>((resolve, reject) => {
        release = resolve
        fail = () => reject(new Error('Temporarily busy'))
      })
      return page(0, 3)
    }
  )
  await items.request({ kind: 'latest' })
  // jsdom has no layout. Rows stack immediately below a message that can grow.
  let messageHeight = 640
  const scroller = () => container.querySelector<HTMLElement>('[data-slot="history-scroll"]')!
  const row = (position: number) => container.querySelector<HTMLElement>(`[data-history-entry="item-${position}"]`)
  const rect = (top: number, height: number) => window.DOMRect.fromRect({ y: top, height, width: 640 })
  window.HTMLElement.prototype.getBoundingClientRect = function () {
    const y = messageHeight - (scroller()?.scrollTop ?? 0)
    if (this.dataset.slot === 'history-scroll') return rect(0, 400)
    if (this.dataset.turnId) return rect(y - messageHeight, messageHeight + 1860)
    if (this.dataset.itemId === 'message') return rect(y - messageHeight, messageHeight)
    if (this.dataset.historyEntry) {
      const index = [...container.querySelectorAll('[data-history-entry]')].indexOf(this)
      return rect(y + 180 * index + (container.querySelector('[data-slot="history-content"]') ? 30 : 0), 180)
    }
    return rect(y, 1)
  }
  await React.act(async () => {
    root.render(
      <SessionView
        composer={null}
        timeline={
          <div data-turn-id="turn">
            <div data-item-id="message">Message</div>
            <HistoryCollection page={items} first="latest">
              {(rows) =>
                rows.map(({ id }) => (
                  <div key={id} data-item-id={id} data-history-entry={id}>
                    {id}
                  </div>
                ))
              }
            </HistoryCollection>
          </div>
        }
      />
    )
  })
  const scroll = scroller()
  Object.defineProperties(scroll, {
    scrollHeight: { get: () => messageHeight + items.entries().length * 180 },
    clientHeight: { value: 400 }
  })
  const move = (top: number) =>
    React.act(async () => {
      scroll.scrollTop = top
      scroll.dispatchEvent(new window.Event('scroll'))
      await setImmediate()
    })
  await move(1140)
  await move(540)
  await settle()
  assert.ok(release)
  assert.equal(row(3)?.getBoundingClientRect().top, 100, 'the loading row also preserves the first file')
  return {
    scroll,
    move,
    row,
    async grow(by: number) {
      messageHeight += by
      await React.act(async () => resize())
      await settle()
    },
    async retry() {
      await React.act(async () => fail())
      await settle()
      const retry = container.querySelector<HTMLButtonElement>('[data-slot="history-content"] button')!
      assert.ok(retry, 'a failed edge waits for Retry instead of launching another read')
      assert.equal(retry.textContent, 'Retry')
      await React.act(async () => retry.click())
      await settle()
    },
    async finish() {
      await React.act(async () => release())
      await settle()
      assert.ok(row(2), 'the earlier page arrived')
    }
  }
}

test('loading earlier entries below a visible message keeps the first file at its reading position', async (t) => {
  const { scroll, move, row, finish } = await earlierRead(t)
  await move(scroll.scrollTop - 10)
  await finish()
  assert.equal(
    row(3)?.getBoundingClientRect().top,
    110,
    'preserves the latest reader offset through page and loading-row removal'
  )
})

test('a message can grow independently while the earlier files are still loading', async (t) => {
  const { scroll, grow, row, finish } = await earlierRead(t)
  const before = scroll.scrollTop
  await grow(80)
  assert.equal(scroll.scrollTop, before, 'keep the visible message at the top during an unrelated resize')
  assert.equal(row(3)?.getBoundingClientRect().top, 180)
  await finish()
  assert.equal(row(3)?.getBoundingClientRect().top, 180, 'use the new file position when its page arrives')
})

test('retrying the older read keeps the first visible file below the error in place', async (t) => {
  const { row, retry, finish } = await earlierRead(t)
  await retry()
  await finish()
  assert.equal(row(3)?.getBoundingClientRect().top, 100)
})

test('a downward move before the scroll event takes priority over the incoming older page', async (t) => {
  const { scroll, finish } = await earlierRead(t)
  const destination = scroll.scrollTop + 14
  scroll.scrollTop = destination
  await finish()
  assert.equal(scroll.scrollTop, destination)
})
