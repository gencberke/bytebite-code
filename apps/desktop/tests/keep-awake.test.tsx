import assert from 'node:assert/strict'
import { registerHooks } from 'node:module'
import test from 'node:test'
import { setImmediate } from 'node:timers/promises'
import { JSDOM } from 'jsdom'
import React from 'react'
import type { SessionController } from '../src/app/session-controller'
import type { Command, KeepAwakeStatus, Snapshot } from '../src/generated/contracts'

// Keep awake in the status bar (resource-usage-and-keep-awake spec, GEN-44): the cup follows the
// host's status, its menu saves the mode the host then applies, and a refusal by macOS shows as
// variant A (a warning mark, "Failed" and the reason under the menu's header).

// The real source over a scripted engine (tests/app); typed here only as far as this test uses it.
type CallArgs = { command?: Command; [name: string]: unknown }
type Engine = {
  decide: (command: Command) => string | undefined
  handlers: Map<string, (args: CallArgs) => unknown>
  hold(match: string): { release(): void }
  snapshot: Snapshot
  dispatched: Command[]
  listen?(name: string, handler: (event: { payload: unknown }) => void): () => void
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

const refusal = 'macOS refused the sleep assertion (kIOReturnNotPermitted).'

test('the cup follows the host, its menu saves the mode, and a refusal shows why while the mode stays', async () => {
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
  const { KeepAwakeReadout } = await import('../src/screens/status-bar-readouts')
  const { ScriptedEngine, openRealController } = (await import(harnessUrl)) as Harness

  // The host: its status, and the event it sends when the status changes.
  let status: KeepAwakeStatus = { revision: 1, mode: 'off', state: 'inactive' }
  const hostEvents = new Map<string, (event: { payload: unknown }) => void>()
  const engine = new ScriptedEngine()
  engine.handlers.set('read_keep_awake', () => status)
  engine.listen = (name, handler) => {
    hostEvents.set(name, handler)
    return () => hostEvents.delete(name)
  }
  let refuse: string | undefined
  engine.decide = (command) => {
    if (command.kind !== 'saveSetting' || command.setting.key !== 'general.keepAwake') return
    return refuse
  }
  const hostReport = (next: KeepAwakeStatus) =>
    React.act(async () => {
      status = next
      hostEvents.get('keep-awake-changed')?.({ payload: next })
    })

  const flush = async () => {
    for (let round = 0; round < 20; round++) await React.act(() => setImmediate())
  }
  const read = engine.hold('read_keep_awake')
  const app = await openRealController(engine)
  const { controller } = app
  const container = window.document.getElementById('root')!
  const root = createRoot(container)
  const cup = () => container.querySelector<HTMLButtonElement>('button[aria-label^="Keep computer awake"]')
  const openMenu = () =>
    React.act(async () => {
      cup()!.dispatchEvent(new window.MouseEvent('pointerdown', { bubbles: true, cancelable: true, button: 0 }))
    })
  const modes = () => [...window.document.querySelectorAll<HTMLElement>('[role="menuitemradio"]')]
  const choose = async (label: string) => {
    const item = modes().find((entry) => entry.textContent?.startsWith(label))
    assert.ok(item, `mode ${label}`)
    await React.act(async () => item.click())
    await flush()
  }
  const keepAwakeSaves = () =>
    engine.dispatched.flatMap((command) =>
      command.kind === 'saveSetting' && command.setting.key === 'general.keepAwake' ? [command.setting.value] : []
    )
  try {
    await React.act(async () => {
      root.render(
        <TooltipProvider>
          <KeepAwakeReadout controller={controller} />
        </TooltipProvider>
      )
    })
    await flush()
    assert.equal(cup(), null, 'no cup until the host says where Keep awake stands')

    read.release()
    await flush()
    assert.equal(cup()?.getAttribute('aria-label'), 'Keep computer awake, Off · Inactive', 'a fresh install is Off')

    // Agent is saved; the host applies the saved mode and reports it held while a Session works.
    await openMenu()
    assert.deepEqual(
      modes().map((item) => [item.textContent, item.getAttribute('aria-checked')]),
      [
        ['OnKeep this computer awake continuously', 'false'],
        ['AgentStay awake while an agent is working', 'false'],
        ['OffAllow normal system sleep behavior', 'true']
      ]
    )
    await choose('Agent')
    assert.deepEqual(keepAwakeSaves(), ['agent'], 'the mode goes to the settings store')
    assert.equal(
      cup()?.getAttribute('aria-label'),
      'Keep computer awake, Off · Inactive',
      'the cup shows what the host holds, not the click'
    )
    await hostReport({ revision: 2, mode: 'agent', state: 'held' })
    assert.equal(cup()?.getAttribute('aria-label'), 'Keep computer awake, Agent · Active')

    // A late answer to an earlier read never replaces a newer status.
    hostEvents.get('keep-awake-changed')?.({ payload: { revision: 1, mode: 'off', state: 'inactive' } })
    await flush()
    assert.equal(cup()?.getAttribute('aria-label'), 'Keep computer awake, Agent · Active')

    // macOS refuses: variant A, the mode stays chosen and the menu says why under its header.
    await hostReport({ revision: 3, mode: 'agent', state: 'failed', reason: refusal })
    assert.equal(cup()?.getAttribute('aria-label'), 'Keep computer awake, Agent · Failed')
    await openMenu()
    const reason = window.document.querySelector('[role="status"]')
    assert.match(reason?.textContent ?? '', /^Could not keep this computer awake/)
    assert.match(reason?.textContent ?? '', /kIOReturnNotPermitted\)\. ByteBite Code tries again when the mode/)
    assert.equal(
      modes().find((item) => item.getAttribute('aria-checked') === 'true')?.textContent?.startsWith('Agent'),
      true
    )

    // A refused save leaves the saved mode in use and says so.
    refuse = 'Settings storage is read-only.'
    await choose('Off')
    assert.deepEqual(keepAwakeSaves(), ['agent', 'off'])
    assert.equal(cup()?.getAttribute('aria-label'), 'Keep computer awake, Agent · Failed')
    assert.equal(
      controller.actionError,
      'Keep awake could not be saved. Settings storage is read-only. The last saved mode is still in use.'
    )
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
