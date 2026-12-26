import assert from 'node:assert/strict'
import test from 'node:test'
import React from 'react'
import { renderToStaticMarkup } from 'react-dom/server'
import { RemoteAccess } from '../src/app/remote-access'
import { RemoteClient } from '../src/app/remote-client'
import { RemoteSettings } from '../src/components/remote/remote-settings'
import type {
  RemoteClientAction,
  RemoteClientStatus,
  RemoteDirectoryDevice,
  RemoteHostAction,
  RemoteHostResult,
  RemoteHostStatus,
  RemotePairRequest
} from '../src/generated/contracts'
import { needsJoining } from '../src/app/use-remote-devices'
import { connectionRequests, remoteView } from '../src/screens/remote-access'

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
const off: RemoteHostStatus = { ...online, mode: 'off', origin: null, label: null, username: null, hostId: null }
const device = (
  endpointId: string,
  deviceId: string,
  label: string,
  rest: Partial<RemoteDirectoryDevice> = {}
): RemoteDirectoryDevice => ({
  endpointId,
  deviceId,
  label,
  role: 'client',
  online: true,
  suspended: false,
  lastSeenMs: 0,
  ...rest
})
const signedIn: RemoteClientStatus = {
  origin: online.origin,
  username: 'user',
  label: 'Mac Air',
  suggestedLabel: null,
  clientId: 'air',
  message: null,
  available: true,
  connections: [],
  snapshot: {
    accountId: 'account',
    username: 'user',
    version: 1,
    language: 'en',
    theme: 'system',
    leaseUntilMs: Date.now() + 60000,
    pending: [],
    bindings: [
      { clientId: 'air', hostId: 'server-host', requestId: 'grant', scopes: ['read'], active: true },
      { clientId: 'phone', hostId: 'air-host', requestId: 'pair', scopes: ['read'], active: true }
    ],
    devices: [
      device('air-host', 'air', 'Mac Air', { role: 'host' }),
      device('air', 'air', 'Mac Air'),
      device('server-host', 'server', 'Mac Server', { role: 'host' }),
      device('server', 'server', 'Mac Server'),
      device('windows-host', 'windows', 'Windows', { role: 'host' }),
      device('phone', 'phone', 'iPhone', { kind: 'phone', online: false })
    ]
  }
}

async function open(host: RemoteHostStatus, clientStatus: RemoteClientStatus) {
  const hostCalls: RemoteHostAction[] = []
  const clientCalls: RemoteClientAction[] = []
  const incoming = new RemoteAccess({
    host: async (action) => {
      if (action.kind === 'status') return { kind: 'status', status: host }
      hostCalls.push(action)
      return { kind: 'ok' }
    }
  })
  const client = new RemoteClient(
    async (action) => {
      if (action.kind === 'status') return { kind: 'status', status: clientStatus }
      clientCalls.push(action)
      return { kind: 'ok' }
    },
    async () => assert.fail('Unexpected authorization')
  )
  await incoming.submit({ kind: 'status' })
  await client.refresh()
  const view = () => remoteView(incoming, incoming.read(), client, client.read())
  return { view, page: () => renderToStaticMarkup(<RemoteSettings view={view()} />), hostCalls, clientCalls }
}
const settle = () => new Promise<void>((resolve) => setImmediate(resolve))

test('setup starts at sign-in and offers nothing else until there is an account', async () => {
  const nobody = { ...signedIn, clientId: null, snapshot: null, label: null, username: null, origin: null }
  const { view, page } = await open(off, nobody)
  assert.equal(view().stage, 'signIn')
  assert.match(page(), /aria-current="step".*Sign in/s)
  assert.doesNotMatch(page(), /Your devices|Sign out/)
})

test('a sign-in that cannot be read can be cleared', async () => {
  const broken = { ...signedIn, clientId: null, snapshot: null, message: 'The saved sign-in is damaged.' }
  const { view, page, clientCalls } = await open(off, broken)
  assert.match(page(), /damaged/)
  view().reset?.()
  await settle()
  assert.deepEqual(clientCalls, [{ kind: 'signOut' }])
})

