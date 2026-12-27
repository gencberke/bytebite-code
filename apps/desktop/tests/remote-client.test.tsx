import assert from 'node:assert/strict'
import test from 'node:test'
import { setImmediate as settle } from 'node:timers/promises'
import { JSDOM } from 'jsdom'
import { RemoteClient } from '../src/app/remote-client'
import { ComposerDraftStorage } from '../src/app/composer-draft-storage'
import type { RemoteClientStatus, RemoteDirectorySnapshot, RemoteResponse } from '../src/generated/contracts'

const target = { hostId: 'host', grantId: 'grant' }
const directory: RemoteDirectorySnapshot = {
  accountId: 'account',
  username: 'user',
  devices: [{ endpointId: 'host', role: 'host', label: 'Workstation', suspended: false, online: true, lastSeenMs: 1 }],
  pending: [],
  bindings: [{ hostId: 'host', clientId: 'device', requestId: 'grant', active: true, scopes: ['read'] }],
  version: 1,
  language: 'en',
  theme: 'system',
  leaseUntilMs: Date.now() + 60000
}
const linked = { ...target, connected: true, cursor: 'initial', ended: false, message: null }
const online: RemoteClientStatus = {
  clientId: 'device',
  label: 'Device',
  suggestedLabel: null,
  username: 'user',
  origin: 'https://example.invalid',
  message: null,
  snapshot: directory,
  available: true,
  connections: [linked]
}

/** Signed in, with no computer that granted access. */
const idle = { ...online, connections: [] }

async function connect(t: test.TestContext) {
  const dom = new JSDOM('', { url: 'https://example.invalid' })
  const previous = Object.getOwnPropertyDescriptor(globalThis, 'window')
  Object.defineProperty(globalThis, 'window', { value: dom.window, configurable: true })
  t.after(() => {
    if (previous) Object.defineProperty(globalThis, 'window', previous)
    else Reflect.deleteProperty(globalThis, 'window')
    dom.window.close()
  })
  const storage = dom.window.localStorage
  const scope = JSON.stringify(['account', 'host', 'device', 'grant'])
  const other = JSON.stringify(['account', 'host', 'device', 'another'])
  for (const key of [scope, other, undefined]) {
    const drafts = new ComposerDraftStorage(key)
    drafts.read()
    drafts.write('test', 'draft')
    drafts.writePending('test', [{ commandId: 'pending' }])
    if (key) storage.setItem('bytebite.remote.sidebar.' + key, 'saved')
  }
  const read = (key?: string) => new ComposerDraftStorage(key).read().test?.text
  const pending = (key: string) => {
    const drafts = new ComposerDraftStorage(key)
    drafts.read()
    return drafts.readPending().test
  }
  const waits: Array<{ cursor: string; reply: (response: RemoteResponse) => void }> = []
  let status = online
  const client = new RemoteClient(
    async (action) => {
      switch (action.kind) {
        case 'status':
          return { kind: 'status', status }
        case 'connect':
          if (action.hostId !== target.hostId) throw new Error('Dial failed')
          return { kind: 'ok' }
        case 'exchange': {
          assert.ok(status.connections.some((c) => c.hostId === action.hostId && c.grantId === action.grantId))
          const { operation } = action
          assert.ok(operation.kind === 'wait')
          const response = await new Promise<RemoteResponse>((reply) => waits.push({ cursor: operation.cursor, reply }))
          return { kind: 'response', response }
        }
        case 'signOut':
          status = { ...online, clientId: null, snapshot: null, available: false, connections: [] }
          throw new Error('Could not confirm remote sign-out.')
        default:
          assert.fail('Unexpected remote operation')
      }
    },
    async () => assert.fail('Unexpected authorization')
  )
  await client.refresh()
  await client.show(target.hostId, target.grantId)
  await settle()
  assert.ok(client.read().peer?.online)
  return {
    client,
    waits,
    scope,
    other,
    storage,
    read,
    pending,
    update: async (next: RemoteClientStatus) => {
      status = next
      await client.refresh()
    }
  }
}

