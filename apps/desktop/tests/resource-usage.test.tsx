import assert from 'node:assert/strict'
import { registerHooks } from 'node:module'
import test from 'node:test'
import { setImmediate } from 'node:timers/promises'
import { JSDOM } from 'jsdom'
import React from 'react'
import type { SessionController } from '../src/app/session-controller'
import type {
  Command,
  EngineUpdate,
  ResourceUsageRow,
  ResourceUsageSample,
  SessionSummary,
  Snapshot
} from '../src/generated/contracts'

// The resource readout in the status bar (resource-usage-and-keep-awake spec, GEN-44): it asks the
// engine to sample only while its popover or tooltip shows and the window is visible, and shows
// each sample as the owner's variant A draws it.

// The real source over a scripted engine (tests/app); typed here only as far as this test uses it.
type Engine = {
  snapshot: Snapshot
  dispatched: Command[]
  addSession(id: string, options?: { summary?: Partial<SessionSummary> }): SessionSummary
  emit(update: EngineUpdate): void
}
type Harness = {
  ScriptedEngine: new () => Engine
  openRealController(engine: Engine): Promise<{ controller: SessionController; close(): void }>
}
const harnessUrl = new URL('../../../tests/app/scripted-engine-connection.ts', import.meta.url).href

registerHooks({
  load(url, context, nextLoad) {
    if (url.endsWith('.svg')) return { format: 'module', source: 'export default ""', shortCircuit: true }
    return nextLoad(url, context)
  }
})

const MB = 1024 * 1024
const row = (patch: Partial<ResourceUsageRow>): ResourceUsageRow => ({
  providerInstance: 'claude',
  provider: 'Claude',
  shared: false,
  sessions: [{ sessionId: 'design', title: 'Design reference HTML' }],
  figures: { cpuPercent: null, memoryBytes: 388 * MB },
  ...patch
})
const sample = (patch: Partial<ResourceUsageSample>): ResourceUsageSample => ({
  generation: 1,
  sequence: 1,
  sampledAtMs: 0,
  total: { cpuPercent: null, memoryBytes: 1.2 * 1024 * MB },
  rows: [row({})],
  coverage: { kind: 'complete' },
  windowCounted: true,
  ...patch
})

