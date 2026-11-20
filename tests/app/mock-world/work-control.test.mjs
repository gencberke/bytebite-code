import assert from 'node:assert/strict'
import { test } from 'node:test'
import { MockClock } from '../../../apps/desktop/src/mock/mock-clock.ts'
import { MockWorkControl } from '../../../apps/desktop/src/mock/mock-work-control.ts'
import { partialWire } from '../wire-fixture.ts'
/** @import { Session, TurnStatus } from '../../../apps/desktop/src/generated/contracts.ts' */

function fixture() {
  const clock = new MockClock()
  const selection = { provider: 'Codex', model: 'gpt-6-luna', effort: 'medium' }
  /** @type {Session} */
  const session = partialWire({
    id: 's',
    turns: [
      { id: 'turn-1', status: 'working', modelSelection: selection, runtimeMode: 'Workspace write · Ask on request' }
    ]
  })
  const sessions = new Map([['s', session]])
  const starts = []
  let next = 1
  let allow = true
  let control
  control = new MockWorkControl({
    clock,
    sessions,
    id: () => `id-${next++}`,
    unavailableReason: () => undefined,
    start: (id, text, options) => {
      if (!allow) return false
      starts.push({ id, text, options })
      session.turns.push(
        partialWire({
          id: `turn-${next++}`,
          status: 'working',
          modelSelection: options.selection,
          runtimeMode: options.runtimeMode
        })
      )
      control.started(id)
      return true
    }
  })
  control.started('s')
  /** @param {TurnStatus} [status] */
  function finish(status = 'completed') {
    session.turns.at(-1).status = status
    control.settled('s', status)
  }
  return {
    clock,
    session,
    control,
    starts,
    finish,
    setAllow: (v) => {
      allow = v
    }
  }
}

test('FIFO captures settings, deletes queued work, and starts only after normal completion', async () => {
  const { clock, session, control, starts, finish } = fixture()
  await control.enqueue('s', 'one', 'q1')
  await control.configure(
    's',
    { selection: { provider: 'Codex', model: 'gpt-6-luna', effort: 'high' }, interactionMode: 'plan' },
    'c1'
  )
  await control.enqueue('s', 'two', 'q2')
  await control.enqueue('s', 'delete', 'q3')
  const deleted = control.read().sessions.s.queue[2].id
  await control.remove('s', deleted, 'r1')
  assert.equal(session.turns[0].modelSelection.effort, 'medium')
  finish()
  assert.equal(starts.length, 0)
  clock.advance(100)
  assert.equal(starts[0].text, 'one')
  assert.equal(starts[0].options.selection.effort, 'medium')
  finish()
  clock.advance(100)
  assert.equal(starts[1].text, 'two')
  assert.equal(starts[1].options.selection.effort, 'high')
  assert.equal(starts[1].options.interactionMode, 'plan')
  assert.equal(control.read().sessions.s.queue.length, 0)
  assert.equal((await control.enqueue('s', 'two', 'q2')).accepted, true)
  assert.equal(control.read().sessions.s.queue.length, 0)
})

test('Stop fences scheduled dispatch and resume retains accepted work until admitted', async () => {
  const { clock, control, starts, finish, setAllow } = fixture()
  await control.enqueue('s', 'waiting', 'q')
  finish()
  control.stopping('s')
  clock.advance(100)
  assert.equal(starts.length, 0)
  assert.equal(control.read().sessions.s.queue.length, 1)
  setAllow(false)
  await control.resume('s', 'resume1')
  clock.advance(100)
  assert.equal(control.read().sessions.s.queue.length, 1)
  assert.ok(control.read().sessions.s.pausedReason)
  setAllow(true)
  await control.resume('s', 'resume2')
  clock.advance(100)
  assert.equal(starts[0].text, 'waiting')
  assert.equal(control.read().sessions.s.queue.length, 0)
})

test('rejected or uncertain queued steering preserves queue and turn; Stop fences late receipt', async () => {
  const { clock, session, control } = fixture()
  await control.enqueue('s', 'instruction', 'q')
  const id = control.read().sessions.s.queue[0].id
  for (const profile of ['steer-rejected', 'steer-uncertain']) {
    control.setProfile(profile)
    const receipt = await control.steerQueued('s', id, profile)
    assert.equal(receipt.turnId, 'turn-1')
    clock.advance(400)
    assert.equal(control.read().sessions.s.steer.status, profile === 'steer-rejected' ? 'rejected' : 'uncertain')
    assert.equal(control.read().sessions.s.queue.length, 1)
    assert.equal(session.turns.length, 1)
  }
  control.setProfile('ready')
  await control.steerQueued('s', id, 'last')
  control.stopping('s')
  clock.advance(400)
  assert.equal(control.read().sessions.s.steer.status, 'uncertain')
  assert.equal(control.read().sessions.s.queue.length, 1)
})

