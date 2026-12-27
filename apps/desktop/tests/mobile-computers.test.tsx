import assert from 'node:assert/strict'
import { registerHooks } from 'node:module'
import test from 'node:test'
import { JSDOM } from 'jsdom'
import type { RemoteDirectorySnapshot, RemoteFrame, SessionSummary } from '../src/generated/contracts'

registerHooks({
  load(url, context, nextLoad) {
    if (url.endsWith('.svg') || url.endsWith('.css'))
      return { format: 'module', source: 'export default ""', shortCircuit: true }
    return nextLoad(url, context)
  }
})

async function createPhone() {
  const { window } = new JSDOM('<!doctype html><div id="root" data-remote-web></div>', {
    url: 'http://localhost/',
    pretendToBeVisual: true
  })
  const { document } = window
  document.documentElement.dataset.motion = 'reduced'
  window.HTMLElement.prototype.scrollTo = window.HTMLElement.prototype.scrollIntoView = () => {}
  const width = new window.EventTarget()
  let narrow = true
  window.matchMedia = ((query: string) => ({
    matches: narrow && query === '(max-width: 700px)',
    media: query,
    addEventListener: width.addEventListener.bind(width),
    removeEventListener: width.removeEventListener.bind(width)
  })) as unknown as typeof window.matchMedia
  class Observer {
    observe() {}
    unobserve() {}
    disconnect() {}
  }
  const browser = [
    'document',
    'navigator',
    'location',
    'localStorage',
    'sessionStorage',
    'matchMedia',
    'HTMLElement',
    'HTMLButtonElement',
    'HTMLInputElement',
    'HTMLFormElement',
    'HTMLTextAreaElement',
    'Element',
    'Node',
    'NodeFilter',
    'Document',
    'DocumentFragment',
    'ShadowRoot',
    'Event',
    'CustomEvent',
    'AbortController',
    'KeyboardEvent',
    'DOMRect',
    'SVGElement',
    'customElements',
    'MutationObserver'
  ] as const
  const React = await import('react')
  const globals = {
    React,
    ...Object.fromEntries(browser.map((key) => [key, window[key]])),
    window,
    CSSStyleSheet: class {
      replaceSync() {}
    },
    ResizeObserver: Observer,
    IntersectionObserver: Observer,
    getComputedStyle: window.getComputedStyle.bind(window),
    requestAnimationFrame: window.requestAnimationFrame.bind(window),
    cancelAnimationFrame: window.cancelAnimationFrame.bind(window),
    IS_REACT_ACT_ENVIRONMENT: true
  }
  const previous = Object.keys(globals).map((key) => [key, Object.getOwnPropertyDescriptor(globalThis, key)] as const)
  for (const [key, value] of Object.entries(globals))
    Object.defineProperty(globalThis, key, { configurable: true, writable: true, value })

  const { createRoot } = await import('react-dom/client')
  const { isMacPlatform } = await import('../src/lib/platform-keys')
  const { TooltipProvider } = await import('../src/components/ui/tooltip')
  const { Remote } = await import(new URL('../../remote/src/remote.tsx', import.meta.url).href)
  const { settle, sessionSummary } = (await import(
    new URL('../../../tests/app/scripted-engine-connection.ts', import.meta.url).href
  )) as {
    settle(): Promise<void>
    sessionSummary(id: string): SessionSummary
  }
  const hosts = ['A', 'B', 'C']
  const snapshot: RemoteDirectorySnapshot = {
    accountId: 'account',
    username: 'user',
    devices: hosts.map((endpointId) => ({
      endpointId,
      label: endpointId,
      role: 'host',
      suspended: false,
      online: true,
      lastSeenMs: 1
    })),
    pending: [],
    bindings: hosts.map((hostId) => ({
      hostId,
      clientId: 'phone',
      requestId: 'grant-' + hostId,
      active: true,
      scopes: ['read', 'terminal']
    })),
    version: 1,
    language: 'en',
    theme: 'system',
    leaseUntilMs: 1
  }
  let state = { snapshot, status: 'current' }
  const listeners = new Set<() => void>()
  const opened: string[] = []
  const closed: string[] = []
  const frames: RemoteFrame[] = []
  const encode = (reply: unknown) => new TextEncoder().encode(JSON.stringify(reply))
  // Replace the WASM line, keeping the web client's real handshake, directory subscription and Session screens.
  const line = {
    async connect(hostId: string) {
      opened.push(hostId)
      const session = { ...sessionSummary('work-' + hostId), workspace: '/workspace/' + hostId }
      const stamp = { epoch: hostId, sequence: 1 }
      let interrupt: (() => void) | undefined
      return {
        async exchange(bytes: Uint8Array) {
          const frame = JSON.parse(new TextDecoder().decode(bytes)) as RemoteFrame
          frames.push(frame)
          const { operation, version } = frame
          if (operation.kind === 'hello') {
            if (hostId === 'C' && version === 2) return encode({ kind: 'incompatible' })
            const scopes = state.snapshot.bindings.find((b) => b.hostId === hostId)!.scopes
            return encode({
              kind: 'ready',
              cursor: '1',
              version,
              hostId,
              scopes,
              features: version === 2 && scopes.includes('operate') ? ['sessionControls'] : []
            })
          }
          if (operation.kind === 'wait')
            return new Promise<Uint8Array>((_, reject) => {
              interrupt = () => reject(new Error('closed'))
            })
          if (operation.kind === 'agent' && operation.call.kind === 'overview')
            return encode({
              kind: 'agent',
              reply: {
                kind: 'overview',
                ...stamp,
                projects: [],
                sessions: [session],
                nextOffset: null
              }
            })
          if (operation.kind === 'agent' && 'sessionId' in operation.call && operation.call.sessionId === session.id) {
            if (operation.call.kind === 'sessionAction') {
              return encode({
                kind: 'agent',
                reply: {
                  kind: 'sessionAction',
                  receipt: {
                    commandId: operation.call.intentId,
                    sessionId: session.id,
                    accepted: false,
                    error: 'A turn is still running.',
                    projectId: null,
                    turnId: null
                  }
                }
              })
            }
            if (operation.call.kind === 'sessionView')
              return encode({
                kind: 'agent',
                reply: {
                  kind: 'sessionView',
                  revision: 'r1',
                  activity: 'a1',
                  template: {
                    folder: session.workspace,
                    provider: session.provider,
                    model: session.latestModelSelection.model,
                    mode: 'Default'
                  },
                  control: {
                    ...stamp,
                    sessionId: session.id,
                    summary: session,
                    latestTurn: null,
                    runtimePresent: false,
                    pendingRequests: []
                  }
                }
              })
            if (operation.call.kind === 'timeline')
              return encode({
                kind: 'agent',
                reply: {
                  kind: 'timeline',
                  page: {
                    ...stamp,
                    sessionId: session.id,
                    parentId: null,
                    collectionRevision: null,
                    entries: [],
                    beforeCursor: null,
                    afterCursor: null,
                    hasOlder: false,
                    hasNewer: false
                  }
                }
              })
          }
          return encode({ kind: 'denied' })
        },
        close() {
          closed.push(hostId)
          interrupt?.()
        },
        free() {}
      }
    },
    async close() {},
    free() {}
  }
  const directory = {
    device: { id: 'phone', label: 'Phone', accountId: snapshot.accountId, identity: { open: async () => line } },
    start: () => () => {},
    valid: () => state.status === 'current',
    retry() {},
    getSnapshot: () => state,
    subscribe(listener: () => void) {
      listeners.add(listener)
      return () => listeners.delete(listener)
    }
  }
  const root = createRoot(document.getElementById('root')!)
  const publish = (next: RemoteDirectorySnapshot, status = 'current') =>
    React.act(async () => {
      state = { snapshot: next, status }
      for (const listener of listeners) listener()
    })
  const resize = (mobile: boolean) =>
    React.act(async () => {
      narrow = mobile
      width.dispatchEvent(new window.Event('change'))
    })
  // Rows from a different computer include their grant before the session ID.
  const row = (id: string) => document.querySelector(`[data-session-row-id$="work-${id}"]`)
  const shortcut = async (key: string) => {
    await React.act(async () => {
      const event = new window.KeyboardEvent('keydown', {
        key,
        ctrlKey: !isMacPlatform,
        metaKey: isMacPlatform,
        bubbles: true,
        cancelable: true
      })
      document.body.dispatchEvent(event)
    })
    await React.act(settle)
  }
  const mount = async (hostId: string, initial = snapshot) => {
    state = { snapshot: initial, status: 'current' }
    window.localStorage.setItem('bytebite.remote.environment.account.phone', hostId)
    // Preload the same lazy chunk before asserting what happens to its connections.
    await import('../src/screens/connected-workspace')
    await React.act(async () => {
      root.render(
        <TooltipProvider>
          <Remote directory={directory} initialNotice={null} signOut={async () => {}} />
        </TooltipProvider>
      )
    })
    await React.act(settle)
  }
  const close = async () => {
    await React.act(async () => root.unmount())
    for (const [key, descriptor] of previous) {
      if (descriptor) Object.defineProperty(globalThis, key, descriptor)
      else Reflect.deleteProperty(globalThis, key)
    }
    window.close()
  }
  return {
    React,
    window,
    document,
    snapshot,
    hosts,
    opened,
    closed,
    frames,
    publish,
    resize,
    row,
    shortcut,
    mount,
    close
  }
}

