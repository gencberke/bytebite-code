import assert from 'node:assert/strict'
import test from 'node:test'
import { JSDOM } from 'jsdom'

/**
 * The user's own send returns the open Session to its latest Turn, wherever its reader was
 * (GEN-181, T3 Code's behavior). A reopened Session that keeps the reader's place shows a
 * newly arrived Turn only as newer work; without the return the user's message stays unseen.
 */
async function openSession() {
  const dom = new JSDOM('<!doctype html><div id="root"></div>', { url: 'http://localhost/' })
  const window = dom.window
  class ResizeObserverStub {
    observe() {}
    disconnect() {}
  }
  window.HTMLElement.prototype.scrollTo = function () {}
  const globals = new Map<string, unknown>([
    ['window', window],
    ['document', window.document],
    ['navigator', window.navigator],
    ['HTMLElement', window.HTMLElement],
    ['ResizeObserver', ResizeObserverStub],
    ['IS_REACT_ACT_ENVIRONMENT', true]
  ])
  const previous = new Map<string, PropertyDescriptor | undefined>()
  for (const [name, value] of globals) {
    previous.set(name, Object.getOwnPropertyDescriptor(globalThis, name))
    Object.defineProperty(globalThis, name, { configurable: true, writable: true, value })
  }

  const React = await import('react')
  const { createRoot } = await import('react-dom/client')
  const { SessionView } = await import('../src/components/session-view/session-view')

  let latestReads = 0
  const render = (latestRequest: number, hasNewer: boolean) => (
    <SessionView
      latestRequest={latestRequest}
      composer={null}
      timeline={<div data-turn-id="turn-1">turn-1</div>}
      history={{
        firstVisiblePosition: 0,
        hasOlder: false,
        loading: false,
        onLoad() {},
        hasNewer,
        async onLatest() {
          latestReads++
          return true
        }
      }}
    />
  )
  const root = createRoot(window.document.getElementById('root')!)
  await React.act(async () => root.render(render(0, false)))
  return {
    rerender: (latestRequest: number, hasNewer: boolean) =>
      React.act(async () => root.render(render(latestRequest, hasNewer))),
    latestReads: () => latestReads,
    close: async () => {
      await React.act(async () => root.unmount())
      for (const [name, descriptor] of previous) {
        if (descriptor) Object.defineProperty(globalThis, name, descriptor)
        else Reflect.deleteProperty(globalThis, name)
      }
      window.close()
    }
  }
}

test("the user's send reads the latest Turns when newer work is not loaded", async () => {
  const session = await openSession()
  try {
    // The Session's own new Turn arrives past the loaded page: only newer work is signalled.
    await session.rerender(0, true)
    assert.equal(session.latestReads(), 0, 'newer work alone leaves the reader in place')
    await session.rerender(1, true)
    assert.equal(session.latestReads(), 1, 'the send returns the view to the latest Turn')
    await session.rerender(1, true)
    assert.equal(session.latestReads(), 1, 'one return per send')
  } finally {
    await session.close()
  }
})

test("the user's send at the loaded end keeps following without a new read", async () => {
  const session = await openSession()
  try {
    await session.rerender(1, false)
    assert.equal(session.latestReads(), 0)
  } finally {
    await session.close()
  }
})
