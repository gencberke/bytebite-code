import assert from 'node:assert/strict'
import { test } from 'node:test'
import { ScriptedEngine, openRealController, settle } from './scripted-engine-connection.ts'

// Selecting Sessions and paging their history, through the real controller and
// source over a scripted engine.

const ids = (/** @type {{ id: string }[]} */ entries) => entries.map((entry) => entry.id)
const historyRead = (/** @type {string} */ sessionId) => (call) =>
  (call.name === 'read_session_control' || call.name === 'read_session_history') && call.args.sessionId === sessionId

for (const refused of [false, true]) {
  test(`a late first send does not ${refused ? 'retry a refused switch' : 'restart the reader in another Session'}`, async () => {
    const engine = new ScriptedEngine()
    engine.addSession('other', { turns: 5 })
    const f = await openRealController(engine)
    const first = engine.hold(({ name, args }) => name === 'dispatch' && args.command.kind === 'startSession')
    let switchReceipt
    let refuseOnce = refused
    engine.decide = (command) => {
      if (command.kind === 'startSession') return { sessionId: 'created' }
      if (command.kind === 'selectSession' && command.sessionId === 'other' && refuseOnce) {
        refuseOnce = false
        return 'Switch refused'
      }
    }
    try {
      await f.controller.select()
      f.controller.setDraft('Start something new')
      const send = f.controller.send()
      await settle()
      assert.ok(engine.dispatched.some((command) => command.kind === 'startSession'))
      if (refused)
        switchReceipt = engine.hold(({ name, args }) => name === 'dispatch' && args.command.kind === 'selectSession')
      const selecting = f.controller.select('other')
      await settle()
      const before = f.controller.read().timeline
      if (!refused) {
        const edge = before.turns.windows().find((window) => window.hasOlder)
        assert.ok(edge)
        assert.ok(await before.turns.request({ kind: 'before', cursor: edge.beforeCursor }))
      }
      first.release()
      await send
      switchReceipt?.release()
      await selecting
      await settle()
      const after = f.controller.read()
      assert.equal(after.selected, refused ? undefined : 'other')
      assert.equal(after.error, refused ? 'Switch refused' : undefined)
      assert.ok(after.timeline === before, 'the existing reading window stays mounted')
      const last = engine.dispatched.filter((command) => command.kind === 'selectSession').at(-1)
      assert.equal(last?.sessionId, refused ? null : 'other', 'the engine follows the accepted selection')
    } finally {
      first.release()
      switchReceipt?.release()
      f.close()
    }
  })
}

test('loading an older Turn leaves latest working controls and Stop on the current Turn', async () => {
  const engine = new ScriptedEngine()
  engine.addSession('s1', { turns: 5, status: 'working' })
  const f = await openRealController(engine)
  try {
    await f.controller.select('s1')
    await settle()
    const view = f.controller.read().timeline
    const latest = f.controller.read().control.latestTurn
    assert.equal(latest.status, 'working')
    const edge = view.turns.windows().find((window) => window.hasOlder)
    assert.ok(edge)
    assert.equal(await view.turns.request({ kind: 'before', cursor: edge.beforeCursor }), true)
    assert.ok(view.turns.entries()[0].position < latest.position - 2)
    assert.equal(f.controller.read().control.latestTurn.id, latest.id)
    assert.equal(f.controller.block.kind, 'turn-working')
    await f.controller.stop()
    assert.equal(f.controller.read().control.latestTurn.id, latest.id)
    assert.equal(f.controller.read().control.latestTurn.status, 'stopping')
    assert.deepEqual(
      engine.dispatched.filter((command) => command.kind === 'interrupt').map((command) => command.turnId),
      [latest.id]
    )
  } finally {
    f.close()
  }
})

test('a delayed old selection control cannot overwrite the newly selected Session', async () => {
  const engine = new ScriptedEngine()
  engine.addSession('saved')
  engine.addSession('active')
  const f = await openRealController(engine)
  let delayed
  try {
    await f.controller.select('active')
    await settle()
    delayed = engine.hold((call) => call.name === 'read_session_control' && call.args.sessionId === 'saved')
    await f.controller.select('saved')
    await settle()
    assert.equal(f.controller.read().selected, 'saved')
    assert.equal(f.controller.read().control, undefined)
    await f.controller.select('active')
    await settle()
    assert.equal(f.controller.read().control.sessionId, 'active')
    delayed.release()
    await settle()
    assert.equal(f.controller.read().selected, 'active')
    assert.equal(f.controller.read().control.sessionId, 'active')
    assert.equal(f.controller.read().timeline.scope.sessionId, 'active')
  } finally {
    delayed?.release()
    f.close()
  }
})

