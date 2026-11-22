import assert from 'node:assert/strict'
import { test } from 'node:test'
import { setImmediate } from 'node:timers/promises'
import { HistoryTextState, HISTORY_TEXT_BYTES } from '../../apps/desktop/src/app/history-text-state.ts'
import { HistoryCacheBudget, HistoryReadPool } from '../../apps/desktop/src/app/history-cache-budget.ts'
/** @import { HistoryTextWindow } from '../../apps/desktop/src/generated/contracts.ts' */

const encoder = new TextEncoder()
const ref = { id: 'body', revision: 'one' }
function descriptor(textRef = ref, preview = '', byteLength = '4000') {
  return { textRef, preview, byteLength, complete: BigInt(encoder.encode(preview).byteLength) === BigInt(byteLength) }
}
function chunk(text, { textRef = ref, start = 0, total = 4000, epoch = 'epoch', sessionId = 'session' } = {}) {
  const end = start + encoder.encode(text).byteLength
  return {
    epoch,
    sequence: 20,
    sessionId,
    textRef,
    startByte: String(start),
    endByte: String(end),
    totalBytes: String(total),
    text,
    beforeCursor: 'before',
    afterCursor: 'after',
    hasEarlier: start > 0,
    hasLater: end < total
  }
}

test('old reads cannot restore an invalid revision, evicted body or prior selection', async () => {
  const pending = []
  const state = new HistoryTextState('epoch', 'session', () => new Promise((resolve) => pending.push(resolve)))
  state.descriptor(descriptor(), 10)
  const old = state.request(ref, { kind: 'head' })
  await setImmediate()
  const newer = { id: ref.id, revision: 'two' }
  state.descriptor(descriptor(newer, 'new'), 21)
  assert.equal(state.descriptor(descriptor(), 19), false)
  pending.shift()(chunk('old'))
  assert.equal(await old, false)
  assert.equal(state.text(newer, '0', '3'), 'new')
  const evicted = state.request(newer, { kind: 'head' })
  await setImmediate()
  state.retain([])
  state.descriptor(descriptor(newer, 'new'), 21)
  pending.shift()(chunk('new', { textRef: newer }))
  assert.equal(await evicted, false)
  assert.equal(state.usage().entries, 1)
  state.descriptor(descriptor(), 30)
  const previousSelection = state.request(ref, { kind: 'head' })
  await setImmediate()
  state.reset('next-epoch', 'next-session')
  pending.shift()(chunk('old'))
  assert.equal(await previousSelection, false)
  assert.equal(state.text(ref, '0', '3'), undefined)
})

test('overlapping Unicode chunks reconstruct exact ranges without duplicating the preview', async () => {
  const text = 'αβ🙂e\u0301\n'.repeat(400)
  const bytes = encoder.encode(text)
  const decode = (start, end) => new TextDecoder('utf-8', { fatal: true }).decode(bytes.subarray(start, end))
  const state = new HistoryTextState('epoch', 'session', async (_session, textRef, window) => {
    const start = window.kind === 'head' ? 0 : 240
    return chunk(decode(start, start + 480), { textRef, start, total: bytes.length })
  })
  state.descriptor(descriptor(ref, decode(0, 120), String(bytes.length)), 10)
  assert.equal(state.text(ref, '0', '240'), undefined)
  await state.request(ref, { kind: 'head' })
  await state.request(ref, { kind: 'after', cursor: 'overlapping' })
  assert.equal(state.text(ref, '0', '720'), decode(0, 720))
  assert.equal(state.text(ref, '360', '720'), decode(360, 720))
  assert.equal(state.text(ref, '0', '960'), undefined)
  assert.throws(() => state.text(ref, '1', '3'), /encoded data|UTF-8/i)
  state.descriptor(descriptor({ id: 'empty', revision: 'one' }, '', '0'), 10)
  assert.equal(state.text({ id: 'empty', revision: 'one' }, '0', '0'), '')
})

test('range reads and live trims preserve literal byte-order marks', async () => {
  const original = 'a\uFEFFbody'
  const state = new HistoryTextState('epoch', 'session', async (_session, textRef) =>
    chunk(original, { textRef, total: encoder.encode(original).byteLength })
  )
  state.descriptor(descriptor(ref, 'a', String(encoder.encode(original).byteLength)), 10)
  await state.request(ref, { kind: 'head' })
  assert.equal(state.text(ref, '1', '4'), '\uFEFF')
  const nextRef = { id: ref.id, revision: 'two' }
  const expected = '\uFEFFbody\uFEFFtail'
  state.append(
    {
      kind: 'contentAppended',
      sessionId: 'session',
      itemId: 'item',
      field: 'text',
      previousRevision: ref.revision,
      value: descriptor(nextRef, '', String(encoder.encode(expected).byteLength)),
      fragment: '\uFEFFtail',
      trimStartBytes: 1,
      outputDroppedBytes: null
    },
    21
  )
  assert.equal(state.text(nextRef, '0', String(encoder.encode(expected).byteLength)), expected)
  state.reset('epoch', 'session')
})

