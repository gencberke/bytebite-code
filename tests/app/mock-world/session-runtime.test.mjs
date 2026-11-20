import assert from 'node:assert/strict'
import { test } from 'node:test'
import { setImmediate } from 'node:timers/promises'
import { SessionController } from '../../../apps/desktop/src/app/session-controller.ts'
import { MockClock } from '../../../apps/desktop/src/mock/mock-clock.ts'
import { MockWorld } from '../../../apps/desktop/src/mock/mock-world.ts'
import { createMockSessionSource } from '../../../apps/desktop/src/mock/session-source.ts'
/** @import { WorkProgress } from '../../../apps/desktop/src/app-source/conversation-source.ts' */

const readItems = async (controller, turnId) => {
  const id = controller.read().selected
  const page = await controller.source.historyReader.items(id, turnId, 'all', { kind: 'first' })
  assert.equal(page.hasNewer, false)
  return page.entries
}
const readRequests = async (controller, turnId) => {
  const page = await controller.source.historyReader.requests(controller.read().selected, turnId, { kind: 'first' })
  assert.equal(page.hasNewer, false)
  return page.entries
}

const platform = {
  chooseWorkspace: async () => {
    throw new Error('Unexpected platform operation')
  }
}

test('question drafts survive navigation; required answers precede finalizing and settlement', async () => {
  const world = new MockWorld(5, 'ready', 'm1')
  const controller = new SessionController(createMockSessionSource(world), platform)
  try {
    await setImmediate()
    const saved = controller.read().snapshot.sessions[0].id
    controller.setDraft('Plan and verify the change')
    await controller.send()
    await setImmediate()
    const active = controller.read().selected
    world.clock.advance(1800)
    const approval = controller.read().control.pendingRequests[0]
    await controller.answer(approval.id, approval.options[0].id)
    world.clock.advance(1000)
    const question = controller.read().conversation.questions[0]
    assert.equal(controller.read().snapshot.sessions.find((s) => s.id === active).pendingRequests, 1)
    const refused = await world.conversation.answer(question.id, controller.questionDraft(question).answers, world.id())
    assert.equal(refused.accepted, false)
    const draft = {
      step: 1,
      answers: [
        { questionId: 'color', optionIds: [], text: 'Slate' },
        { questionId: 'scope', optionIds: ['sidebar', 'composer'], text: '' }
      ]
    }
    controller.setQuestionDraft(question.id, draft)
    await controller.select(saved)
    await controller.select(active)
    assert.deepEqual(controller.questionDraft(question), draft)
    await controller.answerQuestion(question)
    assert.equal(controller.read().conversation.questions[0].submitting, true)
    world.clock.advance(500)
    const turnId = question.turnId
    assert.equal(/** @type {WorkProgress} */ (controller.read().conversation.progress[turnId]).phase, 'finalizing')
    assert.equal(controller.read().control.latestTurn.status, 'working')
    world.clock.advance(1200)
    assert.equal(controller.read().control.latestTurn.status, 'completed')
    assert.equal(controller.read().snapshot.sessions.find((s) => s.id === active).pendingRequests, 0)
    assert.equal(controller.read().conversation.questions[0].status, 'resolved')
    assert.ok(
      /** @type {WorkProgress} */ (controller.read().conversation.progress[turnId]).tasks.every(
        (task) => task.status === 'done'
      )
    )
    assert.equal(
      (await readItems(controller, turnId)).find((item) => item.work?.title.preview === 'ls /nope').work.status,
      'failed'
    )
  } finally {
    controller.close()
    world.close()
  }
})

test('Stop during question submission cancels the Request and fences late finalization', async () => {
  const world = new MockWorld(6, 'ready', 'm1')
  const id = world.seed('question')
  const controller = new SessionController(createMockSessionSource(world), platform)
  try {
    await controller.select(id)
    const question = controller.read().conversation.questions[0]
    controller.setQuestionDraft(question.id, {
      step: 1,
      answers: [
        { questionId: 'color', optionIds: ['blue'], text: '' },
        { questionId: 'scope', optionIds: [], text: '' }
      ]
    })
    await controller.answerQuestion(question)
    await controller.stop()
    world.clock.advance(10000)
    assert.equal(controller.read().control.latestTurn.status, 'interrupted')
    assert.equal(controller.read().conversation.questions[0].status, 'cancelled')
    assert.equal(controller.read().conversation.progress[question.turnId].usage, null)
  } finally {
    controller.close()
    world.close()
  }
})

