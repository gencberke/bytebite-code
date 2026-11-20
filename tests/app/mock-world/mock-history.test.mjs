import assert from 'node:assert/strict'
import { test } from 'node:test'
import { MockClock } from '../../../apps/desktop/src/mock/mock-clock.ts'
import { MockHistory } from '../../../apps/desktop/src/mock/mock-history.ts'
import { partialWire } from '../wire-fixture.ts'
/** @import { Session } from '../../../apps/desktop/src/generated/contracts.ts' */

function fixture() {
  const clock = new MockClock()
  /** @type {Session} */
  const session = partialWire({
    id: 's',
    turns: Array.from({ length: 5 }, (_, position) => ({
      id: `t${position}`,
      position,
      status: position === 4 ? 'interrupted' : 'completed'
    }))
  })
  const sessions = new Map([['s', session]])
  let starts = 0
  let unavailable
  let succeeds = true
  const history = new MockHistory({
    clock,
    sessions,
    unavailableReason: () => unavailable,
    startContinuation: (_id, turnId) => {
      starts++
      if (!succeeds) return false
      session.turns.push(partialWire({ id: 'next', position: 5, status: 'working' }))
      assert.equal(turnId, 't4')
      return true
    }
  })
  return {
    clock,
    session,
    history,
    starts: () => starts,
    unavailable: (value) => {
      unavailable = value
    },
    succeeds: (value) => {
      succeeds = value
    }
  }
}

test('older read failure keeps the boundary and retry prepends one Turn', () => {
  const { clock, session, history } = fixture()
  history.initialize('s')
  assert.equal(history.read().sessions.s.firstVisiblePosition, 2)
  history.setProfile('older-failure')
  history.loadOlder('s')
  history.loadOlder('s')
  assert.equal(history.read().sessions.s.loading, true)
  clock.advance(500)
  assert.equal(history.read().sessions.s.firstVisiblePosition, 2)
  assert.match(history.read().sessions.s.error, /try again/i)
  history.setProfile('ready')
  history.loadOlder('s')
  clock.advance(500)
  assert.equal(history.read().sessions.s.firstVisiblePosition, 1)
  assert.equal(history.read().sessions.s.error, undefined)
  session.turns.push(partialWire({ id: 'new', position: 5, status: 'completed' }))
  history.initialize('s')
  assert.equal(history.read().sessions.s.firstVisiblePosition, 1)
})

test('continue now and cancellation fence scheduled callbacks and duplicate commands', async () => {
  const first = fixture()
  first.history.setAutoContinue(true)
  first.history.restartInterrupted('s', 't4', 'Interrupted', true)
  assert.equal(first.history.read().sessions.s.recovery.autoContinueAt, first.clock.now() + 10000)
  assert.equal((await first.history.continue('s', 'continue')).accepted, true)
  assert.equal((await first.history.continue('s', 'continue')).accepted, true)
  assert.equal((await first.history.continue('s', 'another')).accepted, false)
  first.clock.advance(10000)
  assert.equal(first.starts(), 1)
  const second = fixture()
  second.history.setAutoContinue(true)
  second.history.restartInterrupted('s', 't4', 'Interrupted', true)
  assert.equal((await second.history.cancelContinuation('s', 'cancel')).accepted, true)
  second.clock.advance(10000)
  assert.equal(second.starts(), 0)
  assert.equal(second.history.read().sessions.s.recovery.autoContinueAt, undefined)
})

test('unavailability and failed start preserve recovery and never replace history', async () => {
  const f = fixture()
  f.history.restartInterrupted('s', 't4', 'Interrupted', true)
  f.unavailable('Workspace unavailable')
  assert.equal((await f.history.continue('s', 'one')).accepted, false)
  assert.equal(f.starts(), 0)
  assert.match(f.history.read().sessions.s.recovery.reason, /workspace/i)
  f.unavailable(undefined)
  f.succeeds(false)
  assert.equal((await f.history.continue('s', 'two')).accepted, false)
  assert.equal(f.session.turns.length, 5)
  assert.equal(f.history.read().sessions.s.recovery.turnId, 't4')
  f.succeeds(true)
  f.session.turns.push(partialWire({ id: 'later', position: 5, status: 'completed' }))
  assert.equal((await f.history.continue('s', 'three')).accepted, false)
  assert.equal(f.starts(), 1)
})

test('automatic continuation checks eligibility and availability when the deadline arrives', () => {
  const f = fixture()
  f.history.setAutoContinue(true)
  f.history.restartInterrupted('s', 't4', 'Not eligible', false)
  f.clock.advance(10000)
  assert.equal(f.starts(), 0)
  f.history.restartInterrupted('s', 't4', 'Interrupted', true)
  f.history.setProfile('continuation-unavailable')
  f.clock.advance(10000)
  assert.equal(f.starts(), 0)
  assert.match(f.history.read().sessions.s.recovery.reason, /unavailable/i)
  f.history.setProfile('ready')
  f.history.restartInterrupted('s', 't4', 'Interrupted', true)
  f.clock.advance(9999)
  assert.equal(f.starts(), 0)
  f.clock.advance(1)
  assert.equal(f.starts(), 1)
})

test('new work supersedes recovery and closing fences pending reads and actions', async () => {
  const f = fixture()
  f.history.initialize('s')
  f.history.setAutoContinue(true)
  f.history.restartInterrupted('s', 't4', 'Interrupted', true)
  f.session.turns.push(partialWire({ id: 'manual', position: 5, status: 'working' }))
  f.history.initialize('s')
  assert.equal(f.history.read().sessions.s.recovery, undefined)
  assert.equal(f.history.read().sessions.s.firstVisiblePosition, 2)
  f.clock.advance(10000)
  assert.equal(f.starts(), 0)
  f.history.loadOlder('s')
  const beforeClose = structuredClone(f.history.read())
  f.history.close()
  f.clock.advance(500)
  f.history.loadOlder('s')
  f.history.setAutoContinue(false)
  f.history.restartInterrupted('s', 't4', 'Interrupted', true)
  assert.equal((await f.history.continue('s', 'closed')).accepted, false)
  assert.equal((await f.history.cancelContinuation('s', 'closed-cancel')).accepted, false)
  assert.deepEqual(f.history.read(), beforeClose)
})
