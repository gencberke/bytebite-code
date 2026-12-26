import assert from 'node:assert/strict'
import test from 'node:test'
import { JSDOM } from 'jsdom'
import type { EnvironmentMenu } from '../src/components/remote/environment'
import type { RemotePeer } from '../src/remote-source/peer'

test('a reconnected computer says so for a moment, and one that was always there never does', async (t) => {
  const dom = new JSDOM('<!doctype html><html><body><div id="root"></div></body></html>')
  const names = { window: dom.window, document: dom.window.document, IS_REACT_ACT_ENVIRONMENT: true }
  const previous = Object.keys(names).map((name) => [name, Object.getOwnPropertyDescriptor(globalThis, name)] as const)
  for (const [name, value] of Object.entries(names))
    Object.defineProperty(globalThis, name, { configurable: true, writable: true, value })
  t.mock.timers.enable({ apis: ['setTimeout'] })
  try {
    const React = await import('react')
    const { createRoot } = await import('react-dom/client')
    const { EnvironmentContext } = await import('../src/components/remote/environment')
    const { RemoteSessionContext } = await import('../src/components/remote/session-context')
    const { useSessionComputer } = await import('../src/components/remote/session-computer')
    function Probe() {
      return <>{useSessionComputer()?.connection}</>
    }
    const root = createRoot(document.getElementById('root')!)
    const show = (id: string, online: boolean, offline = false) =>
      React.act(async () =>
        root.render(
          <EnvironmentContext.Provider
            value={{ id, name: id, kind: 'laptop', offline, computers: [] } as unknown as EnvironmentMenu}
          >
            <RemoteSessionContext.Provider value={{ peer: { grantId: id, online } as unknown as RemotePeer }}>
              <Probe />
            </RemoteSessionContext.Provider>
          </EnvironmentContext.Provider>
        )
      )
    const text = () => document.body.textContent
    await show('air', false)
    await show('air', true)
    assert.equal(text(), 'connected')
    await show('air', false)
    assert.equal(text(), 'reconnecting')
    await show('air', false, true)
    assert.equal(text(), 'offline')
    await show('air', true)
    assert.equal(text(), 'restored')
    await React.act(async () => t.mock.timers.tick(10_000))
    assert.equal(text(), 'connected')
    // Choosing another computer while this one is away is not a reconnection.
    await show('air', false)
    await show('server', true)
    assert.equal(text(), 'connected')
    await React.act(async () => root.unmount())
  } finally {
    t.mock.timers.reset()
    dom.window.close()
    for (const [name, descriptor] of previous)
      if (descriptor) Object.defineProperty(globalThis, name, descriptor)
      else Reflect.deleteProperty(globalThis, name)
  }
})