test('accepted Stop immediately closes questions and rejects a later answer', async () => {
  const world = new MockWorld(7, 'ready', 'm1')
  const id = world.seed('question')
  const controller = new SessionController(createMockSessionSource(world), platform)
  try {
    await controller.select(id)
    const request = controller.read().conversation.questions[0]
    const answers = [
      { questionId: 'color', optionIds: ['blue'], text: '' },
      { questionId: 'scope', optionIds: [], text: '' }
    ]
    controller.setQuestionDraft(request.id, { step: 1, answers })
    await controller.stop()
    assert.equal(controller.read().control.latestTurn.status, 'stopping')
    assert.equal(controller.read().conversation.questions[0].status, 'cancelled')
    assert.equal(controller.read().snapshot.sessions.find((s) => s.id === id).pendingRequests, 0)
    assert.equal(controller.read().questionDrafts[request.id], undefined)
    assert.equal((await world.conversation.answer(request.id, answers, world.id())).accepted, false)
  } finally {
    controller.close()
    world.close()
  }
})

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
    const conflicting = await world.submit({
      kind: 'startSession',
      commandId: world.id(),
      text: 'Concurrent work',
      expectedDraftRevision: null
    })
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
    const request = controller.read().control.pendingRequests[0]
    assert.equal(request.status, 'pending')
    assert.equal(controller.read().snapshot.sessions.find((s) => s.id === active).pendingRequests, 1)
    await controller.answer(request.id, request.options[0].id)
    assert.equal(controller.read().control.pendingRequests[0].responseSubmitted, true)
    await controller.select(saved)
    controller.setDraft('Keep this independent draft')
    world.clock.advance(2000)
    assert.equal(controller.read().selected, saved)
    const summary = controller.read().snapshot.sessions.find((s) => s.id === active)
    assert.equal(summary.latestTurnStatus, 'completed')
    assert.equal(summary.pendingRequests, 0)
    assert.equal(summary.unread, true)
    await controller.select(active)
    const history = (await readRequests(controller, request.turnId))[0]
    assert.equal(history.status, 'resolved')
    assert.equal(history.hasSelectedOption, true)
    assert.equal(history.selectedOptionLabel.preview, request.options[0].label)
    assert.match((await readItems(controller, request.turnId)).at(-1).text.preview, /README/)
    assert.equal(controller.composer.readDraft({ kind: 'session', id: saved }), 'Keep this independent draft')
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
    assert.equal(controller.composer.readDraft({ kind: 'session', id: other }), 'Draft in the session I selected')
    assert.equal(controller.composer.readDraft({ kind: 'draft', id: 'new' }), '')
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
    const request = controller.read().control.pendingRequests[0]
    await controller.answer(request.id, request.options[0].id)
    await controller.stop()
    assert.equal(controller.read().control.latestTurn.status, 'stopping')
    world.clock.advance(10000)
    const control = controller.read().control
    assert.equal(control.latestTurn.status, 'interrupted')
    assert.equal((await readRequests(controller, request.turnId))[0].status, 'cancelled')
    assert.equal(controller.read().snapshot.sessions.find((s) => s.id === control.sessionId).pendingRequests, 0)
    assert.equal(
      (await readItems(controller, request.turnId)).filter((item) => item.kind === 'assistantMessage').length,
      1
    )
  } finally {
    controller.close()
    world.close()
  }
})

test('adoption updates the selected workspace and sidebar together without replacing history', async () => {
  const world = new MockWorld(7, 'ready', 'm1')
  const controller = new SessionController(createMockSessionSource(world), platform)
  try {
    await setImmediate()
    controller.setDraft('Move this workspace')
    await controller.send()
    await setImmediate()
    const id = controller.read().selected
    await controller.stop()
    world.clock.advance(500)
    const before = controller.read().control.summary
    const beforeTurns = await controller.source.historyReader.turns(id, { kind: 'latest' })
    const beforeItems = await readItems(controller, controller.read().control.latestTurn.id)
    await world.workspaces.preview(id, { projectId: 'ledger' })
    world.workspaces.resolve('README.md', 'keep-destination')
    await world.workspaces.confirm()
    world.clock.advance(800)
    const after = controller.read().control.summary
    assert.equal(after.workspace, '/mock/ledger-api')
    assert.equal(after.projectId, 'ledger')
    assert.equal(after.id, before.id)
    assert.equal(after.providerConversationReference, before.providerConversationReference)
    assert.deepEqual((await controller.source.historyReader.turns(id, { kind: 'latest' })).entries, beforeTurns.entries)
    assert.deepEqual(await readItems(controller, controller.read().control.latestTurn.id), beforeItems)
    const summary = controller.read().snapshot.sessions.find((s) => s.id === id)
    assert.equal(summary.workspace, after.workspace)
    assert.equal(summary.continuationUnavailableReason, null)
  } finally {
    controller.close()
    world.close()
  }
})

test('missing Project blocks draft admission and shared roots cannot be moved out from under sibling Sessions', async () => {
  const world = new MockWorld(8, 'ready', 'm1')
  const controller = new SessionController(createMockSessionSource(world), platform)
  try {
    await setImmediate()
    world.workspaces.setProfile('missing-folder')
    await controller.chooseTarget('/mock/ledger-api', 'ledger')
    world.clock.advance(400)
    assert.match(/** @type {{ reason: string }} */ (controller.block).reason, /folder is missing/)
    const refused = await world.submit({
      kind: 'startSession',
      commandId: world.id(),
      text: 'Missing project',
      expectedDraftRevision: null
    })
    assert.equal(refused.accepted, false)
    assert.equal(world.sessions.size, 1)
    world.workspaces.setProfile('ready')
    controller.setDraft('Second session in the shared project')
    await controller.send()
    await setImmediate()
    const id = controller.read().selected
    await controller.stop()
    world.clock.advance(500)
    await controller.action({ kind: 'removeProject', commandId: world.id(), projectId: 'ledger' })
    const before = [...world.sessions.values()].map((session) => [session.id, session.workspace, session.projectId])
    await world.workspaces.preview(id, { name: 'Moved' })
    assert.match(world.workspaces.read().move.blockedReason, /Other sessions/)
    await world.workspaces.confirm()
    world.clock.advance(800)
    assert.equal(world.workspaces.read().move.phase, 'preview')
    assert.deepEqual(
      [...world.sessions.values()].map((session) => [session.id, session.workspace, session.projectId]),
      before
    )
    assert.equal(world.projects.size, 0)
  } finally {
    controller.close()
    world.close()
  }
})
