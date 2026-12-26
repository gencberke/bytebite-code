import assert from 'node:assert/strict'
import test from 'node:test'
import { JSDOM } from 'jsdom'
import { readHistory } from '../src/lib/external-history'
import { useLocalHistory } from '../src/components/session-inspector/local-history'

test('return checks wait for disconnect, respect opt-out while queued and resume on focus', async () => {
  const dom = new JSDOM('<div id="root"></div>', { url: 'http://localhost/' })
  const { window } = dom
  Object.assign(globalThis, { window, document: window.document, IS_REACT_ACT_ENVIRONMENT: true })
  const React = await import('react')
  const { createRoot } = await import('react-dom/client')
  const root = createRoot(window.document.getElementById('root')!)
  let checks = 0
  const refresh = async () => ++checks
  function Details({ attached }: { attached: boolean }) {
    const sync = useLocalHistory({ id: 'local', attached, refresh })!
    return <button onClick={() => sync.toggle(!sync.enabled)}>{sync.enabled ? 'On' : 'Off'}</button>
  }
  const toggle = () => React.act(async () => window.document.querySelector('button')!.click())
  const focus = () =>
    React.act(async () => {
      window.dispatchEvent(new window.Event('focus'))
    })
  let release!: () => void
  const blocked = new Promise<void>((resolve) => {
    release = resolve
  })
  try {
    await React.act(async () => root.render(<Details attached />))
    await toggle()
    await focus()
    assert.equal(checks, 0)
    const prior = readHistory(
      () => true,
      () => blocked
    )
    await React.act(async () => root.render(<Details attached={false} />))
    await toggle()
    await React.act(async () => {
      release()
      await prior
    })
    await focus()
    assert.equal(checks, 0)
    await toggle()
    assert.equal(checks, 1)
    await focus()
    assert.equal(checks, 2)
  } finally {
    release()
    await React.act(async () => root.unmount())
    window.close()
    for (const key of ['window', 'document', 'IS_REACT_ACT_ENVIRONMENT']) Reflect.deleteProperty(globalThis, key)
  }
})
