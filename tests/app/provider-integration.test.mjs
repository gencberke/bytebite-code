import assert from 'node:assert/strict'
import { test } from 'node:test'
import { MockWorld } from '../../apps/desktop/src/mock/mock-world.ts'
import { createMockSessionSource } from '../../apps/desktop/src/mock/session-source.ts'

const submit = (world, kind, fields = {}) => world.submit({ kind, commandId: world.id(), ...fields })
const provider = (world, id) => world.providers.read().instances.find((instance) => instance.id === id)

async function start(world, text = 'Start work') {
  const receipt = await submit(world, 'startSession', { text })
  assert.equal(receipt.accepted, true, receipt.error)
  return receipt.sessionId
}

async function finish(world, id) {
  world.clock.advance(1800)
  const session = world.sessions.get(id)
  const turn = session.turns.at(-1)
  const approval = session.requests.find((request) => request.turnId === turn.id && request.status === 'pending')
  if (approval) {
    const result = await submit(world, 'answerRequest', {
      sessionId: id,
      requestId: approval.id,
      optionId: approval.options[0].id
    })
    assert.equal(result.accepted, true)
    world.clock.advance(1000)
  }
  const question = world.conversation
    .read()
    .questions.find((entry) => entry.turnId === turn.id && entry.status === 'pending')
  assert.ok(question)
  const answers = question.questions.map((item) => ({
    questionId: item.id,
    optionIds: item.optional ? [] : [item.options[0].id],
    text: ''
  }))
  assert.equal((await world.conversation.answer(question.id, answers, world.id())).accepted, true)
  world.clock.advance(1700)
  assert.equal(session.turns.find((item) => item.id === turn.id).status, 'completed')
}

test('Claude first and follow-up Turns stay bound when the draft switches to Codex', async () => {
  const world = new MockWorld(51, 'ready', 'm1')
  try {
    await world.providers.select('claude-default', world.id())
    assert.deepEqual(world.setup.selection, { provider: 'Claude', model: 'claude-haiku-5-5', effort: 'medium' })
    await submit(world, 'configure', {
      workspace: world.setup.workspace,
      projectId: null,
      model: null,
      effort: 'high'
    })
    world.clock.advance(400)
    const id = await start(world)
    const session = world.sessions.get(id)
    assert.equal(session.provider, 'Claude')
    assert.equal(session.providerInstance, 'claude-default')
    assert.equal(session.turns[0].modelSelection.effort, 'high')
    await finish(world, id)
    assert.equal(
      (
        await world.workControl.configure(
          id,
          { selection: { ...session.turns[0].modelSelection, effort: 'low' } },
          world.id()
        )
      ).accepted,
      true
    )
    await world.providers.select('default', world.id())
    assert.equal(world.setup.selection.provider, 'Codex')
    const wrong = await world.workControl.configure(id, { selection: world.setup.selection }, world.id())
    assert.equal(wrong.accepted, false)
    const receipt = await submit(world, 'sendMessage', { sessionId: id, text: 'Follow up' })
    assert.equal(receipt.accepted, true)
    assert.equal(session.providerInstance, 'claude-default')
    assert.deepEqual(session.turns.at(-1).modelSelection, {
      provider: 'Claude',
      model: 'claude-haiku-5-5',
      effort: 'low'
    })
  } finally {
    world.close()
  }
})

test('unavailable or removed bound instance blocks continuation while history remains readable', async () => {
  const world = new MockWorld(52, 'ready', 'm1')
  let snapshot
  const connection = createMockSessionSource(world).connect({
    snapshot: (value) => (snapshot = value),
    detail: () => {},
    error: () => {},
    removed: () => {}
  })
  try {
    await world.providers.select('claude-default', world.id())
    const id = await start(world)
    world.simulateRestart()
    world.clock.advance(500)
    world.providers.setProfile('claude-default', 'signed-out')
    world.clock.advance(500)
    await world.providers.select('default', world.id())
    const saved = world.detail(id)
    assert.match(snapshot.sessions.find((row) => row.id === id).continuationUnavailableReason, /signed out/i)
    assert.equal((await submit(world, 'sendMessage', { sessionId: id, text: 'Must not start' })).accepted, false)
    assert.equal((await world.history.continue(id, world.id())).accepted, false)
    assert.deepEqual(world.detail(id).session, saved.session)
    await world.providers.remove('claude-default', world.id())
    assert.match(snapshot.sessions.find((row) => row.id === id).continuationUnavailableReason, /removed/i)
    assert.equal((await world.history.continue(id, world.id())).accepted, false)
    assert.equal(world.detail(id).session.providerInstance, 'claude-default')
    assert.deepEqual(world.detail(id).session.turns, saved.session.turns)
    assert.equal(world.providers.read().selectedId, 'default')
  } finally {
    connection.close()
    world.close()
  }
})

