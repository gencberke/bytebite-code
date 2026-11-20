import assert from 'node:assert/strict'
import { test } from 'node:test'
import { setImmediate } from 'node:timers/promises'
import { MockWorld } from '../../../apps/desktop/src/mock/mock-world.ts'
import { createMockHistoryReader } from '../../../apps/desktop/src/mock/history-reader.ts'
import { SessionHistoryState } from '../../../apps/desktop/src/app/session-history-state.ts'
import { selectOrdinaryText } from '../../../apps/desktop/src/app/history-text-residency.ts'
import { partialWire } from '../wire-fixture.ts'
/** @import { AcceptedTextLineage } from '../../../apps/desktop/src/app/history-text-residency.ts' */
/** @import { HistoryReader } from '../../../apps/desktop/src/app-source/history-reader.ts' */
import {
  HistoryCacheBudget,
  HistoryReadPool,
  HISTORY_CACHE_BYTES
} from '../../../apps/desktop/src/app/history-cache-budget.ts'

async function fixture(text, wrap = (reader) => reader) {
  const world = new MockWorld(149, 'ready', 'm1')
  const session = [...world.sessions.values()][0]
  const item = session.items[0]
  item.text = text
  const reader = wrap(createMockHistoryReader(world))
  const budget = new HistoryCacheBudget(),
    reads = new HistoryReadPool(),
    errors = []
  const view = new SessionHistoryState(
    reader,
    world.snapshot().epoch,
    session.id,
    budget,
    reads,
    () => {},
    () => {},
    (error) => errors.push(error)
  )
  const descriptor = async () =>
    (await reader.items(session.id, item.turnId, 'all', { kind: 'first' })).entries.find((row) => row.id === item.id)
      .text
  return { world, view, budget, reads, item, descriptor, errors }
}
async function settled(lease) {
  for (let i = 0; i < 30 && lease.read().pending; i++) await setImmediate()
  return lease.read()
}

test('shared leases reconstruct multichunk UTF-8 text and release the shared budget last', async () => {
  const text = '😀αZ'.repeat(30000)
  const f = await fixture(text)
  const before = f.budget.usage()
  const descriptor = await f.descriptor()
  const a = f.view.ordinaryText.acquire(descriptor, 1)
  const b = f.view.ordinaryText.acquire(descriptor, 1)
  assert.equal(a.read().text, undefined)
  assert.equal((await settled(a)).text, text)
  assert.equal(b.read().text, text)
  assert.ok(f.budget.usage().bytes < Buffer.byteLength(text) * 2)
  a.close()
  assert.equal(b.read().text, text)
  assert.ok(f.budget.usage().bytes > before.bytes)
  b.close()
  assert.equal(b.read().text, undefined)
  assert.deepEqual(f.budget.usage(), before)
  f.view.close()
  f.world.close()
})

test('settled reconstruction and live trim preserve literal byte-order marks', async () => {
  const text = 'a'.repeat(512) + '\uFEFF' + 'b'.repeat(1024)
  const f = await fixture(text)
  const value = await f.descriptor()
  const lease = f.view.ordinaryText.acquire(value, 1)
  assert.equal((await settled(lease)).text, text)

  const fragment = '\uFEFFtail'
  const nextText = text.slice(512) + fragment
  const next = {
    ...value,
    textRef: { ...value.textRef, revision: 'next' },
    preview: nextText.slice(0, 100),
    byteLength: String(Buffer.byteLength(nextText)),
    complete: false
  }
  f.view.event(2, {
    kind: 'contentAppended',
    sessionId: f.item.sessionId,
    itemId: f.item.id,
    field: 'text',
    previousRevision: value.textRef.revision,
    value: next,
    fragment,
    trimStartBytes: 512,
    outputDroppedBytes: null
  })
  assert.equal(lease.read().error, undefined)
  assert.equal(lease.read().text, nextText)
  lease.close()
  assert.equal(f.budget.usage().bytes, 0)
  f.view.close()
  f.world.close()
})

