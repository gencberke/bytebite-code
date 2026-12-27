import assert from 'node:assert/strict'
import test from 'node:test'
import type {
  RemoteAgentCall,
  RemoteAgentReply,
  RemoteModelCatalog,
  RemoteModelOption
} from '../src/generated/contracts'
import type { Request } from '../src/remote-source/history-reader'
import type { RemotePeer } from '../src/remote-source/peer'
import { createRemoteModels, remoteModelSelection } from '../src/remote-source/session-models'

type SetModelCall = Extract<RemoteAgentCall, { kind: 'setModel' }>

const modelA: RemoteModelOption = {
  id: 'model-a',
  label: 'Model A',
  efforts: ['low', 'high'],
  defaultEffort: 'low',
  isDefault: true
}
const modelB: RemoteModelOption = {
  id: 'model-b',
  label: 'Model B',
  efforts: [],
  isDefault: false
}

function catalog(overrides: Partial<RemoteModelCatalog> = {}): RemoteModelCatalog {
  return {
    sessionId: 'session',
    provider: 'Test provider',
    revision: 'rev-1',
    selection: { provider: 'Test provider', model: 'model-a', effort: 'low' },
    models: [modelA, modelB],
    editable: true,
    truncated: false,
    ...overrides
  }
}

function peer(scopes: RemotePeer['scopes'] = ['read', 'operate'], online = true): RemotePeer {
  return {
    accountId: 'account',
    hostId: 'host',
    deviceId: 'device',
    grantId: 'grant',
    label: 'Host',
    online,
    scopes,
    cursor: 'cursor',
    agent: async () => assert.fail('Unexpected agent call'),
    io: async () => assert.fail('Unexpected file call')
  }
}

function host(initial: RemoteModelCatalog, beforeSet?: (call: SetModelCall) => Promise<void> | void) {
  const calls: RemoteAgentCall[] = []
  let current = initial
  let sets = 0
  const request = (async (call: RemoteAgentCall) => {
    calls.push(call)
    if (call.kind === 'models') return { kind: 'models', catalog: current } satisfies RemoteAgentReply
    if (call.kind === 'setModel') {
      sets++
      await beforeSet?.(call)
      current = {
        ...current,
        revision: `rev-${sets + 1}`,
        selection: { ...call.selection }
      }
      return { kind: 'accepted' } satisfies RemoteAgentReply
    }
    throw new Error('Unexpected host call')
  }) as Request
  return {
    request,
    calls,
    setCalls: () => calls.filter((call): call is SetModelCall => call.kind === 'setModel'),
    catalog: () => current,
    replace(next: RemoteModelCatalog) {
      current = next
    }
  }
}

test('selections stay inside the current provider and its supported efforts', () => {
  const current = catalog()
  assert.deepEqual(remoteModelSelection(current, { provider: 'Test provider', model: 'model-a', effort: null }), {
    ok: true,
    selection: { provider: 'Test provider', model: 'model-a', effort: null }
  })
  assert.deepEqual(remoteModelSelection(current, { provider: 'Test provider', model: 'model-b', effort: null }), {
    ok: true,
    selection: { provider: 'Test provider', model: 'model-b', effort: null }
  })
  assert.equal(remoteModelSelection(current, { provider: 'Other', model: 'model-a', effort: 'low' }).ok, false)
  assert.equal(remoteModelSelection(current, { provider: 'Test provider', model: 'missing', effort: null }).ok, false)
  assert.equal(remoteModelSelection(current, { provider: 'Test provider', model: 'model-b', effort: 'high' }).ok, false)
  assert.equal(
    remoteModelSelection(current, { provider: 'Test provider', model: 'model-a', effort: 'extreme' }).ok,
    false
  )
})

test('models load, select the next turn, refuse mode changes and refresh the revision', async () => {
  const source = host(catalog())
  const models = createRemoteModels({ request: source.request, peer: () => peer() })
  const loaded = await models.load('session')
  assert.equal(loaded?.revision, 'rev-1')
  assert.equal(models.read('session').catalog?.editable, true)
  assert.equal(models.read('session').configuring, false)

  const refusedMode = await models.configure('session', { runtimeMode: 'full' }, 'mode-change')
  assert.equal(refusedMode.accepted, false)
  assert.match(refusedMode.error ?? '', /host computer/)
  const refusedProvider = await models.configure(
    'session',
    { selection: { provider: 'Other', model: 'model-a', effort: 'low' } },
    'provider-change'
  )
  assert.equal(refusedProvider.accepted, false)
  assert.equal(source.setCalls().length, 0)

  const receipt = await models.configure(
    'session',
    { selection: { provider: 'Test provider', model: 'model-a', effort: 'high' } },
    'select-high'
  )
  assert.equal(receipt.accepted, true)
  assert.equal(receipt.commandId, 'select-high')
  assert.deepEqual(
    source.setCalls().map((call) => ({
      sessionId: call.sessionId,
      revision: call.revision,
      intentId: call.intentId,
      selection: call.selection
    })),
    [
      {
        sessionId: 'session',
        revision: 'rev-1',
        intentId: 'select-high',
        selection: { provider: 'Test provider', model: 'model-a', effort: 'high' }
      }
    ]
  )
  assert.deepEqual(
    source.calls.map((call) => call.kind),
    ['models', 'setModel', 'models']
  )
  const state = models.read('session')
  assert.equal(state.configuring, false)
  assert.equal(state.stale, false)
  assert.equal(state.catalog?.revision, 'rev-2')
  assert.deepEqual(state.catalog?.selection, {
    provider: 'Test provider',
    model: 'model-a',
    effort: 'high'
  })
  models.close()
})