test('a phone keeps the other computers connected when the selected grant ends and waits for a choice', async () => {
  const { React, window, document, snapshot, hosts, opened, closed, frames, publish, resize, row, mount, close } =
    await createPhone()
  try {
    await mount('B')
    assert.ok(row('B'))
    assert.deepEqual(opened.toSorted(), hosts)
    const legacy = frames.filter((frame) => frame.hostId === 'C')
    assert.deepEqual(
      legacy.filter((frame) => frame.operation.kind === 'hello').map((frame) => frame.version),
      [2, 1]
    )
    assert.ok(legacy.some((frame) => frame.operation.kind === 'agent' && frame.version === 1))
    const renamed = {
      ...snapshot,
      devices: snapshot.devices.map((d) => (d.endpointId === 'B' ? { ...d, label: 'Studio' } : d)),
      bindings: snapshot.bindings.map((b) => ({ ...b, scopes: [...b.scopes].reverse() }))
    }
    await publish(renamed)
    await React.act(async () => {
      document.dispatchEvent(new window.Event('visibilitychange'))
    })
    await resize(false)
    assert.ok(document.querySelector('[aria-label="Environment, Studio"]'))
    await resize(true)
    assert.ok(row('B'))
    assert.deepEqual(closed, [])
    const remaining = { ...renamed, bindings: renamed.bindings.filter((b) => b.hostId !== 'B') }
    await publish(remaining)
    assert.deepEqual(closed, ['B'])
    assert.match(document.body.textContent!, /Access unavailable/)
    assert.equal(document.querySelector('[data-slot="app-shell"]'), null)
    await React.act(async () => {
      const devices = [...document.querySelectorAll('button')].find((button) => button.textContent === 'Open Devices')
      assert.ok(devices)
      devices.click()
    })
    await React.act(async () => {
      const choose = document.querySelector<HTMLButtonElement>('button[aria-label="Open A"]')
      assert.ok(choose)
      choose.click()
    })
    assert.ok(row('A'))
    assert.deepEqual(opened.toSorted(), hosts)
    await publish(remaining, 'offline')
    assert.ok(row('A'), 'the last list stays visible while the directory is unavailable')
    await publish(remaining)
    assert.deepEqual(opened.toSorted(), ['A', 'A', 'B', 'C', 'C'])
    await publish({
      ...remaining,
      bindings: remaining.bindings.map((binding) =>
        binding.hostId === 'C' ? { ...binding, scopes: ['read'] } : binding
      )
    })
    assert.deepEqual(opened.toSorted(), ['A', 'A', 'B', 'C', 'C', 'C'])
    assert.ok(row('A'))
  } finally {
    await close()
  }
})