test('queued Claude work captures its model, rejects steering, and waits for provider recovery', async () => {
  const world = new MockWorld(53, 'ready', 'm1')
  try {
    await world.providers.select('claude-default', world.id())
    const id = await start(world)
    const session = world.sessions.get(id)
    const initial = session.turns[0].modelSelection
    assert.equal(world.workControl.read().sessions[id].canSteer, false)
    assert.equal((await world.workControl.steer(id, 'Guide active work', world.id())).accepted, false)
    assert.equal(
      (await world.workControl.configure(id, { selection: { ...initial, effort: 'high' } }, world.id())).accepted,
      true
    )
    assert.equal((await world.workControl.enqueue(id, 'Queued Claude work', world.id())).accepted, true)
    await world.workControl.configure(id, { selection: { ...initial, effort: 'low' } }, world.id())
    await world.providers.select('default', world.id())
    world.providers.setProfile('claude-default', 'missing')
    assert.equal(session.turns[0].status, 'working')
    assert.equal((await world.workControl.enqueue(id, 'Blocked while checking', world.id())).accepted, false)
    await finish(world, id)
    world.clock.advance(100)
    assert.equal(session.turns.length, 1)
    assert.match(world.workControl.read().sessions[id].pausedReason, /not found/i)
    assert.equal(world.workControl.read().sessions[id].queue.length, 1)
    world.providers.setProfile('claude-default', 'ready')
    assert.equal((await world.workControl.configureDraft({ runtimeMode: 'read-only' }, world.id())).accepted, true)
    world.clock.advance(500)
    assert.equal((await world.workControl.resume(id, world.id())).accepted, true)
    world.clock.advance(100)
    assert.equal(session.turns.length, 2)
    assert.equal(session.turns[1].modelSelection.provider, 'Claude')
    assert.equal(session.turns[1].modelSelection.effort, 'high')
    assert.equal(world.workControl.read().sessions[id].next.selection.effort, 'low')
    assert.equal(world.workControl.read().sessions[id].canSteer, false)
  } finally {
    world.close()
  }
})

test('provider changes fence pending configuration and checks cannot claim workspace readiness', async () => {
  const world = new MockWorld(54, 'ready', 'm1')
  try {
    assert.equal(
      (
        await submit(world, 'configure', {
          workspace: '/mock/selected-workspace',
          projectId: null,
          model: null,
          effort: 'high'
        })
      ).accepted,
      true
    )
    assert.equal(world.setup.checking, true)
    await world.providers.select('claude-default', world.id())
    assert.equal(world.setup.workspace, '/mock/selected-workspace')
    world.clock.advance(400)
    assert.deepEqual(world.setup.selection, { provider: 'Claude', model: 'claude-haiku-5-5', effort: 'medium' })
    assert.equal(world.setup.checking, false)
    world.providers.setProfile('claude-default', 'ready')
    assert.equal((await world.workControl.configureDraft({ runtimeMode: 'read-only' }, world.id())).accepted, false)
    assert.equal(
      (
        await submit(world, 'configure', {
          workspace: '/mock/second-workspace',
          projectId: null,
          model: null,
          effort: null
        })
      ).accepted,
      true
    )
    world.clock.advance(400)
    assert.equal(world.setup.checking, true)
    assert.equal((await submit(world, 'startSession', { text: 'Too early' })).accepted, false)
    world.clock.advance(100)
    assert.equal(world.setup.checking, false)
    assert.equal(world.setup.workspace, '/mock/second-workspace')
    assert.equal((await submit(world, 'startSession', { text: 'Ready now' })).accepted, true)
  } finally {
    world.close()
  }
})

