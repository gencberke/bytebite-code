import assert from 'node:assert/strict'
import { registerHooks } from 'node:module'
import test from 'node:test'
import { JSDOM } from 'jsdom'
import { createSystemClock } from '../src/lib/clock'

registerHooks({
  load(url, context, nextLoad) {
    if (url.endsWith('.svg')) return { format: 'module', source: 'export default ""', shortCircuit: true }
    return nextLoad(url, context)
  }
})

test('an idle row never wakes on the clock, and a read Done listens only until its mark fades', async (t) => {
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
    const { PresentationClock } = await import('../src/lib/presentation-clock')
    const { SessionRow } = await import('../src/components/session-list/session-row')

    t.mock.timers.enable({ apis: ['Date', 'setInterval'], now: 100_000 })
    const rawClock = createSystemClock()
    let listening = 0
    let minuteSubscriptions = 0
    const clock = {
      ...rawClock,
      subscribe(listener: () => void) {
        listening++
        const stop = rawClock.subscribe(listener)
        return () => {
          listening--
          stop()
        }
      },
      subscribeMinute(listener: () => void) {
        minuteSubscriptions++
        return rawClock.subscribeMinute!(listener)
      }
    }
    const container = document.getElementById('root')!
    const root = createRoot(container)
    const row = (state: 'idle' | 'done') =>
      React.act(async () =>
        root.render(
          <PresentationClock.Provider value={clock}>
            <SessionRow
              session={{
                title: 'A session',
                unread: false,
                state,
                lastActivityAtMs: Date.now(),
                childCount: 0,
                provider: { name: 'Codex', mark: 'codex' }
              }}
            />
          </PresentationClock.Provider>
        )
      )
    try {
      await row('idle')
      await React.act(async () => t.mock.timers.tick(60_000))
      assert.equal(listening, 0, 'an idle row does not subscribe to 1 Hz ticks')
      assert.equal(minuteSubscriptions, 0, 'nor to minute ticks: it shows no age (GEN-290)')

      // Finished now and read already: the mark waits on the clock for 30 seconds, then stops listening.
      await row('done')
      assert.equal(listening, 1)
      assert.match(container.textContent!, /Done/)
      await React.act(async () => t.mock.timers.tick(30_000))
      assert.doesNotMatch(container.textContent!, /Done/)
      assert.equal(listening, 0, 'a faded mark no longer wakes on the clock')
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