test('moving within a body fences a late offscreen range without discarding the retained anchor', async () => {
  let complete
  const state = new HistoryTextState('epoch', 'session', async (_session, textRef, window) =>
    window.kind === 'head'
      ? new Promise((resolve) => {
          complete = resolve
        })
      : chunk('anchor', { textRef, start: 2048 })
  )
  state.descriptor(descriptor(), 10)
  await state.request(ref, { kind: 'around', byteOffset: '2048' })
  const old = state.request(ref, { kind: 'head' })
  await setImmediate()
  state.retain([{ textRef: ref, startByte: '2048', endByte: '2054' }])
  complete(chunk('old text'))
  assert.equal(await old, false)
  assert.equal(state.text(ref, '2048', '2054'), 'anchor')
  assert.equal(state.text(ref, '0', '8'), undefined)
  assert.equal(state.usage().entries, 2)
})

test('traversing more than the cache budget releases old chunks while retaining the reading anchor', async () => {
  const size = 64 * 1024
  const count = 300
  const state = new HistoryTextState('epoch', 'session', async (_session, textRef, window) => {
    const start = Number(/** @type {Extract<HistoryTextWindow, { kind: 'around' }>} */ (window).byteOffset)
    return chunk('x'.repeat(size), { textRef, start, total: count * size })
  })
  state.descriptor(descriptor(ref, 'x'.repeat(512), String(count * size)), 10)
  for (let index = 0; index < count; index++) {
    const start = index * size
    await state.request(ref, { kind: 'around', byteOffset: String(start) })
    state.retain([{ textRef: ref, startByte: String(Math.max(0, start - size)), endByte: String(start + size) }])
    assert.equal(state.text(ref, String(start), String(start + size)), 'x'.repeat(size))
    if (index > 0) assert.equal(state.text(ref, String(start - size), String(start)), 'x'.repeat(size))
    assert.ok(state.usage().bytes < 140000)
    assert.ok(state.usage().entries <= 3)
  }
  assert.ok(count * size > HISTORY_TEXT_BYTES)
  assert.equal(state.text(ref, String(size), String(2 * size)), undefined)
  state.retain([])
  assert.deepEqual(state.usage(), { bytes: 0, entries: 0, pending: 0 })
})

test('duplicate reads coalesce, old generations count toward concurrency, and failed reads remain retryable', async () => {
  const resolves = []
  const state = new HistoryTextState(
    'epoch',
    'session',
    () => new Promise((resolve, reject) => resolves.push({ resolve, reject }))
  )
  state.descriptor(descriptor(), 10)
  const first = state.request(ref, { kind: 'head' })
  assert.equal(state.request(ref, { kind: 'head' }), first)
  const reads = [first, ...[1, 2, 3].map((n) => state.request(ref, { kind: 'around', byteOffset: String(n) }))]
  await setImmediate()
  state.reset('epoch', 'session')
  state.descriptor(descriptor(), 10)
  const queued = state.request(ref, { kind: 'tail' })
  assert.equal(resolves.length, 4)
  for (const entry of resolves.splice(0)) entry.resolve(chunk('old'))
  assert.deepEqual(await Promise.all(reads), [false, false, false, false])
  await setImmediate()
  assert.equal(resolves.length, 1)
  resolves.shift().resolve(chunk('new'))
  assert.equal(await queued, true)
  const failed = state.request(ref, { kind: 'head' })
  await setImmediate()
  resolves.shift().reject(new Error('Transport lost'))
  await assert.rejects(failed, /Transport lost/)
  const retry = state.request(ref, { kind: 'head' })
  await setImmediate()
  resolves.shift().resolve(chunk('new'))
  assert.equal(await retry, true)
  assert.equal(state.text(ref, '0', '3'), 'new')
})

