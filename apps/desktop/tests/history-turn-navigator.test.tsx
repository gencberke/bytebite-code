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
test('reader control of the Turn Navigator and paged scrollbar', async (t) => {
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

    const track = container.querySelector<HTMLElement>('[role="scrollbar"]')!
    await t.test('progress uses only indexed visible rows and survives a gap', async () => {
      scroller.getBoundingClientRect = () => new window.DOMRect(0, 0, 300, 400)
      const rows = container.querySelectorAll<HTMLElement>('[data-turn-id]')
      rows[1]!.getBoundingClientRect = () => new window.DOMRect(0, 20, 300, 100)
      rows[2]!.getBoundingClientRect = () => new window.DOMRect(0, 120, 300, 100)
      rows[2]!.dataset.turnId = 'unindexed'
      const move = () =>
        React.act(async () => {
          scroller.scrollTop -= 10
          scroller.dispatchEvent(new window.Event('scroll'))
        })
      await move()
      assert.equal(track.getAttribute('aria-valuenow'), '89')
      rows[1]!.dataset.turnId = 'also-unindexed'
      await move()
      assert.equal(track.getAttribute('aria-valuenow'), '89')
    })
    const calls: string[] = []
    await React.act(async () =>
      root.render(
        <TooltipProvider>
          <SessionView
            composer={null}
            timeline={null}
            history={{
              ...paging!,
              hasOlder: true,
              hasNewer: true,
              onLoad: () => calls.push('older'),
              onLoadNewer: () => calls.push('newer'),
              task: { position: 2, finish() {} },
              navigator: { ...paging!.navigator!, cancel: () => calls.push('cancel') }
            }}
          />
        </TooltipProvider>
      )
    )
    const bar = container.querySelector<HTMLElement>('[role="scrollbar"]')!
    const scroll = container.querySelector<HTMLElement>('[data-slot="history-scroll"]')!
    const wheel = (deltaY: number, deltaMode: number) =>
      new window.WheelEvent('wheel', { bubbles: true, deltaY, deltaMode })
    const key = (key: string) => new window.KeyboardEvent('keydown', { bubbles: true, key })
    await t.test('wheel and keys at stationary edges cancel navigation and page', async () => {
      await React.act(async () => {
        scroll.scrollTop = 0
        bar.dispatchEvent(wheel(-1, 0))
        bar.dispatchEvent(key('ArrowUp'))
        scroll.scrollTop = maximum
        bar.dispatchEvent(key('PageDown'))
        scroll.dispatchEvent(key('ArrowDown'))
      })
      assert.deepEqual(calls, ['cancel', 'older', 'cancel', 'older', 'cancel', 'newer', 'cancel', 'newer'])
    })
    await t.test('the scrollbar respects line and page wheel units', async () => {
      scroll.style.lineHeight = '20px'
      scroll.scrollTop = 500
      await React.act(async () => {
        bar.dispatchEvent(wheel(2, 1))
        bar.dispatchEvent(wheel(1, 2))
      })
      assert.equal(scroll.scrollTop, 940)
    })
    await t.test('a conversation shows its marks from the second Turn on', async () => {
      const marks = async (last: number) => {
        await React.act(async () =>
          root.render(
            <TooltipProvider>
              <SessionView
                composer={null}
                timeline={null}
                history={{ ...paging!, navigator: { ...paging!.navigator!, last } }}
              />
            </TooltipProvider>
          )
        )
        return container.querySelectorAll('[data-slot="turn-navigator"] button').length
      }
      assert.equal(await marks(0), 0)
      assert.equal(await marks(1), 2)
    })
    // Give the three resident Turns real positions relative to the moving viewport.
    // Layout can commit a height change before the browser delivers its scroll event.
    let instance = 0
    async function transcript() {
      instance++
      const render = () =>
        React.act(async () =>
          root.render(
            <TooltipProvider>
              <SessionView
                key={instance}
                composer={null}
                history={{ ...paging!, onViewport() {}, onLoad() {}, onLoadNewer() {} }}
                timeline={paging!.navigator!.entries.map(({ id }) => (
                  <div key={id} data-turn-id={id} />
                ))}
              />
            </TooltipProvider>
          )
        )
      await render()
      const element = container.querySelector<HTMLElement>('[data-slot="history-scroll"]')!
      let above = 0
      let below = 0
      element.getBoundingClientRect = () => new window.DOMRect(0, 0, 300, 400)
      Object.defineProperty(element, 'scrollHeight', { get: () => 2000 + above + below })
      container.querySelectorAll<HTMLElement>('[data-turn-id]').forEach((row, index) => {
        row.getBoundingClientRect = () => new window.DOMRect(0, above + index * 650 - element.scrollTop, 300, 650)
      })
      return {
        element,
        move: (top: number) =>
          React.act(async () => {
            element.scrollTop = top
            element.dispatchEvent(new window.Event('scroll'))
          }),
        resize: (before: number, after: number) => {
          above = before
          below = after
          return render()
        }
      }
    }
    await t.test('the mark waits out a burst and settles on the final reading position', async (t) => {
      t.mock.timers.enable({ apis: ['setTimeout'] })
      const { move, resize } = await transcript()
      const current = () => container.querySelector('[aria-current="location"]')?.getAttribute('aria-label')
      assert.match(current()!, /^Turn 10:/)
      await move(910)
      await React.act(async () => t.mock.timers.tick(80))
      await move(320)
      await resize(0, 100)
      await React.act(async () => t.mock.timers.tick(80))
      assert.match(current()!, /^Turn 10:/)
      await React.act(async () => t.mock.timers.tick(150))
      assert.match(current()!, /^Turn 8:/)
    })
    await t.test('the marks pass wheel input to the transcript without snapping to the end', async () => {
      const { move, element, resize } = await transcript()
      await move(1540)
      const mark = container.querySelector('[data-slot="turn-navigator"] button')!
      await React.act(async () => {
        mark.dispatchEvent(wheel(30, 0))
      })
      await move(element.scrollTop)
      await resize(0, 100)
      assert.equal(element.scrollTop, 1570)
    })
    await t.test('a prepend and a pending upward scroll both count', async () => {
      const { move, element, resize } = await transcript()
      await move(900)
      element.scrollTop -= 60
      await resize(300, 0)
      assert.equal(element.scrollTop, 1140)
    })
    await t.test('a reply growing below the reader cannot undo a pending downward scroll', async () => {
      const { move, element, resize } = await transcript()
      await move(900)
      element.scrollTop += 60
      await resize(0, 300)
      assert.equal(element.scrollTop, 960)
    })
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
