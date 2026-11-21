import assert from 'node:assert/strict'
import { registerHooks } from 'node:module'
import test from 'node:test'
import { setImmediate } from 'node:timers/promises'
import { JSDOM } from 'jsdom'
import type { SessionController } from '../src/app/session-controller'
import type { Command } from '../src/generated/contracts'

// The real source over a scripted engine (tests/app); typed here only as far as this test uses it.
type Harness = {
  ScriptedEngine: new () => { decide: (command: Command) => string | undefined }
  openRealController(engine: unknown): Promise<{ controller: SessionController; close(): void }>
}
const harnessUrl = new URL('../../../tests/app/scripted-engine-connection.ts', import.meta.url).href

// Vite serves the provider marks' SVG files as URLs; here they are empty ones.
registerHooks({
  load(url, context, nextLoad) {
    if (url.endsWith('.svg')) return { format: 'module', source: 'export default ""', shortCircuit: true }
    return nextLoad(url, context)
  }
})

test('the open Settings screen shows a refusal when it arrives', async () => {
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
    ['HTMLFormElement', window.HTMLFormElement],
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

  const React = await import('react')
  const { createRoot } = await import('react-dom/client')
  const { SettingsScreen } = await import('../src/screens/settings-screen')
  const { ProviderUpdateRequests } = await import('../src/app/provider-update-requests')
  const { TooltipProvider } = await import('../src/components/ui/tooltip')

  const { ScriptedEngine, openRealController } = (await import(harnessUrl)) as Harness
  const engine = new ScriptedEngine()
  engine.decide = (command) =>
    command.kind === 'setProviderUpdateChecks' ? 'Update checks could not be changed.' : undefined
  const app = await openRealController(engine)
  const { controller } = app
  const updateRequests = new ProviderUpdateRequests(controller.action, controller.commandId, () =>
    controller.source.providers?.read()
  )
  const container = window.document.getElementById('root')!
  const root = createRoot(container)
  const flush = async () => {
    for (let round = 0; round < 20; round++) await React.act(() => setImmediate())
  }
  try {
    await React.act(async () => {
      root.render(
        <TooltipProvider>
          <SettingsScreen
            controller={controller}
            page="providers"
            onPageChange={() => undefined}
            onClose={() => undefined}
            updateRequests={updateRequests}
          />
        </TooltipProvider>
      )
    })
    await flush()
    assert.doesNotMatch(container.textContent ?? '', /Could not complete the action/)
    const toggle = container.querySelector<HTMLButtonElement>('[aria-label="Check for provider updates"]')
    assert.ok(toggle, 'the update-checks switch is shown')
    await React.act(async () => toggle.click())
    await flush()
    assert.equal(controller.actionError, 'Update checks could not be changed.', 'the refusal reached the controller')
    assert.match(container.textContent ?? '', /Could not complete the action/)
    assert.match(container.textContent ?? '', /Update checks could not be changed\./)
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
