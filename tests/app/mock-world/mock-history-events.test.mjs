import assert from 'node:assert/strict'
import { test } from 'node:test'
import { MockWorld } from '../../../apps/desktop/src/mock/mock-world.ts'
import { createMockHistoryReader } from '../../../apps/desktop/src/mock/history-reader.ts'
import { SessionHistoryState } from '../../../apps/desktop/src/app/session-history-state.ts'
import { HistoryCacheBudget, HistoryReadPool } from '../../../apps/desktop/src/app/history-cache-budget.ts'

test('committed bounded events carry question lifecycle into shared selected control and history', async () => {
  const world = new MockWorld(93, 'ready', 'm1')
  const events = []
  const stop = world.listen((batch) => events.push(...batch))
  const started = await world.submit({
    kind: 'startSession',
    commandId: 'start',
    text: 'x'.repeat(200000),
    expectedDraftRevision: null
  })
  const { sessionId, turnId } = started
  const snapshot = world.snapshot()
  const failures = []
  const state = new SessionHistoryState(
    createMockHistoryReader(world),
    snapshot.epoch,
    sessionId,
    new HistoryCacheBudget(),
    new HistoryReadPool(),
    () => {},
    () => {},
    (error) => failures.push(error)
  )
  const off = world.listen((batch) => {
    for (const event of batch) state.event(event.sequence, event.update)
  })
  await state.open()
  assert.equal(state.control.read().latestTurn.status, 'working')
  assert.equal(state.control.read().latestTurn.itemCount, 1)
  assert.ok(events.every((event) => Buffer.byteLength(JSON.stringify(event)) < 256 * 1024))
  const item = events.find((event) => event.update.kind === 'itemChanged').update.item
  assert.equal(typeof item.text.preview, 'string')
  assert.ok(Buffer.byteLength(item.text.preview) <= 512)
  const summary = events.find((event) => event.update.kind === 'sessionChanged').update.session
  assert.equal('items' in summary, false)
  assert.equal('turns' in summary, false)
  assert.equal('requests' in summary, false)

  world.conversation.ask(sessionId, turnId)
  const question = world.conversation.read().questions.at(-1)
  let current = state.control.read()
  assert.equal(current.pendingRequests.length, 1)
  assert.equal(
    current.pendingRequests[0].question.questions[0].options[0].label,
    question.questions[0].options[0].label
  )
  assert.equal(current.latestTurn.requestCount, 1)
  assert.equal(world.snapshot().sessions.find((session) => session.id === sessionId).pendingQuestions, 1)
  const answers = question.questions.map((q) => ({ questionId: q.id, optionIds: [q.options[0].id], text: '' }))
  assert.equal((await world.conversation.answer(question.id, answers, 'answer')).accepted, true)
  current = state.control.read()
  assert.deepEqual(current.pendingRequests[0].question.answers, answers)
  assert.equal(current.pendingRequests[0].responseSubmitted, true)
  world.clock.advance(500)
  assert.equal(state.control.read().pendingRequests.length, 0)
  const terminal = events.findLast(
    (event) => event.update.kind === 'requestChanged' && event.update.history.id === question.id
  )
  assert.equal(terminal.update.request, null)
  assert.equal(terminal.update.history.status, 'resolved')
  assert.equal(world.snapshot().sessions.find((session) => session.id === sessionId).pendingQuestions, 0)
  world.clock.advance(1200)
  current = state.control.read()
  assert.equal(current.latestTurn.status, 'completed')
  assert.equal(current.runtimePresent, false)
  assert.ok(current.latestTurn.finalAssistantMessage)
  assert.equal(
    current.latestTurn.itemCount,
    world.sessions.get(sessionId).items.filter((i) => i.turnId === turnId).length
  )
  assert.deepEqual(failures, [])
  for (let i = 1; i < events.length; i++) assert.equal(events[i].sequence, events[i - 1].sequence + 1)
  off()
  stop()
  state.close()
  world.close()
})

test('pending empty answers remain distinct from no answers and interruption closes the request', async () => {
  const world = new MockWorld(94, 'ready', 'm1')
  const started = await world.submit({
    kind: 'startSession',
    commandId: 'start',
    text: 'start',
    expectedDraftRevision: null
  })
  const events = []
  const off = world.listen((batch) => events.push(...batch))
  world.conversation.ask(started.sessionId, started.turnId)
  const question = world.conversation.read().questions.at(-1)
  question.questions = []
  assert.equal((await world.conversation.answer(question.id, [], 'empty')).accepted, true)
  const pending = events.findLast((event) => event.update.kind === 'requestChanged').update.request
  assert.deepEqual(pending.question.answers, [])
  assert.equal(pending.responseSubmitted, true)
  const receipt = await world.submit({
    kind: 'interrupt',
    commandId: 'stop',
    sessionId: started.sessionId,
    turnId: started.turnId
  })
  assert.equal(receipt.accepted, true)
  const closed = events.findLast(
    (event) => event.update.kind === 'requestChanged' && event.update.history.id === question.id
  )
  assert.equal(closed.update.request, null)
  assert.equal(closed.update.history.status, 'cancelled')
  off()
  world.close()
})

test('restart publishes expired approvals and questions from committed state', async () => {
  const world = new MockWorld(95, 'ready', 'm1')
  const started = await world.submit({
    kind: 'startSession',
    commandId: 'start',
    text: 'start',
    expectedDraftRevision: null
  })
  world.clock.advance(1800)
  const approval = world.sessions.get(started.sessionId).requests.find((request) => request.status === 'pending')
  world.conversation.ask(started.sessionId, started.turnId)
  const question = world.conversation.read().questions.at(-1)
  const epoch = world.snapshot().epoch
  const events = []
  const off = world.listen((batch) => events.push(...batch))
  world.simulateRestart()
  assert.notEqual(world.snapshot().epoch, epoch)
  for (const id of [approval.id, question.id]) {
    const event = events.find((entry) => entry.update.kind === 'requestChanged' && entry.update.history.id === id)
    assert.equal(event.update.history.status, 'expired')
    assert.equal(event.update.request, null)
  }
  assert.equal(world.snapshot().sessions.find((row) => row.id === started.sessionId).pendingQuestions, 0)
  off()
  world.close()
})
