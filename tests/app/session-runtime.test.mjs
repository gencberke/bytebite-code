import assert from 'node:assert/strict'
import { test } from 'node:test'
import { setImmediate } from 'node:timers/promises'
import { SessionController } from '../../apps/desktop/src/app/session-controller.ts'
import { MockClock } from '../../apps/desktop/src/mock/mock-clock.ts'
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

test('follow-up retains its Session model and active work excludes another Session in that workspace', async () => {
  const world = new MockWorld(4)
  try {
    const saved = world.snapshot().sessions[0]
    await world.submit({
      kind: 'configure',
      commandId: world.id(),
      workspace: saved.workspace,
      projectId: saved.projectId,
      model: 'gpt-6-luna',
      effort: 'high'
    })
    world.clock.advance(400)
    const followup = await world.submit({
      kind: 'sendMessage',
      commandId: world.id(),
      sessionId: saved.id,
      text: 'Continue'
    })
    assert.equal(followup.accepted, true)
    assert.equal(world.detail(saved.id).session.turns.at(-1).modelSelection.effort, 'medium')
    const conflicting = await world.submit({ kind: 'startSession', commandId: world.id(), text: 'Concurrent work' })
    assert.equal(conflicting.accepted, false)
    assert.match(conflicting.error, /workspace/)
    assert.equal(world.snapshot().sessions.length, 1)
  } finally {
    world.close()
  }
})

test('answer and background settlement update the same Request, sidebar and history', async () => {
  const world = new MockWorld(1)
  const controller = new SessionController(createMockSessionSource(world), platform)
  try {
    await setImmediate()
    const saved = controller.read().snapshot.sessions[0].id
    controller.setDraft('Inspect the project and ask before running the migration')
    await controller.send()
    await setImmediate()
    const active = controller.read().selected
    assert.notEqual(active, saved)
    world.clock.advance(1800)
    const request = controller.read().detail.session.requests[0]
    assert.equal(request.status, 'pending')
    assert.equal(controller.read().snapshot.sessions.find((s) => s.id === active).pendingRequests, 1)
    await controller.answer(request.id, request.options[0].id)
    assert.equal(controller.read().detail.session.requests[0].responseSubmitted, true)
    await controller.select(saved)
    controller.setDraft('Keep this independent draft')
    world.clock.advance(2000)
    assert.equal(controller.read().selected, saved)
    const summary = controller.read().snapshot.sessions.find((s) => s.id === active)
    assert.equal(summary.latestTurnStatus, 'completed')
    assert.equal(summary.pendingRequests, 0)
    assert.equal(summary.unread, true)
    await controller.select(active)
    assert.equal(controller.read().detail.session.requests[0].status, 'resolved')
    assert.equal(controller.read().detail.session.requests[0].selectedOption, request.options[0].id)
    assert.match(controller.read().detail.session.items.at(-1).text, /README/)
    assert.equal(controller.read().drafts[saved], 'Keep this independent draft')
  } finally {
    controller.close()
    world.close()
  }
})

test('late first-message admission preserves newer navigation and its draft', async () => {
  const world = new MockWorld(2)
  const source = createMockSessionSource(world)
  let release
  const controller = new SessionController(
    {
      ...source,
      async submit(command) {
        const receipt = await source.submit(command)
        if (command.kind === 'startSession')
          await new Promise((resolve) => {
            release = resolve
          })
        return receipt
      }
    },
    platform
  )
  try {
    await setImmediate()
    const other = controller.read().snapshot.sessions[0].id
    controller.setDraft('First message delayed in transport')
    const send = controller.send()
    await setImmediate()
    await controller.select(other)
    controller.setDraft('Draft in the session I selected')
    release()
    await send
    await setImmediate()
    assert.equal(controller.read().selected, other)
    assert.equal(controller.read().drafts[other], 'Draft in the session I selected')
    assert.equal(controller.read().drafts[''], '')
    assert.equal(world.snapshot().sessions.length, 2)
  } finally {
    controller.close()
    world.close()
  }
})

test('reset fences scheduled work, including a reset inside an event', () => {
  const clock = new MockClock(1000)
  const events = []
  clock.schedule(5, () => events.push('stale'))
  clock.reset()
  clock.advance(10)
  assert.deepEqual(events, [])
  clock.schedule(5, () => {
    events.push('reset')
    clock.reset()
    clock.schedule(1, () => events.push('new'))
  })
  clock.schedule(6, () => events.push('old-after-reset'))
  clock.advance(10)
  assert.deepEqual(events, ['reset'])
  assert.equal(clock.now(), 1000)
  clock.advance(1)
  assert.deepEqual(events, ['reset', 'new'])
  clock.close()
})

test('Stop during answer delivery cancels the Request and rejects late work', async () => {
  const world = new MockWorld(3)
  const controller = new SessionController(createMockSessionSource(world), platform)
  try {
    await setImmediate()
    controller.setDraft('A turn to interrupt')
    await controller.send()
    await setImmediate()
    world.clock.advance(1800)
    const request = controller.read().detail.session.requests[0]
    await controller.answer(request.id, request.options[0].id)
    await controller.stop()
    assert.equal(controller.read().detail.session.turns[0].status, 'stopping')
    world.clock.advance(10000)
    const session = controller.read().detail.session
    assert.equal(session.turns[0].status, 'interrupted')
    assert.equal(session.requests[0].status, 'cancelled')
    assert.equal(controller.read().snapshot.sessions.find((s) => s.id === session.id).pendingRequests, 0)
    assert.equal(session.items.filter((item) => item.kind === 'assistantMessage').length, 1)
  } finally {
    controller.close()
    world.close()
  }
})
