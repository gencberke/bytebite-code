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
