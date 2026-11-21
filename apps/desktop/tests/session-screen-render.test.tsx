import assert from 'node:assert/strict'
import { registerHooks } from 'node:module'
import test from 'node:test'
import { setImmediate } from 'node:timers/promises'
import { JSDOM } from 'jsdom'
import type { SessionController } from '../src/app/session-controller'
import type { EngineUpdate, SessionSummary } from '../src/generated/contracts'

// The real source over a scripted engine (tests/app); typed here only as far as this test uses it.
type Harness = {
  ScriptedEngine: new () => {
    addSession(id: string, options?: { turns?: number; summary?: Partial<SessionSummary> }): unknown
    emit(update: EngineUpdate): void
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

/**
 * A change to another Session in the sidebar re-renders the sidebar, not the open Session
 * (GEN-175). Renders are read from React's commits through the DevTools hook, so the test
 * names components, not how they subscribe.
 */
type Fiber = {
  tag: number
  type: unknown
  flags: number
  child: Fiber | null
  sibling: Fiber | null
}
const PERFORMED_WORK = 1
const FUNCTION_TAGS = new Set([0, 11, 14, 15])

test("another Session's title change renders its sidebar row, not the open Session", async () => {
  const dom = new JSDOM('<!doctype html><div id="root"></div>', { url: 'http://localhost/', pretendToBeVisual: true })
  const window = dom.window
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
  // A fiber rendered in a commit when it performed work and is not the object the last commit
  // already held (subtrees React skips keep their previous fibers, flags included).
  let previous = new Set<Fiber>()
  let renders: string[] = []
  const hook = {
    supportsFiber: true,
    isDisabled: false,
    renderers: new Map(),
    inject: () => 1,
    checkDCE() {},
    onScheduleFiberRoot() {},
    onCommitFiberUnmount() {},
    onPostCommitFiberRoot() {},
    onCommitFiberRoot(_id: number, root: { current: Fiber }) {
      const seen = new Set<Fiber>()
      const stack: Fiber[] = root.current.child ? [root.current.child] : []
      while (stack.length) {
        const fiber = stack.pop()!
        if (fiber.sibling) stack.push(fiber.sibling)
        if (fiber.child) stack.push(fiber.child)
        if (!FUNCTION_TAGS.has(fiber.tag)) continue
        seen.add(fiber)
        if (previous.has(fiber) || !(fiber.flags & PERFORMED_WORK)) continue
        const type = fiber.type as { name?: string; displayName?: string; type?: { name?: string } } | undefined
        renders.push(type?.displayName ?? type?.name ?? type?.type?.name ?? '?')
      }
      previous = seen
    }
  }
  const globals = new Map<string, unknown>([
    ['window', window],
    ['document', window.document],
    ['navigator', window.navigator],
    ['HTMLElement', window.HTMLElement],
    ['Element', window.Element],
    ['Node', window.Node],
    ['KeyboardEvent', window.KeyboardEvent],
    ['DOMRect', window.DOMRect],
    ['customElements', window.customElements],
    ['MutationObserver', window.MutationObserver],
    ['getComputedStyle', window.getComputedStyle.bind(window)],
    ['requestAnimationFrame', window.requestAnimationFrame.bind(window)],
    ['cancelAnimationFrame', window.cancelAnimationFrame.bind(window)],
    ['ResizeObserver', ResizeObserverStub],
    ['IS_REACT_ACT_ENVIRONMENT', true],
    ['__REACT_DEVTOOLS_GLOBAL_HOOK__', hook]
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

  const { ScriptedEngine, openRealController, sessionSummary } = (await import(harnessUrl)) as Harness
  const engine = new ScriptedEngine()
  engine.addSession('open', { turns: 2, summary: { title: 'Open Session' } })
  engine.addSession('other', { turns: 1, summary: { title: 'Other Session' } })
  const app = await openRealController(engine)
  const container = window.document.getElementById('root')!
  const root = createRoot(container)
  const flush = async () => {
    for (let round = 0; round < 20; round++) await React.act(() => setImmediate())
  }
  try {
    await React.act(async () => {
      root.render(
        <TooltipProvider>
          <SessionScreen controller={app.controller} />
        </TooltipProvider>
      )
    })
    await React.act(async () => {
      await app.controller.select('open')
    })
    await flush()
    assert.equal(app.controller.read().selected, 'open')
    assert.ok(container.querySelector('[data-turn-id="open-t2"]'), 'the open Session shows its latest Turn')
    assert.ok(container.querySelector('textarea[aria-label="Message"]'), 'the composer is mounted')
    assert.match(container.textContent ?? '', /Other Session/)

    renders = []
    await React.act(async () => {
      engine.emit({
        kind: 'sessionChanged',
        session: sessionSummary('other', { title: 'Renamed elsewhere', unread: true })
      })
    })
    await flush()
    assert.match(container.textContent ?? '', /Renamed elsewhere/, 'the sidebar shows the new title')
    assert.ok(renders.includes('SessionRow'), `the sidebar row renders: ${renders.join(', ')}`)
    const openSession = renders.filter((name) =>
      ['SessionScreen', 'SessionView', 'HistoryTurn', 'HistoryContent', 'WorkControlDock', 'Composer'].includes(name)
    )
    assert.deepEqual(openSession, [], "the open Session's timeline, dock and composer do not render")

    // Typing renders the composer, not the timeline or the sidebar.
    renders = []
    await React.act(async () => {
      app.controller.setDraft('A new message')
    })
    await flush()
    assert.equal(container.querySelector('textarea')?.value, 'A new message')
    assert.ok(renders.includes('Composer'), 'the composer renders the draft')
    const others = renders.filter((name) =>
      ['SessionScreen', 'SessionView', 'HistoryTurn', 'WorkControlDock', 'SessionRow'].includes(name)
    )
    assert.deepEqual(others, [], 'typing renders neither the timeline, the dock nor the sidebar')

    // The send block follows the snapshot without the whole screen rendering.
    await React.act(async () => {
      engine.emit({
        kind: 'sessionChanged',
        session: sessionSummary('open', {
          title: 'Open Session',
          continuationUnavailableReason: 'This Session can no longer continue.'
        })
      })
    })
    await flush()
    const message = container.querySelector<HTMLTextAreaElement>('textarea[aria-label="Message"]')!
    assert.equal(message.readOnly, true, 'the composer is read-only under the block the snapshot introduced')
    assert.equal(message.placeholder, 'This Session can no longer continue.')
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
