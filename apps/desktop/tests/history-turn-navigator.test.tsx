import assert from 'node:assert/strict'
import test from 'node:test'
import { setImmediate } from 'node:timers/promises'
import { JSDOM } from 'jsdom'
import type { HistoryPage, HistoryWindow, SessionControl, TurnOverview } from '../src/generated/contracts'
import type { HistoryReader } from '../src/app-source/history-reader'

/**
 * A Turn Navigator jump reads the destination's page before it moves the view. The reader's own
 * scroll (keys, the scrollbar; no wheel) while that read is pending ends the jump: a page that
 * arrives right after the scroll, before React commits the cancelled destination, must neither
 * replace the resident Turns nor move the view. jsdom has no layout, so the scroller declares a
 * fixed overflow and its scroll top moves only by the reader or by scrollTo.
 */
test('scrolling while a Turn Navigator jump reads keeps the reader where they went', async () => {
  const dom = new JSDOM('<!doctype html><div id="root"></div>', { url: 'http://localhost/' })
  const window = dom.window
  class ResizeObserverStub {
    observe() {}
    disconnect() {}
  }
  const tops = new WeakMap<object, number>()
  const maximum = 1600
  Object.defineProperty(window.HTMLElement.prototype, 'scrollHeight', { configurable: true, get: () => 2000 })
  Object.defineProperty(window.HTMLElement.prototype, 'clientHeight', { configurable: true, get: () => 400 })
  Object.defineProperty(window.HTMLElement.prototype, 'scrollTop', {
    configurable: true,
    get() {
      return tops.get(this) ?? 0
    },
    set(value: number) {
      tops.set(this, Math.max(0, Math.min(maximum, value)))
    }
  })
  window.HTMLElement.prototype.scrollTo = function (options?: ScrollToOptions | number) {
    if (typeof options === 'object' && options.top !== undefined) this.scrollTop = options.top
  }
  const globals = new Map<string, unknown>([
    ['window', window],
    ['document', window.document],
    ['navigator', window.navigator],
    ['HTMLElement', window.HTMLElement],
    ['ResizeObserver', ResizeObserverStub],
    ['getComputedStyle', window.getComputedStyle.bind(window)],
    ['CSS', { escape: (value: string) => value.replace(/[^\w-]/g, (char) => `\\${char}`) }],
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
  const { TooltipProvider } = await import('../src/components/ui/tooltip')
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
  let release!: () => void
  const gate = new Promise<void>((resolve) => {
    release = resolve
  })
  let destinationRead = false
  const reader = {
    async turns(_session: string, request: HistoryWindow) {
      if (request.kind === 'latest') return page(total - 3, total)
      if (request.kind === 'atTurn') return page(request.position, request.position + 1)
      if (request.kind === 'around' && request.anchorId === 'turn-2') {
        destinationRead = true
        await gate
        return page(1, 4)
      }
      throw new Error(`unexpected ${request.kind} read`)
    }
  } as unknown as HistoryReader
  const control = {
    epoch: 'epoch',
    sequence: 0,
    sessionId: 'session',
    summary: { id: 'session' },
    latestTurn: turn(total - 1),
    runtimePresent: false,
    pendingRequests: []
  } as unknown as SessionControl
  const history = new SessionHistoryState(
    reader,
    'epoch',
    'session',
    new HistoryCacheBudget(),
    new HistoryReadPool(),
    () => {},
    () => {},
    () => {},
    control
  )
  await history.turns.request({ kind: 'latest' })
  let paging: ReturnType<typeof useSessionPaging>
  function Session() {
    paging = useSessionPaging(history, { setHistoryAnchor() {} })
    const rows = React.useSyncExternalStore(history.turns.subscribe, () => history.turns.version())
    return (
      <SessionView
        history={paging}
        composer={null}
        timeline={
          <div data-rows={rows}>
            {history.turns.entries().map((row) => (
              <div key={row.id} data-turn-id={row.id}>
                {row.id}
              </div>
            ))}
          </div>
        }
      />
    )
  }
  const container = window.document.getElementById('root')!
  const root = createRoot(container)
  const settle = async () => {
    for (let round = 0; round < 20; round++)
      await React.act(async () => {
        await setImmediate()
      })
  }
  const turnIds = () => [...container.querySelectorAll<HTMLElement>('[data-turn-id]')].map((row) => row.dataset.turnId)
  try {
    await React.act(async () =>
      root.render(
        <TooltipProvider>
          <Session />
        </TooltipProvider>
      )
    )
    await settle()
    const scroller = container.querySelector<HTMLElement>('[data-slot="history-scroll"]')!
    assert.deepEqual(turnIds(), ['turn-7', 'turn-8', 'turn-9'])
    assert.ok(paging!.navigator, 'the Turn Navigator is offered')
    await React.act(async () => paging!.navigator!.jump(2))
    await settle()
    assert.ok(destinationRead, 'the destination page is being read')
    // The reader scrolls without the wheel; the destination page arrives before React commits.
    await React.act(async () => {
      scroller.scrollTop = 900
      scroller.dispatchEvent(new window.Event('scroll'))
      release()
      for (let round = 0; round < 10; round++) await setImmediate()
    })
    await settle()
    assert.deepEqual(turnIds(), ['turn-7', 'turn-8', 'turn-9'], 'the resident page stays')
    assert.equal(scroller.scrollTop, 900, 'the view stays where the reader scrolled')
    assert.equal(paging!.task, undefined, 'the jump has ended')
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
