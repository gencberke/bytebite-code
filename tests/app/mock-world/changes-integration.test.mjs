import assert from 'node:assert/strict'
import { test } from 'node:test'
import { setImmediate } from 'node:timers/promises'
import { SessionController } from '../../../apps/desktop/src/app/session-controller.ts'
import { MockWorld } from '../../../apps/desktop/src/mock/mock-world.ts'
import { createMockSessionSource } from '../../../apps/desktop/src/mock/session-source.ts'
/** @import { ChangesData } from '../../../apps/desktop/src/app-source/changes-source.ts' */
/** @import { WorkProgress } from '../../../apps/desktop/src/app-source/conversation-source.ts' */

const platform = {
  chooseWorkspace: async () => {
    throw new Error('Unexpected host access')
  }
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
  const turnId = controller.read().control.latestTurn.id
  const approval = controller
    .read()
    .control.pendingRequests.find((request) => request.turnId === turnId && !request.question)
  if (approval) {
    await controller.answer(approval.id, approval.options[0].id)
    world.clock.advance(1000)
  }
  const question = controller
    .read()
    .conversation.questions.find((request) => request.turnId === turnId && request.status === 'pending')
  await controller.cancelQuestion(question.id)
  world.clock.advance(500)
}

test('provider finalization holds the capture open, then settles changes before queued work starts', async () => {
  const { world, controller, close } = await fixture()
  try {
    await controller.select([...world.sessions.keys()][0])
    const id = controller.read().selected
    await send(controller, 'Update the project')
    const turnId = controller.read().control.latestTurn.id
    await finalize(world, controller)
    assert.equal(/** @type {WorkProgress} */ (controller.read().conversation.progress[turnId]).phase, 'finalizing')
    assert.equal(controller.read().changes.sessions[id].turns.at(-1).status, 'capturing')
    controller.setDraft('Next update')
    await controller.send('queue')
    world.clock.advance(1200)
    assert.equal(controller.read().changes.sessions[id].turns.find((turn) => turn.turnId === turnId).status, 'ready')
    // Read the latest history page as the view does; the queued Turn may already be newer.
    const timeline = controller.read().timeline
    await timeline.turns.request({ kind: 'latest' })
    assert.equal(timeline.turns.entry(turnId).status, 'completed')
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
    assert.equal(controller.read().control.latestTurn.status, 'completed')
    assert.equal(controller.read().changes.sessions[id].data.kind, 'error')
    const reply = controller.read().control.latestTurn.finalAssistantMessage
    assert.ok(reply?.kind === 'assistantMessage' && reply.completed)
    world.changes.retry(id)
    world.changes.setProfile(id, 'binary')
    world.clock.advance(500)
    assert.ok(
      /** @type {Extract<ChangesData, { kind: 'ready' }>} */ (controller.read().changes.sessions[id].data).files.some(
        (file) => file.availability === 'binary'
      )
    )
    world.changes.setProfile(id, 'ready')
    controller.configureWork({ interactionMode: 'plan' })
    await send(controller, 'Plan only')
    await finalize(world, controller)
    world.clock.advance(1200)
    const latest = controller.read().control.latestTurn
    world.changes.selectScope(id, latest.id)
    assert.deepEqual(controller.read().changes.sessions[id].data, { kind: 'ready', files: [] })
  } finally {
    close()
  }
})