test('independent text consumers share admission and pending-read budgets without releasing each other', async () => {
  const budget = new HistoryCacheBudget()
  const reads = new HistoryReadPool()
  const pending = []
  const read = () => new Promise((resolve) => pending.push(resolve))
  const first = new HistoryTextState('epoch', 'session', read, undefined, budget, reads)
  const second = new HistoryTextState('epoch', 'session', read, undefined, budget, reads)
  const pageOwner = {}
  budget.replace(pageOwner, { bytes: 1024, entries: 999 })
  first.descriptor(descriptor(), 10)
  const retained = budget.usage()
  assert.throws(() => second.descriptor(descriptor(), 10), /exceeds its retained window/)
  assert.deepEqual(budget.usage(), retained)
  assert.equal(first.text(ref, '0', '0'), '')
  first.retain([])
  assert.deepEqual(budget.usage(), { bytes: 1024, entries: 999 })
  second.descriptor(descriptor(), 10)
  second.reset('epoch', 'session')
  assert.deepEqual(budget.usage(), { bytes: 1024, entries: 999 })
  budget.replace(pageOwner, { bytes: HISTORY_TEXT_BYTES, entries: 1 })
  assert.throws(() => first.descriptor(descriptor(), 10), /exceeds its retained window/)
  budget.replace(pageOwner, { bytes: 0, entries: 0 })
  first.descriptor(descriptor(), 10)
  second.descriptor(descriptor(), 10)
  const requests = [first, second].flatMap((state) =>
    [0, 1].map((offset) => state.request(ref, { kind: 'around', byteOffset: String(offset) }))
  )
  await setImmediate()
  first.reset('epoch', 'session')
  assert.equal(reads.usage(), 4)
  const queued = second.request(ref, { kind: 'tail' })
  pending.splice(0).forEach((resolve) => resolve(chunk('new')))
  assert.deepEqual(await Promise.all(requests), [false, false, true, true])
  await setImmediate()
  assert.equal(pending.length, 1)
  pending.shift()(chunk('new'))
  assert.equal(await queued, true)
  assert.equal(reads.usage(), 0)
  first.reset('epoch', 'session')
  assert.ok(budget.usage().entries > 0)
  second.reset('epoch', 'session')
  assert.deepEqual(budget.usage(), { bytes: 0, entries: 0 })
})

test('budget refusal keeps the previous revision, coverage and charge until a retry fits', async () => {
  const budget = new HistoryCacheBudget()
  const pageOwner = {}
  const original = 'a🙂'
  const retained = descriptor(ref, 'a', '5')
  let notifications = 0
  const state = new HistoryTextState(
    'epoch',
    'session',
    async () => chunk(original, { total: 5 }),
    () => notifications++,
    budget
  )
  state.descriptor(retained, 10)
  await state.request(ref, { kind: 'head' })
  const sibling = descriptor({ id: 'other', revision: '1' }, 'independent', '11')
  state.descriptor(sibling, 11)
  const before = state.usage()
  const beforeNotifications = notifications
  const pageCharge = { bytes: HISTORY_TEXT_BYTES - before.bytes, entries: 1 }
  budget.replace(pageOwner, pageCharge)
  const charged = budget.usage()

  const fragment = '"\n'
  const nextRef = { ...ref, revision: 'two' }
  const next = descriptor(nextRef, original + fragment, '7')
  /** @type {Parameters<HistoryTextState['append']>[0]} */
  const update = {
    kind: 'contentAppended',
    sessionId: 'session',
    itemId: 'item',
    field: 'text',
    previousRevision: ref.revision,
    value: next,
    fragment,
    trimStartBytes: 0,
    outputDroppedBytes: null
  }
  assert.throws(() => state.append(update, 12), /exceeds its retained window/)
  assert.equal(state.current(ref.id), retained)
  assert.equal(state.text(ref, '0', '5'), original)
  assert.equal(notifications, beforeNotifications)
  assert.deepEqual(state.usage(), before)
  assert.deepEqual(budget.usage(), charged)

  budget.replace(pageOwner, { bytes: 4096, entries: 1 })
  assert.equal(state.append(update, 12), true)
  assert.equal(state.text(nextRef, '0', '7'), original + fragment)
  assert.equal(state.current(sibling.textRef.id), sibling)
  assert.equal(notifications, beforeNotifications + 1)
  const bytes = [sibling, next, ...state.chunks(nextRef)].reduce(
    (sum, value) => sum + Buffer.byteLength(JSON.stringify(value)),
    0
  )
  assert.deepEqual(state.usage(), { bytes, entries: 3, pending: 0 })
  assert.deepEqual(budget.usage(), { bytes: bytes + 4096, entries: 4 })
  state.reset('next-epoch', 'next-session')
  assert.deepEqual(budget.usage(), { bytes: 4096, entries: 1 })
})