test('unrelated checks preserve draft and Session choices; stale catalogs cannot select a fallback', async () => {
  const world = new MockWorld(55, 'ready', 'm1')
  try {
    await world.providers.select('claude-default', world.id())
    await submit(world, 'configure', { workspace: world.setup.workspace, projectId: null, model: null, effort: 'high' })
    world.clock.advance(400)
    const id = await start(world)
    const next = { ...world.workControl.options(id).selection, effort: 'low' }
    await world.workControl.configure(id, { selection: next }, world.id())
    world.providers.setProfile('default', 'missing')
    world.clock.advance(500)
    assert.equal(world.setup.selection.effort, 'high')
    assert.deepEqual(world.workControl.options(id).selection, next)
    world.providers.setProfile('default', 'failed-refresh')
    world.clock.advance(500)
    await world.providers.select('default', world.id())
    assert.equal(world.setup.provider, 'Codex')
    assert.equal(world.setup.selection, null)
    assert.equal(world.setup.availability, null)
    assert.match(world.setup.error, /failed/i)
    assert.equal((await submit(world, 'startSession', { text: 'Blocked stale catalog' })).accepted, false)
    world.providers.setProfile('default', 'ready')
    world.clock.advance(500)
    assert.equal(world.setup.selection.model, 'gpt-6-luna')
    assert.deepEqual(world.workControl.options(id).selection, next)
    await world.providers.remove('default', world.id())
    assert.equal(world.providers.read().selectedId, 'default')
    assert.equal(world.setup.provider, 'Codex')
    assert.equal(world.setup.selection, null)
    assert.match(world.setup.error, /removed/i)
    assert.equal((await submit(world, 'startSession', { text: 'Removed selection' })).accepted, false)
  } finally {
    world.close()
  }
})

test('app restart clears version acknowledgements, rechecks, and leaves history readable', async () => {
  const world = new MockWorld(56, 'ready', 'm1')
  try {
    world.providers.setProfile('default', 'untested')
    world.clock.advance(500)
    const version = provider(world, 'default').version
    assert.equal(world.setup.error, null)
    assert.equal(world.setup.untestedVersion, version)
    assert.equal((await submit(world, 'acknowledgeVersion', { providerInstance: 'default', version })).accepted, true)
    const id = await start(world)
    const source = createMockSessionSource(world)
    const connection = source.connect({ snapshot: () => {}, detail: () => {}, error: () => {}, removed: () => {} })
    connection.close()
    assert.equal(provider(world, 'default').acknowledgedVersion, version)
    world.simulateRestart()
    assert.equal(provider(world, 'default').status, 'checking')
    assert.equal(provider(world, 'default').acknowledgedVersion, null)
    assert.equal(world.detail(id).session.turns[0].status, 'interrupted')
    assert.match(world.summary(world.sessions.get(id)).continuationUnavailableReason, /checking/i)
    world.clock.advance(500)
    assert.equal(world.setup.error, null)
    assert.equal(world.setup.untestedVersion, version)
    assert.match(world.summary(world.sessions.get(id)).continuationUnavailableReason, /acknowledge/i)
    assert.equal((await world.history.continue(id, world.id())).accepted, false)
    assert.equal((await submit(world, 'acknowledgeVersion', { providerInstance: 'default', version })).accepted, true)
    assert.equal((await world.history.continue(id, world.id())).accepted, true)
    assert.equal(world.detail(id).session.turns.at(-1).modelSelection.provider, 'Codex')
  } finally {
    world.close()
  }
})

test('closing the world fences provider checks and stops notifications', () => {
  const world = new MockWorld(57, 'ready', 'm1')
  let notifications = 0
  world.providers.subscribe(() => notifications++)
  world.providers.setProfile('default', 'missing')
  assert.equal(notifications, 1)
  world.close()
  world.clock.advance(1000)
  assert.equal(provider(world, 'default').status, 'checking')
  assert.equal(notifications, 1)
})
