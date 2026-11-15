import assert from 'node:assert/strict'
import { MockWorld } from '../apps/desktop/src/mock/mock-world.ts'
import { createMockHistoryReader } from '../apps/desktop/src/mock/history-reader.ts'
import { SessionHistoryState } from '../apps/desktop/src/app/session-history-state.ts'
import {
  HistoryCacheBudget,
  HistoryReadPool,
  HISTORY_CACHE_BYTES,
  HISTORY_CACHE_ENTRIES
} from '../apps/desktop/src/app/history-cache-budget.ts'

// Data-path regression only; native N3 owns the actual UI/rendering evidence.
const world = new MockWorld(131, 'ready', 'm1')
const session = [...world.sessions.values()][0]
const oldest = session.turns[0]
const template = session.items.find((item) => item.turnId === oldest.id)
for (let i = 0; i < 1000; i++) {
  session.items.push({
    ...template,
    id: `cold-${i}`,
    position: 10000 + i,
    kind: 'assistantMessage',
    text: 'h'.repeat(2048)
  })
}
const retainedTurn = session.turns.at(-1)
const retainedItem = session.items.find((item) => item.turnId === retainedTurn.id && item.kind === 'userMessage')
retainedItem.text = 'retained historical content '.repeat(80)
const receipt = await world.submit({
  kind: 'sendMessage',
  commandId: 'stream-cost',
  sessionId: session.id,
  text: 'start'
})
assert.equal(receipt.accepted, true)
world.clock.advance(400)
const activeItem = session.items.find((item) => item.turnId === receipt.turnId && item.kind === 'assistantMessage')
assert.ok(activeItem)
const base = createMockHistoryReader(world)
const loadedItemParents = []
const reader = {
  ...base,
  async items(id, turnId, collection, window) {
    loadedItemParents.push(turnId)
    return base.items(id, turnId, collection, window)
  }
}
const budget = new HistoryCacheBudget(),
  errors = []
let controlNotifications = 0
const view = new SessionHistoryState(
  reader,
  world.snapshot().epoch,
  session.id,
  budget,
  new HistoryReadPool(),
  () => {
    controlNotifications++
  },
  () => {},
  (error) => errors.push(error)
)
try {
  await view.open()
  assert.equal(view.turns.entries().length, 3)
  assert.ok(view.turns.windows()[0].hasOlder)
  assert.ok(!view.turns.entries().some((turn) => turn.id === oldest.id))
  assert.deepEqual(loadedItemParents, [])
  const retained = view.turns.entries().find((turn) => turn.id === retainedTurn.id).userMessage.text
  const oldLease = view.ordinaryText.acquire(retained, world.snapshot().sequence)
  while (oldLease.read().pending) await new Promise((resolve) => setImmediate(resolve))
  assert.equal(oldLease.read().text, retainedItem.text)
  const activePage = view.items(receipt.turnId, 'all')
  await activePage.request({ kind: 'first' })
  assert.deepEqual(loadedItemParents, [receipt.turnId])
  let active = activePage.entry(activeItem.id).text
  const initialText = activeItem.text
  view.text.descriptor(active, world.snapshot().sequence)
  let oldNotifications = 0,
    activeNotifications = 0,
    turnNotifications = 0
  const offOld = view.subscribeText(retained.textRef.id, () => oldNotifications++)
  const offActive = view.subscribeText(active.textRef.id, () => activeNotifications++)
  const offTurns = view.turns.subscribe(() => turnNotifications++)
  controlNotifications = 0
  let full = initialText
  let sequence = world.snapshot().sequence
  const start = performance.now()
  for (let i = 0; i < 300; i++) {
    const fragment = 'd'.repeat(32)
    const previousRevision = active.textRef.revision
    full += fragment
    const next = {
      preview: full.slice(0, 512),
      complete: full.length <= 512,
      byteLength: String(Buffer.byteLength(full)),
      textRef: { id: active.textRef.id, revision: `delta-${i}` }
    }
    view.event(++sequence, {
      kind: 'contentAppended',
      sessionId: session.id,
      itemId: activeItem.id,
      field: 'text',
      previousRevision,
      value: next,
      fragment,
      trimStartBytes: 0,
      outputDroppedBytes: null
    })
    active = next
  }
  const elapsedMs = performance.now() - start
  assert.equal(oldNotifications, 0)
  assert.equal(activeNotifications, 300)
  assert.equal(turnNotifications, 0)
  assert.equal(controlNotifications, 0)
  assert.equal(oldLease.read().text, retainedItem.text)
  assert.deepEqual(activePage.entry(activeItem.id).text, active)
  assert.equal(view.text.current(active.textRef.id).textRef.revision, active.textRef.revision)
  view.event(sequence - 300, {
    kind: 'contentAppended',
    sessionId: session.id,
    itemId: activeItem.id,
    field: 'text',
    previousRevision: 'obsolete',
    value: { ...active, textRef: { ...active.textRef, revision: 'obsolete' } },
    fragment: 'old',
    trimStartBytes: 0,
    outputDroppedBytes: null
  })
  assert.equal(view.text.current(active.textRef.id).textRef.revision, active.textRef.revision)
  assert.equal(activePage.entry(activeItem.id).text.textRef.revision, active.textRef.revision)
  assert.equal(activeNotifications, 300)
  const usage = budget.usage()
  assert.ok(usage.bytes <= HISTORY_CACHE_BYTES && usage.entries <= HISTORY_CACHE_ENTRIES)
  assert.ok(usage.entries < 30)
  assert.deepEqual(errors, [])
  console.log(
    JSON.stringify({
      test: 'paged history fragment regression',
      coldSourceItems: 1000,
      residentTurns: view.turns.entries().length,
      residentActiveItems: activePage.entries().length,
      deltas: 300,
      elapsedMs,
      logicalBytes: usage.bytes,
      entries: usage.entries,
      oldNotifications,
      activeNotifications,
      turnNotifications,
      controlNotifications
    })
  )
  offOld()
  offActive()
  offTurns()
  oldLease.close()
} finally {
  view.close()
  world.close()
}
assert.deepEqual(budget.usage(), { bytes: 0, entries: 0 })
