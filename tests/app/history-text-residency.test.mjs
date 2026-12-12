import assert from 'node:assert/strict'
import { test } from 'node:test'
import { setImmediate } from 'node:timers/promises'
import { SessionHistoryState } from '../../apps/desktop/src/app/session-history-state.ts'
import { selectOrdinaryText } from '../../apps/desktop/src/app/history-text-residency.ts'
import { partialWire } from './wire-fixture.ts'
import { gate, historyItem } from './scripted-engine-connection.ts'
import { ScriptedHistoryReader } from './scripted-history-reader.ts'
/** @import { AcceptedTextLineage } from '../../apps/desktop/src/app/history-text-residency.ts' */
/** @import { HistoryTextRef } from '../../apps/desktop/src/generated/contracts.ts' */
import {
  HistoryCacheBudget,
  HistoryReadPool,
  HISTORY_CACHE_BYTES
} from '../../apps/desktop/src/app/history-cache-budget.ts'

/** One Item whose text body `text` the scripted reader serves; `item.text` reads and rewrites the body. */
async function fixture(text) {
  const reader = new ScriptedHistoryReader()
  const sessionId = 'session'
  const [turn] = reader.addSession(sessionId)
  const row = historyItem(sessionId, turn.id, 'item', 1)
  reader.history.items.set(turn.id, [row])
  const textId = row.text.textRef.id
  reader.setText(textId, text)
  const item = {
    id: row.id,
    sessionId,
    turnId: turn.id,
    get text() {
      return reader.body(textId)
    },
    set text(value) {
      reader.setText(textId, value)
    }
  }
  const budget = new HistoryCacheBudget(),
    reads = new HistoryReadPool(),
    errors = []
  const view = new SessionHistoryState(
    reader,
    reader.epoch,
    sessionId,
    budget,
    reads,
    () => {},
    () => {},
    (error) => errors.push(error)
  )
  const descriptor = async () =>
    (await reader.items(sessionId, item.turnId, 'all', { kind: 'first' })).entries.find((entry) => entry.id === item.id)
      .text
  /** Text reads the reader has received. */
  const textReads = () => reader.callsOf('text').length
  return { reader, view, budget, reads, item, descriptor, errors, textReads }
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
})

