import assert from 'node:assert/strict'
import { test } from 'node:test'
import { setImmediate } from 'node:timers/promises'
import { SessionController } from '../../apps/desktop/src/app/session-controller.ts'
import { MockWorld } from '../../apps/desktop/src/mock/mock-world.ts'
import { createMockSessionSource } from '../../apps/desktop/src/mock/session-source.ts'

async function turns(controller) {
  const page = await controller.source.historyReader.turns(controller.read().selected, { kind: 'latest' })
  assert.equal(page.hasOlder, false)
  return page.entries
}
async function items(controller, turnId) {
  const page = await controller.source.historyReader.items(controller.read().selected, turnId, 'all', { kind: 'first' })
  assert.equal(page.hasNewer, false)
  return page.entries
}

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
  const turn = controller.read().control.latestTurn
  const approval = controller
    .read()
    .control.pendingRequests.find((r) => r.turnId === turn.id && r.status === 'pending' && !r.question)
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
  assert.equal((await turns(controller)).find((t) => t.id === turn.id).status, 'completed')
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
    const history = await turns(controller)
    assert.equal(history.length, 2)
    assert.equal(history[1].status, 'working')
    assert.equal(history[1].modelEffort.preview, 'high')
    assert.equal(history[1].runtimeMode.preview, 'Read only · Plan')
    assert.equal(
      (await items(controller, history[1].id)).find((item) => item.kind === 'userMessage').text.preview,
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
    assert.equal((await turns(controller)).length, 1)
    assert.equal(controller.read().control.latestTurn.status, 'interrupted')
    assert.equal(controller.read().workControl.sessions[id].queue.length, 1)
    assert.ok(controller.read().workControl.sessions[id].pausedReason)
    await controller.workAction(() => world.workControl.resume(id, controller.commandId()))
    world.clock.advance(100)
    assert.equal(controller.read().control.latestTurn.status, 'working')
    assert.equal(
      (await items(controller, controller.read().control.latestTurn.id)).at(-1).text.preview,
      'Continue later'
    )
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
    const turn = controller.read().control.latestTurn
    assert.equal(turn.runtimeMode.preview, 'Read only · Plan')
    await complete(world, controller)
    const result = (await items(controller, turn.id)).filter((item) => item.kind === 'assistantMessage').at(-1)
    assert.match(result.text.preview, /plan/i)
    assert.match(result.text.preview, /No workspace files were changed/)
    assert.equal(
      (
        await controller.source.historyReader.requests(controller.read().selected, turn.id, { kind: 'first' })
      ).entries.filter((request) => !request.isQuestion).length,
      0
    )
  } finally {
    close()
  }
})

test('confirmed steering affects the active result but not the next Turn', async () => {
  const { world, controller, close } = await fixture()
  try {
    await start(controller)
    const first = controller.read().control.latestTurn.id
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
    const results = async (id) =>
      (await items(controller, id)).filter((item) => item.kind === 'assistantMessage' && item.completed)
    assert.match((await results(first)).at(-1).text.preview, /Focus on accessibility/)
    controller.setDraft('Follow up')
    await controller.send()
    const second = controller.read().control.latestTurn.id
    await complete(world, controller)
    assert.doesNotMatch((await results(second)).at(-1).text.preview, /Focus on accessibility/)
  } finally {
    close()
  }
})