function hiddenPage(t: test.TestContext) {
  const page = Object.assign(new EventTarget(), { hidden: true })
  const previous = Object.getOwnPropertyDescriptor(globalThis, 'document')
  Object.defineProperty(globalThis, 'document', { value: page, configurable: true })
  t.after(() => {
    if (previous) Object.defineProperty(globalThis, 'document', previous)
    else Reflect.deleteProperty(globalThis, 'document')
  })
  t.mock.timers.enable({ apis: ['setTimeout'] })
  return async (hidden: boolean) => {
    page.hidden = hidden
    page.dispatchEvent(new Event('visibilitychange'))
    await settle()
  }
}

test('an idle Connect dialog polls only while visible and resumes immediately until unsubscribed', async (t) => {
  const setHidden = hiddenPage(t)
  let reads = 0
  const client = new RemoteClient(
    async () => {
      reads++
      return { kind: 'status', status: idle }
    },
    async () => assert.fail('Unexpected authorization')
  )
  const stop = client.subscribe(() => {})
  await client.open()
  t.mock.timers.tick(8000)
  await settle()
  assert.equal(reads, 0)
  await setHidden(false)
  assert.equal(reads, 1)
  t.mock.timers.tick(4000)
  await settle()
  assert.equal(reads, 2)
  await setHidden(true)
  t.mock.timers.tick(8000)
  await settle()
  assert.equal(reads, 2)
  await setHidden(false)
  assert.equal(reads, 3)
  stop()
  await setHidden(true)
  await setHidden(false)
  t.mock.timers.tick(8000)
  await settle()
  assert.equal(reads, 3)
})

test('a hidden client keeps checking a disconnected peer and honors revocation', async (t) => {
  const { client, waits } = await connect(t)
  hiddenPage(t)
  const stop = client.subscribe(() => {})
  await settle()
  waits[0]!.reply({ kind: 'error', message: 'Connection interrupted' })
  await settle()
  assert.equal(client.read().peer?.online, false)
  t.mock.timers.tick(4000)
  await settle()
  assert.equal(client.read().peer?.online, true)
  waits[1]!.reply({ kind: 'denied' })
  await settle()
  assert.equal(client.read().peer, undefined)
  stop()
})

test('a hidden pending request still learns of a decline on the next pairing check', async (t) => {
  hiddenPage(t)
  const request = {
    ...directory.bindings[0]!,
    requestId: 'new-request',
    label: 'Device',
    digits: '1234',
    expiresAtMs: Date.now() + 60000
  }
  let pending = [request]
  const client = new RemoteClient(
    async (action) =>
      action.kind === 'request'
        ? { kind: 'pending', request }
        : { kind: 'status', status: { ...online, snapshot: { ...directory, pending } } },
    async () => assert.fail('Unexpected authorization')
  )
  const stop = client.subscribe(() => {})
  await client.open()
  await client.run({ kind: 'request', hostId: 'host', scopes: ['read'] })
  await settle()
  assert.equal(client.read().pending?.requestId, request.requestId)
  pending = []
  t.mock.timers.tick(1400)
  await settle()
  assert.equal(client.read().pending, undefined)
  assert.equal(client.read().declined, 'host')
  stop()
})

test('watch advances from the exact prior cursor and drops stale changes on reconnect', async (t) => {
  const { client, waits, update, read, scope } = await connect(t)
  waits[0]!.reply({ kind: 'changed', cursor: 'next', sessionIds: ['selected'] })
  await settle()
  assert.deepEqual(client.read().peer?.change, { from: 'initial', sessionIds: ['selected'] })
  assert.equal(client.read().peer?.cursor, 'next')
  await update({ ...online, available: false, connections: [{ ...linked, connected: false }], snapshot: null })
  assert.equal(client.read().peer?.online, false)
  assert.equal(client.read().peer?.change, undefined)
  assert.equal(read(scope), 'draft')
  await update(online)
  assert.ok(client.read().peer?.online)
  assert.equal(client.read().peer?.change, undefined)
  assert.ok(client.read().peer?.awaitingChanges)
  assert.equal(waits[2]!.cursor, 'next')
  waits[1]!.reply({ kind: 'changed', cursor: 'obsolete', sessionIds: ['wrong'] })
  await settle()
  assert.equal(client.read().peer?.cursor, 'next')
  waits[2]!.reply({ kind: 'changed', cursor: 'full', sessionIds: null })
  await settle()
  assert.equal(client.read().peer?.cursor, 'full')
  assert.equal(client.read().peer?.awaitingChanges, false)
  assert.equal(client.read().peer?.change, undefined)
})

