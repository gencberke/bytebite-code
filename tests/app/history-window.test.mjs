import assert from 'node:assert/strict'
import { test } from 'node:test'
import { SessionHistoryState } from '../../apps/desktop/src/app/session-history-state.ts'
import { HistoryCacheBudget, HistoryReadPool } from '../../apps/desktop/src/app/history-cache-budget.ts'
import { historyEdges, historyWindowIds } from '../../apps/desktop/src/app/history-window.ts'
import { historyItem, turnOverview, workItem } from './scripted-engine-connection.ts'
import { ScriptedHistoryReader } from './scripted-history-reader.ts'

/** A Session of 53 completed Turns, each with a user message, work and an answer. */
async function fixture() {
  const reader = new ScriptedHistoryReader()
  const session = { id: 'session' }
  for (const turn of reader.addSession(session.id, { turns: 53 }))
    reader.history.items.set(turn.id, [
      turn.userMessage,
      workItem(session.id, turn.id, `${turn.id}-work`, 1, 2),
      historyItem(session.id, turn.id, `${turn.id}-answer`, 2)
    ])
  const budget = new HistoryCacheBudget()
  const view = new SessionHistoryState(
    reader,
    reader.epoch,
    session.id,
    budget,
    new HistoryReadPool(),
    () => {},
    () => {},
    (error) => {
      throw error
    }
  )
  const stop = reader.listen((sequence, update) => view.event(sequence, update))
  await view.open()
  return {
    reader,
    session,
    view,
    budget,
    close() {
      stop()
      view.close()
    }
  }
}

test('walking thirty older Turn pages retains the reading window and usable reverse cursors', async () => {
  const f = await fixture()
  try {
    assert.equal(f.view.turns.entries().length, 3)
    const latest = f.view.turns.entries().at(-1).position
    for (let step = 0; step < 30; step++) {
      const { first } = historyEdges(f.view.turns)
      const oldFirst = f.view.turns.entries()[0]
      await f.view.turns.request({ kind: 'before', cursor: first.beforeCursor })
      assert.equal(f.view.turns.entries()[0].position, oldFirst.position - 1)
      f.view.retainTurns(historyWindowIds(f.view.turns, [f.view.turns.entries()[0].id]))
      assert.ok(f.view.turns.entries().length <= 5)
      assert.ok(f.budget.usage().entries < 15)
    }
    const { last } = historyEdges(f.view.turns)
    assert.equal(last.hasNewer, true)
    const lastPosition = f.view.turns.entries().at(-1).position
    await f.view.turns.request({ kind: 'after', cursor: last.afterCursor })
    assert.equal(f.view.turns.entries().at(-1).position, lastPosition + 1)
    assert.ok(lastPosition < latest)
  } finally {
    f.close()
  }
  assert.deepEqual(f.budget.usage(), { bytes: 0, entries: 0 })
})

test('new work wakes page-edge subscribers without inserting unloaded history', async () => {
  const f = await fixture()
  try {
    const rows = f.view.turns.entries()
    const revision = f.view.turns.version()
    // The engine accepted a message: its new working Turn arrives as an update.
    const latest = f.reader.history.turns.get(f.session.id).at(-1)
    const turnId = 'new-turn-edge'
    f.reader.changeTurn(turnOverview(f.session.id, turnId, latest.position + 1, 'working'))
    assert.equal(f.view.turns.entries(), rows)
    assert.ok(f.view.turns.version() > revision)
    const { last } = historyEdges(f.view.turns)
    assert.equal(last.hasNewer, true)
    await f.view.turns.request({ kind: 'after', cursor: last.afterCursor })
    assert.equal(f.view.turns.entries().at(-1).id, turnId)
    assert.equal(historyEdges(f.view.turns).last.hasNewer, false)
  } finally {
    f.close()
  }
})
