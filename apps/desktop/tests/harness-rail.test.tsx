import assert from 'node:assert/strict'
import { registerHooks } from 'node:module'
import test from 'node:test'
import { JSDOM } from 'jsdom'

// Vite serves the provider marks' SVG files as URLs; here they are empty ones.
registerHooks({
  load(url, context, nextLoad) {
    if (url.endsWith('.svg')) return { format: 'module', source: 'export default ""', shortCircuit: true }
    return nextLoad(url, context)
  }
})

test('choosing an unavailable harness in the model picker shows why, without switching to it', async () => {
  const dom = new JSDOM('<!doctype html><div id="root"></div>', { url: 'http://localhost/', pretendToBeVisual: true })
  const window = dom.window
  window.HTMLElement.prototype.scrollTo = function () {}
  window.HTMLElement.prototype.scrollIntoView = function () {}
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
  const { ModelOptionsPicker } = await import('../src/components/composer/model-options-picker')
  const { TooltipProvider } = await import('../src/components/ui/tooltip')
  const claude = { name: 'Claude Code', mark: 'claude' as const }
  const codex = { name: 'Codex', mark: 'codex' as const }
  const reason = 'Not signed in. Sign in with the Codex CLI, then try again.'
  const switched: string[] = []
  const root = createRoot(document.getElementById('root')!)

  const render = (unavailableReason?: string) =>
    React.act(async () =>
      root.render(
        <TooltipProvider>
          <ModelOptionsPicker
            provider={claude}
            harness={{
              instances: [
                { id: 'claude', provider: claude },
                { id: 'codex', provider: codex, unavailableReason }
              ],
              instanceId: 'claude',
              onChange: (id) => switched.push(id)
            }}
            models={[{ id: 'opus', label: 'Opus 5.5' }]}
            modelId="opus"
            options={[]}
            onModelChange={() => {}}
            onEffortChange={() => {}}
            onFastChange={() => {}}
            onOptionChange={() => {}}
          />
        </TooltipProvider>
      )
    )
  try {
    await render(reason)
    const trigger = document.querySelector<HTMLButtonElement>('button[aria-label="Model and options, Claude Code"]')!
    await React.act(async () => trigger.click())
    const unavailable = document.querySelector<HTMLButtonElement>(
      '[role="group"][aria-label="Harness"] button[aria-label^="Codex"]'
    )
    assert.ok(unavailable, 'the unavailable harness stays in the rail')
    assert.equal(unavailable.disabled, false, 'it stays reachable by pointer and keyboard')
    assert.equal(unavailable.getAttribute('aria-disabled'), 'true')
    await React.act(async () => unavailable.click())
    // The reason shows in the picker itself, not only in the mark's tooltip.
    assert.equal(document.querySelector('[data-slot="harness-unavailable"]')?.textContent, `Codex${reason}`)
    assert.deepEqual(switched, [], 'choosing it does not switch the harness')
    const selected = document.querySelector<HTMLButtonElement>('[aria-label="Harness"] button[aria-pressed="true"]')!
    await React.act(async () => selected.click())
    assert.match(document.querySelector('[role="option"]')?.textContent ?? '', /Opus/)
    await React.act(async () => unavailable.click())
    await render()
    assert.match(document.querySelector('[role="option"]')?.textContent ?? '', /Opus/)
    await render(reason)
    assert.equal(document.querySelector('[data-slot="harness-unavailable"]'), null)
    assert.deepEqual(
      switched,
      [],
      'returning to the current account or a change in availability never selects another account'
    )
    await render()
    await React.act(async () => unavailable.click())
    assert.deepEqual(switched, ['codex'])
  } finally {
    await React.act(async () => root.unmount())
    for (const [name, descriptor] of saved) {
      if (descriptor) Object.defineProperty(globalThis, name, descriptor)
      else Reflect.deleteProperty(globalThis, name)
    }
    window.close()
  }
})