test('the readout samples only while shown, follows each sample and opens a Session from its row', async () => {
  const dom = new JSDOM('<!doctype html><div id="root"></div>', { url: 'http://localhost/', pretendToBeVisual: true })
  const window = dom.window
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
  let hidden = false
  Object.defineProperty(window.document, 'hidden', { configurable: true, get: () => hidden })
  const globals = new Map<string, unknown>([
    ['window', window],
    ['document', window.document],
    ['navigator', window.navigator],
    ['HTMLElement', window.HTMLElement],
    ['HTMLButtonElement', window.HTMLButtonElement],
    ['HTMLInputElement', window.HTMLInputElement],
    ['SVGElement', window.SVGElement],
    ['Document', window.Document],
    ['DocumentFragment', window.DocumentFragment],
    ['ShadowRoot', window.ShadowRoot],
    ['NodeFilter', window.NodeFilter],
    ['CustomEvent', window.CustomEvent],
    ['Element', window.Element],
    ['Node', window.Node],
    ['Event', window.Event],
    ['MouseEvent', window.MouseEvent],
    ['PointerEvent', window.MouseEvent],
    ['KeyboardEvent', window.KeyboardEvent],
    ['FocusEvent', window.FocusEvent],
    ['DOMRect', window.DOMRect],
    ['MutationObserver', window.MutationObserver],
    ['getComputedStyle', window.getComputedStyle.bind(window)],
    ['requestAnimationFrame', window.requestAnimationFrame.bind(window)],
    ['cancelAnimationFrame', window.cancelAnimationFrame.bind(window)],
    [
      'ResizeObserver',
      class {
        observe() {}
        unobserve() {}
        disconnect() {}
      }
    ],
    ['IS_REACT_ACT_ENVIRONMENT', true]
  ])
  const saved = new Map<string, PropertyDescriptor | undefined>()
  for (const [name, value] of globals) {
    saved.set(name, Object.getOwnPropertyDescriptor(globalThis, name))
    Object.defineProperty(globalThis, name, { configurable: true, writable: true, value })
  }
  const { createRoot } = await import('react-dom/client')
  const { TooltipProvider } = await import('../src/components/ui/tooltip')
  const { ResourceUsageReadout } = await import('../src/screens/status-bar-readouts')
  const { ScriptedEngine, openRealController } = (await import(harnessUrl)) as Harness

  const engine = new ScriptedEngine()
  engine.addSession('design', { summary: { title: 'Design reference HTML', provider: 'Claude' } })
  const flush = async () => {
    for (let round = 0; round < 20; round++) await React.act(() => setImmediate())
  }
  const app = await openRealController(engine)
  const { controller } = app
  const container = window.document.getElementById('root')!
  const root = createRoot(container)
  const icon = () => container.querySelector<HTMLButtonElement>('button[aria-label^="Resource usage"]')!
  const popover = () => window.document.querySelector<HTMLElement>('[data-slot="popover-content"]')
  const text = () => popover()?.textContent ?? ''
  const watches = () =>
    engine.dispatched.flatMap((command) => (command.kind === 'watchResourceUsage' ? [command.watching] : []))
  const toggle = () =>
    React.act(async () => {
      icon().dispatchEvent(new window.MouseEvent('pointerdown', { bubbles: true, cancelable: true, button: 0 }))
      icon().click()
    })
  const publish = (value: ResourceUsageSample) =>
    React.act(async () => engine.emit({ kind: 'resourceUsageChanged', sample: value }))
  try {
    await React.act(async () => {
      root.render(
        <TooltipProvider>
          <ResourceUsageReadout controller={controller} />
        </TooltipProvider>
      )
    })
    await flush()
    assert.equal(icon().getAttribute('aria-label'), 'Resource usage', 'the icon is there to be opened')
    assert.deepEqual(watches(), [], 'nothing samples while nothing shows the figures')

    await toggle()
    await flush()
    assert.ok(popover(), 'the popover opens')
    assert.deepEqual(watches(), [true], 'opening it starts sampling')

    // The first sample: memory now, CPU as a dash until the next reading, never 0%.
    await publish(sample({}))
    assert.match(text(), /^Resources1\.2 GB/)
    assert.match(text(), /Design reference HTML—CPU not measured yet388 MB/)
    assert.match(text(), /CPU shows after the next reading\./)
    assert.equal(icon().getAttribute('aria-label'), 'Resource usage: memory 1.2 GB, CPU not measured yet')

    // The second sample has CPU; one from an earlier generation or out of order changes nothing.
    await publish(
      sample({
        sequence: 2,
        total: { cpuPercent: 14.2, memoryBytes: 1.2 * 1024 * MB },
        rows: [row({ figures: { cpuPercent: 4.4, memoryBytes: 388 * MB } })]
      })
    )
    assert.match(text(), /^ResourcesCPU 14% · 1\.2 GB/)
    assert.match(text(), /Design reference HTML4%388 MB/)
    await publish(sample({ sequence: 1 }))
    await publish(sample({ generation: 0, sequence: 9 }))
    assert.match(text(), /^ResourcesCPU 14% · 1\.2 GB/, 'a late sample never replaces a newer one')

    // A shared runtime names its Sessions and opens nothing; partial and uncounted-window notes.
    await publish(
      sample({
        sequence: 3,
        total: { cpuPercent: 22, memoryBytes: 1.9 * 1024 * MB },
        rows: [
          row({ figures: { cpuPercent: 4, memoryBytes: 388 * MB } }),
          row({
            providerInstance: 'default',
            provider: 'Codex',
            shared: true,
            sessions: [
              { sessionId: 'engine-ipc', title: 'Engine IPC sketch' },
              { sessionId: 'api-cleanup', title: 'API cleanup' }
            ],
            figures: { cpuPercent: 17, memoryBytes: 934 * MB }
          })
        ],
        coverage: { kind: 'partial', unread: 2 },
        windowCounted: false
      })
    )
    assert.match(text(), /Codex runtimeEngine IPC sketch, API cleanup17%934 MB/)
    assert.equal(
      [...popover()!.querySelectorAll('button')].filter((button) => /Codex runtime/.test(button.textContent ?? ''))
        .length,
      0,
      'the shared runtime row is not a button'
    )
    assert.match(text(), /2 processes could not be read, so these figures may be low\./)
    assert.match(text(), /This window's own processes are not counted\./)

    // A failed pass replaces the rows; earlier figures are not shown as current.
    await publish(sample({ sequence: 4, total: null, rows: [], error: 'The process list could not be read: refused' }))
    assert.match(
      text(),
      /Could not read resource use\. Trying again shortly\.The process list could not be read: refused/
    )
    assert.doesNotMatch(text(), /CPU 22%|Design reference HTML/)
    assert.equal(icon().getAttribute('aria-label'), 'Resource usage could not be read')

    // Hiding the window stops sampling while the popover stays open; showing it starts again.
    hidden = true
    await React.act(async () => window.document.dispatchEvent(new window.Event('visibilitychange')))
    hidden = false
    await React.act(async () => window.document.dispatchEvent(new window.Event('visibilitychange')))
    assert.deepEqual(watches(), [true, false, true])

    // A Session's row opens it and closes the popover, which stops sampling.
    await publish(sample({ generation: 2, sequence: 1 }))
    const design = [...popover()!.querySelectorAll('button')].find((button) =>
      button.textContent?.includes('Design reference HTML')
    )
    assert.ok(design, 'the Session row is a button')
    await React.act(async () => design.click())
    await flush()
    assert.equal(controller.read().selected, 'design', 'the row opened its Session')
    assert.equal(popover(), null)
    assert.deepEqual(watches(), [true, false, true, false], 'closing stops sampling')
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