test('a third rapid selection automatically loads after four retired reads settle', async () => {
  const engine = new ScriptedEngine()
  for (const id of ['a', 'b', 'c']) engine.addSession(id)
  const f = await openRealController(engine)
  const reads = engine.track((call) => call.name === 'read_session_control' || call.name === 'read_session_history')
  const first = engine.hold(historyRead('a'))
  const second = engine.hold(historyRead('b'))
  try {
    await f.controller.select('a')
    await settle()
    await f.controller.select('b')
    await settle()
    assert.equal(reads.running, 4)
    await f.controller.select('c')
    await settle()
    assert.equal(f.controller.read().selected, 'c')
    assert.equal(f.controller.read().control, undefined)
    first.release()
    second.release()
    await settle()
    assert.equal(f.controller.read().control?.sessionId, 'c')
    assert.equal(f.controller.read().timeline.scope.sessionId, 'c')
    assert.ok(f.controller.read().timeline.turns.entries().length)
    assert.equal(reads.maximum, 4)
  } finally {
    first.release()
    second.release()
    f.close()
  }
})

test('restart actions are scoped to the selected interrupted Turn through real command inputs', async () => {
  const engine = new ScriptedEngine()
  engine.addSession('s1', { turns: 2, status: 'interrupted' })
  engine.controls.set('s1', {
    restartContinuation: {
      sessionId: 's1',
      turnId: 's1-t2',
      reason: 'Work may have taken effect',
      canContinue: true,
      autoContinueAt: 10_000
    }
  })
  const f = await openRealController(engine)
  const sent = () =>
    engine.dispatched.filter(
      (command) => command.kind === 'continueInterruptedTurn' || command.kind === 'cancelRestartContinuation'
    )
  try {
    await f.controller.select('s1')
    await settle()
    const offer = f.controller.restartContinuation
    assert.equal(offer.sessionId, 's1')
    await f.controller.continueRestart('s1', 'obsolete-turn')
    await f.controller.cancelRestart('wrong-session', offer.turnId)
    assert.deepEqual(sent(), [])
    await f.controller.cancelRestart('s1', offer.turnId)
    await f.controller.continueRestart('s1', offer.turnId)
    assert.deepEqual(
      sent().map((command) => ({
        kind: command.kind,
        sessionId: 'sessionId' in command && command.sessionId,
        turnId: 'turnId' in command && command.turnId
      })),
      [
        { kind: 'cancelRestartContinuation', sessionId: 's1', turnId: offer.turnId },
        { kind: 'continueInterruptedTurn', sessionId: 's1', turnId: offer.turnId }
      ]
    )
    assert.notEqual(sent()[0].commandId, sent()[1].commandId)
    await f.controller.openDraft()
    await f.controller.continueRestart('s1', offer.turnId)
    assert.equal(sent().length, 2)
  } finally {
    f.close()
  }
})

test('reselecting history opens the latest three Turns and ignores an older selection read', async () => {
  const engine = new ScriptedEngine()
  engine.addSession('s1', { turns: 5 })
  const f = await openRealController(engine)
  let older
  try {
    await f.controller.select('s1')
    await settle()
    const latest = ids(f.controller.read().timeline.turns.entries())
    assert.deepEqual(latest, ['s1-t3', 's1-t4', 's1-t5'])
    older = engine.hold((call) => call.name === 'read_session_history' && call.args.window.kind === 'before')
    const first = f.controller.read().timeline
    const edge = first.turns.windows().find((window) => window.hasOlder)
    const late = first.turns.request({ kind: 'before', cursor: edge.beforeCursor })
    await settle()
    await f.controller.openDraft()
    await f.controller.select('s1')
    await settle()
    const reopened = f.controller.read().timeline
    assert.notEqual(reopened, first)
    assert.deepEqual(ids(reopened.turns.entries()), latest, 'the reopened Session shows its latest Turns')
    older.release()
    assert.equal(await late, false, 'the older read of the left selection is discarded')
    await settle()
    assert.equal(f.controller.read().timeline, reopened)
    assert.deepEqual(ids(reopened.turns.entries()), latest)

    older = undefined
    const reopenedEdge = reopened.turns.windows().find((window) => window.hasOlder)
    assert.equal(await reopened.turns.request({ kind: 'before', cursor: reopenedEdge.beforeCursor }), true)
    assert.deepEqual(ids(reopened.turns.entries()), ['s1-t2', ...latest])
    await f.controller.openDraft()
    await f.controller.select('s1')
    await settle()
    assert.deepEqual(ids(f.controller.read().timeline.turns.entries()), latest)
  } finally {
    older?.release()
    f.close()
  }
})