for (const action of ['button', 'shortcut']) {
  test(`the phone's New session ${action} follows the filtered computer's grant and opens its draft`, async () => {
    const { React, window, document, snapshot, frames, publish, resize, row, shortcut, mount, close } =
      await createPhone()
    const grants = (writer: string): RemoteDirectorySnapshot => ({
      ...snapshot,
      bindings: snapshot.bindings.map((binding) => ({
        ...binding,
        scopes: binding.hostId === writer ? ['read', 'operate'] : ['read']
      }))
    })
    const start = () => document.querySelector<HTMLButtonElement>('button[aria-label="New session"]')
    const onlyB = () => {
      assert.equal(window.localStorage.getItem('bytebite.remote.environment.account.phone'), 'A')
      assert.ok(row('B') && !row('A') && !row('C'))
    }
    try {
      await mount('A', grants('A'))
      assert.ok(start())
      const filter = [...document.querySelectorAll<HTMLButtonElement>('[aria-label="Show sessions from"] button')].find(
        (button) => button.textContent === 'B'
      )
      assert.ok(filter)
      await React.act(async () => filter.click())
      onlyB()
      if (action === 'button') assert.ok(!start(), 'read-only B cannot start a session')
      else {
        await shortcut('n')
        onlyB()
        assert.ok(!frames.some(({ operation }) => operation.kind === 'agent' && operation.call.kind === 'sessionView'))
      }

      // Keep A on screen and the same B filter while the grants change.
      await publish(grants('B'))
      onlyB()
      if (action === 'button') {
        const button = start()
        assert.ok(button)
        await React.act(async () => button.click())
      } else await shortcut('n')
      const picker = document.querySelector('[aria-label="Choose project and session settings"]')
      assert.equal(picker?.textContent, '/workspace/B')

      // The wide window lists every computer. From the draft, Next session opens the first row.
      if (action === 'shortcut') {
        await resize(false)
        assert.ok(row('A') && row('B'))
        await shortcut('ArrowDown')
        assert.ok(row('A')?.querySelector('[aria-current="true"]'))
      }
    } finally {
      await close()
    }
  })
}

test('a refusal on another computer stays visible in the phone list without opening that computer', async () => {
  const { React, window, document, snapshot, frames, row, mount, close, publish } = await createPhone()
  const grants: RemoteDirectorySnapshot = {
    ...snapshot,
    bindings: snapshot.bindings.map((binding) => ({ ...binding, scopes: ['read', 'operate'] }))
  }
  try {
    await mount('A', grants)
    const archive = row('B')?.querySelector<HTMLButtonElement>('button[aria-label="Archive work-B"]')
    assert.ok(archive)
    await React.act(async () => archive.click())
    const requests = frames.filter(
      ({ operation }) => operation.kind === 'agent' && operation.call.kind === 'sessionAction'
    )
    assert.deepEqual(
      requests.map(({ hostId }) => hostId),
      ['B']
    )
    assert.equal(window.localStorage.getItem('bytebite.remote.environment.account.phone'), 'A')
    assert.match(document.body.textContent!, /Could not archive “work-B”. A turn is still running./)
    assert.ok(row('B'))
    await publish({ ...grants, bindings: grants.bindings.filter((grant) => grant.hostId !== 'B') })
    assert.doesNotMatch(document.body.textContent!, /work-B|still running/)
  } finally {
    await close()
  }
})
