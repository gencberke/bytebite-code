import assert from 'node:assert/strict'
import { test } from 'node:test'
import { setImmediate } from 'node:timers/promises'
import { SessionControlState } from '../../apps/desktop/src/app/session-control-state.ts'
import { HistoryReadPool } from '../../apps/desktop/src/app/history-cache-budget.ts'
import { partialWire } from './wire-fixture.ts'
/** @import { ApprovalRequest, EngineUpdate, RestartContinuation, SessionControl, SessionSummary, TurnOverview, TurnStatus } from '../../apps/desktop/src/generated/contracts.ts' */

/** @type {(title?: string) => SessionSummary} */
const summary = (title = 'Session') => partialWire({ id: 'session', title })
/** @type {(id?: string, position?: number, status?: TurnStatus) => TurnOverview} */
const turn = (id = 'current', position = 20, status = 'working') =>
  partialWire({ id, sessionId: 'session', position, status })
/** @type {(id?: string) => ApprovalRequest} */
const request = (id = 'approval') =>
  partialWire({
    id,
    turnId: 'current',
    status: 'pending',
    subject: 'Full operation',
    options: [{ id: 'allow' }]
  })
/** @type {(sequence?: number, extra?: Partial<SessionControl>) => SessionControl} */
const snapshot = (sequence = 100, extra = {}) => ({
  epoch: 'epoch',
  sessionId: 'session',
  sequence,
  summary: summary(),
  latestTurn: turn(),
  runtimePresent: true,
  pendingRequests: [request()],
  ...extra
})
/** @type {(id: string, value: ApprovalRequest | null) => EngineUpdate} */
const updateRequest = (id, value) =>
  partialWire({ kind: 'requestChanged', sessionId: 'session', request: value, history: { id } })
function setup(pool = new HistoryReadPool()) {
  const pending = []
  let invalidations = 0
  const state = new SessionControlState(
    'epoch',
    'session',
    pool,
    () => {},
    () => invalidations++
  )
  const load = () => new Promise((resolve, reject) => pending.push({ resolve, reject }))
  return { state, load, pending, pool, invalidations: () => invalidations }
}

// This is control read/event ordering; history pages are deliberately not an input.
test('delayed control reads cannot resurrect closed approvals or demote current work and cleanup state', async () => {
  const { state, load, pending } = setup()
  const first = state.refresh(load)
  await setImmediate()
  state.event(104, updateRequest('approval', null))
  state.event(105, { kind: 'turnChanged', sessionId: 'session', turn: turn('next', 21, 'completed') })
  state.event(106, { kind: 'sessionChanged', session: summary('Renamed') })
  state.event(107, { kind: 'sessionControlChanged', sessionId: 'session', runtimePresent: false })
  state.event(108, updateRequest('new', request('new')))
  pending.shift().resolve(snapshot(103))
  assert.equal(await first, true)
  assert.equal(state.read().latestTurn.id, 'next')
  assert.equal(state.read().runtimePresent, false)
  assert.equal(state.read().summary.title, 'Renamed')
  assert.deepEqual(
    state.read().pendingRequests.map((entry) => entry.id),
    ['new']
  )
  state.event(109, { kind: 'turnChanged', sessionId: 'session', turn: turn('old', 1, 'interrupted') })
  assert.equal(state.read().latestTurn.id, 'next', 'older historical settlement cannot choose the Stop target')
})

test('complete actionable subject remains intact; settled Requests do not accumulate as controls', async () => {
  const { state, load, pending } = setup()
  const first = state.refresh(load)
  await setImmediate()
  const large = { ...request(), subject: 'é'.repeat(2 * 1024 * 1024) }
  pending.shift().resolve(snapshot(100, { pendingRequests: [large] }))
  await first
  assert.equal(state.read().pendingRequests[0].subject, large.subject)
  state.event(101, updateRequest('approval', null))
  for (let index = 0; index < 2000; index++) {
    state.event(102 + index * 2, updateRequest(String(index), request(String(index))))
    state.event(103 + index * 2, updateRequest(String(index), null))
  }
  assert.deepEqual(state.read().pendingRequests, [])
})

test('removal and retired connections fence delayed reads while retaining their read slot until completion', async () => {
  for (const removal of [true, false]) {
    const { state, load, pending, pool } = setup()
    const first = state.refresh(load)
    assert.equal(state.refresh(load), first)
    await setImmediate()
    if (removal) state.event(101, { kind: 'sessionRemoved', sessionId: 'session' })
    else state.close()
    assert.equal(pool.usage(), 1)
    pending.shift().resolve(snapshot(100))
    assert.equal(await first, false)
    assert.equal(state.read(), undefined)
    assert.equal(pool.usage(), 0)
  }
})

test('wrong epoch, invalid action records and failed reads preserve the last valid control state', async () => {
  const { state, load, pending } = setup()
  const initial = state.refresh(load)
  await setImmediate()
  pending.shift().resolve(snapshot())
  await initial
  for (const invalid of [
    snapshot(101, { epoch: 'previous' }),
    snapshot(101, { pendingRequests: [{ ...request(), status: 'resolved' }] })
  ]) {
    const read = state.refresh(load)
    await setImmediate()
    pending.shift().resolve(invalid)
    await assert.rejects(read)
    assert.equal(state.read().sequence, 100)
    assert.equal(state.read().pendingRequests[0].id, 'approval')
  }
  const failed = state.refresh(load)
  await setImmediate()
  pending.shift().reject(new Error('transport failed'))
  await assert.rejects(failed, /transport failed/)
  assert.equal(state.read().sequence, 100)
})

