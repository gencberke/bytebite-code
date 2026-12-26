import assert from 'node:assert/strict'
import test from 'node:test'
import React from 'react'
import { renderToStaticMarkup } from 'react-dom/server'
import { RemoteAccess } from '../src/app/remote-access'
import type {
  RemoteHostAction,
  RemoteHostResult,
  RemoteHostStatus,
  RemotePairRequest
} from '../src/generated/contracts'
import { hostView } from '../src/screens/remote-access'
import { RemoteSettings } from '../src/components/remote/remote-settings'

const online: RemoteHostStatus = {
  mode: 'online',
  message: null,
  origin: 'https://remote.example',
  label: 'Workstation',
  username: 'user',
  hostId: 'host',
  grants: [],
  connected: [],
  devices: [],
  pending: [],
  activity: [],
  pendingRevocations: 0
}
const off: RemoteHostStatus = { ...online, mode: 'off', origin: null, label: null, username: null, hostId: null }
function settings(source: RemoteAccess) {
  return renderToStaticMarkup(
    <RemoteSettings view={hostView(source, source.read())} clientOrigin="" onConnect={source.openClient} />
  )
}

test('local use needs no account and opening a client cannot enable incoming access', async () => {
  const calls: RemoteHostAction[] = []
  const clients: string[] = []
  const source = new RemoteAccess({
    host: async (action) => {
      calls.push(action)
      return { kind: 'status', status: off }
    },
    openAuthorization: async () => assert.fail('Unexpected authorization'),
    openClient: async (origin) => {
      clients.push(origin)
    }
  })
  await source.submit({ kind: 'status' })
  const page = settings(source)
  assert.match(page, /Sign in and turn on/)
  assert.doesNotMatch(page, /Create code|Approve pairing|Turn off remote access/)
  await source.submit({ kind: 'invite' })
  for (const invalid of [
    'http://remote.example',
    'https://user:pass@remote.example',
    'https://remote.example/#token',
    'https://remote.example/path'
  ])
    await assert.rejects(source.openClient(invalid))
  await source.openClient('https://Remote.example:8443/')
  assert.deepEqual(clients, ['https://remote.example:8443'])
  assert.deepEqual(calls, [{ kind: 'status' }])
})

test('pairing shows session creation authority and approves only a requested subset containing Read', async () => {
  const request: RemotePairRequest = {
    requestId: 'id',
    clientId: 'client',
    hostId: 'host',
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
    },
    openAuthorization: async () => assert.fail('Unexpected authorization'),
    openClient: async () => {}
  })
  await source.submit({ kind: 'status' })
  const page = settings(source)
  assert.match(page, /02345678/)
  assert.match(page, /Start new sessions, send messages and stop turns/)
  assert.match(page, /Run an interactive shell/)
  assert.match(page, /outside the workspace/)
  assert.doesNotMatch(page, /Upload and replace/)
  assert.match(page, /<button[^>]*disabled=""[^>]*>Approve pairing/)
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
  await source.submit(decision)
  assert.deepEqual(calls, [decision])
  status.pending = [{ ...request, expiresAtMs: Date.now() - 1 }]
  await source.submit({ kind: 'status' })
  await source.submit(decision)
  assert.deepEqual(calls, [decision])
})

test('only confirmed online status permits pairing and a failed read never removes the cutoff', async () => {
  let status: RemoteHostStatus | undefined = online
  const source = new RemoteAccess({
    host: async (action) => {
      if (action.kind === 'invite')
        return { kind: 'invitation', code: 'ABCDEF234567', hostId: 'host', expiresAtMs: Date.now() + 120000 }
      if (action.kind === 'disable') {
        status = { ...online, mode: 'off' }
        return { kind: 'ok' }
      }
      if (!status) throw new Error('unreachable')
      return { kind: 'status', status }
    },
    openAuthorization: async () => assert.fail('Unexpected authorization'),
    openClient: async () => {}
  })
  await source.submit({ kind: 'status' })
  await source.submit({ kind: 'invite' })
  assert.equal(hostView(source, source.read()).invitation?.url, 'https://remote.example/#pair=ABCDEF234567&host=host')
  assert.match(settings(source), /ABCDEF234567/)
  status = undefined
  await source.submit({ kind: 'status' })
  assert.doesNotMatch(settings(source), /ABCDEF234567|Create code/)
  assert.match(settings(source), /Turn off remote access/)
  await source.submit({ kind: 'disable' })
  assert.match(settings(source), /Turn on remote access/)
  assert.doesNotMatch(settings(source), /Turn off remote access/)
})

test('turning off interrupts an invitation and ignores its late result', async () => {
  let finish!: (result: RemoteHostResult) => void
  const waiting = new Promise<RemoteHostResult>((resolve) => {
    finish = resolve
  })
  let status = online
  const source = new RemoteAccess({
    host: async (action) => {
      if (action.kind === 'invite') return waiting
      if (action.kind === 'disable') {
        status = { ...online, mode: 'off' }
        return { kind: 'ok' }
      }
      return { kind: 'status', status }
    },
    openAuthorization: async () => assert.fail('Unexpected authorization'),
    openClient: async () => {}
  })
  await source.submit({ kind: 'status' })
  const action = source.submit({ kind: 'invite' })
  await source.submit({ kind: 'disable' })
  finish({ kind: 'invitation', hostId: 'host', code: 'EXPIRED', expiresAtMs: Date.now() + 10000 })
  await action
  assert.equal(source.read().status?.mode, 'off')
  assert.equal(source.read().invitation, undefined)
})

