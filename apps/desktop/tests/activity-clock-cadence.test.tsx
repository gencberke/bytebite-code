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

test('idle sidebar activity timestamps subscribe at minute cadence instead of waking every second', async (t) => {
  const dom = new JSDOM('<!doctype html><div id="root"></div>', { url: 'http://localhost/' })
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
    const { PresentationClock } = await import('../src/lib/presentation-clock')
    const { SessionRow } = await import('../src/components/session-list/session-row')

    t.mock.timers.enable({ apis: ['Date', 'setInterval'], now: 100_000 })
    const rawClock = createSystemClock()
    let secondSubscriptions = 0
    let minuteNotifications = 0
    const clock = {
      ...rawClock,
      subscribe(listener: () => void) {
        secondSubscriptions++
        return rawClock.subscribe(listener)
      },
      subscribeMinute(listener: () => void) {
        return rawClock.subscribeMinute!(() => {
          minuteNotifications++
          listener()
        })
      }
    }
    const container = document.getElementById('root')!
    const root = createRoot(container)
    try {
      await React.act(async () =>
        root.render(
          <PresentationClock.Provider value={clock}>
            <SessionRow
              session={{
                title: 'Idle session',
                unread: false,
                state: 'idle',
                lastActivityAtMs: 100_000,
                childCount: 0,
                model: 'Codex',
                provider: { name: 'Codex', mark: 'codex' }
              }}
            />
          </PresentationClock.Provider>
        )
      )
      assert.equal(secondSubscriptions, 0, 'idle session rows must not subscribe to 1 Hz ticks')
      assert.match(container.textContent, /now/)

      await React.act(async () => t.mock.timers.tick(59_000))
      assert.equal(minuteNotifications, 0, 'no minute notification before 60 seconds elapse')
      assert.match(container.textContent, /now/)

      await React.act(async () => t.mock.timers.tick(1_000))
      assert.equal(minuteNotifications, 1, 'minute notification fires once after 60 seconds')
      assert.match(container.textContent, /1m/)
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