test('each device is one row that offers exactly what it can do', async () => {
  const grants = [{ clientId: 'phone', label: 'iPhone', requestId: 'pair', scopes: ['read' as const] }]
  const { view, page, hostCalls, clientCalls } = await open({ ...online, grants }, signedIn)
  const [server, windows, phone] = view().devices
  assert.deepEqual(
    view().devices.map((item) => item.name),
    ['Mac Server', 'Windows', 'iPhone']
  )
  assert.ok(server?.open)
  assert.ok(windows?.connect && !windows.open)
  assert.ok(!phone?.open && !phone?.connect && phone?.stopAccess)
  assert.doesNotMatch(page(), /server-host|air-host/)

  windows.connect(['read'])
  await settle()
  assert.deepEqual(clientCalls.pop(), { kind: 'request', hostId: 'windows-host', scopes: ['read'] })
  phone.remove()
  await settle()
  assert.deepEqual(hostCalls, [{ kind: 'revoke', clientId: 'phone' }])
  assert.deepEqual(clientCalls.pop(), { kind: 'forget', endpointId: 'phone' })
})

test('keys that signed in separately join one device, and only while this computer is online', async () => {
  const separate = structuredClone(signedIn)
  separate.snapshot!.devices[0]!.deviceId = 'air-host'
  assert.equal(needsJoining({ status: online }, { status: signedIn, peers: [] }), false)
  assert.equal(needsJoining({ status: online }, { status: separate, peers: [] }), true)
  assert.equal(needsJoining({ status: { ...online, mode: 'off' } }, { status: separate, peers: [] }), false)
  assert.equal(needsJoining({ status: online, busy: 'disable' }, { status: separate, peers: [] }), false)
  const { view } = await open(online, separate)
  assert.deepEqual(
    view().devices.map((item) => item.name),
    ['Mac Server', 'Windows', 'iPhone']
  )
})

test('a request is decided with its own digits and only within what it asked for', async () => {
  const request: RemotePairRequest = {
    requestId: 'id',
    clientId: 'client',
    hostId: 'air-host',
    label: 'Phone',
    digits: '02345678',
    scopes: ['read', 'operate', 'terminal'],
    expiresAtMs: Date.now() + 120000
  }
  const status = { ...online, pending: [request] }
  const calls: RemoteHostAction[] = []
  const source = new RemoteAccess({
    host: async (action) => {
      if (action.kind === 'status') return { kind: 'status', status }
      calls.push(action)
      return { kind: 'ok' }
    }
  })
  await source.submit({ kind: 'status' })
  const decision: Extract<RemoteHostAction, { kind: 'decide' }> = {
    kind: 'decide',
    requestId: 'id',
    clientId: 'client',
    digits: '02345678',
    approve: true,
    scopes: ['read']
  }
  await source.submit({ ...decision, scopes: ['terminal'] })
  await source.submit({ ...decision, scopes: ['read', 'fileWrite'] })
  await source.submit({ ...decision, clientId: 'other' })
  await source.submit({ ...decision, digits: '12345678' })
  assert.deepEqual(calls, [])
  connectionRequests(source, source.read())[0]!.decide(true, ['read'])
  await settle()
  assert.deepEqual(calls, [decision])
  status.pending = [{ ...request, expiresAtMs: Date.now() - 1 }]
  await source.submit({ kind: 'status' })
  await source.submit(decision)
  assert.deepEqual(calls, [decision])
})

test('a failed status read hides requests and never removes the way to turn access off', async () => {
  let status: RemoteHostStatus | undefined = {
    ...online,
    pending: [
      {
        requestId: 'id',
        clientId: 'client',
        hostId: 'air-host',
        label: 'Phone',
        digits: '02345678',
        scopes: ['read'],
        expiresAtMs: Date.now() + 120000
      }
    ]
  }
  const source = new RemoteAccess({
    host: async (action) => {
      if (action.kind === 'disable') {
        status = { ...online, mode: 'off' }
        return { kind: 'ok' }
      }
      if (!status) throw new Error('unreachable')
      return { kind: 'status', status }
    }
  })
  const client = new RemoteClient(
    async () => ({ kind: 'status', status: signedIn }),
    async () => {}
  )
  await client.refresh()
  const computer = () => remoteView(source, source.read(), client, client.read()).computer
  await source.submit({ kind: 'status' })
  assert.equal(connectionRequests(source, source.read()).length, 1)
  status = undefined
  await source.submit({ kind: 'status' })
  assert.equal(connectionRequests(source, source.read()).length, 0)
  assert.equal(computer().allowed, true)
  assert.equal(computer().allowBusy, false)
  computer().allow(false)
  await settle()
  assert.equal(computer().allowed, false)
})