test('a transient sync outage keeps a live lease, and a failed switch preserves the original draft and retry', async (t) => {
  const { client, waits, update, read, pending, scope } = await connect(t)
  await update({ ...online, available: false, snapshot: null })
  assert.equal(client.read().peer?.online, true)
  assert.equal(waits.length, 1)
  assert.deepEqual(pending(scope), [{ commandId: 'pending' }])
  // Another computer that does not answer leaves the one on screen connected.
  const next = { hostId: 'other', grantId: 'candidate' }
  await update({
    ...online,
    snapshot: {
      ...directory,
      devices: [...directory.devices, { ...directory.devices[0]!, endpointId: next.hostId }],
      bindings: [...directory.bindings, { ...directory.bindings[0]!, hostId: next.hostId, requestId: next.grantId }]
    },
    connections: [linked, { ...linked, ...next, connected: false }]
  })
  await client.show(next.hostId, next.grantId)
  await settle()
  assert.equal(client.read().error, 'Dial failed')
  assert.equal(client.read().peer?.grantId, target.grantId)
  assert.equal(client.read().peer?.online, true)
  assert.equal(read(scope), 'draft')
  assert.equal(waits.length, 1)
})

test('definitive denial without a snapshot drops the target and only its stored data', async (t) => {
  const { client, waits, update, read, pending, scope, other, storage } = await connect(t)
  const ticket = (id: string) =>
    'bytebite.remote.transfer.' + JSON.stringify(['account', 'device', 'host', id, 'session'])
  const tabs = window.sessionStorage
  tabs.setItem(ticket('grant'), 'old')
  tabs.setItem(ticket('grant-extra'), 'other')
  await update({ ...online, available: false, connections: [{ ...linked, connected: false }], snapshot: null })
  assert.equal(tabs.getItem(ticket('grant')), 'old')
  await update({ ...online, available: false, connections: [], snapshot: null })
  assert.equal(client.read().peer, undefined)
  assert.equal(read(scope), undefined)
  assert.equal(pending(scope), undefined)
  assert.equal(tabs.getItem(ticket('grant')), null)
  assert.equal(tabs.getItem(ticket('grant-extra')), 'other')
  assert.equal(storage.getItem('bytebite.remote.sidebar.' + scope), null)
  assert.equal(storage.getItem('bytebite.remote.sidebar.' + other), 'saved')
  assert.equal(read(other), 'draft')
  assert.equal(read(), 'draft')
  assert.equal(waits.length, 1)
})

test('the watch stops after host denial even when the last directory still listed the computer', async (t) => {
  const { client, waits, read, scope, update } = await connect(t)
  waits[0]!.reply({ kind: 'denied' })
  await settle()
  await update({ ...online, connections: [{ ...linked, connected: false, ended: true }] })
  assert.equal(client.read().peer, undefined)
  assert.equal(waits.length, 1)
  assert.equal(read(scope), undefined)
})

