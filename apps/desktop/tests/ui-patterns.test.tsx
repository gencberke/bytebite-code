import assert from 'node:assert/strict'
import test from 'node:test'
import { JSDOM } from 'jsdom'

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
        const [keepRunning, setKeepRunning] = React.useState(applicationSettings.keepRunning)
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
  } finally {
    dom.window.close()
    for (const [name, descriptor] of previous) {
      if (descriptor) Object.defineProperty(globalThis, name, descriptor)
      else Reflect.deleteProperty(globalThis, name)
    }
  }
})
