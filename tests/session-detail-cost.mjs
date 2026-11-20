import assert from 'node:assert/strict'
import { MockWorld } from '../apps/desktop/src/mock/mock-world.ts'
import { createMockHistoryReader } from '../apps/desktop/src/mock/history-reader.ts'
import { SessionHistoryState } from '../apps/desktop/src/app/session-history-state.ts'
import {
  HistoryCacheBudget,
  HistoryReadPool,
  HISTORY_CACHE_BYTES,
  HISTORY_CACHE_ENTRIES,
  historyEncodedBytes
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

/**
 * Per-fragment work on a resident Turn page must not grow with the rows around the streamed one.
 * Work is counted, not timed: values JSON-encoded for cost accounting, collection version changes
 * (what a collection renders on) and the row notifications a fragment causes. One view's budget
 * holds at most HISTORY_CACHE_ENTRIES rows and windows, so the large page is the largest that fits
 * beside its windows.
 */
async function streamIntoPage(rowCount, fragments = 64) {
  const epoch = 'epoch',
    sessionId = 'session',
    turnId = 'turn'
  const value = (id, text, revision = 'r0') => ({
    preview: text,
    complete: true,
    byteLength: String(Buffer.byteLength(text)),
    textRef: { id, revision }
  })
  const target = `row-${rowCount - 1}`
  const item = (position) => ({
    id: `row-${position}`,
    sessionId,
    turnId,
    position,
    kind: 'assistantMessage',
    completed: position !== rowCount - 1,
    createdAtMs: position,
    text: value(`row-${position}:text`, `resident row ${position}`),
    work: null
  })
  const reader = {
    async items(_session, _turn, _collection, window) {
      const from = window.kind === 'first' ? 0 : Number(window.cursor)
      const to = Math.min(rowCount, from + 100)
      return {
        epoch,
        sequence: 1,
        sessionId,
        parentId: turnId,
        collectionRevision: null,
        entries: Array.from({ length: to - from }, (_, index) => item(from + index)),
        beforeCursor: from ? String(from) : null,
        afterCursor: to < rowCount ? String(to) : null,
        hasOlder: from > 0,
        hasNewer: to < rowCount
      }
    }
  }
  const budget = new HistoryCacheBudget()
  const failures = []
  const view = new SessionHistoryState(
    reader,
    epoch,
    sessionId,
    budget,
    new HistoryReadPool(),
    () => {},
    () => {},
    (error) => failures.push(error)
  )
  const stringify = JSON.stringify
  try {
    const page = view.items(turnId, 'all')
    await page.request({ kind: 'first' })
    while (page.windows().at(-1).hasNewer)
      await page.request({ kind: 'after', cursor: page.windows().at(-1).afterCursor })
    assert.equal(page.entries().length, rowCount)
    let version = page.version()
    let collection = 0,
      targetRow = 0,
      siblingRows = 0
    const offs = [
      page.subscribe(() => {
        if (page.version() !== version) collection++
        version = page.version()
      }),
      page.subscribeRow?.(target, () => targetRow++),
      ...page
        .entries()
        .filter((row) => row.id !== target)
        .map((row) => page.subscribeRow?.(row.id, () => siblingRows++))
    ]
    let text = page.entry(target).text.preview,
      encoded = 0
    JSON.stringify = function (...args) {
      encoded++
      return stringify.apply(this, args)
    }
    for (let index = 0; index < fragments; index++) {
      const previousRevision = page.entry(target).text.textRef.revision
      const fragment = 'f'.repeat(4)
      text += fragment
      view.event(10 + index, {
        kind: 'contentAppended',
        sessionId,
        itemId: target,
        field: 'text',
        previousRevision,
        value: value(`${target}:text`, text, `r${index + 1}`),
        fragment,
        trimStartBytes: 0,
        outputDroppedBytes: null
      })
    }
    JSON.stringify = stringify
    for (const off of offs) off?.()
    assert.equal(page.entry(target).text.preview, text)
    assert.equal(page.entries().at(-1).text.preview, text, 'the snapshot shows the streamed value in place')
    assert.deepEqual(
      page.entries().map((row) => row.position),
      Array.from({ length: rowCount }, (_, index) => index)
    )
    // The retained cost changed by the streamed row's deltas only, and still matches a full count.
    const full =
      page
        .entries()
        .reduce(
          (bytes, row) =>
            bytes + historyEncodedBytes({ value: page.entry(row.id), sequence: page.sequenceFor(row.id) }),
          0
        ) + page.windows().reduce((bytes, window) => bytes + historyEncodedBytes(window), 0)
    assert.equal(budget.usage().bytes, full)
    assert.deepEqual(failures, [])
    return {
      rows: rowCount,
      windows: page.windows().length,
      encodedPerFragment: encoded / fragments,
      collectionVersions: collection,
      targetRowNotifications: targetRow,
      siblingRowNotifications: siblingRows
    }
  } finally {
    JSON.stringify = stringify
    view.close()
  }
}

const small = await streamIntoPage(10)
const large = await streamIntoPage(900)
assert.ok(large.rows + large.windows <= HISTORY_CACHE_ENTRIES)
console.log(JSON.stringify({ test: 'resident page fragment work', small, large }))
assert.equal(
  large.encodedPerFragment,
  small.encodedPerFragment,
  `per-fragment encoding does not grow with the page (${small.encodedPerFragment} at ${small.rows} rows, ${large.encodedPerFragment} at ${large.rows})`
)
for (const result of [small, large]) {
  assert.equal(result.collectionVersions, 0, `${result.rows} rows: a fragment does not advance the collection version`)
  assert.equal(result.siblingRowNotifications, 0, `${result.rows} rows: a fragment does not wake sibling rows`)
  assert.equal(result.targetRowNotifications, 64, `${result.rows} rows: every fragment wakes its own row`)
}