test('several computers stay connected and each follows only its own changes', async (t) => {
  const { client, waits, update } = await connect(t)
  const second = { ...linked, hostId: 'other', grantId: 'second', cursor: 'second-initial' }
  const both: RemoteClientStatus = {
    ...online,
    snapshot: {
      ...directory,
      devices: [...directory.devices, { ...directory.devices[0]!, endpointId: 'other', label: 'Laptop' }],
      bindings: [...directory.bindings, { ...directory.bindings[0]!, hostId: 'other', requestId: 'second' }]
    },
    connections: [linked, second]
  }
  await update(both)
  const peer = (grantId: string) => client.read().peers.find((item) => item.grantId === grantId)
  assert.deepEqual(
    client.read().peers.map((item) => item.label),
    ['Workstation', 'Laptop']
  )
  assert.deepEqual(
    waits.map((wait) => wait.cursor),
    ['initial', 'second-initial']
  )
  waits[1]!.reply({ kind: 'changed', cursor: 'moved', sessionIds: ['one'] })
  await settle()
  assert.equal(peer('second')?.cursor, 'moved')
  assert.equal(peer('grant')?.cursor, 'initial')
  // Showing the other one keeps the first connected, and so does losing it.
  client.choose('second')
  assert.equal(client.read().peer?.label, 'Laptop')
  assert.equal(peer('grant')?.online, true)
  await update({ ...both, connections: [linked, { ...second, connected: false }] })
  assert.equal(client.read().peer?.online, false)
  assert.equal(peer('grant')?.online, true)
  // A grant that ends elsewhere leaves the screen alone.
  client.choose('grant')
  await update({ ...both, connections: [linked, { ...second, connected: false, ended: true }] })
  assert.equal(peer('second'), undefined)
  assert.equal(client.read().peer?.grantId, 'grant')
  assert.equal(client.read().error, undefined)
})

test('a slow connect does not stop the checks the other computers depend on', async (t) => {
  hiddenPage(t)
  let checks = 0
  let answer = () => {}
  const client = new RemoteClient(
    async (action) => {
      if (action.kind === 'connect') return new Promise((reply) => (answer = () => reply({ kind: 'ok' })))
      assert.equal(action.kind, 'status')
      checks++
      return {
        kind: 'status',
        status: {
          ...online,
          connections: [
            { ...linked, connected: false },
            { ...linked, grantId: 'other' }
          ]
        }
      }
    },
    async () => assert.fail('Unexpected authorization')
  )
  const stop = client.subscribe(() => {})
  await client.refresh()
  const connecting = client.show(target.hostId, target.grantId)
  await settle()
  const before = checks
  t.mock.timers.tick(4000)
  await settle()
  t.mock.timers.tick(4000)
  await settle()
  assert.equal(client.read().busy, 'connect')
  assert.equal(checks, before + 2)
  answer()
  await connecting
  stop()
})

test('showing this computer keeps drafts until an authoritative directory removes the grant', async (t) => {
  const { client, read, scope, other, update } = await connect(t)
  client.choose()
  assert.equal(client.read().peer, undefined)
  assert.equal(client.read().peers.length, 1)
  assert.equal(read(scope), 'draft')
  await update({ ...online, connections: [], snapshot: { ...directory, bindings: [] } })
  assert.equal(read(scope), undefined)
  assert.equal(read(other), 'draft')
  assert.equal(client.read().dialog, false)
})

test('sign-out releases the view and clears only remote storage even if the gateway fails', async (t) => {
  const { client, read, scope, other, storage, waits } = await connect(t)
  storage.setItem('bytebite.remoteClientOrigin', 'local preference')
  await client.run({ kind: 'signOut' })
  waits[0]!.reply({ kind: 'changed', cursor: 'late', sessionIds: [] })
  await client.refresh()
  await settle()
  assert.equal(client.read().peer, undefined)
  // Without a stored sign-in the form can show again.
  assert.equal(client.read().status?.clientId, null)
  assert.equal(client.read().known, undefined)
  assert.match(client.read().error ?? '', /sign-out/)
  assert.equal(read(scope), undefined)
  assert.equal(read(other), undefined)
  assert.equal(storage.getItem('bytebite.remoteClientOrigin'), 'local preference')
  assert.equal(read(), 'draft')
})