test('too many concurrent terminal changes retire the pending control read instead of restoring old Requests', async () => {
  const { state, load, pending, invalidations, pool } = setup()
  const first = state.refresh(load)
  await setImmediate()
  for (let index = 0; index < 513; index++) state.event(index + 101, updateRequest(String(index), null))
  assert.equal(invalidations(), 1)
  assert.equal(state.read(), undefined)
  pending.shift().resolve(snapshot(100))
  assert.equal(await first, false)
  assert.equal(pool.usage(), 0)
})

test('latest immutable Turn position wins when an older Turn update arrived during a control read', async () => {
  const { state, load, pending } = setup()
  const first = state.refresh(load)
  await setImmediate()
  state.event(105, { kind: 'turnChanged', sessionId: 'session', turn: turn('older', 20, 'completed') })
  pending.shift().resolve(snapshot(103, { latestTurn: turn('newest', 21), pendingRequests: [] }))
  await first
  assert.equal(state.read().latestTurn.id, 'newest')
})

test('closing a queued control read removes it without invoking transport', async () => {
  const pool = new HistoryReadPool()
  const releases = Array.from({ length: 4 }, () => pool.acquire())
  let starts = 0
  const { state } = setup(pool)
  const queued = state.refresh(async () => {
    starts++
    throw new Error('must not start')
  })
  state.close()
  assert.equal(await queued, false)
  releases.forEach((release) => release())
  await setImmediate()
  assert.equal(starts, 0)
  assert.equal(pool.usage(), 0)
})

test('adopting a coherent control validates identity without starting a read', () => {
  const pool = new HistoryReadPool()
  let changes = 0
  const state = new SessionControlState(
    'epoch',
    'session',
    pool,
    () => changes++,
    () => {}
  )
  state.adopt(snapshot(100), false)
  assert.equal(changes, 0)
  assert.equal(pool.usage(), 0)
  assert.equal(state.read().latestTurn.id, 'current')
  state.event(101, { kind: 'sessionControlChanged', sessionId: 'session', runtimePresent: false })
  state.adopt(snapshot(100))
  assert.equal(state.read().runtimePresent, false)
  assert.throws(() => state.adopt(snapshot(102, { epoch: 'wrong' })), /identity/)
  state.close()
})

test('restart offer changes and cancellation survive delayed Session control reads', async () => {
  const { state, load, pending } = setup()
  /** @type {RestartContinuation} */
  const offer = { sessionId: 'session', turnId: 'current', reason: 'Work may have taken effect', canContinue: true }
  /** @type {RestartContinuation} */
  const scheduled = { ...offer, autoContinueAt: 10_000 }
  /** @type {(continuation: RestartContinuation | null) => EngineUpdate} */
  const update = (continuation) => ({ kind: 'restartContinuationChanged', sessionId: 'session', continuation })
  const first = state.refresh(load)
  await setImmediate()
  state.event(102, update(scheduled))
  pending.shift().resolve(snapshot(101, { restartContinuation: offer }))
  await first
  assert.deepEqual(state.read().restartContinuation, scheduled)

  const refresh = state.refresh(load)
  await setImmediate()
  state.event(103, update(offer))
  pending.shift().resolve(snapshot(102, { restartContinuation: scheduled }))
  await refresh
  assert.deepEqual(state.read().restartContinuation, offer)
  state.event(104, update(null))
  state.event(103, update(scheduled))
  assert.equal(state.read().restartContinuation, undefined)
})

test('inspector checkout and background flags survive delayed control reads and clear on close', async () => {
  const { state, load, pending } = setup()
  const checkout = { label: 'feature', isWorktree: true, detached: false }
  state.adopt(snapshot(100, { checkout, hasBackgroundTasks: true, waitingForBackgroundTasks: true }))
  assert.deepEqual(state.read().checkout, checkout)
  assert.equal(state.read().hasBackgroundTasks, true)
  assert.equal(state.read().waitingForBackgroundTasks, true)

  const refresh = state.refresh(load)
  await setImmediate()
  state.event(105, {
    kind: 'sessionControlChanged',
    sessionId: 'session',
    runtimePresent: true,
    hasBackgroundTasks: false,
    waitingForBackgroundTasks: false
  })
  pending.shift().resolve(snapshot(104, { checkout, hasBackgroundTasks: true, waitingForBackgroundTasks: true }))
  await refresh
  state.event(104, {
    kind: 'sessionControlChanged',
    sessionId: 'session',
    runtimePresent: true,
    hasBackgroundTasks: true,
    waitingForBackgroundTasks: true
  })
  state.event(106, { kind: 'sessionControlChanged', sessionId: 'session', runtimePresent: false })
  assert.deepEqual(state.read().checkout, checkout)
  assert.equal(state.read().hasBackgroundTasks, false)
  assert.equal(state.read().waitingForBackgroundTasks, false)
  state.close()
  state.adopt(snapshot(110, { checkout, hasBackgroundTasks: true, waitingForBackgroundTasks: true }))
  assert.equal(state.read(), undefined)
})
