import assert from 'node:assert/strict'
import test from 'node:test'
import { JSDOM } from 'jsdom'
import type { ComponentProps } from 'react'

test('a waiting send shows progress in the send slot, and Enter sends nothing more', async () => {
  const dom = new JSDOM('<!doctype html><div id="composer-root"></div>', { url: 'http://localhost/' })
  const window = dom.window
  const globals = new Map<string, unknown>([
    ['window', window],
    ['document', window.document],
    ['navigator', window.navigator],
    ['HTMLElement', window.HTMLElement],
    ['IS_REACT_ACT_ENVIRONMENT', true]
  ])
  const previous = new Map<string, PropertyDescriptor | undefined>()
  for (const [name, value] of globals) {
    previous.set(name, Object.getOwnPropertyDescriptor(globalThis, name))
    Object.defineProperty(globalThis, name, { configurable: true, writable: true, value })
  }

  try {
    const React = await import('react')
    const { createRoot } = await import('react-dom/client')
    const { Composer } = await import('../src/components/composer/composer')
    const { TooltipProvider } = await import('../src/components/ui/tooltip')

    const events: string[] = []
    const container = document.getElementById('composer-root')!
    const root = createRoot(container)
    const render = (overrides: Partial<ComponentProps<typeof Composer>> = {}) =>
      React.act(async () =>
        root.render(
          <TooltipProvider>
            <Composer
              draft="Run the checks"
              turn="idle"
              sendMode="send"
              onDraftChange={() => {}}
              onSend={(mode) => events.push(mode)}
              onStop={() => {}}
              {...overrides}
            />
          </TooltipProvider>
        )
      )
    const enter = () =>
      React.act(async () => {
        container
          .querySelector('textarea')!
          .dispatchEvent(new window.KeyboardEvent('keydown', { key: 'Enter', bubbles: true, cancelable: true }))
      })
    const slot = () => container.querySelector<HTMLButtonElement>('button[aria-busy="true"]')

    try {
      await render({ disabledReason: 'Sending…', pending: true })
      assert.equal(slot()?.getAttribute('aria-label'), 'Sending…')
      assert.equal(slot()?.disabled, true)
      assert.ok(slot()?.querySelector('[data-slot="pending-icon"]'), 'progress replaces the Send arrow')
      await enter()
      assert.deepEqual(events, [])
      assert.equal(container.querySelector('textarea')?.value, 'Run the checks', 'the draft stays editable')
      assert.equal(container.querySelector('textarea')?.readOnly, false)

      await render({ disabledReason: 'Cleaning up after the last turn…', pending: true })
      assert.equal(slot()?.getAttribute('aria-label'), 'Cleaning up after the last turn…')

      // Any other reason stays a plain disabled Send.
      await render({ disabledReason: 'History is unavailable' })
      assert.equal(slot(), null)
      assert.equal(container.querySelector<HTMLButtonElement>('button[aria-label="Send"]')?.disabled, true)

      await render()
      await enter()
      assert.deepEqual(events, ['send'])
    } finally {
      await React.act(async () => root.unmount())
    }
  } finally {
    window.close()
    for (const [name, descriptor] of previous) {
      if (descriptor) Object.defineProperty(globalThis, name, descriptor)
      else Reflect.deleteProperty(globalThis, name)
    }
  }
})