test('a revision change fences an old pending body and loads the new revision', async () => {
  let unblock,
    calls = 0
  const gate = new Promise((resolve) => {
    unblock = resolve
  })
  const f = await fixture('α'.repeat(40000), (reader) => ({
    ...reader,
    async text(...args) {
      calls++
      if (calls === 1) await gate
      return reader.text(...args)
    }
  }))
  const old = await f.descriptor()
  const first = f.view.ordinaryText.acquire(old, 1)
  await setImmediate()
  f.item.text = 'new revision 😀'.repeat(7000)
  const current = await f.descriptor()
  f.view.text.descriptor(current, 2)
  assert.equal(first.read().text, undefined, 'replacement immediately hides old content')
  const second = f.view.ordinaryText.acquire(current, 2)
  unblock()
  assert.equal((await settled(second)).text, f.item.text)
  assert.equal(first.read().text, f.item.text)
  first.close()
  assert.equal(second.read().text, f.item.text)
  second.close()
  assert.equal(f.budget.usage().bytes, 0)
  f.view.close()
  f.world.close()
})

test('unmounted queued text never starts transport and leaves no retained body', async () => {
  let calls = 0
  const f = await fixture('x'.repeat(70000), (reader) => ({
    ...reader,
    text(...args) {
      calls++
      return reader.text(...args)
    }
  }))
  const releases = Array.from({ length: 4 }, () => f.reads.acquire())
  const lease = f.view.ordinaryText.acquire(await f.descriptor(), 1)
  lease.close()
  releases.forEach((release) => release())
  await setImmediate()
  assert.equal(calls, 0)
  assert.equal(f.budget.usage().bytes, 0)
  f.view.close()
  f.world.close()
})

test('ordinary content reports budget failure instead of presenting an incomplete preview', async () => {
  const f = await fixture('x'.repeat(70000))
  const blocker = {}
  f.budget.replace(blocker, { bytes: HISTORY_CACHE_BYTES - 1000, entries: 1 })
  const lease = f.view.ordinaryText.acquire(await f.descriptor(), 1)
  const failed = await settled(lease)
  assert.equal(failed.text, undefined)
  assert.ok(failed.error)
  f.budget.replace(blocker, { bytes: 0, entries: 0 })
  lease.retry()
  assert.equal((await settled(lease)).text, f.item.text)
  lease.close()
  assert.equal(f.budget.usage().bytes, 0)
  f.view.close()
  f.world.close()
})

test('a completed 8 MiB body fits the existing shared budget and remains exact', async () => {
  const text = 'x\n'.repeat(4 * 1024 * 1024)
  const f = await fixture(text)
  const lease = f.view.ordinaryText.acquire(await f.descriptor(), 1, true)
  try {
    const result = await settled(lease)
    assert.equal(result.error, undefined)
    assert.ok(result.text === text, 'the whole completed body is available')
    assert.ok(f.budget.usage().bytes <= HISTORY_CACHE_BYTES)
  } finally {
    lease.close()
    assert.equal(f.budget.usage().bytes, 0)
    f.view.close()
    f.world.close()
  }
})

test('completion leaves already-deduplicated text ready without rereading; a later revision still replaces it', async () => {
  let reads = 0
  const f = await fixture('original 😀\n'.repeat(8000), (reader) => ({
    ...reader,
    text(...args) {
      reads++
      return reader.text(...args)
    }
  }))
  const descriptor = await f.descriptor()
  const lease = f.view.ordinaryText.acquire(descriptor, 1)
  try {
    const before = await settled(lease)
    const beforeCost = f.budget.usage().bytes
    const beforeReads = reads
    lease.markCompleted()
    assert.equal(lease.read(), before, 'completion leaves the ready display unchanged')
    assert.ok(lease.read().text === f.item.text)
    assert.equal(reads, beforeReads)
    assert.equal(f.budget.usage().bytes, beforeCost)
    f.item.text = 'replacement 日本語\n'.repeat(7000)
    lease.reconcile(await f.descriptor(), 2)
    assert.equal(lease.read().pending, true)
    assert.ok((await settled(lease)).text === f.item.text)
  } finally {
    lease.close()
    assert.equal(f.budget.usage().bytes, 0)
    f.view.close()
    f.world.close()
  }
})

test('replacing a queued revision cancels its read while keeping the new lease', async () => {
  const revisions = []
  const f = await fixture('old '.repeat(20000), (reader) => ({
    ...reader,
    text(session, ref, window) {
      revisions.push(ref.revision)
      return reader.text(session, ref, window)
    }
  }))
  const releases = Array.from({ length: 4 }, () => f.reads.acquire())
  const old = await f.descriptor()
  const first = f.view.ordinaryText.acquire(old, 1)
  f.item.text = 'new 😀'.repeat(10000)
  const latest = await f.descriptor()
  f.view.text.descriptor(latest, 2)
  const second = f.view.ordinaryText.acquire(latest, 2)
  first.close()
  releases.forEach((release) => release())
  assert.equal((await settled(second)).text, f.item.text)
  assert.ok(revisions.length > 0)
  assert.ok(revisions.every((revision) => revision === latest.textRef.revision))
  second.close()
  assert.equal(f.budget.usage().bytes, 0)
  f.view.close()
  f.world.close()
})

