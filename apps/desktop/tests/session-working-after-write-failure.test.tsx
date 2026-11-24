import assert from 'node:assert/strict'
import { registerHooks } from 'node:module'
import test from 'node:test'
import { setImmediate } from 'node:timers/promises'
import { JSDOM } from 'jsdom'
import type { SessionController } from '../src/app/session-controller'
import type {
  ApprovalRequest,
  EngineUpdate,
  SessionControl,
  SessionSummary,
  Snapshot,
  TurnStatus
} from '../src/generated/contracts'

// The real source over a scripted engine (tests/app); typed here only as far as this test uses it.
type Harness = {
  ScriptedEngine: new () => {
    addSession(
      id: string,
      options?: { turns?: number; status?: TurnStatus; summary?: Partial<SessionSummary> }
    ): unknown
    emit(update: EngineUpdate): void
    resync(): void
    hold(command: string): { release(): void }
    fail(command: string, error: Error): () => void
    snapshot: Snapshot
    controls: Map<string, Partial<Pick<SessionControl, 'runtimePresent' | 'pendingRequests'>>>
  }
  openRealController(engine: unknown): Promise<{ controller: SessionController; close(): void }>
  sessionSummary(id: string, patch?: Partial<SessionSummary>): SessionSummary
}
const harnessUrl = new URL('../../../tests/app/scripted-engine-connection.ts', import.meta.url).href

// Vite serves the provider marks' SVG files as URLs; here they are empty ones.
registerHooks({
  load(url, context, nextLoad) {
    if (url.endsWith('.svg')) return { format: 'module', source: 'export default ""', shortCircuit: true }
    return nextLoad(url, context)
  }
})