test('recovery is shown once and stopping activity, revoking and suspending target distinct identities', async () => {
  const actions: RemoteHostAction[] = []
  const status: RemoteHostStatus = {
    ...online,
    connected: ['client'],
    devices: [{ endpointId: 'client', label: 'Tablet', online: true, role: 'client', suspended: false, lastSeenMs: 0 }],
    grants: [{ clientId: 'client', label: 'Tablet', requestId: 'pair', scopes: ['read', 'terminal'] }],
    activity: [
      {
        device: 'client',
        sessionId: 'session',
        label: 'Build',
        id: 'shell',
        kind: 'terminal',
        attached: false,
        offset: 0,
        size: 0
      }
    ]
  }
  const source = new RemoteAccess({
    host: async (action) => {
      if (action.kind === 'status') return { kind: 'status', status }
      if (action.kind === 'enable') return { kind: 'enabled', recoveryCode: 'one-time-secret' }
      actions.push(action)
      return { kind: 'ok' }
    },
    openAuthorization: async () => assert.fail('Unexpected authorization'),
    openClient: async () => {}
  })
  await source.submit({
    kind: 'enable',
    register: true,
    label: 'Workstation',
    origin: online.origin!,
    username: 'user',
    password: 'do-not-retain'
  })
  assert.match(settings(source), /one-time-secret/)
  assert.doesNotMatch(JSON.stringify(source.read()), /do-not-retain/)
  source.dismissRecovery()
  await source.submit({ kind: 'status' })
  assert.doesNotMatch(settings(source), /one-time-secret/)
  assert.match(settings(source), /End shell/)
  const view = () => hostView(source, source.read())
  view().activity[0]!.stop()
  await new Promise<void>((resolve) => setImmediate(resolve))
  view().paired[0]!.revoke()
  await new Promise<void>((resolve) => setImmediate(resolve))
  view().devices[0]!.suspend()
  assert.deepEqual(actions, [
    { kind: 'stopActivity', id: 'shell' },
    { kind: 'revoke', clientId: 'client' },
    { kind: 'suspend', endpointId: 'client' }
  ])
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
    },
    openAuthorization: async () => assert.fail('Unexpected authorization'),
    openClient: async () => {}
  })
  const sidebar = source.subscribe(() => {})
  const page = source.subscribe(() => {})
  await new Promise<void>((resolve) => setImmediate(resolve))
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

test('Google enrollment is opt-in, origin-bound and single-use even when enrollment fails', async (t) => {
  t.mock.timers.enable({ apis: ['setTimeout'] })
  const origin = online.origin!
  const target = 'https://accounts.google.com/o/oauth2/v2/auth?state=browser-token'
  const opened: string[] = []
  let url = target
  let supported = false
  let probes = 0
  let attempts = 0
  const source = new RemoteAccess({
    openClient: async () => {},
    openAuthorization: async (url) => {
      opened.push(url)
    },
    host: async (action) => {
      if (action.kind === 'googleStatus') {
        probes++
        return { kind: 'googleStatus', enabled: supported }
      }
      if (action.kind === 'googleBegin')
        return {
          kind: 'googleAuthorization',
          url,
          pollSecret: 'poll-secret',
          expiresAtMs: Date.now() + 60000
        }
      if (action.kind === 'googleEnable') {
        attempts++
        throw new Error(JSON.stringify(action))
      }
      return { kind: 'status', status: off }
    }
  })
  await source.submit({ kind: 'status' })
  await source.checkGoogle('https://user:password@remote.example')
  assert.equal(probes, 0)
  await source.checkGoogle(origin)
  assert.doesNotMatch(settings(source), /Continue with Google/)
  supported = true
  await source.checkGoogle(origin)
  assert.match(settings(source), /Continue with Google/)
  for (url of [
    'https://accounts.google.com.evil.example/o/oauth2/v2/auth',
    'http://accounts.google.com/o/oauth2/v2/auth',
    'https://accounts.google.com/other',
    'https://name@accounts.google.com/o/oauth2/v2/auth'
  ])
    await source.beginGoogle()
  assert.deepEqual(opened, [])
  url = target
  await source.beginGoogle()
  assert.deepEqual(opened, [target])
  assert.match(settings(source), /8-digit code/)
  assert.doesNotMatch(JSON.stringify(source.read()), /browser-token|poll-secret/)
  const finish = (address = origin) => source.finishGoogle(address, 'Home', '01234567')
  source.cancelGoogle()
  await finish()
  await source.checkGoogle(origin)
  await source.beginGoogle()
  await finish('https://other.example')
  await source.checkGoogle(origin)
  await source.beginGoogle()
  t.mock.timers.tick(61000)
  await finish()
  assert.equal(attempts, 0)
  assert.match(settings(source), /code expired/)
  await source.beginGoogle()
  await finish()
  await finish()
  assert.equal(attempts, 1)
  assert.match(settings(source), /Google sign-in failed/)
  assert.doesNotMatch(JSON.stringify(source.read()), /browser-token|poll-secret|01234567/)
})