test('a mounted live body reuses appended ranges without rereading old text on each revision', async () => {
  let reads = 0
  const f = await fixture('α'.repeat(40000), (reader) => ({
    ...reader,
    text(...args) {
      reads++
      return reader.text(...args)
    }
  }))
  let value = await f.descriptor()
  const lease = f.view.ordinaryText.acquire(value, 1)
  assert.equal((await settled(lease)).text, f.item.text)
  const initialReads = reads
  assert.equal(initialReads, 2)
  const transitions = []
  const unsubscribe = lease.subscribe(() => transitions.push(lease.read()))
  for (let sequence = 2; sequence <= 301; sequence++) {
    const previousRevision = value.textRef.revision
    const fragment = '😀 live text '
    f.item.text += fragment
    value = await f.descriptor()
    f.view.event(sequence, {
      kind: 'contentAppended',
      sessionId: f.item.sessionId,
      itemId: f.item.id,
      field: 'text',
      previousRevision,
      value,
      fragment,
      trimStartBytes: 0,
      outputDroppedBytes: null
    })
    // A continuously mounted lease stays ready synchronously through each append.
    assert.equal(lease.read().pending, false)
    assert.equal(lease.read().revision, value.textRef.revision)
    assert.equal(lease.read().text, f.item.text)
    assert.equal(reads, initialReads)
  }
  assert.equal(transitions.length, 300)
  assert.ok(transitions.every((snapshot) => !snapshot.pending && snapshot.text !== undefined))
  unsubscribe()
  lease.close()
  assert.equal(f.budget.usage().bytes, 0)
  f.view.close()
  f.world.close()
})

test('matching append keeps its ready lineage; replacement drops it before loading', async () => {
  const f = await fixture('α'.repeat(2000))
  let value = await f.descriptor()
  const lease = f.view.ordinaryText.acquire(value, 1)
  const initial = await settled(lease)
  const snapshots = []
  const stop = lease.subscribe(() => snapshots.push(lease.read()))
  const previousRevision = value.textRef.revision
  const fragment = '😀'
  f.item.text += fragment
  value = await f.descriptor()
  f.view.event(2, {
    kind: 'contentAppended',
    sessionId: f.item.sessionId,
    itemId: f.item.id,
    field: 'text',
    previousRevision,
    value,
    fragment,
    trimStartBytes: 0,
    outputDroppedBytes: null
  })
  assert.equal(lease.read().text, f.item.text)
  assert.equal(lease.read().lineage, initial.lineage)
  assert.ok(snapshots.every((snapshot) => !snapshot.pending && snapshot.text !== undefined))
  f.item.text = 'replacement text '.repeat(500)
  const replacement = await f.descriptor()
  f.view.text.descriptor(replacement, 3)
  assert.equal(lease.read().text, undefined)
  assert.equal(lease.read().pending, true)
  assert.notEqual(lease.read().lineage, initial.lineage)
  assert.equal((await settled(lease)).text, f.item.text)
  stop()
  lease.close()
  f.view.close()
  f.world.close()
})

test('Item page observers see the ready appended text before the new descriptor', async () => {
  const f = await fixture('a'.repeat(4000))
  let value = await f.descriptor()
  const page = f.view.items(f.item.turnId, 'all')
  await page.request({ kind: 'first' })
  const lease = f.view.ordinaryText.acquire(value, 1)
  await settled(lease)
  const seen = []
  const off = page.subscribe(() => seen.push({ descriptor: page.entry(f.item.id).text, snapshot: lease.read() }))
  const previousRevision = value.textRef.revision
  f.item.text += '😀'
  value = await f.descriptor()
  f.view.event(2, {
    kind: 'contentAppended',
    sessionId: f.item.sessionId,
    itemId: f.item.id,
    field: 'text',
    previousRevision,
    value,
    fragment: '😀',
    trimStartBytes: 0,
    outputDroppedBytes: null
  })
  assert.equal(seen.length, 1)
  assert.equal(seen[0].snapshot.pending, false)
  assert.equal(seen[0].snapshot.text, f.item.text)
  assert.equal(seen[0].snapshot.revision, seen[0].descriptor.textRef.revision)
  off()
  lease.close()
  f.view.close()
  f.world.close()
})

