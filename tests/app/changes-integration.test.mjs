import assert from 'node:assert/strict'
import { test } from 'node:test'
import { setImmediate } from 'node:timers/promises'
import { SessionController } from '../../apps/desktop/src/app/session-controller.ts'
import { MockWorld } from '../../apps/desktop/src/mock/mock-world.ts'
import { createMockSessionSource } from '../../apps/desktop/src/mock/session-source.ts'

const platform = {
  chooseWorkspace: async () => {
    throw new Error('Unexpected host access')
  },
  quit: async () => {}
}
async function fixture() {
  const world = new MockWorld(61, 'ready', 'm1')
  const controller = new SessionController(createMockSessionSource(world), platform)
  await setImmediate()
  return {
    world,
    controller,
    close() {
      controller.close()
      world.close()
    }
  }
}
async function send(controller, text) {
  controller.setDraft(text)
  await controller.send()
  await setImmediate()
}
async function finalize(world, controller) {
  world.clock.advance(1800)
  const session = controller.read().detail.session
  const approval = session.requests.find(
    (request) => request.turnId === session.turns.at(-1).id && request.status === 'pending'
  )
  if (approval) {
    await controller.answer(approval.id, approval.options[0].id)
    world.clock.advance(1000)
  }
  const question = controller
    .read()
    .conversation.questions.find(
      (request) => request.turnId === session.turns.at(-1).id && request.status === 'pending'
    )
  await controller.cancelQuestion(question.id)
  world.clock.advance(500)
}

test('provider finalization holds the capture open, then settles changes before queued work starts', async () => {
  const { world, controller, close } = await fixture()
  try {
    await controller.select([...world.sessions.keys()][0])
    const id = controller.read().selected
    await send(controller, 'Update the project')
    const turnId = controller.read().detail.session.turns.at(-1).id
    await finalize(world, controller)
    assert.equal(controller.read().conversation.progress[turnId].phase, 'finalizing')
    assert.equal(controller.read().changes.sessions[id].turns.at(-1).status, 'capturing')
    controller.setDraft('Next update')
    await controller.send('queue')
    world.clock.advance(1200)
    assert.equal(controller.read().changes.sessions[id].turns.find((turn) => turn.turnId === turnId).status, 'ready')
    assert.equal(controller.read().detail.session.turns.find((turn) => turn.id === turnId).status, 'completed')
    world.clock.advance(100)
    assert.equal(controller.read().changes.sessions[id].turns.at(-1).status, 'capturing')
  } finally {
    close()
  }
})

test('no Git keeps work usable; initialization cannot reconstruct earlier Turns', async () => {
  const { world, controller, close } = await fixture()
  try {
    await send(controller, 'Projectless work')
    const id = controller.read().selected
    await controller.stop()
    world.clock.advance(500)
    assert.equal(controller.read().changes.sessions[id].data.kind, 'no-git')
    world.changes.initializeGit(id)
    world.clock.advance(500)
    assert.equal(controller.read().changes.sessions[id].baselinePosition, 1)
    await send(controller, 'Tracked work')
    await controller.stop()
    world.clock.advance(500)
    const changes = controller.read().changes.sessions[id]
    assert.deepEqual(
      changes.turns.map((turn) => turn.status),
      ['untracked', 'ready']
    )
    world.changes.selectScope(id, changes.turns[0].turnId)
    assert.equal(controller.read().changes.sessions[id].data.kind, 'error')
    assert.equal(world.changes.retry(id), false)
  } finally {
    close()
  }
})

test('capture failure preserves the completed conversation and retry, while Plan has no mock edits', async () => {
  const { world, controller, close } = await fixture()
  try {
    const id = [...world.sessions.keys()][0]
    await controller.select(id)
    world.changes.setProfile(id, 'failure')
    await send(controller, 'Finish even if the checkpoint fails')
    await finalize(world, controller)
    world.clock.advance(1200)
    assert.equal(controller.read().detail.session.turns.at(-1).status, 'completed')
    assert.equal(controller.read().changes.sessions[id].data.kind, 'error')
    assert.ok(controller.read().detail.session.items.some((item) => item.kind === 'assistantMessage' && item.completed))
    world.changes.retry(id)
    world.changes.setProfile(id, 'binary')
    world.clock.advance(500)
    assert.ok(controller.read().changes.sessions[id].data.files.some((file) => file.availability === 'binary'))
    world.changes.setProfile(id, 'ready')
    controller.configureWork({ interactionMode: 'plan' })
    await send(controller, 'Plan only')
    await finalize(world, controller)
    world.clock.advance(1200)
    const latest = controller.read().detail.session.turns.at(-1)
    world.changes.selectScope(id, latest.id)
    assert.deepEqual(controller.read().changes.sessions[id].data, { kind: 'ready', files: [] })
  } finally {
    close()
  }
})
