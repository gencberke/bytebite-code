import assert from 'node:assert/strict'
import test from 'node:test'
import { JSDOM } from 'jsdom'
import { RemoteAccess } from '../src/app/remote-access'
import { RemoteClient } from '../src/app/remote-client'
import { ComposerDraftStorage } from '../src/app/composer-draft-storage'
import { connectionRequests, remoteView } from '../src/screens/remote-access'
import type {
  RemoteClientStatus,
  RemoteDirectorySnapshot,
  RemoteHostAction,
  RemoteHostStatus,
  RemotePairRequest,
  RemoteResponse
} from '../src/generated/contracts'

const online: RemoteHostStatus = {
  mode: 'online',
  message: null,
  origin: 'https://remote.example',
  label: 'Mac Air',
  username: 'user',
  hostId: 'air-host',
  grants: [],
  connected: [],
  devices: [],
  pending: [],
  activity: [],
  pendingRevocations: 0
}
const device = (endpointId: string, label: string, role: 'host' | 'client' = 'client') => ({
  endpointId,
  deviceId: endpointId,
  label,
  role,
  online: true,
  suspended: false,
  lastSeenMs: 0
})
const directory: RemoteDirectorySnapshot = {
  accountId: 'account',
  username: 'user',
  version: 1,
  language: 'en',
  theme: 'system',
  leaseUntilMs: Date.now() + 60000,
  pending: [],
  bindings: [
    { clientId: 'air', hostId: 'server-host', requestId: 'grant', scopes: ['read'], active: true },
    { clientId: 'phone', hostId: 'air-host', requestId: 'pair', scopes: ['read', 'operate'], active: true }
  ],
  devices: [
    device('air-host', 'Mac Air', 'host'),
    device('air', 'Mac Air'),
    device('server-host', 'Mac Server', 'host'),
    device('server', 'Mac Server'),
    device('phone', 'iPhone')
  ]
}
const signedIn: RemoteClientStatus = {
  origin: online.origin,
  username: 'user',
  label: 'Mac Air',
  suggestedLabel: null,
  clientId: 'air',
  message: null,
  available: true,
  connections: [],
  snapshot: directory
}
const settle = () => new Promise<void>((resolve) => setImmediate(resolve))

test('a device row grants and retracts Session management consent on its exact grant', async () => {
  const calls: RemoteHostAction[] = []
  let controls = false
  const grant = () => ({
    clientId: 'phone',
    label: 'iPhone',
    requestId: 'pair',
    scopes: ['read' as const, 'operate' as const],
    ...(controls ? { sessionControls: true } : {})
  })
  const source = new RemoteAccess({
    host: async (action) => {
      if (action.kind === 'status') return { kind: 'status', status: { ...online, grants: [grant()] } }
      calls.push(action)
      return { kind: 'ok' }
    }
  })
  const client = new RemoteClient(
    async () => ({ kind: 'status', status: signedIn }),
    async () => assert.fail('Unexpected authorization')
  )
  await source.submit({ kind: 'status' })
  await client.refresh()
  const phone = () =>
    remoteView(source, source.read(), client, client.read()).devices.find((item) => item.name === 'iPhone')
  assert.equal(phone()?.manage?.granted, false)
  assert.equal(phone()?.manage?.canGrant, true)
  phone()?.manage?.change(true)
  await settle()
  assert.deepEqual(calls.pop(), {
    kind: 'setSessionControls',
    clientId: 'phone',
    requestId: 'pair',
    allow: true
  })
  controls = true
  await source.submit({ kind: 'status' })
  assert.equal(phone()?.manage?.granted, true)
  phone()?.manage?.change(false)
  await settle()
  assert.deepEqual(calls.pop(), {
    kind: 'setSessionControls',
    clientId: 'phone',
    requestId: 'pair',
    allow: false
  })
})

