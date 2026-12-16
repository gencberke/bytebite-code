import assert from 'node:assert/strict'
import test from 'node:test'
import { JSDOM } from 'jsdom'
import { createSystemClock } from '../src/lib/clock'

test('a new continuation deadline counts down from the current time between shared clock ticks', async (t) => {
  const dom = new JSDOM('<!doctype html><div id="root"></div>', { url: 'http://localhost/' })
  const window = dom.window
  const globals = new Map<string, unknown>([
    ['window', window],
    ['document', window.document],
    ['navigator', window.navigator],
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
    const { InterruptedTurnNotice } = await import('../src/components/session-timeline/interrupted-turn-notice')
    const { PresentationClock, usePresentationTime } = await import('../src/lib/presentation-clock')

    t.mock.timers.enable({ apis: ['Date', 'setInterval'], now: 1_000 })
    const clock = createSystemClock()
    const container = document.getElementById('root')!
    const root = createRoot(container)
    function ExistingSubscriber() {
      const time = usePresentationTime()
      return <span data-testid="existing-tick">{time}</span>
    }
    let cancellations = 0
    const render = (at?: number, block?: string) =>
      React.act(async () =>
        root.render(
          <PresentationClock.Provider value={clock}>
            <ExistingSubscriber />
            <InterruptedTurnNotice
              notice={{ tone: 'warning', title: 'Work was interrupted', body: block }}
              continueDisabled={Boolean(block)}
              autoContinueAt={at}
              onContinue={() => {}}
              onCancelAutoContinue={() => cancellations++}
            />
          </PresentationClock.Provider>
        )
      )

    try {
      await render()
      t.mock.timers.tick(260)
      assert.equal(container.querySelector('[data-testid="existing-tick"]')?.textContent, '1000')
      const at = Date.now() + 10_000
      await render(at)
      assert.match(container.textContent, /Continuing in 10s/)

      // The UI derives the count from the deadline instead of imposing a maximum.
      await render(Date.now() + 12_500)
      assert.match(container.textContent, /Continuing in 13s/)

      await render(at)
      await React.act(async () => t.mock.timers.tick(1_000))
      assert.match(container.textContent, /Continuing in 9s/)
      await React.act(async () => t.mock.timers.tick(9_000))
      assert.match(container.textContent, /Continuing…/)
      const cancel = [...container.querySelectorAll('button')].find((button) => button.textContent === 'Cancel')!
      await React.act(async () => cancel.click())
      assert.equal(cancellations, 1, 'a scheduled continuation is cancellable during admission')
      await render(at, 'The provider is updating.')
      assert.match(container.textContent, /The provider is updating\./)
      assert.doesNotMatch(container.textContent, /Continuing…|in 0s/)
      assert.ok(container.querySelector('button')?.disabled)
      await React.act(async () => cancel.click())
      assert.equal(cancellations, 2, 'the block still allows cancellation after the deadline')
      await render(undefined, 'The provider is updating.')
      assert.doesNotMatch(container.textContent, /Cancel/)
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