test('a late-mounted assistant reply fills its live body while every read overlaps an append', async () => {
  const f = await fixture('α😀Z'.repeat(23000))
  let value = await f.descriptor()
  let sequence = 1
  let reads = 0
  const append = (fragment) => {
    const previousRevision = value.textRef.revision
    f.item.text += fragment
    value = f.reader.value(value.textRef.id)
    f.view.event(++sequence, {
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
  }
  f.reader.text = async (sessionId, textRef, window) => {
    const body = Buffer.from(f.item.text)
    assert.deepEqual(textRef, value.textRef, 'each request starts at a known revision')
    if (++reads > 4) throw new Error('The live body kept restarting from the head')
    await setImmediate()
    append(` after read ${reads} 😀`)
    if (window.kind !== 'livePrefix') throw new Error('History text has changed')
    const start = Number(window.byteOffset)
    let end = Math.min(start + 64 * 1024, body.length)
    while (end < body.length && (body[end] & 0xc0) === 0x80) end--
    return {
      epoch: f.reader.epoch,
      sequence,
      sessionId,
      textRef,
      startByte: String(start),
      endByte: String(end),
      totalBytes: String(body.length),
      text: body.subarray(start, end).toString(),
      beforeCursor: null,
      afterCursor: null,
      hasEarlier: start > 0,
      hasLater: end < body.length
    }
  }
  const ranges = []
  const unsubscribe = f.view.subscribeText(value.textRef.id, () => {
    ranges.push(f.view.text.chunks(value.textRef).map(({ startByte, endByte }) => [Number(startByte), Number(endByte)]))
  })
  const lease = f.view.ordinaryText.acquire(value, sequence, false, true)
  try {
    const shown = await settled(lease)
    assert.equal(shown.error, undefined)
    assert.ok(shown.text === f.item.text, 'the entire active body includes all appends during construction')
    assert.equal(shown.revision, value.textRef.revision)
    assert.equal(reads, 3)
    for (const snapshot of ranges) {
      snapshot.sort((a, b) => a[0] - b[0])
      assert.ok(
        snapshot.every(([start, end], index) => end - start <= 64 * 1024 && (!index || start >= snapshot[index - 1][1]))
      )
    }
    assert.deepEqual(f.view.text.chunks(value.textRef), [], 'ready text retires the construction ranges')
    append(' remains live')
    assert.ok(lease.read().text === f.item.text, 'the next append advances the verified ready body')
    assert.equal(reads, 3)
  } finally {
    unsubscribe()
    lease.close()
    f.view.close()
  }
  assert.deepEqual(f.budget.usage(), { bytes: 0, entries: 0 })
})

test('a pending live tail that cannot fit keeps the conversation current and retries only that body', async () => {
  const f = await fixture('x'.repeat(70000))
  const before = await f.descriptor()
  const blocker = {}
  const held = gate()
  const started = gate()
  const read = f.reader.text.bind(f.reader)
  f.reader.text = async (session, ref, window) => {
    const page = await read(session, ref, window)
    if (ref.revision === before.textRef.revision) {
      started.release()
      await held.promise
    }
    return page
  }
  const lease = f.view.ordinaryText.acquire(before, 1, false, true)
  try {
    await started.promise
    f.budget.replace(blocker, { bytes: HISTORY_CACHE_BYTES - f.budget.usage().bytes - 512, entries: 1 })
    const fragment = 'more ✓'.repeat(300)
    f.item.text += fragment
    const value = await f.descriptor()
    f.view.event(2, {
      kind: 'contentAppended',
      sessionId: f.item.sessionId,
      itemId: f.item.id,
      field: 'text',
      previousRevision: before.textRef.revision,
      value,
      fragment,
      trimStartBytes: 0,
      outputDroppedBytes: null
    })
    assert.deepEqual(f.errors, [], 'pressure on one live read must not freeze the conversation')
    held.release()
    const failed = await settled(lease)
    assert.equal(failed.revision, value.textRef.revision)
    assert.equal(failed.text, undefined)
    assert.match(failed.error, /retained window/)
    f.budget.replace(blocker, { bytes: 0, entries: 0 })
    lease.retry()
    assert.ok((await settled(lease)).text === f.item.text)
    assert.equal(f.view.text.usage().pending, 0)
  } finally {
    held.release()
    lease.close()
    f.view.close()
  }
  assert.deepEqual(f.budget.usage(), { bytes: 0, entries: 0 })
})

test('a replacement hides a previously requested live prefix even if its exact read returns', async () => {
  const f = await fixture('old α😀'.repeat(400))
  const value = await f.descriptor()
  const actualRead = f.reader.text.bind(f.reader)
  const delayedResponse = await actualRead(f.item.sessionId, value.textRef, { kind: 'around', byteOffset: '0' })
  const delayed = gate()
  const started = gate()
  f.reader.text = (sessionId, ref, window) => {
    if (ref.revision !== value.textRef.revision) return actualRead(sessionId, ref, window)
    started.release()
    return delayed.promise.then(() => delayedResponse)
  }
  const lease = f.view.ordinaryText.acquire(value, 1, false, true)
  try {
    await started.promise
    f.item.text = 'new Z😀'.repeat(400)
    const replacement = await f.descriptor()
    f.view.text.refresh(replacement, 2)
    const shown = await settled(lease)
    assert.equal(shown.text, f.item.text)
    delayed.release()
    await setImmediate()
    assert.equal(lease.read().text, f.item.text)
    assert.equal(lease.read().revision, replacement.textRef.revision)
    assert.equal(f.view.text.usage().pending, 0)
    assert.deepEqual(f.view.text.chunks(replacement.textRef), [])
  } finally {
    lease.close()
    f.view.close()
  }
  assert.deepEqual(f.budget.usage(), { bytes: 0, entries: 0 })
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
})

test('a revision change fences an old pending body and loads the new revision', async () => {
  const f = await fixture('α'.repeat(40000))
  const firstRead = f.reader.hold((call) => call.method === 'text' && f.textReads() === 1)
  const old = await f.descriptor()
  const first = f.view.ordinaryText.acquire(old, 1)
  await setImmediate()
  f.item.text = 'new revision 😀'.repeat(7000)
  const current = await f.descriptor()
  f.view.text.descriptor(current, 2)
  assert.equal(first.read().text, undefined, 'replacement immediately hides old content')
  const second = f.view.ordinaryText.acquire(current, 2)
  firstRead.release()
  assert.equal((await settled(second)).text, f.item.text)
  assert.equal(first.read().text, f.item.text)
  first.close()
  assert.equal(second.read().text, f.item.text)
  second.close()
  assert.equal(f.budget.usage().bytes, 0)
  f.view.close()
})

test('unmounted queued text never starts transport and leaves no retained body', async () => {
  const f = await fixture('x'.repeat(70000))
  const releases = Array.from({ length: 4 }, () => f.reads.acquire())
  const lease = f.view.ordinaryText.acquire(await f.descriptor(), 1)
  lease.close()
  releases.forEach((release) => release())
  await setImmediate()
  assert.equal(f.textReads(), 0)
  assert.equal(f.budget.usage().bytes, 0)
  f.view.close()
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
  }
})

test('completion leaves already-deduplicated text ready without rereading; a later revision still replaces it', async () => {
  const f = await fixture('original 😀\n'.repeat(8000))
  const descriptor = await f.descriptor()
  const lease = f.view.ordinaryText.acquire(descriptor, 1)
  try {
    const before = await settled(lease)
    const beforeCost = f.budget.usage().bytes
    const beforeReads = f.textReads()
    lease.markCompleted()
    assert.equal(lease.read(), before, 'completion leaves the ready display unchanged')
    assert.ok(lease.read().text === f.item.text)
    assert.equal(f.textReads(), beforeReads)
    assert.equal(f.budget.usage().bytes, beforeCost)
    f.item.text = 'replacement 日本語\n'.repeat(7000)
    lease.reconcile(await f.descriptor(), 2)
    assert.equal(lease.read().pending, true)
    assert.ok((await settled(lease)).text === f.item.text)
  } finally {
    lease.close()
    assert.equal(f.budget.usage().bytes, 0)
    f.view.close()
  }
})

test('replacing a queued revision cancels its read while keeping the new lease', async () => {
  const f = await fixture('old '.repeat(20000))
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
  const revisions = f.reader.callsOf('text').map((call) => /** @type {HistoryTextRef} */ (call.args[1]).revision)
  assert.ok(revisions.length > 0)
  assert.ok(revisions.every((revision) => revision === latest.textRef.revision))
  second.close()
  assert.equal(f.budget.usage().bytes, 0)
  f.view.close()
})

test('a mounted live body reuses appended ranges without rereading old text on each revision', async () => {
  const f = await fixture('α'.repeat(40000))
  let value = await f.descriptor()
  const lease = f.view.ordinaryText.acquire(value, 1)
  assert.equal((await settled(lease)).text, f.item.text)
  const initialReads = f.textReads()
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
    assert.equal(f.textReads(), initialReads)
  }
  assert.equal(transitions.length, 300)
  assert.ok(transitions.every((snapshot) => !snapshot.pending && snapshot.text !== undefined))
  unsubscribe()
  lease.close()
  assert.equal(f.budget.usage().bytes, 0)
  f.view.close()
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
})

