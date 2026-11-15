import assert from 'node:assert/strict'
import { test } from 'node:test'
import { RealProviders } from '../../apps/desktop/src/real-source/provider-source.ts'

const model = { id: 'luna', label: 'Luna', efforts: ['medium'], defaultEffort: 'medium', isDefault: true }
const availability = { executable: '/fixture/codex', version: '0.167.0', tested: true, models: [model] }
const check = {
  providerInstance: 'default',
  provider: 'Codex',
  checkRequired: true,
  checking: false,
  availability,
  error: null,
  lastSuccessfulCatalog: { version: availability.version, models: [model] },
  capabilities: { questions: false, steering: false }
}
const snapshot = (patch = {}, setup = {}) => ({ providerChecks: [{ ...check, ...patch }], setup })

test('registered providers select through the engine and only snapshots change the selected draft', async () => {
  const sent = []
  const source = new RealProviders(async (command) => {
    sent.push(command)
    return { accepted: true }
  })
  const data = {
    providerChecks: [check, { ...check, providerInstance: 'claude', provider: 'Claude' }],
    setup: { providerInstance: 'default' }
  }
  source.update(data)
  assert.equal(source.read().instances.length, 2)
  await source.select('claude', 'choose')
  assert.deepEqual(sent, [{ kind: 'selectProvider', providerInstance: 'claude', commandId: 'choose' }])
  assert.equal(source.read().selectedId, 'default')
  source.update({ ...data, setup: { providerInstance: 'claude' } })
  assert.equal(source.read().selectedId, 'claude')
  assert.equal(source.defaultSelection('claude').provider, 'Claude')
  assert.equal((await source.select('missing', 'unknown')).accepted, false)
  assert.equal(sent.length, 1)
})

test('version acknowledgements follow each provider even when another draft is selected', () => {
  const source = new RealProviders(() => {
    throw new Error('Unexpected dispatch')
  })
  source.update({
    providerChecks: [
      { ...check, availability: { ...availability, tested: false }, acknowledgedVersions: [] },
      {
        ...check,
        providerInstance: 'claude',
        provider: 'Claude',
        availability: { ...availability, tested: false },
        acknowledgedVersions: [availability.version]
      }
    ],
    setup: { providerInstance: 'default', untestedVersion: availability.version }
  })
  assert.match(source.unavailableReason('default'), /Acknowledge/)
  assert.equal(source.unavailableReason('claude'), undefined)
})

test('current checked version overrides an invalid workspace draft’s older warning and acknowledgement', () => {
  const source = new RealProviders(() => {
    throw new Error('Unexpected dispatch')
  })
  source.update(snapshot({}, { untestedVersion: 'old', acknowledgedVersion: 'old', error: 'Invalid workspace' }))
  assert.equal(source.read().instances[0].status, 'ready')
  assert.equal(source.read().instances[0].version, availability.version)
  source.update(
    snapshot(
      { availability: { ...availability, tested: false, version: 'new' } },
      { untestedVersion: 'old', acknowledgedVersion: 'old' }
    )
  )
  assert.equal(source.read().instances[0].status, 'untested')
  assert.equal(source.read().instances[0].version, 'new')
  assert.match(source.unavailableReason('default'), /Acknowledge/)
})

test('real provider cache stays visible but never supplies a usable stale selection', () => {
  const source = new RealProviders(() => {
    throw new Error('Unexpected dispatch')
  })
  source.update(snapshot())
  assert.deepEqual(source.defaultSelection('default'), { provider: 'Codex', model: 'luna', effort: 'medium' })
  source.update(snapshot({ checking: true, availability: null }))
  assert.equal(source.read().instances[0].catalogStale, true)
  assert.deepEqual(source.read().instances[0].models, [model])
  assert.equal(source.defaultSelection('default'), undefined)
  source.update(snapshot({ availability: null, error: 'Catalog refresh failed' }))
  assert.equal(
    source.selectionReason('default', { provider: 'Codex', model: 'luna', effort: 'medium' }),
    'Catalog refresh failed'
  )
  assert.equal(source.read().instances[0].status, 'failed')
  source.update(
    snapshot({
      availability: { ...availability, models: [] },
      lastSuccessfulCatalog: { version: availability.version, models: [] }
    })
  )
  assert.deepEqual(source.read().instances[0].models, [])
  assert.equal(source.read().instances[0].catalogStale, false)
  assert.equal(source.defaultSelection('default'), undefined)
})

test('engine version admission survives catalog invalidation; acknowledgement comes only from snapshots', async () => {
  const sent = []
  const source = new RealProviders(async (command) => {
    sent.push(command)
    return { accepted: true }
  })
  source.update(
    snapshot(
      { availability: null, error: 'Recheck required' },
      { untestedVersion: '0.166.0', acknowledgedVersion: null }
    )
  )
  const instance = source.read().instances[0]
  assert.equal(instance.status, 'untested')
  assert.equal(instance.version, '0.166.0')
  await source.acknowledge('default', '0.166.0', 'ack')
  assert.equal(source.read().instances[0].acknowledgedVersion, null)
  assert.deepEqual(sent[0], {
    kind: 'acknowledgeVersion',
    providerInstance: 'default',
    version: '0.166.0',
    commandId: 'ack'
  })
  source.update(
    snapshot(
      { availability: null, error: 'Recheck required' },
      { untestedVersion: '0.166.0', acknowledgedVersion: '0.166.0' }
    )
  )
  assert.equal(source.unavailableReason('default'), 'Recheck required')
  assert.deepEqual(instance.capabilities, { questions: false, steer: false, plan: false })
  assert.equal(source.create, undefined)
  assert.equal(source.edit, undefined)
  assert.equal(source.remove, undefined)
  assert.equal((await source.recheck('unknown', 'bad')).accepted, false)
  source.close()
  assert.equal((await source.recheck('default', 'closed')).accepted, false)
  assert.equal(sent.length, 1)
})
