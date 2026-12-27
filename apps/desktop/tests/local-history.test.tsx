import assert from 'node:assert/strict'
import test from 'node:test'
import { JSDOM } from 'jsdom'
import { readHistory } from '../src/lib/external-history'
import { useLocalHistory } from '../src/components/session-inspector/local-history'

test('history is read only when asked, never while attached, and a queued check dies with its source', async () => {
  const dom = new JSDOM('<div id="root"></div>', { url: 'http://localhost/' })
  const { window } = dom
  Object.assign(globalThis, { window, document: window.document, IS_REACT_ACT_ENVIRONMENT: true })
  const React = await import('react')
  const { createRoot } = await import('react-dom/client')
  const root = createRoot(window.document.getElementById('root')!)
  let checks = 0
  const refresh = async () => ++checks
  function Details({ attached }: { attached: boolean }) {
    const history = useLocalHistory({ id: 'local', attached, refresh })
    return history ? <button onClick={history.refresh}>{history.message || 'Check'}</button> : null
  }
  const button = () => window.document.querySelector('button')
  const flush = () =>
    React.act(async () => {
      await new Promise((resolve) => setTimeout(resolve, 0))
    })
  let release!: () => void
  const blocked = new Promise<void>((resolve) => {
    release = resolve
  })
  try {
    await React.act(async () => root.render(<Details attached />))
    assert.equal(button(), null, 'an attached runtime offers no check')
    await React.act(async () => root.render(<Details attached={false} />))
    await React.act(async () => {
      window.dispatchEvent(new window.Event('focus'))
    })
    await flush()
    assert.equal(checks, 0, 'opening and returning focus do not scan')
    await React.act(async () => button()!.click())
    await flush()
    assert.equal(checks, 1)
    assert.equal(button()!.textContent, 'Added 1 new message.')
    const prior = readHistory(
      () => true,
      () => blocked
    )
    await React.act(async () => button()!.click())
    await React.act(async () => root.render(<Details attached />))
    release()
    await prior
    await flush()
    assert.equal(checks, 1, 'a check still queued when a runtime attaches never reads')
  } finally {
    release()
    await React.act(async () => root.unmount())
    window.close()
    for (const key of ['window', 'document', 'IS_REACT_ACT_ENVIRONMENT']) Reflect.deleteProperty(globalThis, key)
  }
})