test('turning off interrupts a slow command and ignores its late result', async () => {
  let finish!: (result: RemoteHostResult) => void
  let status = online
  const source = new RemoteAccess({
    host: async (action) => {
      if (action.kind === 'revoke')
        return new Promise<RemoteHostResult>((_, reject) => {
          finish = () => reject(new Error('late'))
        })
      if (action.kind === 'disable') status = { ...online, mode: 'off' }
      return action.kind === 'status' ? { kind: 'status', status } : { kind: 'ok' }
    }
  })
  await source.submit({ kind: 'status' })
  const slow = source.submit({ kind: 'revoke', clientId: 'phone' })
  await source.submit({ kind: 'disable' })
  finish({ kind: 'ok' })
  await slow
  assert.equal(source.read().status?.mode, 'off')
  assert.equal(source.read().error, undefined)
})

test('the window shares one status poll while enabled, with no polling when off or unmounted', async (t) => {
  t.mock.timers.enable({ apis: ['setTimeout'] })
  let reads = 0
  let status = off
  const source = new RemoteAccess({
    host: async (action) => {
      if (action.kind === 'status') {
        reads++
        return { kind: 'status', status }
      }
      status = action.kind === 'resume' ? online : off
      return { kind: 'ok' }
    }
  })
  const sidebar = source.subscribe(() => {})
  const page = source.subscribe(() => {})
  await settle()
  t.mock.timers.tick(30000)
  assert.equal(reads, 1)
  await source.submit({ kind: 'resume' })
  assert.equal(reads, 2)
  t.mock.timers.tick(2000)
  assert.equal(reads, 2)
  t.mock.timers.tick(1000)
  assert.equal(reads, 3)
  await source.submit({ kind: 'disable' })
  t.mock.timers.tick(30000)
  assert.equal(reads, 4)
  await source.submit({ kind: 'resume' })
  page()
  sidebar()
  t.mock.timers.tick(30000)
  assert.equal(reads, 5)
})

test('a request set aside stays reviewable, and each one is set aside on its own', async () => {
  const request = (id: string): RemotePairRequest => ({
    requestId: id,
    clientId: 'client-' + id,
    hostId: 'air-host',
    label: 'Phone ' + id,
    digits: '02345678',
    scopes: ['read'],
    expiresAtMs: Date.now() + 120000
  })
  const source = new RemoteAccess({
    host: async () => ({ kind: 'status', status: { ...online, pending: [request('a'), request('b')] } })
  })
  await source.submit({ kind: 'status' })
  const waiting = () => connectionRequests(source, source.read()).filter((item) => !item.postponed)
  waiting()[0]!.postpone()
  waiting()[0]!.postpone()
  assert.deepEqual(waiting(), [])
  connectionRequests(source, source.read())[1]!.review()
  assert.deepEqual(
    waiting().map((item) => item.id),
    ['b']
  )
})

test('an unreachable directory keeps the known devices and never claims there are none', async () => {
  let status = signedIn
  const incoming = new RemoteAccess({ host: async () => ({ kind: 'status', status: online }) })
  const client = new RemoteClient(
    async () => ({ kind: 'status', status }),
    async () => {}
  )
  await incoming.submit({ kind: 'status' })
  await client.refresh()
  status = { ...signedIn, snapshot: null, available: false, message: 'Cannot reach the ByteBite gateway.' }
  await client.refresh()
  const view = remoteView(incoming, incoming.read(), client, client.read())
  assert.match(view.error ?? '', /Cannot reach/)
  assert.equal(view.devices.length, 3)
  assert.ok(view.devices.every((item) => !item.online && !item.open && !item.connect))
  const page = renderToStaticMarkup(<RemoteSettings view={{ ...view, devices: [] }} />)
  assert.doesNotMatch(page, /No other devices yet/)
})

test('access that is on but unreachable still reads as on and can be turned off', async () => {
  const { view, hostCalls } = await open({ ...online, mode: 'unavailable', message: 'Cannot reach it.' }, signedIn)
  assert.equal(view().computer.allowed, true)
  view().computer.allow(false)
  await settle()
  assert.deepEqual(hostCalls, [{ kind: 'disable' }])
})

test('an approval that fails says so', async () => {
  const request: RemotePairRequest = {
    requestId: 'id',
    clientId: 'client',
    hostId: 'air-host',
    label: 'Phone',
    digits: '02345678',
    scopes: ['read'],
    expiresAtMs: Date.now() + 120000
  }
  const source = new RemoteAccess({
    host: async (action) => {
      if (action.kind === 'decide') throw new Error('That request expired.')
      return { kind: 'status', status: { ...online, pending: [request] } }
    }
  })
  await source.submit({ kind: 'status' })
  connectionRequests(source, source.read())[0]!.decide(true, ['read'])
  await settle()
  assert.equal(source.read().unapproved, 'That request expired.')
  source.acknowledge()
  assert.equal(source.read().unapproved, undefined)
})