test('an archived catalog refuses selection without contacting SetModel', async () => {
  const source = host(catalog({ editable: false, reason: 'Archived sessions are read-only.' }))
  const models = createRemoteModels({ request: source.request, peer: () => peer() })
  await models.load('session')
  const receipt = await models.configure(
    'session',
    { selection: { provider: 'Test provider', model: 'model-b', effort: null } },
    'archived'
  )
  assert.equal(receipt.accepted, false)
  assert.equal(receipt.error, 'Archived sessions are read-only.')
  assert.equal(source.setCalls().length, 0)
  models.close()
})

test('a stale or lost selection reconciles through Models and is never replayed automatically', async () => {
  const source = host(catalog(), (call) => {
    if (call.revision === 'rev-1') throw new Error('State changed. Refresh before trying again.')
  })
  const models = createRemoteModels({ request: source.request, peer: () => peer() })
  await models.load('session')
  // Another client changed the Session, so the cached revision is stale.
  source.replace(catalog({ revision: 'rev-2' }))
  const stale = await models.configure(
    'session',
    { selection: { provider: 'Test provider', model: 'model-b', effort: null } },
    'stale-1'
  )
  assert.equal(stale.accepted, false)
  assert.match(stale.error ?? '', /State changed/)
  assert.match(stale.error ?? '', /refreshed/)
  assert.equal(source.setCalls().length, 1)
  assert.equal(models.read('session').catalog?.revision, 'rev-2')
  assert.equal(models.read('session').stale, false)
  const retry = await models.configure(
    'session',
    { selection: { provider: 'Test provider', model: 'model-b', effort: null } },
    'fresh-1'
  )
  assert.equal(retry.accepted, true)
  assert.equal(source.setCalls().at(-1)?.revision, 'rev-2')
  assert.equal(models.read('session').catalog?.revision, 'rev-3')
  models.close()
})

test('only one selection runs at a time, scopes gate calls and late replies are dropped', async () => {
  let release!: () => void
  let entered!: () => void
  const gate = new Promise<void>((resolve) => (release = resolve))
  const started = new Promise<void>((resolve) => (entered = resolve))
  const source = host(catalog(), async () => {
    entered()
    await gate
  })
  const models = createRemoteModels({ request: source.request, peer: () => peer() })
  await models.load('session')
  const first = models.configure(
    'session',
    { selection: { provider: 'Test provider', model: 'model-a', effort: 'high' } },
    'first'
  )
  await started
  const second = await models.configure(
    'session',
    { selection: { provider: 'Test provider', model: 'model-a', effort: 'low' } },
    'second'
  )
  assert.equal(second.accepted, false)
  assert.match(second.error ?? '', /Wait for the model change/)
  release()
  assert.equal((await first).accepted, true)
  assert.equal(source.setCalls().length, 1)

  const offline = createRemoteModels({ request: source.request, peer: () => peer(['read', 'operate'], false) })
  const offlineReceipt = await offline.configure(
    'session',
    { selection: { provider: 'Test provider', model: 'model-a', effort: 'low' } },
    'offline'
  )
  assert.equal(offlineReceipt.accepted, false)
  assert.match(offlineReceipt.error ?? '', /reconnect/)
  const readOnly = createRemoteModels({ request: source.request, peer: () => peer(['read']) })
  const readOnlyReceipt = await readOnly.configure(
    'session',
    { selection: { provider: 'Test provider', model: 'model-a', effort: 'low' } },
    'read-only'
  )
  assert.equal(readOnlyReceipt.accepted, false)
  assert.match(readOnlyReceipt.error ?? '', /permission/)

  let resolveLoad!: (value: RemoteAgentReply) => void
  let loadCalls = 0
  const lateRequest = ((call: RemoteAgentCall) => {
    loadCalls++
    if (call.kind === 'models') {
      return new Promise<RemoteAgentReply>((resolve) => (resolveLoad = resolve))
    }
    return Promise.reject(new Error('Unexpected host call'))
  }) as Request
  const late = createRemoteModels({ request: lateRequest, peer: () => peer() })
  const loading = late.load('session')
  late.close()
  resolveLoad({ kind: 'models', catalog: catalog() })
  assert.equal(await loading, undefined)
  assert.equal(late.read('session').catalog, undefined)
  assert.equal(loadCalls, 1)
  assert.equal(models.read('session').catalog?.revision, 'rev-2')
  models.close()
  offline.close()
  readOnly.close()
})