test('partial registration keeps recovery visible across status refreshes until explicitly saved', async () => {
  const source = new RemoteAccess({
    openClient: async () => {},
    openAuthorization: async () => {},
    host: async (action) =>
      action.kind === 'enable'
        ? { kind: 'registrationIncomplete', recoveryCode: 'private-code', message: 'error containing private-code' }
        : { kind: 'status', status: off }
  })
  await source.submit({
    kind: 'enable',
    register: true,
    origin: online.origin!,
    label: 'Home',
    username: 'user',
    password: 'do-not-retain'
  })
  assert.match(settings(source), /account was created/)
  assert.doesNotMatch(source.read().error ?? '', /private-code|do-not-retain/)
  await source.submit({ kind: 'status' })
  assert.match(settings(source), /private-code/)
  assert.doesNotMatch(settings(source), /Sign in and turn on/)
  source.dismissRecovery()
  assert.doesNotMatch(settings(source), /private-code/)
  assert.match(settings(source), /Sign in and turn on/)
})

const registration = {
  kind: 'enable',
  register: true,
  origin: 'https://Remote.example/',
  label: 'Home',
  username: 'User',
  password: 'not-in-state'
} as const

function interruptedRegistration() {
  let complete!: (result: RemoteHostResult) => void
  let cutoff!: () => void
  let status = off
  const calls: string[] = []
  const source = new RemoteAccess({
    openClient: async () => {},
    openAuthorization: async () => {},
    host: async (action) => {
      calls.push(action.kind)
      if (action.kind === 'enable')
        return new Promise<RemoteHostResult>((resolve) => {
          complete = resolve
        })
      if (action.kind === 'disable')
        return new Promise<RemoteHostResult>((resolve) => {
          cutoff = () => resolve({ kind: 'ok' })
        })
      return { kind: 'status', status }
    }
  })
  const enrolling = source.submit(registration)
  assert.match(settings(source), /Turn off remote access/)
  const disabling = source.submit({ kind: 'disable' })
  assert.deepEqual(calls, ['enable', 'disable'])
  return {
    source,
    calls,
    async finish(result: RemoteHostResult) {
      complete(result)
      await enrolling
    },
    async turnOff(next: RemoteHostStatus) {
      status = next
      cutoff()
      await disabling
    }
  }
}

test('successful registration can deliver recovery while cutoff is pending without restoring incoming access', async () => {
  const { source, finish, turnOff, calls } = interruptedRegistration()
  await finish({ kind: 'enabled', recoveryCode: 'late-code' })
  assert.equal(source.read().busy, 'disable')
  assert.match(settings(source), /late-code/)
  await turnOff({ ...online, mode: 'off' })
  await source.submit({ kind: 'signOut' })
  assert.deepEqual(calls, ['enable', 'disable', 'status'])
  assert.match(settings(source), /late-code/)
  assert.doesNotMatch(settings(source), /Create code|Turn off remote access/)
  assert.match(settings(source), /Turn on remote access/)
  source.dismissRecovery()
  await source.submit({ kind: 'signOut' })
  assert.ok(calls.includes('signOut'))
  assert.doesNotMatch(settings(source), /late-code/)
})

test('a late partial registration after cutoff and navigation keeps the code for the creating account until saved', async () => {
  const { source, finish, turnOff, calls } = interruptedRegistration()
  await turnOff(off)
  const leave = source.subscribe(() => {})
  leave()
  await source.submit({ ...registration, username: 'other' })
  assert.equal(calls.filter((kind) => kind === 'enable').length, 1)
  assert.doesNotMatch(settings(source), /Sign in and turn on|Turn off remote access/)
  await finish({ kind: 'registrationIncomplete', recoveryCode: 'late-code', message: 'not-in-state' })
  await source.submit({ kind: 'status' })
  assert.match(settings(source), /late-code/)
  assert.match(settings(source), /user · https:\/\/remote.example/)
  assert.doesNotMatch(JSON.stringify(source.read()), /not-in-state/)
  assert.doesNotMatch(settings(source), /Sign in and turn on|Turn off remote access/)
  source.dismissRecovery()
  assert.match(settings(source), /Sign in and turn on/)
  assert.doesNotMatch(settings(source), /late-code/)
})

test('a registration result cannot supply recovery for another user or gateway', async () => {
  for (const other of [
    { ...online, username: 'other' },
    { ...online, origin: 'https://other.example' }
  ]) {
    const { source, finish, turnOff } = interruptedRegistration()
    await turnOff(other)
    await finish({ kind: 'enabled', recoveryCode: 'wrong-account-code' })
    assert.equal(source.read().recovery, undefined)
    assert.equal(source.read().registration, undefined)
    assert.doesNotMatch(settings(source), /wrong-account-code/)
  }
})