test('saving stopped leaves the saved Turn readable without claiming that work or an approval is still live', async () => {
  const dom = new JSDOM('<!doctype html><div id="root"></div>', { url: 'http://localhost/' })
  const window = dom.window
  const scrollHeight = Object.getOwnPropertyDescriptor(window.Element.prototype, 'scrollHeight')!
  let heightReads = 0
  Object.defineProperty(window.Element.prototype, 'scrollHeight', {
    ...scrollHeight,
    get: function (this: Element) {
      if (this.getAttribute('data-slot') === 'history-scroll') heightReads++
      return scrollHeight.get!.call(this)
    }
  })
  class ResizeObserverStub {
    observe() {}
    unobserve() {}
    disconnect() {}
  }
  window.HTMLElement.prototype.scrollTo = function () {}
  window.HTMLElement.prototype.scrollIntoView = function () {}
  window.matchMedia = ((query: string) => ({
    matches: false,
    media: query,
    addEventListener() {},
    removeEventListener() {},
    addListener() {},
    removeListener() {}
  })) as unknown as typeof window.matchMedia
  window.document.documentElement.dataset.motion = 'reduced'
  const globals = new Map<string, unknown>([
    ['window', window],
    ['document', window.document],
    ['navigator', window.navigator],
    ['HTMLElement', window.HTMLElement],
    ['HTMLButtonElement', window.HTMLButtonElement],
    ['Element', window.Element],
    ['Node', window.Node],
    ['KeyboardEvent', window.KeyboardEvent],
    ['DOMRect', window.DOMRect],
    ['customElements', window.customElements],
    ['MutationObserver', window.MutationObserver],
    ['getComputedStyle', window.getComputedStyle.bind(window)],
    // A working Turn animates; frames that never come keep that animation from looping here.
    ['requestAnimationFrame', () => 0],
    ['cancelAnimationFrame', () => {}],
    ['ResizeObserver', ResizeObserverStub],
    ['IS_REACT_ACT_ENVIRONMENT', true]
  ])
  const saved = new Map<string, PropertyDescriptor | undefined>()
  for (const [name, value] of globals) {
    saved.set(name, Object.getOwnPropertyDescriptor(globalThis, name))
    Object.defineProperty(globalThis, name, { configurable: true, writable: true, value })
  }

  const React = await import('react')
  const { createRoot } = await import('react-dom/client')
  const { SessionScreen } = await import('../src/screens/session-screen')
  const { TooltipProvider } = await import('../src/components/ui/tooltip')
  const { PresentationClock } = await import('../src/lib/presentation-clock')

  const { ScriptedEngine, openRealController } = (await import(harnessUrl)) as Harness
  const engine = new ScriptedEngine()
  engine.addSession('open', { turns: 1, status: 'working', summary: { title: 'Open Session' } })
  engine.addSession('other', { turns: 1, status: 'working', summary: { title: 'Other Session' } })
  engine.addSession('saved', { turns: 3, status: 'completed', summary: { title: 'Saved Session' } })
  engine.controls.set('other', { runtimePresent: true })
  const approval: ApprovalRequest = {
    id: 'approval-1',
    turnId: 'open-t1',
    providerReference: 'request-1',
    itemId: null,
    title: 'Permission to run',
    subject: 'Read the test result',
    isCommand: false,
    reason: '',
    scope: '',
    details: '',
    options: [{ id: 'once', label: 'Run once', detail: '' }],
    status: 'pending',
    selectedOption: null,
    responseSubmitted: false,
    uncertain: false,
    question: null
  }
  engine.controls.set('open', { runtimePresent: true, pendingRequests: [approval] })
  const app = await openRealController(engine)
  const container = window.document.getElementById('root')!
  const root = createRoot(container)
  const flush = async () => {
    for (let round = 0; round < 20; round++) await React.act(() => setImmediate())
  }
  let now = 10_001
  const subscribers = new Set<() => void>()
  const clock = {
    now: () => now,
    subscribe(listener: () => void) {
      subscribers.add(listener)
      return () => {
        subscribers.delete(listener)
      }
    }
  }
  const turn = () => container.querySelector('[data-turn-id="open-t1"]')!
  const bar = () => turn().querySelector('[data-slot="turn-line"]')!
  const tick = (elapsed: number) =>
    React.act(async () => {
      now += elapsed
      for (const subscriber of subscribers) subscriber()
    })
  try {
    await React.act(async () => {
      root.render(
        <TooltipProvider>
          <PresentationClock.Provider value={clock}>
            <SessionScreen controller={app.controller} />
          </PresentationClock.Provider>
        </TooltipProvider>
      )
    })
    await React.act(async () => {
      await app.controller.select('open')
    })
    await flush()
    assert.match(turn().textContent ?? '', /Awaiting approval:.*Read the test result/)
    assert.match(bar().textContent ?? '', /Working for 10s/)
    assert.ok(container.querySelector('[aria-label="Approval request"]'))
    const activeHeightReads = heightReads
    await tick(1000)
    assert.match(bar().textContent ?? '', /Working for 11s/)
    assert.equal(heightReads, activeHeightReads, 'the changing Turn duration leaves transcript geometry alone')

    await React.act(async () => {
      const storage = { path: '/store', error: 'The disk refused the write.', fault: 'writeFailed' } as const
      engine.snapshot = { ...engine.snapshot, storage }
      engine.controls.set('open', { runtimePresent: false })
      engine.emit({ kind: 'storageChanged', storage })
      engine.emit({ kind: 'sessionControlChanged', sessionId: 'open', runtimePresent: false })
    })
    await flush()
    assert.match(container.textContent ?? '', /Saving stopped/i)
    assert.equal(Boolean(container.querySelector('[aria-label="Approval request"]')), false)
    assert.doesNotMatch(turn().textContent ?? '', /Awaiting approval/)
    assert.equal(Boolean(turn().querySelector('[data-slot="turn-activity-line"]')), false)
    assert.equal(turn().getAttribute('data-turn-status'), 'working')
    assert.equal(bar().textContent, 'Working')
    assert.equal(Boolean(bar().querySelector('.text-breathe')), false)

    const frozenHeightReads = heightReads
    await tick(60_000)
    assert.equal(bar().textContent, 'Working')
    assert.equal(heightReads, frozenHeightReads, 'a frozen transcript does not measure scrolling on ticks')

    const reconnect = engine.hold('connect')
    const stopFailing = engine.fail('connect', new Error('Reconnect failed'))
    try {
      await React.act(async () => engine.resync())
      await flush()
      assert.equal(bar().textContent, 'Working', 'the saved bar stays static during reconnect')
      assert.equal(turn().querySelector('[data-slot="turn-activity-line"]'), null)

      await React.act(async () => reconnect.release())
      await flush()
      assert.match(container.textContent ?? '', /Reconnect failed/)
      assert.equal(bar().textContent, 'Working', 'the saved bar stays static after reconnect fails')
      assert.equal(turn().querySelector('[data-slot="turn-activity-line"]'), null)
    } finally {
      reconnect.release()
      stopFailing()
    }

    await React.act(async () => engine.resync())
    await flush()
    assert.equal(bar().textContent, 'Working', 'a refreshed control still reports that the runtime is gone')
    assert.equal(turn().querySelector('[data-slot="turn-activity-line"]'), null)

    await React.act(async () => app.controller.select('other'))
    await flush()
    assert.ok(container.querySelector('[data-turn-id="other-t1"] [data-slot="turn-activity-line"]'))

    await React.act(async () => app.controller.select('open'))
    await flush()
    assert.equal(bar().textContent, 'Working')

    await React.act(async () => {
      engine.snapshot = { ...engine.snapshot, epoch: 'epoch-2', storage: null }
      engine.controls.set('open', { runtimePresent: true })
      engine.resync()
    })
    await flush()
    assert.doesNotMatch(container.textContent ?? '', /Saving stopped/i)
    assert.match(bar().textContent ?? '', /Working for /)
    assert.ok(turn().querySelector('[data-slot="turn-activity-line"]'))
    await React.act(async () => app.controller.select('saved'))
    await flush()
    assert.match(
      container.querySelector('[data-turn-id="saved-t1"] [data-slot="turn-line"]')?.textContent ?? '',
      /Worked for 0s/
    )
    const savedHeightReads = heightReads
    for (let second = 0; second < 5; second++) await tick(1000)
    assert.equal(heightReads, savedHeightReads, 'settled history does no transcript layout work across five ticks')
  } finally {
    await React.act(async () => root.unmount())
    app.close()
    for (const [name, descriptor] of saved) {
      if (descriptor) Object.defineProperty(globalThis, name, descriptor)
      else Reflect.deleteProperty(globalThis, name)
    }
    window.close()
  }
})
