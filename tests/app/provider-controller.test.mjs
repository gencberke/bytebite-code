import assert from 'node:assert/strict'
import { test } from 'node:test'
import { setImmediate } from 'node:timers/promises'
import { SessionController } from '../../apps/desktop/src/app/session-controller.ts'
import { MockWorld } from '../../apps/desktop/src/mock/mock-world.ts'
import { createMockSessionSource } from '../../apps/desktop/src/mock/session-source.ts'

const platform = {
  chooseWorkspace: async () => {
    throw new Error('Unexpected platform operation')
  },
  quit: async () => {
    throw new Error('Unexpected platform operation')
  }
}

test('a draft provider refusal cannot block a saved Session on another ready instance', async () => {
  const world = new MockWorld(71, 'ready', 'm1')
  const controller = new SessionController(createMockSessionSource(world), platform)
  try {
    await setImmediate()
    controller.setDraft('Start Codex work')
    await controller.send()
    await setImmediate()
    const id = controller.read().selected
    assert.ok(id)
    const first = controller.read().control.latestTurn
    await controller.stop()
    world.clock.advance(500)
    await world.providers.select('claude-default', world.id())
    world.providers.setProfile('claude-default', 'incompatible')
    world.clock.advance(500)
    assert.match(controller.read().snapshot.setup.error, /incompatible/i)
    assert.equal(controller.block, undefined)
    controller.setDraft('Continue the original Codex Session')
    await controller.send()
    const { control } = controller.read()
    assert.equal(control.sessionId, id)
    assert.notEqual(control.latestTurn.id, first.id)
    assert.equal(control.latestTurn.position, first.position + 1, 'the message continued the same Session')
    assert.equal(control.latestTurn.modelProvider.preview, 'Codex')
    assert.equal(control.summary.providerInstance, 'default')
  } finally {
    controller.close()
    world.close()
  }
})

test('an updating provider refuses new text without replacing a running Turn or its editable draft', async () => {
  const world = new MockWorld(72, 'ready', 'm1')
  const source = createMockSessionSource(world)
  const readProviders = source.providers.read
  let updates
  source.providers.read = () => ({ ...readProviders(), updates })
  const controller = new SessionController(source, platform)
  try {
    await setImmediate()
    controller.setDraft('Start work before the update')
    await controller.send()
    await setImmediate()
    const { selected, control } = controller.read()
    assert.ok(selected)
    assert.equal(control.latestTurn.status, 'working')

    updates = {
      checksEnabled: true,
      entries: [{ providerInstance: 'default', state: 'updating', currentVersion: '0.167.0', latestVersion: '0.170.0' }]
    }
    assert.deepEqual(controller.block, { kind: 'provider-updating', provider: 'Codex' })
    controller.setDraft('Keep this message')
    await controller.send('queue')
    assert.equal(controller.composer.readDraft({ kind: 'session', id: selected }), 'Keep this message')
    assert.equal(controller.read().control.summary.queue.entries.length, 0)
    assert.equal(controller.read().control.latestTurn.id, control.latestTurn.id)
    assert.equal(controller.read().control.latestTurn.status, 'working')

    await controller.stop()
    world.clock.advance(500)
    updates = { ...updates, entries: [] }
    await controller.send()
    assert.equal(controller.composer.readDraft({ kind: 'session', id: selected }), '')
    assert.notEqual(controller.read().control.latestTurn.id, control.latestTurn.id)
  } finally {
    controller.close()
    world.close()
  }
})
