import assert from 'node:assert/strict'
import { test } from 'node:test'
import { MockClock } from '../../apps/desktop/src/mock/mock-clock.ts'
import { MockProviders } from '../../apps/desktop/src/mock/mock-providers.ts'

function fixture() {
  const clock = new MockClock()
  const session = { id: 'saved', provider: 'Codex', providerInstance: 'default', turns: [] }
  const sessions = new Map([[session.id, session]])
  let next = 0
  let changes = 0
  const providers = new MockProviders({
    clock,
    sessions,
    id: () => `instance-${++next}`,
    changed: () => changes++
  })
  const instance = (id) => providers.read().instances.find((item) => item.id === id)
  return { clock, session, sessions, providers, instance, changes: () => changes }
}

test('launch checks both instances on the mock clock and validates each catalog', () => {
  const { clock, providers, instance } = fixture()
  assert.equal(instance('default').status, 'ready')
  assert.equal(instance('claude-default').capabilities.steer, false)
  providers.checkAll()
  assert.equal(instance('default').status, 'checking')
  assert.equal(instance('claude-default').status, 'checking')
  clock.advance(499)
  assert.equal(instance('default').status, 'checking')
  clock.advance(1)
  assert.equal(instance('default').status, 'ready')
  assert.equal(instance('claude-default').status, 'ready')
  const claude = providers.defaultSelection('claude-default')
  assert.deepEqual(claude, { provider: 'Claude', model: 'claude-haiku-5-5', effort: 'medium' })
  assert.equal(providers.selectionReason('claude-default', claude), undefined)
  assert.match(providers.selectionReason('default', claude), /model.*unavailable/i)
  assert.match(providers.selectionReason('claude-default', { ...claude, effort: 'maximum' }), /effort/i)
})

test('failed refresh keeps a labeled stale catalog but cannot admit work until retry', async () => {
  const { clock, providers, instance } = fixture()
  const selection = providers.defaultSelection('default')
  providers.setProfile('default', 'failed-refresh')
  assert.match(providers.unavailableReason('default'), /checking/i)
  clock.advance(500)
  assert.equal(instance('default').status, 'failed')
  assert.equal(instance('default').catalogStale, true)
  assert.equal(instance('default').models[0].id, selection.model)
  assert.match(providers.selectionReason('default', selection), /failed/i)
  assert.equal(providers.defaultSelection('default'), undefined)
  providers.setProfile('default', 'ready')
  clock.advance(500)
  assert.equal(instance('default').catalogStale, false)
  assert.equal(providers.selectionReason('default', selection), undefined)
  assert.equal((await providers.recheck('default', 'retry')).accepted, true)
  clock.advance(500)
  assert.equal(instance('default').status, 'ready')
})

test('saved Sessions retain identity after removal and selection never silently falls back', async () => {
  const { clock, session, providers, instance } = fixture()
  providers.setProfile('default', 'signed-out')
  clock.advance(500)
  assert.equal(providers.read().selectedId, 'default')
  assert.match(providers.unavailableReason(session.providerInstance), /signed out/i)
  providers.setProfile('default', 'ready')
  const removed = await providers.remove('default', 'remove')
  assert.equal(removed.accepted, true)
  assert.equal((await providers.remove('default', 'remove')).accepted, true)
  clock.advance(500)
  assert.equal(instance('default'), undefined)
  assert.equal(providers.read().selectedId, 'default')
  assert.equal(session.providerInstance, 'default')
  assert.match(providers.unavailableReason(session.providerInstance), /removed.*history/i)
  assert.equal((await providers.select('default', 'select-removed')).accepted, false)
  assert.equal((await providers.select('claude-default', 'select-claude')).accepted, true)
  assert.equal(providers.read().selectedId, 'claude-default')
  assert.match(providers.unavailableReason(session.providerInstance), /removed/i)
})

test('referenced instance only permits a name edit; identity changes require a new instance', async () => {
  const { clock, providers, instance } = fixture()
  for (const [field, value] of [
    ['provider', 'Claude'],
    ['command', 'other-codex'],
    ['configDirectory', '/mock/other-account']
  ]) {
    const receipt = await providers.edit('default', { [field]: value }, `edit-${field}`)
    assert.equal(receipt.accepted, false)
    assert.match(receipt.error, /create a new instance/i)
  }
  assert.equal((await providers.edit('default', { name: 'Personal' }, 'rename')).accepted, true)
  assert.equal(instance('default').name, 'Personal')
  assert.equal(instance('default').command, 'codex')
  assert.equal((await providers.edit('default', { name: 'Changed' }, 'rename')).accepted, true)
  assert.equal(instance('default').name, 'Personal')
  providers.setProfile('default', 'missing')
  clock.advance(200)
  await providers.edit('default', { name: 'Renamed while checking' }, 'rename-pending')
  clock.advance(300)
  assert.equal(instance('default').status, 'checking')
  clock.advance(200)
  assert.equal(instance('default').status, 'missing')
  assert.equal(instance('default').name, 'Renamed while checking')
})

test('newer checks and edits fence old results and invalidate the prior identity catalog', async () => {
  const { clock, providers, instance } = fixture()
  await providers.create({ provider: 'Codex', name: 'Other', command: 'codex', configDirectory: '' }, 'create')
  assert.equal(providers.read().instances.length, 3)
  assert.equal(
    (await providers.create({ provider: 'Claude', name: 'Ignored', command: 'claude', configDirectory: '' }, 'create'))
      .accepted,
    true
  )
  assert.equal(providers.read().instances.length, 3)
  clock.advance(500)
  assert.equal(instance('instance-1').status, 'ready')
  providers.setProfile('instance-1', 'ready')
  clock.advance(200)
  await providers.edit('instance-1', { command: 'different' }, 'change-command')
  clock.advance(1)
  providers.setProfile('instance-1', 'failed-refresh')
  clock.advance(299)
  assert.equal(instance('instance-1').status, 'checking')
  clock.advance(200)
  assert.equal(instance('instance-1').status, 'checking')
  clock.advance(1)
  assert.equal(instance('instance-1').status, 'failed')
  assert.equal(instance('instance-1').command, 'different')
  assert.deepEqual(instance('instance-1').models, [])
  assert.equal(instance('instance-1').catalogStale, false)
})

test('untested acknowledgement is specific to instance and observed version', async () => {
  const { clock, providers, instance, changes } = fixture()
  let notifications = 0
  const unsubscribe = providers.subscribe(() => notifications++)
  providers.setProfile('default', 'untested')
  providers.setProfile('claude-default', 'untested')
  clock.advance(500)
  assert.match(providers.unavailableReason('default'), /acknowledge/i)
  assert.equal((await providers.acknowledge('default', 'wrong-version', 'bad-ack')).accepted, false)
  const version = instance('default').version
  assert.equal((await providers.acknowledge('default', version, 'ack')).accepted, true)
  assert.equal(providers.unavailableReason('default'), undefined)
  assert.match(providers.unavailableReason('claude-default'), /acknowledge/i)
  assert.equal((await providers.acknowledge('default', 'wrong-version', 'ack')).accepted, true)
  assert.equal(instance('default').acknowledgedVersion, version)
  assert.equal(changes(), notifications)
  unsubscribe()
  providers.setProfile('default', 'missing')
  clock.advance(500)
  assert.equal(instance('default').status, 'missing')
  assert.match(providers.unavailableReason('default'), /not found/i)
})