test('lease failures remain visible and prior-view observations cannot leak through matching identities', async () => {
  const original = await fixture('original text '.repeat(200))
  const descriptor = await original.descriptor()
  const first = original.view.ordinaryText.acquire(descriptor, 1)
  const ready = await settled(first)
  assert.equal(ready.text, original.item.text)
  const oldObservation = { view: original.view, key: descriptor.textRef.id, snapshot: ready }
  // Only the lineage's view matters here: it belongs to the view the replacement retired.
  /** @type {AcceptedTextLineage} */
  const accepted = partialWire({ view: original.view, key: descriptor.textRef.id, lineage: ready.lineage })
  const source = createMockHistoryReader(original.world)
  const failingReader = {
    ...source,
    text: async () => {
      throw new Error('transport failed')
    }
  }
  const replacement = new SessionHistoryState(
    failingReader,
    original.world.snapshot().epoch,
    original.item.sessionId,
    new HistoryCacheBudget(),
    new HistoryReadPool(),
    () => {},
    () => {},
    () => {}
  )
  assert.deepEqual(selectOrdinaryText(replacement, descriptor, oldObservation, accepted, true, 1), { pending: true })
  const reusedLineage = { view: replacement, key: descriptor.textRef.id, snapshot: { ...ready, revision: 'newer' } }
  assert.deepEqual(selectOrdinaryText(replacement, descriptor, reusedLineage, accepted, true, 1), { pending: true })
  const second = replacement.ordinaryText.acquire(descriptor, 1)
  const failure = await settled(second)
  assert.match(failure.error, /transport failed/)
  assert.equal(failure.revision, descriptor.textRef.revision)
  const current = { view: replacement, key: descriptor.textRef.id, snapshot: failure }
  assert.equal(selectOrdinaryText(replacement, descriptor, current, accepted, true, 1).error, failure.error)
  assert.equal(selectOrdinaryText(replacement, descriptor, current, accepted, true, 1).pending, false)
  first.close()
  second.close()
  replacement.close()
  original.view.close()
  original.world.close()
})

test('a prop-only newer page replacement hides stale content and reconciles the mounted lease', async () => {
  const f = await fixture('old text '.repeat(1000))
  const old = await f.descriptor()
  const lease = f.view.ordinaryText.acquire(old, 10)
  const ready = await settled(lease)
  const accepted = {
    view: f.view,
    key: old.textRef.id,
    lineage: ready.lineage,
    revision: old.textRef.revision,
    sequence: 10
  }
  const observation = { view: f.view, key: old.textRef.id, snapshot: ready }
  f.item.text = 'new page content '.repeat(1000)
  const replacement = await f.descriptor()
  const selected = selectOrdinaryText(f.view, replacement, observation, accepted, true, 20)
  assert.equal(selected.text, undefined, 'a new page revision must never render the old body')
  assert.equal(selected.pending, true)
  lease.reconcile(replacement, 20)
  assert.equal(lease.read().text, undefined)
  assert.equal((await settled(lease)).text, f.item.text)
  lease.close()
  f.view.close()
  f.world.close()
})

test('append provenance allows only older accepted props and rejects delayed old descriptors', async () => {
  const f = await fixture('original '.repeat(800))
  const old = await f.descriptor()
  const lease = f.view.ordinaryText.acquire(old, 10)
  const ready = await settled(lease)
  const accepted = {
    view: f.view,
    key: old.textRef.id,
    lineage: ready.lineage,
    revision: old.textRef.revision,
    sequence: 10
  }
  let previous = old
  for (let sequence = 11; sequence <= 13; sequence++) {
    const fragment = '😀'
    f.item.text += fragment
    const appended = await f.descriptor()
    f.view.event(sequence, {
      kind: 'contentAppended',
      sessionId: f.item.sessionId,
      itemId: f.item.id,
      field: 'text',
      previousRevision: previous.textRef.revision,
      value: appended,
      fragment,
      trimStartBytes: 0,
      outputDroppedBytes: null
    })
    const latest = lease.read()
    assert.equal(latest.text, f.item.text)
    const observation = { view: f.view, key: old.textRef.id, snapshot: latest }
    assert.equal(selectOrdinaryText(f.view, old, observation, accepted, true, 10).text, f.item.text)
    previous = appended
  }
  const observation = { view: f.view, key: old.textRef.id, snapshot: lease.read() }
  const unrelated = { ...old, textRef: { ...old.textRef, revision: 'unrelated' } }
  assert.equal(selectOrdinaryText(f.view, unrelated, observation, accepted, true, 12).text, undefined)
  lease.reconcile(old, 10)
  assert.equal(lease.read().revision, previous.textRef.revision)
  assert.equal(lease.read().text, f.item.text)
  lease.close()
  f.view.close()
  f.world.close()
})