test('settings rejection and invalid values leave active and future settings untouched', async () => {
  const { session, control } = fixture()
  const before = structuredClone(control.read().sessions.s.next)
  control.setProfile('settings-rejected')
  assert.equal((await control.configure('s', { runtimeMode: 'full-access' }, 'c1')).accepted, false)
  control.setProfile('ready')
  assert.equal(
    (await control.configure('s', { selection: { provider: 'Codex', model: 'unknown', effort: 'high' } }, 'c2'))
      .accepted,
    false
  )
  assert.deepEqual(control.read().sessions.s.next, before)
  assert.equal(session.turns[0].runtimeMode, 'Workspace write · Ask on request')
})

test('confirmed queued steering consumes only that entry and restart pauses the remainder', async () => {
  const { clock, control, session } = fixture()
  await control.enqueue('s', 'apply to active work', 'q1')
  await control.enqueue('s', 'later work', 'q2')
  const first = control.read().sessions.s.queue[0].id
  await control.steerQueued('s', first, 'steer')
  clock.advance(400)
  assert.equal(control.read().sessions.s.steer.status, 'applied')
  assert.deepEqual(
    control.read().sessions.s.queue.map((entry) => entry.text),
    ['later work']
  )
  assert.equal(session.turns.length, 1)
  control.simulateRestart()
  assert.match(control.read().sessions.s.pausedReason, /restart/i)
})

test('uncertain queued steer pauses normal completion until explicit resume', async () => {
  const { clock, control, starts, finish } = fixture()
  await control.enqueue('s', 'guidance', 'q')
  const id = control.read().sessions.s.queue[0].id
  control.setProfile('steer-uncertain')
  await control.steerQueued('s', id, 'steer')
  clock.advance(400)
  finish()
  clock.advance(100)
  assert.equal(starts.length, 0)
  assert.equal(control.read().sessions.s.queue[0].id, id)
  assert.match(control.read().sessions.s.pausedReason, /uncertain/i)
  await control.resume('s', 'resume')
  clock.advance(100)
  assert.equal(starts[0].text, 'guidance')
})

test('draft modes validate, reject settings failure, and survive Session state updates', async () => {
  const { control } = fixture()
  assert.deepEqual(control.read().draft, { runtimeMode: 'workspace-write', interactionMode: 'default' })
  const receipt = await control.configureDraft({ runtimeMode: 'read-only', interactionMode: 'plan' }, 'draft')
  assert.equal(receipt.accepted, true)
  assert.equal(receipt.sessionId, null)
  await control.enqueue('s', 'queued', 'q')
  assert.deepEqual(control.read().draft, { runtimeMode: 'read-only', interactionMode: 'plan' })
  assert.equal((await control.configureDraft({ runtimeMode: 'invalid' }, 'invalid')).accepted, false)
  control.setProfile('settings-rejected')
  assert.equal((await control.configureDraft({ interactionMode: 'default' }, 'rejected')).accepted, false)
  assert.equal((await control.configureDraft({ interactionMode: 'default' }, 'draft')).accepted, true)
  assert.deepEqual(control.read().draft, { runtimeMode: 'read-only', interactionMode: 'plan' })
})

test('new Turn clears old steering receipt and first Turn options reflect actual plan label', async () => {
  const { clock, control, session } = fixture()
  await control.steer('s', 'guidance', 'steer')
  clock.advance(400)
  assert.equal(control.read().sessions.s.steer.status, 'applied')
  session.turns.push({ ...session.turns[0], id: 'turn-2' })
  control.started('s')
  assert.equal(control.read().sessions.s.steer, undefined)
  /** @type {Session} */
  const planSession = partialWire({
    id: 'plan',
    turns: [{ ...session.turns[0], id: 'turn-plan', runtimeMode: 'Read only · Plan' }]
  })
  // A separate Session reads its effective first-Turn modes, not the launch draft.
  const clock2 = new MockClock()
  const separate = new MockWorkControl({
    clock: clock2,
    sessions: new Map([['plan', planSession]]),
    id: () => 'id',
    unavailableReason: () => undefined,
    start: () => false
  })
  separate.started('plan')
  assert.equal(separate.options('plan').runtimeMode, 'read-only')
  assert.equal(separate.options('plan').interactionMode, 'plan')
})

test('deleting an uncertain entry keeps other work paused, but an empty queue loses its stale pause', async () => {
  const { clock, control, finish, starts } = fixture()
  await control.enqueue('s', 'uncertain guidance', 'q1')
  await control.enqueue('s', 'remaining work', 'q2')
  const [first, second] = control.read().sessions.s.queue
  control.setProfile('steer-uncertain')
  await control.steerQueued('s', first.id, 'steer')
  clock.advance(400)
  await control.remove('s', first.id, 'delete1')
  assert.ok(control.read().sessions.s.pausedReason)
  await control.remove('s', second.id, 'delete2')
  assert.equal(control.read().sessions.s.pausedReason, undefined)
  await control.enqueue('s', 'new follow-up', 'q3')
  finish()
  clock.advance(100)
  assert.equal(starts[0].text, 'new follow-up')
})
