import assert from 'node:assert/strict'
import { registerHooks } from 'node:module'
import test from 'node:test'
import { JSDOM } from 'jsdom'

registerHooks({
  load(url, context, nextLoad) {
    if (url.endsWith('.svg')) return { format: 'module', source: 'export default ""', shortCircuit: true }
    return nextLoad(url, context)
  }
})

test('UI SDK switch pattern checks the application settings control', async (t) => {
  const dom = new JSDOM('<!doctype html><html><body></body></html>', {
    url: 'http://localhost/',
    pretendToBeVisual: true
  })
  const window = dom.window
  const globals = [
    'window',
    'document',
    'navigator',
    'Node',
    'Element',
    'HTMLElement',
    'HTMLInputElement',
    'HTMLButtonElement',
    'HTMLTextAreaElement',
    'HTMLSelectElement',
    'HTMLAnchorElement',
    'SVGElement',
    'HTMLFieldSetElement',
    'HTMLFormElement',
    'HTMLLegendElement',
    'HTMLLabelElement',
    'HTMLOptionElement',
    'Document',
    'DocumentFragment',
    'ShadowRoot',
    'MutationObserver',
    'NodeFilter',
    'KeyboardEvent',
    'MouseEvent',
    'Event',
    'CustomEvent',
    'InputEvent',
    'FocusEvent',
    'DOMRect',
    'getComputedStyle',
    'requestAnimationFrame',
    'cancelAnimationFrame'
  ] as const
  const previous = new Map<string, PropertyDescriptor | undefined>()
  function setGlobal(name: string, value: unknown) {
    previous.set(name, Object.getOwnPropertyDescriptor(globalThis, name))
    Object.defineProperty(globalThis, name, { configurable: true, writable: true, value })
  }
  for (const name of globals) setGlobal(name, window[name])
  setGlobal('PointerEvent', window.PointerEvent ?? window.MouseEvent)
  setGlobal('IS_REACT_ACT_ENVIRONMENT', true)

  try {
    const React = await import('react')
    const { createRoot } = await import('react-dom/client')
    const { checkPattern } = await import('@ui-sdk/core/testing')
    const { Switch } = await import('../src/components/ui/switch')
    const { ApplicationSettings } = await import('../src/components/settings/application-settings')
    const { applicationSettings } = await import('../src/components/settings/application-settings-samples')

    await t.test('checks the named settings switch and exercises its keyboard state', async () => {
      const changes: boolean[] = []
      function Harness() {
        const [keepRunning, setKeepRunning] = React.useState<boolean>(applicationSettings.keepRunning)
        return (
          <ApplicationSettings
            view={{ ...applicationSettings, keepRunning }}
            onKeepRunning={(value) => {
              changes.push(value)
              setKeepRunning(value)
            }}
            onAutoContinue={() => {}}
            onTitleModel={() => {}}
            onTitleEffort={() => {}}
            onEditor={() => {}}
          />
        )
      }
      const container = document.createElement('div')
      document.body.append(container)
      const root = createRoot(container)
      try {
        await React.act(async () => root.render(<Harness />))
        const control = container.querySelector('section[aria-label="Sessions"] [role="switch"]')
        assert.ok(control instanceof HTMLElement)
        assert.equal(control.getAttribute('aria-checked'), 'false')
        await React.act(async () => checkPattern(control, 'switch'))
        assert.equal(control.getAttribute('aria-label'), 'Keep sessions running when the window closes')
        assert.deepEqual(changes, [true, false])
        assert.equal(control.getAttribute('aria-checked'), 'false')
        assert.equal(document.activeElement, control)
      } finally {
        await React.act(async () => root.unmount())
        container.remove()
      }
    })

    await t.test('reports a missing accessible name', async () => {
      const container = document.createElement('div')
      document.body.append(container)
      const root = createRoot(container)
      try {
        await React.act(async () => root.render(<Switch />))
        const control = container.querySelector('[role="switch"]')
        assert.ok(control instanceof HTMLElement)
        await assert.rejects(
          async () => await React.act(async () => checkPattern(control, 'switch')),
          /has no accessible name/
        )
      } finally {
        await React.act(async () => root.unmount())
        container.remove()
      }
    })

    // Keep this test last and bounded. If the Close tooltip opens on the dialog's own opening
    // focus, the render never settles: `act` keeps flushing and memory keeps growing. The
    // timeout turns that into a failure, and the script's `--test-force-exit` and heap limit
    // stop what is still running.
    await t.test('keeps the dialog Close tooltip shut for focus the dialog moves, and opens it on keyboard focus', { timeout: 5000 }, async () => {
      const { Dialog, DialogContent, DialogTitle, DialogDescription } = await import('../src/components/ui/dialog')
      const { TooltipProvider } = await import('../src/components/ui/tooltip')
      // jsdom has no focus-visible heuristic: treat every focus as a keyboard focus, which is
      // what the browser reports for focus moved by script after a keyboard-opened dialog.
      const matches = window.Element.prototype.matches
      // The cast stands for DOM's overloaded type-predicate signature, which a plain function cannot declare.
      window.Element.prototype.matches = function (this: Element, selector: string) {
        return selector === ':focus-visible' ? true : matches.call(this, selector)
      } as Element['matches']
      const container = document.createElement('div')
      document.body.append(container)
      const root = createRoot(container)
      const tooltip = () => document.querySelector('[data-slot="tooltip-content"]')
      try {
        await React.act(async () =>
          root.render(
            <TooltipProvider>
              <Dialog open>
                <DialogContent>
                  <DialogTitle>Details</DialogTitle>
                  <DialogDescription>Nothing here takes focus.</DialogDescription>
                </DialogContent>
              </Dialog>
            </TooltipProvider>
          )
        )
        await React.act(async () => new Promise((resolve) => setTimeout(resolve, 20)))
        const close = document.querySelector('[data-slot="dialog-close"]')
        assert.ok(close instanceof HTMLElement)
        assert.equal(close.getAttribute('aria-label'), 'Close')
        assert.equal(document.activeElement, close)
        assert.equal(tooltip(), null)

        await React.act(async () => close.blur())
        await React.act(async () => close.focus())
        assert.equal(tooltip()?.textContent, 'Close')
      } finally {
        window.Element.prototype.matches = matches
        await React.act(async () => root.unmount())
        container.remove()
      }
    })
  } finally {
    dom.window.close()
    for (const [name, descriptor] of previous) {
      if (descriptor) Object.defineProperty(globalThis, name, descriptor)
      else Reflect.deleteProperty(globalThis, name)
    }
  }
})