test('matching append read failure preserves validated text through retry and fences replacement', async () => {
  let fail = false
  const f = await fixture('α'.repeat(40000), (reader) => ({
    ...reader,
    text(...args) {
      if (fail) return Promise.reject(new Error('append read failed'))
      return reader.text(...args)
    }
  }))
  let value = await f.descriptor()
  const lease = f.view.ordinaryText.acquire(value, 1)
  const original = (await settled(lease)).text
  const blocker = {}
  f.budget.replace(blocker, { bytes: HISTORY_CACHE_BYTES - f.budget.usage().bytes - 1000, entries: 1 })
  fail = true
  const previousRevision = value.textRef.revision
  const fragment = 'z'.repeat(2000)
  f.item.text = f.item.text.slice(1) + fragment
  value = await f.descriptor()
  f.view.event(2, {
    kind: 'contentAppended',
    sessionId: f.item.sessionId,
    itemId: f.item.id,
    field: 'text',
    previousRevision,
    value,
    fragment,
    trimStartBytes: 2,
    outputDroppedBytes: null
  })
  assert.match(lease.read().error, /retained window/)
  assert.equal(lease.read().text, original)
  f.budget.replace(blocker, { bytes: 0, entries: 0 })
  const failedRevision = value.textRef.revision
  f.item.text += 'q'
  value = await f.descriptor()
  f.view.event(3, {
    kind: 'contentAppended',
    sessionId: f.item.sessionId,
    itemId: f.item.id,
    field: 'text',
    previousRevision: failedRevision,
    value,
    fragment: 'q',
    trimStartBytes: 0,
    outputDroppedBytes: null
  })
  await setImmediate()
  await setImmediate()
  assert.match(lease.read().error, /append read failed/)
  assert.equal(lease.read().text, original, 'an older accepted body cannot be patched as the failed revision')
  lease.retry()
  assert.equal(lease.read().text, original)
  await setImmediate()
  await setImmediate()
  assert.match(lease.read().error, /append read failed/)
  fail = false
  lease.retry()
  for (let i = 0; i < 30 && lease.read().text !== f.item.text; i++) await setImmediate()
  assert.equal(lease.read().text, f.item.text)
  f.item.text = 'replacement '.repeat(10000)
  fail = true
  lease.reconcile(await f.descriptor(), 4)
  await setImmediate()
  await setImmediate()
  assert.match(lease.read().error, /append read failed/)
  assert.equal(lease.read().text, undefined)
  lease.close()
  assert.equal(f.budget.usage().bytes, 0)
  f.view.close()
  f.world.close()
})

test('completed near-budget append and replacement fit alongside another resident body', async () => {
  let reads = 0
  const f = await fixture('😀' + 'a'.repeat(6 * 1024 * 1024 - 4), (reader) => ({
    ...reader,
    text(...args) {
      reads++
      return reader.text(...args)
    }
  }))
  const blocker = {}
  f.budget.replace(blocker, { bytes: 6 * 1024 * 1024, entries: 1 })
  let value = await f.descriptor()
  const lease = f.view.ordinaryText.acquire(value, 1, true)
  assert.equal((await settled(lease)).text, f.item.text)
  const initialReads = reads
  const previousRevision = value.textRef.revision
  f.item.text = f.item.text.slice(2) + 'z'
  value = await f.descriptor()
  f.view.event(2, {
    kind: 'contentAppended',
    sessionId: f.item.sessionId,
    itemId: f.item.id,
    field: 'text',
    previousRevision,
    value,
    fragment: 'z',
    trimStartBytes: 4,
    outputDroppedBytes: null
  })
  for (let i = 0; i < 300 && !lease.read().error && lease.read().text !== f.item.text; i++) await setImmediate()
  assert.equal(lease.read().error, undefined)
  assert.ok(lease.read().text === f.item.text)
  assert.equal(reads, initialReads)
  f.item.text = 'b'.repeat(6 * 1024 * 1024)
  lease.reconcile(await f.descriptor(), 3)
  const result = await settled(lease)
  assert.equal(result.error, undefined)
  assert.equal(result.text, f.item.text)
  lease.close()
  f.budget.replace(blocker, { bytes: 0, entries: 0 })
  assert.equal(f.budget.usage().bytes, 0)
  f.view.close()
  f.world.close()
})