test('matching append and Unicode trim preserve cached ranges and fence old reads', async () => {
  const original = 'α🙂'.repeat(200)
  const bytes = encoder.encode(original)
  let resolveOld
  const state = new HistoryTextState('epoch', 'session', async (_session, textRef, window) =>
    window.kind === 'tail'
      ? chunk(original, { textRef, total: bytes.length })
      : new Promise((resolve) => {
          resolveOld = resolve
        })
  )
  state.descriptor(descriptor(ref, 'α🙂', String(bytes.length)), 10)
  await state.request(ref, { kind: 'tail' })
  const oldRead = state.request(ref, { kind: 'head' })
  await setImmediate()
  const nextRef = { id: ref.id, revision: 'two' }
  const expected = new TextDecoder().decode(bytes.subarray(2)) + 'β'
  const length = encoder.encode(expected).byteLength
  assert.equal(
    state.append(
      {
        kind: 'contentAppended',
        sessionId: 'session',
        itemId: 'item',
        field: 'output',
        previousRevision: 'one',
        value: descriptor(nextRef, '🙂α', String(length)),
        fragment: 'β',
        trimStartBytes: 2,
        outputDroppedBytes: 2
      },
      21
    ),
    true
  )
  assert.equal(state.text(nextRef, '0', String(length)), expected)
  resolveOld(chunk(original, { total: bytes.length }))
  assert.equal(await oldRead, false)
  assert.equal(state.text(ref, '0', '6'), undefined)
})

test('offscreen or mismatched fragments never invent a missing prefix or resurrect an evicted body', async () => {
  const state = new HistoryTextState('epoch', 'session', async (_session, textRef) =>
    chunk('x'.repeat(600), { textRef, total: 2000 })
  )
  state.descriptor(descriptor(ref, 'x'.repeat(512), '2000'), 10)
  await state.request(ref, { kind: 'head' })
  state.retain([{ textRef: ref, startByte: '0', endByte: '600' }])
  const nextRef = { id: ref.id, revision: 'two' }
  /** @type {Parameters<HistoryTextState['append']>[0]} */
  const update = {
    kind: 'contentAppended',
    sessionId: 'session',
    itemId: 'item',
    field: 'text',
    previousRevision: 'one',
    value: descriptor(nextRef, 'x'.repeat(512), '2003'),
    fragment: 'new',
    trimStartBytes: 0,
    outputDroppedBytes: null
  }
  state.append(update, 20)
  assert.equal(state.text(nextRef, '0', '600'), 'x'.repeat(600))
  assert.equal(state.text(nextRef, '2000', '2003'), undefined)
  state.append(
    { ...update, previousRevision: 'missing', value: descriptor({ id: ref.id, revision: 'three' }, 'fresh', '2003') },
    21
  )
  assert.equal(state.text({ id: ref.id, revision: 'three' }, '0', '600'), undefined)
  state.retain([])
  assert.equal(state.append(update, 22), false)
  assert.equal(state.usage().entries, 0)
})

test('many contiguous fragments coalesce within bounded chunks instead of exhausting entry capacity', async () => {
  const state = new HistoryTextState('epoch', 'session', async () => {
    throw new Error('Unexpected read')
  })
  let current = { id: 'stream', revision: '0' }
  state.descriptor(descriptor(current, '', '0'), 1)
  for (let i = 1; i <= 2500; i++) {
    const next = { id: 'stream', revision: String(i) }
    const text = 'x'.repeat(i * 32)
    state.append(
      {
        kind: 'contentAppended',
        sessionId: 'session',
        itemId: 'item',
        field: 'text',
        previousRevision: current.revision,
        value: descriptor(next, text.slice(0, 512), String(text.length)),
        fragment: 'x'.repeat(32),
        trimStartBytes: 0,
        outputDroppedBytes: null
      },
      i + 1
    )
    current = next
    assert.ok(state.usage().entries <= 3)
  }
  assert.equal(state.text(current, '0', '65536'), 'x'.repeat(65536))
  assert.equal(state.text(current, '65536', '80000'), 'x'.repeat(14464))
})