test('an incoming approval carries Session management consent only when explicitly chosen', async () => {
  const request: RemotePairRequest = {
    requestId: 'id',
    clientId: 'client',
    hostId: 'air-host',
    label: 'Phone',
    digits: '02345678',
    scopes: ['read', 'operate'],
    expiresAtMs: Date.now() + 120000
  }
  const calls: RemoteHostAction[] = []
  const source = new RemoteAccess({
    host: async (action) => {
      if (action.kind === 'status') return { kind: 'status', status: { ...online, pending: [request] } }
      calls.push(action)
      return { kind: 'ok' }
    }
  })
  await source.submit({ kind: 'status' })
  const decide = () => connectionRequests(source, source.read())[0]!
  decide().decide(true, ['read', 'operate'], true)
  await settle()
  assert.deepEqual(calls.pop(), {
    kind: 'decide',
    requestId: 'id',
    clientId: 'client',
    digits: '02345678',
    approve: true,
    scopes: ['read', 'operate'],
    sessionControls: true
  })
  decide().decide(true, ['read', 'operate'])
  await settle()
  assert.deepEqual(calls.pop(), {
    kind: 'decide',
    requestId: 'id',
    clientId: 'client',
    digits: '02345678',
    approve: true,
    scopes: ['read', 'operate']
  })
  decide().decide(false, [], true)
  await settle()
  assert.deepEqual(calls.pop(), {
    kind: 'decide',
    requestId: 'id',
    clientId: 'client',
    digits: '02345678',
    approve: false,
    scopes: []
  })
})

test('re-negotiated features update in place without purging drafts', async (t) => {
  const dom = new JSDOM('', { url: 'https://example.invalid' })
  const previous = Object.getOwnPropertyDescriptor(globalThis, 'window')
  Object.defineProperty(globalThis, 'window', { value: dom.window, configurable: true })
  t.after(() => {
    if (previous) Object.defineProperty(globalThis, 'window', previous)
    else Reflect.deleteProperty(globalThis, 'window')
    dom.window.close()
  })
  const target = { hostId: 'server-host', grantId: 'grant' }
  const linked = (features: string[] | undefined, connected = true) => ({
    ...target,
    connected,
    cursor: 'initial',
    ended: false,
    message: null,
    ...(features ? { features } : {})
  })
  let status: RemoteClientStatus = { ...signedIn, connections: [linked(['catalog'])] }
  const client = new RemoteClient(
    async (action) => {
      if (action.kind === 'status') return { kind: 'status', status }
      if (action.kind === 'connect') return { kind: 'ok' }
      assert.equal(action.kind, 'exchange')
      assert.equal(action.operation.kind, 'wait')
      return { kind: 'response', response: await new Promise<RemoteResponse>(() => {}) }
    },
    async () => assert.fail('Unexpected authorization')
  )
  const drafts = new ComposerDraftStorage(JSON.stringify(['account', target.hostId, 'air', target.grantId]))
  drafts.read()
  drafts.write('test', 'draft')
  const read = () =>
    new ComposerDraftStorage(JSON.stringify(['account', target.hostId, 'air', target.grantId])).read().test?.text
  await client.refresh()
  await client.show(target.hostId, target.grantId)
  assert.deepEqual(client.read().peer?.features, ['catalog'])
  status = { ...signedIn, connections: [linked(undefined, false)] }
  await client.refresh()
  assert.equal(client.read().peer?.online, false)
  assert.equal(read(), 'draft')
  status = { ...signedIn, connections: [linked(['catalog', 'sessionControls'], true)] }
  await client.refresh()
  assert.equal(client.read().peer?.online, true)
  assert.deepEqual(client.read().peer?.features, ['catalog', 'sessionControls'])
  assert.equal(read(), 'draft')
  status = { ...signedIn, connections: [linked(['catalog'], true)] }
  await client.refresh()
  assert.deepEqual(client.read().peer?.features, ['catalog'])
  assert.equal(read(), 'draft')
})