test('an over-budget append keeps the validated body and can retry after space is released', async () => {
  const f = await fixture('α'.repeat(2000))
  let value = await f.descriptor()
  const lease = f.view.ordinaryText.acquire(value, 1, true)
  const original = (await settled(lease)).text
  const blocker = {}
  f.budget.replace(blocker, { bytes: HISTORY_CACHE_BYTES - f.budget.usage().bytes - 1000, entries: 1 })
  const previousRevision = value.textRef.revision
  const fragment = 'z'.repeat(2000)
  f.item.text += fragment
  value = await f.descriptor()
  f.view.event(2, {
    kind: 'contentAppended',
    sessionId: f.item.sessionId,
    itemId: f.item.id,
    field: 'text',
    previousRevision,
    value,
    fragment,
    trimStartBytes: 0,
    outputDroppedBytes: null
  })
  assert.match(lease.read().error, /retained window/)
  assert.equal(lease.read().text, original)
  f.budget.replace(blocker, { bytes: 0, entries: 0 })
  lease.retry()
  for (let i = 0; i < 30 && lease.read().text !== f.item.text; i++) await setImmediate()
  assert.equal(lease.read().text, f.item.text)
  lease.close()
  assert.equal(f.budget.usage().bytes, 0)
  f.view.close()
  f.world.close()
})

test('an active 8 MiB body and 300 appends fit without rereading old text', async () => {
  let reads = 0
  const f = await fixture('x\n'.repeat(4 * 1024 * 1024), (reader) => ({
    ...reader,
    text(...args) {
      reads++
      return reader.text(...args)
    }
  }))
  let value = await f.descriptor()
  const lease = f.view.ordinaryText.acquire(value, 1)
  const result = await settled(lease)
  assert.equal(result.error, undefined)
  assert.ok(result.text === f.item.text)
  const before = reads
  let bytes = BigInt(value.byteLength)
  for (let sequence = 2; sequence <= 301; sequence++) {
    const previousRevision = value.textRef.revision
    const fragment = sequence === 2 ? '😀' : 'z'
    f.item.text += fragment
    bytes += BigInt(Buffer.byteLength(fragment))
    value = { ...value, byteLength: String(bytes), textRef: { ...value.textRef, revision: `live-${sequence}` } }
    f.view.event(sequence, {
      kind: 'contentAppended',
      sessionId: f.item.sessionId,
      itemId: f.item.id,
      field: 'text',
      previousRevision,
      value,
      fragment,
      trimStartBytes: 0,
      outputDroppedBytes: null
    })
    assert.equal(lease.read().error, undefined)
    assert.equal(lease.read().revision, value.textRef.revision)
  }
  assert.ok(lease.read().text === f.item.text)
  assert.equal(reads, before)
  lease.close()
  assert.equal(f.budget.usage().bytes, 0)
  f.view.close()
  f.world.close()
})

