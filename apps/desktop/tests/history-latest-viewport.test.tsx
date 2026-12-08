import assert from 'node:assert/strict'
import test from 'node:test'
import { setImmediate } from 'node:timers/promises'
import { JSDOM } from 'jsdom'
import type { EngineUpdate, HistoryPage, HistoryWindow, TurnOverview } from '../src/generated/contracts'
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

/**
 * Jump to latest from older history reads the latest page. The reader may scroll up while it is
 * pending: that releases following, and the read's completion must then leave the viewport and the
 * resident Turns alone (GEN-285). A failed read moves nothing either. jsdom has no layout, so the
 * scroller declares a fixed overflow and its scroll top moves only by the reader or by scrollTo.
 */
async function openOlderHistory(latest: 'deliver' | 'fail') {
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
  const reader = {
    async turns(_session: string, request: HistoryWindow) {
      if (request.kind === 'first') return page(0, 3)
      if (request.kind !== 'latest') throw new Error(`unexpected ${request.kind} read`)
      await gate
      if (latest === 'fail') throw new Error('Newer history is unavailable')
      return page(total - 3, total)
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
  function Session() {
    const paging = useSessionPaging(history, { setHistoryAnchor() {} })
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
  await React.act(async () => root.render(<Session />))
  const scroller = container.querySelector<HTMLElement>('[data-slot="history-scroll"]')!
  const settle = async () => {
    for (let round = 0; round < 20; round++)
      await React.act(async () => {
        await setImmediate()
      })
  }
  /** The reader's own scroll: the scroller moves, then reports it. */
  const scrollTo = (top: number) =>
    React.act(async () => {
      scroller.scrollTop = top
      scroller.dispatchEvent(new window.Event('scroll'))
    })
  // The reader leaves the end, then older history becomes the resident window.
  await scrollTo(600)
  await React.act(async () => {
    await history.turns.request({ kind: 'first' })
  })
  await settle()
  return {
    container,
    scroller,
    scrollTo,
    settle,
    release,
    jump: async () => {
      const button = [...container.querySelectorAll('button')].find((row) => row.textContent === 'Jump to latest')
      assert.ok(button, 'Jump to latest is offered in older history')
      await React.act(async () => button.click())
    },
    turnIds: () => [...container.querySelectorAll<HTMLElement>('[data-turn-id]')].map((row) => row.dataset.turnId),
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

test('Jump to latest ends at the latest Turns when the reader leaves it alone', async () => {
  const session = await openOlderHistory('deliver')
  try {
    assert.deepEqual(session.turnIds(), ['turn-0', 'turn-1', 'turn-2'])
    await session.jump()
    session.release()
    await session.settle()
    assert.deepEqual(session.turnIds(), ['turn-7', 'turn-8', 'turn-9'])
    assert.equal(session.scroller.scrollTop, 1600, 'the view follows the end')
  } finally {
    await session.close()
  }
})

test('scrolling up while Jump to latest reads keeps the reader where they went', async () => {
  const session = await openOlderHistory('deliver')
  try {
    await session.jump()
    await session.scrollTo(500)
    session.release()
    await session.settle()
    assert.equal(session.scroller.scrollTop, 500, 'the completed read does not return the view to the end')
    assert.deepEqual(
      session.turnIds().slice(0, 3),
      ['turn-0', 'turn-1', 'turn-2'],
      'the Turns the reader returned to stay resident'
    )
  } finally {
    await session.close()
  }
})

test('a failed Jump to latest read leaves the reader in place', async () => {
  const session = await openOlderHistory('fail')
  try {
    const top = session.scroller.scrollTop
    await session.jump()
    await session.settle()
    assert.equal(session.scroller.scrollTop, top, 'the view waits for the read')
    session.release()
    await session.settle()
    assert.equal(session.scroller.scrollTop, top, 'a failed read moves nothing')
    assert.deepEqual(session.turnIds(), ['turn-0', 'turn-1', 'turn-2'])
    assert.match(session.container.textContent ?? '', /Newer history is unavailable/)
  } finally {
    await session.close()
  }
})

/**
 * A reader who left the end, and whose whole conversation then fits the view without their
 * moving (the dock's Request card closed after their answer), is at the latest edge again: a
 * Turn the engine starts next (a delegated task's result) arrives in view, with no Jump to latest
 * (GEN-69). jsdom has no layout, so the scroller declares its overflow and the browser's clamp.
 */
test('a Turn started after the content came to fit the view is shown', async () => {
  const dom = new JSDOM('<!doctype html><div id="root"></div>', { url: 'http://localhost/' })
  const window = dom.window
  const observers = new Set<() => void>()
  class ResizeObserverStub {
    callback: () => void
    constructor(callback: () => void) {
      this.callback = callback
    }
    observe() {
      observers.add(this.callback)
    }
    disconnect() {
      observers.delete(this.callback)
    }
  }
  const tops = new WeakMap<object, number>()
  const client = 400
  let height = 2000
  Object.defineProperty(window.HTMLElement.prototype, 'scrollHeight', { configurable: true, get: () => height })
  Object.defineProperty(window.HTMLElement.prototype, 'clientHeight', { configurable: true, get: () => client })
  Object.defineProperty(window.HTMLElement.prototype, 'scrollTop', {
    configurable: true,
    get() {
      return Math.min(tops.get(this) ?? 0, Math.max(0, height - client))
    },
    set(value: number) {
      tops.set(this, Math.max(0, Math.min(height - client, value)))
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

  const text = (id: string) => ({
    preview: id,
    complete: true,
    byteLength: String(id.length),
    textRef: { id: `text-${id}`, revision: 'r' }
  })
  const turn = (position: number) =>
    ({
      id: `turn-${position}`,
      sessionId: 'session',
      position,
      modelProvider: text(`provider-${position}`),
      modelId: text(`model-${position}`),
      runtimeMode: text(`mode-${position}`)
    }) as unknown as TurnOverview
  const page = (from: number, to: number, sequence: number): HistoryPage<TurnOverview> => ({
    epoch: 'epoch',
    sequence,
    sessionId: 'session',
    parentId: null,
    collectionRevision: null,
    entries: Array.from({ length: to - from }, (_, index) => turn(from + index)),
    beforeCursor: `before:${from}`,
    afterCursor: `after:${to}`,
    hasOlder: from > 0,
    hasNewer: false
  })
  const reader = {
    async turns(_session: string, request: HistoryWindow) {
      await setImmediate()
      if (request.kind === 'latest') return page(0, 3, 1)
      if (request.kind === 'after' && request.cursor === 'after:3') return page(3, 4, 2)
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
  function Session() {
    const paging = useSessionPaging(history, { setHistoryAnchor() {} })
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
  try {
    await React.act(async () => root.render(<Session />))
    await settle()
    const scroller = container.querySelector<HTMLElement>('[data-slot="history-scroll"]')!
    assert.equal(scroller.scrollTop, 1600, 'the open Session follows its end')
    // The reader scrolls up, away from the end.
    await React.act(async () => {
      scroller.scrollTop = 600
      scroller.dispatchEvent(new window.Event('scroll'))
    })
    // The dock shrinks: the whole conversation fits, and the browser clamps the view to it.
    height = client
    await React.act(async () => {
      for (const callback of [...observers]) callback()
    })
    await settle()
    // The engine starts a Turn of its own past the loaded end.
    await React.act(async () => {
      history.event(3, { kind: 'turnChanged', sessionId: 'session', turn: turn(3) } as EngineUpdate)
    })
    await settle()
    const ids = [...container.querySelectorAll<HTMLElement>('[data-turn-id]')].map((row) => row.dataset.turnId)
    assert.deepEqual(ids, ['turn-0', 'turn-1', 'turn-2', 'turn-3'], 'the new Turn arrives in view')
    const jump = [...container.querySelectorAll('button')].some((button) => button.textContent === 'Jump to latest')
    assert.equal(jump, false, 'nothing is left to jump to')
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
