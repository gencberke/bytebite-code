import assert from 'node:assert/strict'
import test from 'node:test'
import { setImmediate } from 'node:timers/promises'
import { JSDOM } from 'jsdom'
import type { HistoryPage, HistoryWindow, TurnOverview } from '../src/generated/contracts'
import type { HistoryReader } from '../src/app-source/history-reader'

/**
 * A short Session whose loaded top edge is already in view reads older Turns by itself (GEN-159).
 * jsdom has no layout: the scroll top reads 0 (nothing to scroll) until the test declares overflow.
 */
type Script = { total: number; overflowAt?: number; before?: 'fail' | 'nothing' }

async function openSession(script: Script) {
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

  const React = await import('react')
  const { createRoot } = await import('react-dom/client')
  const { SessionView } = await import('../src/components/session-view/session-view')
  const { useSessionPaging } = await import('../src/screens/use-session-paging')
  const { SessionHistoryState } = await import('../src/app/session-history-state')
  const { HistoryCacheBudget, HistoryReadPool } = await import('../src/app/history-cache-budget')

  const reads: HistoryWindow[] = []
  let inFlight = 0,
    maxInFlight = 0
  const turn = (position: number) => ({ id: `turn-${position}`, sessionId: 'session', position }) as TurnOverview
  const page = (from: number, to: number): HistoryPage<TurnOverview> => ({
    epoch: 'epoch',
    sequence: 1,
    sessionId: 'session',
    parentId: null,
    collectionRevision: null,
    entries: Array.from({ length: to - from }, (_, index) => turn(from + index)),
    beforeCursor: `before:${from}`,
    afterCursor: `after:${to}`,
    hasOlder: from > 0,
    hasNewer: to < script.total
  })
  const reader = {
    async turns(_session: string, request: HistoryWindow) {
      reads.push(request)
      inFlight++
      maxInFlight = Math.max(maxInFlight, inFlight)
      try {
        await setImmediate()
        if (request.kind === 'latest') return page(Math.max(0, script.total - 3), script.total)
        if (request.kind !== 'before') throw new Error(`unexpected ${request.kind} read`)
        if (script.before === 'fail') throw new Error('Older history is unavailable')
        const boundary = Number(request.cursor.split(':')[1])
        if (script.before === 'nothing') return { ...page(boundary, boundary), hasOlder: true }
        return page(boundary - 1, boundary)
      } finally {
        inFlight--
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
  await history.turns.request({ kind: 'latest' })

  function Session() {
    const paging = useSessionPaging(history, { setHistoryAnchor() {} })
    return (
      <SessionView
        history={paging}
        composer={null}
        timeline={history.turns.entries().map((row) => (
          <div key={row.id} data-turn-id={row.id}>
            {row.id}
          </div>
        ))}
      />
    )
  }
  const container = window.document.getElementById('root')!
  const root = createRoot(container)
  await React.act(async () => {
    root.render(<Session />)
  })
  // Overflow, once declared, leaves the reader at the end with the top edge out of view.
  const scroller = container.querySelector<HTMLElement>('[data-slot="history-scroll"]')!
  Object.defineProperty(scroller, 'scrollTop', {
    configurable: true,
    get: () =>
      script.overflowAt !== undefined && container.querySelectorAll('[data-turn-id]').length >= script.overflowAt
        ? 400
        : 0,
    set() {}
  })
  const settle = async () => {
    for (let round = 0; round < 200; round++)
      await React.act(async () => {
        await setImmediate()
      })
  }
  await settle()
  return {
    container,
    settle,
    olderReads: () => reads.filter((read) => read.kind === 'before').length,
    turnIds: () => [...container.querySelectorAll<HTMLElement>('[data-turn-id]')].map((row) => row.dataset.turnId),
    maxInFlight: () => maxInFlight,
    close: async () => {
      await React.act(async () => root.unmount())
      history.close()
      for (const [name, descriptor] of previous) {
        if (descriptor) Object.defineProperty(globalThis, name, descriptor)
        else Reflect.deleteProperty(globalThis, name)
      }
      window.close()
    }
  }
}

test('a short Session loads its older Turns one at a time until none remain', async () => {
  const session = await openSession({ total: 6 })
  try {
    assert.deepEqual(session.turnIds(), ['turn-0', 'turn-1', 'turn-2', 'turn-3', 'turn-4', 'turn-5'])
    assert.equal(session.olderReads(), 3, 'one read per older Turn, and none past the beginning')
    assert.equal(session.maxInFlight(), 1, 'one in-flight request at a time')
    assert.equal(session.container.querySelector('[data-slot="history-edge"]') === null, true, 'no edge row')
  } finally {
    await session.close()
  }
})

test('older Turns stop loading once the view overflows', async () => {
  const session = await openSession({ total: 20, overflowAt: 5 })
  try {
    assert.deepEqual(session.turnIds(), ['turn-15', 'turn-16', 'turn-17', 'turn-18', 'turn-19'])
    assert.equal(session.olderReads(), 2)
  } finally {
    await session.close()
  }
})

test('a failed or empty older read is not repeated without the reader', async () => {
  const failed = await openSession({ total: 6, before: 'fail' })
  try {
    await failed.settle()
    assert.equal(failed.olderReads(), 1)
    const edge = failed.container.querySelector('[data-slot="history-edge"]')
    assert.match(edge?.textContent ?? '', /Older history is unavailable/)
    assert.ok(edge?.querySelector('button'), 'the local Retry remains')
  } finally {
    await failed.close()
  }
  const empty = await openSession({ total: 6, before: 'nothing' })
  try {
    await empty.settle()
    assert.equal(empty.olderReads(), 1)
    assert.deepEqual(empty.turnIds(), ['turn-3', 'turn-4', 'turn-5'])
  } finally {
    await empty.close()
  }
})