test('a frozen ready body transfers into a replacement view without rereading or duplicate charges', async () => {
  let reads = 0
  const f = await fixture('😀 content\n'.repeat(20000), (reader) => ({
    ...reader,
    text(...args) {
      reads++
      return reader.text(...args)
    }
  }))
  const value = await f.descriptor()
  const lease = f.view.ordinaryText.acquire(value, 1)
  assert.equal((await settled(lease)).text, f.item.text)
  const candidate = f.view.ordinaryText.ready(value)
  assert.ok(candidate)
  assert.ok(Object.isFrozen(candidate) && Object.isFrozen(candidate.value) && Object.isFrozen(candidate.value.textRef))
  assert.equal(candidate.text, f.item.text)
  assert.equal(f.view.ordinaryText.ready({ ...value, byteLength: '1' }), undefined)
  const base = createMockHistoryReader(f.world)
  /** @type {HistoryReader} */
  const reader = {
    ...base,
    text: (...args) => {
      reads++
      return base.text(...args)
    }
  }
  const replacement = new SessionHistoryState(
    reader,
    f.world.snapshot().epoch,
    f.item.sessionId,
    f.budget,
    f.reads,
    () => {},
    () => {},
    () => {}
  )
  f.view.suspend('resync')
  assert.ok(f.view.ordinaryText.ready(value))
  const priorReads = reads
  f.view.close()
  assert.equal(f.budget.usage().bytes, 0)
  const unchanged = f.budget.usage()
  assert.equal(
    replacement.ordinaryText.adoptReady(
      { ...value, textRef: { ...value.textRef, revision: 'different' } },
      2,
      candidate
    ),
    false
  )
  assert.equal(replacement.ordinaryText.adoptReady({ ...value, preview: 'wrong' }, 2, candidate), false)
  assert.equal(replacement.ordinaryText.adoptReady({ ...value, byteLength: '1' }, 2, candidate), false)
  assert.equal(replacement.ordinaryText.adoptReady(value, 2, { ...candidate, text: 'partial' }), false)
  assert.deepEqual(f.budget.usage(), unchanged)
  const blocker = {}
  f.budget.replace(blocker, { bytes: HISTORY_CACHE_BYTES - 1000, entries: 1 })
  const blocked = f.budget.usage()
  assert.equal(replacement.ordinaryText.adoptReady(value, 2, candidate), false)
  assert.deepEqual(f.budget.usage(), blocked)
  f.budget.replace(blocker, { bytes: 0, entries: 0 })
  assert.equal(replacement.ordinaryText.adoptReady(value, 2, candidate), true)
  assert.ok(f.budget.usage().bytes < Buffer.byteLength(candidate.text) * 2)
  const next = replacement.ordinaryText.acquire(value, 2)
  assert.equal(next.read().text, candidate.text)
  assert.equal(reads, priorReads)
  next.close()
  assert.equal(f.budget.usage().bytes, 0)
  lease.close()
  replacement.close()
  f.world.close()
})

test('pending or stale text cannot be adopted and unused adopted bodies release on close', async () => {
  let unblock
  const gate = new Promise((resolve) => {
    unblock = resolve
  })
  const f = await fixture('old '.repeat(20000), (reader) => ({
    ...reader,
    async text(...args) {
      await gate
      return reader.text(...args)
    }
  }))
  const value = await f.descriptor()
  const lease = f.view.ordinaryText.acquire(value, 1)
  await setImmediate()
  assert.equal(f.view.ordinaryText.ready(value), undefined)
  unblock()
  assert.equal((await settled(lease)).text, f.item.text)
  const candidate = f.view.ordinaryText.ready(value)
  assert.ok(candidate)
  f.item.text = 'new '.repeat(20000)
  const changed = await f.descriptor()
  lease.reconcile(changed, 2)
  assert.equal(f.view.ordinaryText.ready(value), undefined)
  const reader = createMockHistoryReader(f.world)
  const replacement = new SessionHistoryState(
    reader,
    f.world.snapshot().epoch,
    f.item.sessionId,
    f.budget,
    f.reads,
    () => {},
    () => {},
    () => {}
  )
  f.view.close()
  assert.equal(replacement.ordinaryText.adoptReady(changed, 2, candidate), false)
  replacement.text.descriptor(changed, 10)
  const beforeStale = f.budget.usage()
  assert.equal(replacement.ordinaryText.adoptReady(value, 1, candidate), false)
  assert.deepEqual(f.budget.usage(), beforeStale)
  replacement.text.release(changed.textRef)
  assert.equal(replacement.ordinaryText.adoptReady(value, 1, candidate), true)
  replacement.ordinaryText.releaseReady(value)
  assert.equal(f.budget.usage().bytes, 0)
  assert.equal(replacement.ordinaryText.adoptReady(value, 1, candidate), true)
  replacement.close()
  assert.equal(f.budget.usage().bytes, 0)
  lease.close()
  f.world.close()
})

test('an independent retained raw range survives materialization and ordinary lease release', async () => {
  const f = await fixture('abcdef'.repeat(20000))
  const value = await f.descriptor()
  const lease = f.view.ordinaryText.acquire(value, 1)
  f.view.text.retain([{ textRef: value.textRef, startByte: '1000', endByte: '1100' }])
  assert.equal((await settled(lease)).text, f.item.text)
  assert.equal(f.view.text.text(value.textRef, '1000', '1010'), f.item.text.slice(1000, 1010))
  lease.close()
  assert.equal(f.view.text.text(value.textRef, '1000', '1010'), f.item.text.slice(1000, 1010))
  f.view.text.retain([])
  assert.equal(f.budget.usage().bytes, 0)
  f.view.close()
  f.world.close()
})