test('a completion that continues the live body keeps the shown text without reading it again', async () => {
  const f = await fixture('streamed reply 😀 '.repeat(400))
  const live = await f.descriptor()
  const page = f.view.items(f.item.turnId, 'all')
  await page.request({ kind: 'first' })
  const lease = f.view.ordinaryText.acquire(live, 1)
  const ready = await settled(lease)
  const reads = f.textReads()
  const snapshots = []
  const stop = lease.subscribe(() => snapshots.push(lease.read()))
  // The engine saves the same bytes under a completed revision and links it to the live one.
  f.item.text = ready.text
  const completed = await f.descriptor()
  assert.notEqual(completed.textRef.revision, live.textRef.revision)
  f.view.event(2, {
    kind: 'contentAppended',
    sessionId: f.item.sessionId,
    itemId: f.item.id,
    field: 'text',
    previousRevision: live.textRef.revision,
    value: completed,
    fragment: '',
    trimStartBytes: 0,
    outputDroppedBytes: null
  })
  f.view.event(3, {
    kind: 'itemChanged',
    sessionId: f.item.sessionId,
    item: { ...page.entry(f.item.id), completed: true, text: completed }
  })
  lease.reconcile(completed, 3)
  lease.markCompleted()
  assert.ok(snapshots.length > 0)
  assert.ok(
    snapshots.every((snapshot) => !snapshot.pending && snapshot.text === ready.text),
    'the text never leaves the screen'
  )
  assert.equal(lease.read().revision, completed.textRef.revision)
  assert.equal(lease.read().lineage, ready.lineage)
  assert.equal(f.textReads(), reads, 'the completed body is not read again')
  stop()
  lease.close()
  f.view.close()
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
  original.reader.fail('text', new Error('transport failed'))
  const replacement = new SessionHistoryState(
    original.reader,
    original.reader.epoch,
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
})

test('matching append read failure preserves validated text through retry and fences replacement', async () => {
  const f = await fixture('α'.repeat(40000))
  const failReads = () => f.reader.fail('text', new Error('append read failed'))
  let value = await f.descriptor()
  const lease = f.view.ordinaryText.acquire(value, 1)
  const original = (await settled(lease)).text
  const blocker = {}
  f.budget.replace(blocker, { bytes: HISTORY_CACHE_BYTES - f.budget.usage().bytes - 1000, entries: 1 })
  let stopFailing = failReads()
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
  stopFailing()
  lease.retry()
  for (let i = 0; i < 30 && lease.read().text !== f.item.text; i++) await setImmediate()
  assert.equal(lease.read().text, f.item.text)
  f.item.text = 'replacement '.repeat(10000)
  stopFailing = failReads()
  lease.reconcile(await f.descriptor(), 4)
  await setImmediate()
  await setImmediate()
  assert.match(lease.read().error, /append read failed/)
  assert.equal(lease.read().text, undefined)
  lease.close()
  assert.equal(f.budget.usage().bytes, 0)
  f.view.close()
})

test('completed near-budget trim and replacement fit alongside another resident body', async (t) => {
  const residentBytes = 6 * 1024 * 1024
  const removed = '😀\t"\\\u0000'
  const kept = 'a'.repeat(residentBytes - Buffer.byteLength(removed))
  const f = await fixture(removed + kept)
  const blocker = {}
  f.budget.replace(blocker, { bytes: residentBytes, entries: 1 })
  let value = await f.descriptor()
  const lease = f.view.ordinaryText.acquire(value, 1, true)
  assert.equal((await settled(lease)).text, f.item.text)
  const initialReads = f.textReads()
  const previousRevision = value.textRef.revision
  const fragment = '\uFEFF\nz'
  f.item.text = kept + fragment
  value = await f.descriptor()
  let largestEncoding = 0
  const encoder = new TextEncoder()
  const encode = encoder.encode.bind(encoder)
  const conversions = t.mock.method(TextEncoder.prototype, 'encode', (source) => {
    const bytes = encode(source)
    largestEncoding = Math.max(largestEncoding, bytes.byteLength)
    return bytes
  })
  try {
    f.view.event(2, {
      kind: 'contentAppended',
      sessionId: f.item.sessionId,
      itemId: f.item.id,
      field: 'text',
      previousRevision,
      value,
      fragment,
      trimStartBytes: Buffer.byteLength(removed),
      outputDroppedBytes: null
    })
  } finally {
    conversions.mock.restore()
  }
  for (let i = 0; i < 300 && !lease.read().error && lease.read().text !== f.item.text; i++) await setImmediate()
  assert.equal(lease.read().error, undefined)
  assert.ok(lease.read().text === f.item.text)
  assert.equal(f.textReads(), initialReads)
  assert.ok(largestEncoding <= 64 * 1024, 'the update encodes at most one wire chunk at a time')
  assert.equal(
    f.budget.usage().bytes - f.view.text.usage().bytes - residentBytes,
    kept.length + Buffer.byteLength(JSON.stringify(fragment))
  )
  f.item.text = 'b'.repeat(residentBytes)
  lease.reconcile(await f.descriptor(), 3)
  const result = await settled(lease)
  assert.equal(result.error, undefined)
  assert.equal(result.text, f.item.text)
  lease.close()
  f.budget.replace(blocker, { bytes: 0, entries: 0 })
  assert.equal(f.budget.usage().bytes, 0)
  f.view.close()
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
})

test('an active 8 MiB body and 300 appends fit without rereading old text', async () => {
  const f = await fixture('x\n'.repeat(4 * 1024 * 1024))
  let value = await f.descriptor()
  const lease = f.view.ordinaryText.acquire(value, 1)
  const result = await settled(lease)
  assert.equal(result.error, undefined)
  assert.ok(result.text === f.item.text)
  const before = f.textReads()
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
  assert.equal(f.textReads(), before)
  lease.close()
  assert.equal(f.budget.usage().bytes, 0)
  f.view.close()
})

test('zero-trim appends validate growing previews and charge the exact escaped body', async () => {
  let text = '\uFFFD' + 'a'.repeat(490)
  const f = await fixture(text)
  let value = { ...(await f.descriptor()), preview: '\ud800', complete: false }
  const lease = f.view.ordinaryText.acquire(value, 1)
  assert.equal((await settled(lease)).text, value.preview + text.slice(1))
  const reads = f.textReads()

  for (const { sequence, fragment, actualFragment } of [
    { sequence: 2, fragment: 'b', actualFragment: 'b' },
    { sequence: 3, fragment: '\uFEFF😀\t"\\\n\u0000\udc00', actualFragment: '\uFEFF😀\t"\\\n\u0000\uFFFD' }
  ]) {
    const previousRevision = value.textRef.revision
    text += actualFragment
    value = {
      ...value,
      preview: sequence === 2 ? text.slice(0, 1) : text,
      byteLength: String(Buffer.byteLength(text)),
      textRef: { ...value.textRef, revision: `live-${sequence}` }
    }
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
    assert.equal(lease.read().text, text)
    assert.equal(f.budget.usage().bytes - f.view.text.usage().bytes, Buffer.byteLength(JSON.stringify(text)))
  }
  f.view.event(4, {
    kind: 'contentAppended',
    sessionId: f.item.sessionId,
    itemId: f.item.id,
    field: 'text',
    previousRevision: value.textRef.revision,
    value: {
      ...value,
      preview: text.slice(0, 100) + 'wrong',
      byteLength: String(Buffer.byteLength(text) + 1),
      textRef: { ...value.textRef, revision: 'live-4' }
    },
    fragment: 'z',
    trimStartBytes: 0,
    outputDroppedBytes: null
  })
  assert.match(lease.read().error, /Invalid history text append/)
  assert.equal(lease.read().text, text)
  assert.equal(f.budget.usage().bytes - f.view.text.usage().bytes, Buffer.byteLength(JSON.stringify(text)))
  assert.equal(f.textReads(), reads)
  lease.close()
  assert.equal(f.budget.usage().bytes, 0)
  f.view.close()
})

test('a frozen ready body transfers into a replacement view without rereading or duplicate charges', async () => {
  const f = await fixture('😀 content\n'.repeat(20000))
  const value = await f.descriptor()
  const lease = f.view.ordinaryText.acquire(value, 1)
  assert.equal((await settled(lease)).text, f.item.text)
  const candidate = f.view.ordinaryText.ready(value)
  assert.ok(candidate)
  assert.ok(Object.isFrozen(candidate) && Object.isFrozen(candidate.value) && Object.isFrozen(candidate.value.textRef))
  assert.equal(candidate.text, f.item.text)
  assert.equal(f.view.ordinaryText.ready({ ...value, byteLength: '1' }), undefined)
  const replacement = new SessionHistoryState(
    f.reader,
    f.reader.epoch,
    f.item.sessionId,
    f.budget,
    f.reads,
    () => {},
    () => {},
    () => {}
  )
  f.view.suspend('resync')
  assert.ok(f.view.ordinaryText.ready(value))
  const priorReads = f.textReads()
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
  const encode = TextEncoder.prototype.encode
  let encodedBodyBytes = 0
  TextEncoder.prototype.encode = function (input) {
    const result = encode.call(this, input)
    if (input === candidate.text) encodedBodyBytes += result.byteLength
    return result
  }
  try {
    assert.equal(replacement.ordinaryText.adoptReady(value, 2, candidate), true)
  } finally {
    TextEncoder.prototype.encode = encode
  }
  assert.equal(encodedBodyBytes, 0, 'a ready body is not re-encoded during handoff')
  assert.equal(
    f.budget.usage().bytes - replacement.text.usage().bytes,
    Buffer.byteLength(JSON.stringify(candidate.text))
  )
  const next = replacement.ordinaryText.acquire(value, 2)
  assert.equal(next.read().text, candidate.text)
  assert.equal(f.textReads(), priorReads)
  next.close()
  assert.equal(f.budget.usage().bytes, 0)
  lease.close()
  replacement.close()
})

test('pending or stale text cannot be adopted and unused adopted bodies release on close', async () => {
  const f = await fixture('old '.repeat(20000))
  const textReads = f.reader.hold('text')
  const value = await f.descriptor()
  const lease = f.view.ordinaryText.acquire(value, 1)
  await setImmediate()
  assert.equal(f.view.ordinaryText.ready(value), undefined)
  textReads.release()
  assert.equal((await settled(lease)).text, f.item.text)
  const candidate = f.view.ordinaryText.ready(value)
  assert.ok(candidate)
  f.item.text = 'new '.repeat(20000)
  const changed = await f.descriptor()
  lease.reconcile(changed, 2)
  assert.equal(f.view.ordinaryText.ready(value), undefined)
  const replacement = new SessionHistoryState(
    f.reader,
    f.reader.epoch,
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
})

test('same-revision complete flag changes permit exact handoff', async () => {
  const f = await fixture('short text')
  const value = await f.descriptor()
  const lease = f.view.ordinaryText.acquire(value, 1)
  assert.equal((await settled(lease)).text, 'short text')
  const candidate = f.view.ordinaryText.ready(value)
  const target = { ...value, complete: !value.complete }
  const replacement = new SessionHistoryState(
    f.reader,
    f.reader.epoch,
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
})

test('a recently closed completed body can be reused after reading every chunk again', async () => {
  const text = 'Line with "quotes", α and 😀\n'.repeat(6000)
  const f = await fixture(text)
  const value = await f.descriptor()
  const opened = f.view.ordinaryText.acquire(value, 1, true)
  const previous = await settled(opened)
  assert.ok(previous.text === text)
  const originalReads = f.textReads()
  assert.ok(originalReads > 1)
  opened.close()
  assert.equal(f.budget.usage().bytes, 0)

  const join = Array.prototype.join
  let joins = 0
  Array.prototype.join = function (separator) {
    if (separator === '' && this.length > 1 && this[0] === value.preview) joins++
    return join.call(this, separator)
  }
  const reopened = f.view.ordinaryText.acquire(value, 1, true)
  try {
    assert.ok((await settled(reopened)).text === previous.text)
  } finally {
    Array.prototype.join = join
    reopened.close()
    f.view.close()
  }
  assert.equal(f.textReads() - originalReads, originalReads, 'reopen validates the stored chunks')
  assert.equal(joins, 0, 'a still-live matching string needs no new full-body join')
  assert.equal(f.budget.usage().bytes, 0)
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
})

test('a queued replacement cancels without transport when the shared construction slot is busy', async () => {
  const f = await fixture('x'.repeat(10000))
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
  const before = f.textReads()
  lease.retry()
  await setImmediate()
  assert.equal(lease.read().pending, true)
  assert.equal(f.textReads(), before)
  lease.close()
  release()
  await setImmediate()
  assert.equal(f.budget.construction.usage(), 0)
  assert.equal(f.textReads(), before)
  assert.equal(f.budget.usage().bytes, 0)
  f.view.close()
})
