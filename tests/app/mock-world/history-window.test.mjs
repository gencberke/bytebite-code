import assert from 'node:assert/strict'
import { test } from 'node:test'
import { MockWorld } from '../../../apps/desktop/src/mock/mock-world.ts'
import { createMockHistoryReader } from '../../../apps/desktop/src/mock/history-reader.ts'
import { SessionHistoryState } from '../../../apps/desktop/src/app/session-history-state.ts'
import { HistoryCacheBudget, HistoryReadPool } from '../../../apps/desktop/src/app/history-cache-budget.ts'
import { historyEdges, historyWindowIds } from '../../../apps/desktop/src/app/history-window.ts'

async function fixture() {
  const world = new MockWorld(177, 'ready', 'm1')
  const session = [...world.sessions.values()][0]
  const original = session.turns.at(-1)
  const items = session.items.filter((row) => row.turnId === original.id)
  for (let index = 1; index <= 50; index++) {
    const turn = { ...original, id: `extra-${index}`, position: original.position + index }
    session.turns.push(turn)
    for (const item of items) session.items.push({ ...item, id: `${turn.id}:${item.id}`, turnId: turn.id })
  }
  const budget = new HistoryCacheBudget()
  const view = new SessionHistoryState(
    createMockHistoryReader(world),
    world.snapshot().epoch,
    session.id,
    budget,
    new HistoryReadPool(),
    () => {},
    () => {},
    (error) => {
      throw error
    }
  )
  const stop = world.listen((events) => events.forEach((event) => view.event(event.sequence, event.update)))
  await view.open()
  return {
    world,
    session,
    view,
    budget,
    close() {
      stop()
      view.close()
      world.close()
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
    const receipt = await f.world.submit({
      kind: 'sendMessage',
      commandId: 'new-turn-edge',
      sessionId: f.session.id,
      text: 'Next'
    })
    assert.equal(receipt.accepted, true)
    assert.equal(f.view.turns.entries(), rows)
    assert.ok(f.view.turns.version() > revision)
    const { last } = historyEdges(f.view.turns)
    assert.equal(last.hasNewer, true)
    await f.view.turns.request({ kind: 'after', cursor: last.afterCursor })
    assert.equal(f.view.turns.entries().at(-1).id, receipt.turnId)
    assert.equal(historyEdges(f.view.turns).last.hasNewer, false)
  } finally {
    f.close()
  }
})