test('a stream gap fences pending text reads while preserving the validated reading anchor', async () => {
  let resolve
  const pool = new HistoryReadPool()
  const state = new HistoryTextState(
    'epoch',
    'session',
    async (_session, textRef, window) =>
      window.kind === 'head'
        ? new Promise((done) => {
            resolve = done
          })
        : chunk('anchor', { textRef, start: 2048 }),
    () => {},
    new HistoryCacheBudget(),
    pool
  )
  state.descriptor(descriptor(), 10)
  await state.request(ref, { kind: 'around', byteOffset: '2048' })
  const pending = state.request(ref, { kind: 'head' })
  await setImmediate()
  state.suspend()
  assert.equal(state.text(ref, '2048', '2054'), 'anchor')
  assert.equal(pool.usage(), 1)
  await assert.rejects(state.request(ref, { kind: 'head' }), /resynchronization/)
  assert.equal(state.descriptor(descriptor({ id: 'other', revision: 'r' }), 30), false)
  resolve(chunk('stale'))
  assert.equal(await pending, false)
  assert.equal(state.text(ref, '0', '5'), undefined)
  assert.equal(pool.usage(), 0)
  state.reset('new-epoch', 'session')
  assert.equal(state.usage().entries, 0)
  assert.equal(state.descriptor(descriptor(), 40), true)
})

test('queued text reads are cancelled before transport when a view is suspended', async () => {
  const pool = new HistoryReadPool()
  const releases = Array.from({ length: 4 }, () => pool.acquire())
  let starts = 0
  const state = new HistoryTextState(
    'epoch',
    'session',
    async () => {
      starts++
      return chunk('new')
    },
    undefined,
    new HistoryCacheBudget(),
    pool
  )
  state.descriptor(descriptor(), 10)
  const queued = state.request(ref, { kind: 'head' })
  state.suspend()
  assert.equal(await queued, false)
  releases.forEach((release) => release())
  await setImmediate()
  assert.equal(starts, 0)
  assert.equal(pool.usage(), 0)
})

test('transient construction reads do not retain chunks and fence invalid or superseded revisions', async () => {
  const pending = []
  const state = new HistoryTextState('epoch', 'session', () => new Promise((resolve) => pending.push(resolve)))
  state.descriptor(descriptor(), 10)
  const before = state.usage()
  const first = state.readTransient(ref, { kind: 'head' })
  await setImmediate()
  pending.shift()(chunk('valid'))
  assert.equal((await first).text, 'valid')
  assert.deepEqual(state.usage(), before)
  assert.equal(state.text(ref, '0', '5'), undefined)
  const invalid = state.readTransient(ref, { kind: 'head' })
  await setImmediate()
  pending.shift()(chunk('wrong', { epoch: 'other' }))
  await assert.rejects(invalid, /different identity/)
  const delayed = state.readTransient(ref, { kind: 'head' })
  await setImmediate()
  state.descriptor(descriptor({ id: ref.id, revision: 'new' }), 21)
  pending.shift()(chunk('stale'))
  assert.equal(await delayed, undefined)
  assert.equal(state.usage().pending, 0)
  state.reset('epoch', 'session')
})

test('extending a retained raw range preserves exact escaped cost without re-encoding its old body', async (t) => {
  const original = '\uFEFF🙂"\\\n'.repeat(4000)
  const originalBytes = Buffer.byteLength(original)
  const state = new HistoryTextState('epoch', 'session', async () => chunk(original, { total: originalBytes }))
  let previous = ref
  let value = descriptor(ref, '', String(originalBytes))
  state.descriptor(value, 1)
  await state.request(ref, { kind: 'head' })

  // The public encoder also accounts for all new descriptors, headers and fragments.
  const encode = TextEncoder.prototype.encode
  let encodedCharacters = 0
  const counter = t.mock.method(TextEncoder.prototype, 'encode', (input) => {
    encodedCharacters += input?.length ?? 0
    return encode.call(encoder, input)
  })
  let expected = original
  for (let sequence = 2; sequence < 22; sequence++) {
    const fragment = '\t🙂"'
    expected += fragment
    const textRef = { id: ref.id, revision: String(sequence) }
    value = descriptor(textRef, '', String(Buffer.byteLength(expected)))
    state.append(
      {
        kind: 'contentAppended',
        sessionId: 'session',
        itemId: 'item',
        field: 'output',
        previousRevision: previous.revision,
        value,
        fragment,
        trimStartBytes: 0,
        outputDroppedBytes: 0
      },
      sequence
    )
    previous = textRef
  }
  counter.mock.restore()
  assert.ok(encodedCharacters < original.length, 'all 20 appends together encode less than one old body')
  assert.equal(state.text(previous, '0', value.byteLength), expected)
  const charge = [value, ...state.chunks(previous)].reduce(
    (sum, part) => sum + Buffer.byteLength(JSON.stringify(part)),
    0
  )
  assert.equal(state.usage().bytes, charge)
})