test('an approved request stops waiting and offers the computer', async (t) => {
  hiddenPage(t)
  const request = {
    ...directory.bindings[0]!,
    requestId: 'new-request',
    label: 'Device',
    digits: '1234',
    expiresAtMs: Date.now() + 60000
  }
  let snapshot: RemoteDirectorySnapshot = { ...directory, bindings: [], pending: [request] }
  const client = new RemoteClient(
    async (action) =>
      action.kind === 'request' ? { kind: 'pending', request } : { kind: 'status', status: { ...online, snapshot } },
    async () => assert.fail('Unexpected authorization')
  )
  const stop = client.subscribe(() => {})
  await client.open()
  await client.run({ kind: 'request', hostId: 'host', scopes: ['read'] })
  await settle()
  assert.equal(client.read().pending?.digits, '1234')
  snapshot = { ...directory, bindings: [{ ...directory.bindings[0]!, requestId: 'new-request' }] }
  t.mock.timers.tick(1400)
  await settle()
  assert.equal(client.read().pending, undefined)
  assert.equal(client.read().error, undefined)
  stop()
})

test('a computer that only accepts connections joins with that sign-in before it asks for access', async () => {
  const calls: string[] = []
  let joined = false
  const client = new RemoteClient(
    async (action) => {
      // A real status read crosses to the host and back.
      if (action.kind === 'status') await settle()
      if (action.kind === 'status')
        return { kind: 'status', status: joined ? idle : { ...online, clientId: null, snapshot: null } }
      calls.push(action.kind)
      if (action.kind === 'join') {
        joined = true
        return { kind: 'ok' }
      }
      assert.ok(joined)
      return { kind: 'ok' }
    },
    async () => assert.fail('Unexpected authorization')
  )
  await client.refresh()
  await client.run({ kind: 'rename', endpointId: 'host', label: 'Mac Server' })
  await client.run({ kind: 'rename', endpointId: 'host', label: 'Mac Server' })
  assert.deepEqual(calls, ['join', 'rename', 'rename'])
  assert.equal(client.read().error, undefined)
})

test('a failed first sign-in keeps the one-time code until it is saved and never keeps the password', async (t) => {
  hiddenPage(t)
  const client = new RemoteClient(
    async (action) =>
      action.kind === 'enable'
        ? { kind: 'registrationIncomplete', recoveryCode: 'one-time', message: 'Sign in with your new account.' }
        : { kind: 'status', status: { ...online, clientId: null, snapshot: null } },
    async () => assert.fail('Unexpected authorization')
  )
  const enable = {
    kind: 'enable',
    register: true,
    origin: 'https://Remote.example/',
    label: 'Home',
    username: 'user',
    password: 'do-not-retain'
  } as const
  await client.run(enable)
  await settle()
  client.dismiss()
  await client.refresh()
  assert.equal(client.read().recovery, 'one-time')
  assert.doesNotMatch(JSON.stringify(client.read()), /do-not-retain/)
  client.saved()
  assert.equal(client.read().recovery, undefined)
})

test('Google sign-in opens only the real Google page', async (t) => {
  hiddenPage(t)
  const opened: string[] = []
  const target = 'https://accounts.google.com/o/oauth2/v2/auth?state=token'
  let url = target
  const client = new RemoteClient(
    async (action) => {
      if (action.kind === 'googleStatus') return { kind: 'googleStatus', enabled: true }
      if (action.kind === 'googleBegin') return { kind: 'googleAuthorization', url, expiresAtMs: Date.now() + 60000 }
      return { kind: 'status', status: online }
    },
    async (address) => {
      opened.push(address)
    }
  )
  await client.checkGoogle('https://user:password@remote.example')
  assert.equal(client.read().google, undefined)
  for (url of [
    'https://accounts.google.com.evil.example/o/oauth2/v2/auth',
    'http://accounts.google.com/o/oauth2/v2/auth',
    'https://accounts.google.com/other',
    'https://name@accounts.google.com/o/oauth2/v2/auth'
  ]) {
    await client.checkGoogle('https://remote.example')
    await client.beginGoogle()
  }
  assert.deepEqual(opened, [])
  url = target
  await client.checkGoogle('https://remote.example')
  await client.beginGoogle()
  assert.deepEqual(opened, [target])
  assert.equal(client.read().google, 'code')
})