test('same-revision complete flag changes permit exact handoff', async () => {
  const f = await fixture('short text')
  const value = await f.descriptor()
  const lease = f.view.ordinaryText.acquire(value, 1)
  assert.equal((await settled(lease)).text, 'short text')
  const candidate = f.view.ordinaryText.ready(value)
  const target = { ...value, complete: !value.complete }
  const reader = createMockHistoryReader(f.world)
  const replacement = new SessionHistoryState(
    reader,
    f.world.snapshot().epoch,
    f.item.sessionId,
    f.budget,
    f.reads,
    () => {},
    () => {},
    () => {}
  )
  f.view.close()
  assert.equal(replacement.ordinaryText.adoptReady(target, 2, candidate), true)
  const next = replacement.ordinaryText.acquire(target, 2)
  assert.equal(next.read().text, 'short text')
  next.close()
  replacement.close()
  assert.equal(f.budget.usage().bytes, 0)
  lease.close()
  f.world.close()
})

test('retry replaces an 8 MiB preserved body after unrelated pressure is released', async () => {
  const f = await fixture('x'.repeat(8 * 1024 * 1024))
  let value = await f.descriptor()
  const lease = f.view.ordinaryText.acquire(value, 1)
  const original = (await settled(lease)).text
  assert.ok(original === f.item.text)
  const blocker = {}
  f.budget.replace(blocker, { bytes: HISTORY_CACHE_BYTES - f.budget.usage().bytes - 1000, entries: 1 })
  const previousRevision = value.textRef.revision
  const fragment = '\\'.repeat(2000)
  f.item.text = f.item.text.slice(2000) + fragment
  value = await f.descriptor()
  f.view.event(2, {
    kind: 'contentAppended',
    sessionId: f.item.sessionId,
    itemId: f.item.id,
    field: 'text',
    previousRevision,
    value,
    fragment,
    trimStartBytes: 2000,
    outputDroppedBytes: null
  })
  assert.match(lease.read().error, /retained window/)
  assert.ok(lease.read().text === original)
  f.budget.replace(blocker, { bytes: 0, entries: 0 })
  lease.retry()
  assert.ok(lease.read().text === original, 'the accepted display stays visible during Retry')
  for (let i = 0; i < 100 && lease.read().pending; i++) await setImmediate()
  assert.equal(lease.read().error, undefined)
  assert.ok(lease.read().text === f.item.text, 'the newest complete body replaces the old body')
  lease.close()
  assert.equal(f.budget.usage().bytes, 0)
  f.view.close()
  f.world.close()
})

test('a queued replacement cancels without transport when the shared construction slot is busy', async () => {
  let reads = 0
  const f = await fixture('x'.repeat(10000), (reader) => ({
    ...reader,
    text(...args) {
      reads++
      return reader.text(...args)
    }
  }))
  let value = await f.descriptor()
  const lease = f.view.ordinaryText.acquire(value, 1)
  await settled(lease)
  const blocker = {}
  f.budget.replace(blocker, { bytes: HISTORY_CACHE_BYTES - f.budget.usage().bytes - 1000, entries: 1 })
  const fragment = '\\'.repeat(2000),
    previousRevision = value.textRef.revision
  f.item.text = f.item.text.slice(2000) + fragment
  value = await f.descriptor()
  f.view.event(2, {
    kind: 'contentAppended',
    sessionId: f.item.sessionId,
    itemId: f.item.id,
    field: 'text',
    previousRevision,
    value,
    fragment,
    trimStartBytes: 2000,
    outputDroppedBytes: null
  })
  assert.ok(lease.read().error)
  f.budget.replace(blocker, { bytes: 0, entries: 0 })
  const release = f.budget.construction.acquire()
  const before = reads
  lease.retry()
  await setImmediate()
  assert.equal(lease.read().pending, true)
  assert.equal(reads, before)
  lease.close()
  release()
  await setImmediate()
  assert.equal(f.budget.construction.usage(), 0)
  assert.equal(reads, before)
  assert.equal(f.budget.usage().bytes, 0)
  f.view.close()
  f.world.close()
})
