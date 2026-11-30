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

// GEN-258: the row shows only what needs attention.
test('a project-view row shows its state without an age, and a read Done drops its tick a few minutes after finishing', async (t) => {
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

    t.mock.timers.enable({ apis: ['Date', 'setInterval'], now: 1_000_000 })
    const clock = createSystemClock()
    const base = { childCount: 0, model: 'Codex', provider: { name: 'Codex', mark: 'codex' as const } }
    const container = document.getElementById('root')!
    const root = createRoot(container)
    const rows = () =>
      [...container.querySelectorAll('[data-session-title]')].map((row) => ({
        title: row.getAttribute('data-session-title'),
        text: row.textContent
      }))
    try {
      await React.act(async () =>
        root.render(
          <PresentationClock.Provider value={clock}>
            {(
              [
                ['Working', 'working', false],
                ['Waiting', 'needs-answer', false],
                ['Read done', 'done', false],
                ['Unread done', 'done', true]
              ] as const
            ).map(([title, state, unread]) => (
              <div key={title} data-session-title={title}>
                <SessionRow session={{ ...base, title, state, unread, lastActivityAtMs: 1_000_000 }} />
              </div>
            ))}
          </PresentationClock.Provider>
        )
      )
      const [working, waiting, read, unread] = rows()
      assert.doesNotMatch(working!.text!, /now/, 'a working row shows no age')
      assert.match(working!.text!, /Working/)
      assert.doesNotMatch(waiting!.text!, /now/, 'a row waiting for an answer shows no age')
      assert.match(read!.text!, /Done/)
      assert.doesNotMatch(read!.text!, /now/, 'a finished row shows no age either; the activity card has it')

      await React.act(async () => t.mock.timers.tick(5 * 60_000))
      const [, , readLater, unreadLater] = rows()
      assert.doesNotMatch(readLater!.text!, /Done/, 'a read Done drops its tick after a few minutes')
      assert.match(unreadLater!.text!, /Done/, 'an unread Done keeps its tick')
      assert.equal(unread!.title, 'Unread done')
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
