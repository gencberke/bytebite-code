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

test('a draft provider warning cannot block a saved Session on another ready instance', async () => {
  const world = new MockWorld(71, 'ready', 'm1')
  const controller = new SessionController(createMockSessionSource(world), platform)
  try {
    await setImmediate()
    controller.setDraft('Start Codex work')
    await controller.send()
    await setImmediate()
    const id = controller.read().selected
    assert.ok(id)
    await controller.stop()
    world.clock.advance(500)
    await world.providers.select('claude-default', world.id())
    world.providers.setProfile('claude-default', 'untested')
    world.clock.advance(500)
    assert.ok(controller.read().snapshot.setup.untestedVersion)
    assert.equal(controller.block, undefined)
    controller.setDraft('Continue the original Codex Session')
    await controller.send()
    assert.equal(controller.read().detail.session.turns.length, 2)
    assert.equal(controller.read().detail.session.turns.at(-1).modelSelection.provider, 'Codex')
    assert.equal(controller.read().detail.session.providerInstance, 'default')
  } finally {
    controller.close()
    world.close()
  }
})
