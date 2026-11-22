import assert from 'node:assert/strict'
import test from 'node:test'
import { setImmediate } from 'node:timers/promises'
import { JSDOM } from 'jsdom'
import type { HistoryPage, HistoryWindow, TurnOverview } from '../src/generated/contracts'
import type { HistoryReader } from '../src/app-source/history-reader'
import type { HistoryViewport } from '../src/components/session-view/session-view'

/**
 * SessionView reports each distinct viewport once. A viewport reported while a latest read
 * (Jump to latest, the user's own send) owns the view must still reach the history anchor when
 * that read ends; otherwise a later resync reopens around the Turn the reader left.
 */
test('a viewport reported during a latest read becomes the anchor when the read ends', async () => {
  const dom = new JSDOM('<!doctype html><div id="root"></div>', { url: 'http://localhost/' })
  const window = dom.window
  const globals = new Map<string, unknown>([
    ['window', window],
    ['document', window.document],
    ['navigator', window.navigator],
    ['HTMLElement', window.HTMLElement],
    ['IS_REACT_ACT_ENVIRONMENT', true]
  ])
  const previous = new Map<string, PropertyDescriptor | undefined>()
  for (const [name, value] of globals) {
    previous.set(name, Object.getOwnPropertyDescriptor(globalThis, name))
    Object.defineProperty(globalThis, name, { configurable: true, writable: true, value })
  }
  const React = await import('react')
  const { createRoot } = await import('react-dom/client')
  const { useSessionPaging } = await import('../src/screens/use-session-paging')
  const { SessionHistoryState } = await import('../src/app/session-history-state')
  const { HistoryCacheBudget, HistoryReadPool } = await import('../src/app/history-cache-budget')

  const total = 10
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
    hasNewer: to < total
  })
  const reader = {
    async turns(_session: string, request: HistoryWindow) {
      await setImmediate()
      if (request.kind === 'latest') return page(total - 3, total)
      throw new Error(`unexpected ${request.kind} read`)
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

  const anchors: (string | undefined)[] = []
  const controller = { setHistoryAnchor: (turnId?: string) => void anchors.push(turnId) }
  let paging: ReturnType<typeof useSessionPaging>
  function Probe() {
    paging = useSessionPaging(history, controller)
    return null
  }
  const root = createRoot(window.document.getElementById('root')!)
  try {
    await React.act(async () => root.render(<Probe />))
    const latest = paging!.onLatest()
    const final: HistoryViewport = { visibleIds: ['turn-9'], anchorId: 'turn-9', following: true }
    paging!.onViewport(final)
    assert.deepEqual(anchors, [], 'the latest read owns the view until it ends')
    await React.act(async () => {
      await latest
    })
    assert.deepEqual(anchors, ['turn-9'], 'the held viewport is applied once the read ends')
  } finally {
    await React.act(async () => root.unmount())
    for (const [name, descriptor] of previous) {
      if (descriptor) Object.defineProperty(globalThis, name, descriptor)
      else Reflect.deleteProperty(globalThis, name)
    }
    window.close()
  }
})
