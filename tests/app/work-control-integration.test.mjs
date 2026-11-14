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

async function fixture() {
  const world = new MockWorld(31, 'ready', 'm1')
  const controller = new SessionController(createMockSessionSource(world), platform)
  await setImmediate()
  return {
    world,
    controller,
    close: () => {
      controller.close()
      world.close()
    }
  }
}

async function start(controller, text = 'Start work') {
  controller.setDraft(text)
  await controller.send()
  await setImmediate()
  assert.ok(controller.read().selected)
}

async function complete(world, controller) {
  world.clock.advance(1800)
  const turn = controller.read().detail.session.turns.at(-1)
  const approval = controller.read().detail.session.requests.find((r) => r.turnId === turn.id && r.status === 'pending')
  if (approval) {
    await controller.answer(approval.id, approval.options[0].id)
    world.clock.advance(1000)
  }
  const question = controller.read().conversation.questions.find((q) => q.turnId === turn.id && q.status === 'pending')
  assert.ok(question)
  controller.setQuestionDraft(question.id, {
    step: 1,
    answers: question.questions.map((q) => ({
      questionId: q.id,
      optionIds: q.optional ? [] : [q.options[0].id],
      text: ''
    }))
  })
  await controller.answerQuestion(question)
  world.clock.advance(1700)
  assert.equal(controller.read().detail.session.turns.find((t) => t.id === turn.id).status, 'completed')
}

test('queued work starts after completion with settings captured at enqueue time', async () => {
  const { world, controller, close } = await fixture()
  try {
    await start(controller)
    const id = controller.read().selected
    controller.configureWork({
      selection: { provider: 'Codex', model: 'gpt-6-luna', effort: 'high' },
      runtimeMode: 'read-only',
      interactionMode: 'plan'
    })
    controller.setDraft('Queued plan')
    await controller.send('queue')
    controller.configureWork({
      selection: { provider: 'Codex', model: 'gpt-6-luna', effort: 'low' },
      runtimeMode: 'full-access',
      interactionMode: 'default'
    })
    await complete(world, controller)
    world.clock.advance(100)
    const session = controller.read().detail.session
    assert.equal(session.turns.length, 2)
    assert.equal(session.turns[1].status, 'working')
    assert.equal(session.turns[1].modelSelection.effort, 'high')
    assert.equal(session.turns[1].runtimeMode, 'Read only · Plan')
    assert.equal(
      session.items.find((item) => item.turnId === session.turns[1].id && item.kind === 'userMessage').text,
      'Queued plan'
    )
    assert.equal(controller.read().workControl.sessions[id].queue.length, 0)
  } finally {
    close()
  }
})

test('Stop leaves queued work paused until explicitly resumed', async () => {
  const { world, controller, close } = await fixture()
  try {
    await start(controller)
    const id = controller.read().selected
    controller.setDraft('Continue later')
    await controller.send('queue')
    await controller.stop()
    world.clock.advance(10000)
    assert.equal(controller.read().detail.session.turns.length, 1)
    assert.equal(controller.read().detail.session.turns[0].status, 'interrupted')
    assert.equal(controller.read().workControl.sessions[id].queue.length, 1)
    assert.ok(controller.read().workControl.sessions[id].pausedReason)
    await controller.workAction(() => world.workControl.resume(id, controller.commandId()))
    world.clock.advance(100)
    assert.equal(controller.read().detail.session.turns.at(-1).status, 'working')
    assert.equal(controller.read().detail.session.items.at(-1).text, 'Continue later')
    assert.equal(controller.read().workControl.sessions[id].queue.length, 0)
  } finally {
    close()
  }
})

test('draft Plan and read-only modes apply to the first Turn and its result', async () => {
  const { world, controller, close } = await fixture()
  try {
    await controller.workAction(() =>
      world.workControl.configureDraft({ runtimeMode: 'read-only', interactionMode: 'plan' }, controller.commandId())
    )
    await start(controller, 'Plan the change')
    const turn = controller.read().detail.session.turns[0]
    assert.equal(turn.runtimeMode, 'Read only · Plan')
    await complete(world, controller)
    const result = controller
      .read()
      .detail.session.items.filter((item) => item.turnId === turn.id && item.kind === 'assistantMessage')
      .at(-1)
    assert.match(result.text, /plan/i)
    assert.match(result.text, /No workspace files were changed/)
    assert.equal(controller.read().detail.session.requests.length, 0)
  } finally {
    close()
  }
})

test('confirmed steering affects the active result but not the next Turn', async () => {
  const { world, controller, close } = await fixture()
  try {
    await start(controller)
    const first = controller.read().detail.session.turns[0].id
    controller.setDraft('Focus on accessibility')
    await controller.send('steer')
    world.clock.advance(400)
    assert.equal(controller.read().workControl.sessions[controller.read().selected].steer.status, 'applied')
    world.workControl.setProfile('steer-rejected')
    controller.setDraft('Ignore accessibility')
    await controller.send('steer')
    world.clock.advance(400)
    assert.equal(controller.read().workControl.sessions[controller.read().selected].steer.status, 'rejected')
    await complete(world, controller)
    const results = () =>
      controller.read().detail.session.items.filter((item) => item.kind === 'assistantMessage' && item.completed)
    assert.match(
      results()
        .filter((item) => item.turnId === first)
        .at(-1).text,
      /Focus on accessibility/
    )
    controller.setDraft('Follow up')
    await controller.send()
    const second = controller.read().detail.session.turns.at(-1).id
    await complete(world, controller)
    assert.doesNotMatch(
      results()
        .filter((item) => item.turnId === second)
        .at(-1).text,
      /Focus on accessibility/
    )
  } finally {
    close()
  }
})
