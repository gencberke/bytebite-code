import assert from 'node:assert/strict'
import { registerHooks } from 'node:module'
import test from 'node:test'
import { setImmediate } from 'node:timers/promises'
import { JSDOM } from 'jsdom'
import type { SessionController } from '../src/app/session-controller'
import type { EngineUpdate, SessionControl, SessionSummary, TurnStatus } from '../src/generated/contracts'

// The real source over a scripted engine (tests/app); typed here only as far as this test uses it.
type Harness = {
  ScriptedEngine: new () => {
    addSession(
      id: string,
      options?: { turns?: number; status?: TurnStatus; summary?: Partial<SessionSummary> }
    ): unknown
    emit(update: EngineUpdate): void
    controls: Map<string, Partial<Pick<SessionControl, 'runtimePresent'>>>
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
 * A refused write stops the Session's work, but the Turn's saved status can no longer change
 * from `working`. Once the runtime is gone the timeline must not still say the Turn works
 * (GEN-154, plan review of 9af9a72).
 */
test('a Turn whose runtime ended after saving stopped no longer shows as working', async () => {
  const dom = new JSDOM('<!doctype html><div id="root"></div>', { url: 'http://localhost/' })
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

  const { ScriptedEngine, openRealController } = (await import(harnessUrl)) as Harness
  const engine = new ScriptedEngine()
  engine.addSession('open', { turns: 1, status: 'working', summary: { title: 'Open Session' } })
  engine.controls.set('open', { runtimePresent: true })
  const app = await openRealController(engine)
  const container = window.document.getElementById('root')!
  const root = createRoot(container)
  const flush = async () => {
    for (let round = 0; round < 20; round++) await React.act(() => setImmediate())
  }
  const activity = () => container.querySelector('[data-turn-id="open-t1"] [data-slot="turn-activity-line"]')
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
    assert.match(activity()?.textContent ?? '', /Working/, 'a running Turn shows that it works')

    await React.act(async () => {
      engine.emit({
        kind: 'storageChanged',
        storage: { path: '/store', error: 'The disk refused the write.', fault: 'writeFailed' }
      })
      engine.emit({ kind: 'sessionControlChanged', sessionId: 'open', runtimePresent: false })
    })
    await flush()
    assert.match(container.textContent ?? '', /Saving stopped/i)
    // Compare text, never a DOM node: a failing assertion would try to print the whole document.
    assert.equal(activity()?.textContent ?? null, null, 'the stopped Turn no longer says it works')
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
