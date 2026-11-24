import assert from 'node:assert/strict'
import { test } from 'node:test'
import { setImmediate } from 'node:timers/promises'
import { HistoryReadScope, HistoryPageState } from '../../apps/desktop/src/app/history-page-state.ts'
import { HistoryCacheBudget, HistoryReadPool } from '../../apps/desktop/src/app/history-cache-budget.ts'
import { partialWire } from './wire-fixture.ts'
/** @import { HistoryWindow } from '../../apps/desktop/src/generated/contracts.ts' */

const item = (id, position, text = id) => ({ id, position, turnId: 'turn', sessionId: 'session', text })
const page = (entries, sequence = 10, extra = {}) => ({
  epoch: 'epoch',
  sessionId: 'session',
  parentId: 'turn',
  sequence,
  entries,
  collectionRevision: null,
  beforeCursor: entries.length ? 'before' : null,
  afterCursor: entries.length ? 'after' : null,
  hasOlder: false,
  hasNewer: false,
  ...extra
})
const project = (update) => (update.kind === 'itemChanged' && update.item.turnId === 'turn' ? update.item : undefined)
const event = (scope, value, sequence) =>
  scope.event(sequence, { kind: 'itemChanged', sessionId: 'session', item: value })
function setup() {
  const pending = []
  let invalidations = 0
  const scope = new HistoryReadScope(
    'epoch',
    'session',
    () => invalidations++,
    new HistoryCacheBudget(),
    new HistoryReadPool()
  )
  const state = new HistoryPageState(
    scope,
    'turn',
    (window) => new Promise((resolve, reject) => pending.push({ window, resolve, reject })),
    project
  )
  return { scope, state, pending, invalidations: () => invalidations }
}

test('page-local fences retain newer resident data and replay updates for previously unloaded rows', async () => {
  const { scope, state, pending } = setup()
  const initial = state.request({ kind: 'latest' })
  await setImmediate()
  pending.shift().resolve(page([item('b', 2)], 100))
  await initial
  const older = state.request({ kind: 'before', cursor: 'before' })
  await setImmediate()
  event(scope, item('b', 2, 'new b'), 105)
  event(scope, item('a', 1, 'new a'), 104)
  pending.shift().resolve(page([item('a', 1, 'old a'), item('b', 2, 'old b')], 103))
  assert.equal(await older, true)
  assert.deepEqual(
    state.entries().map((row) => row.text),
    ['new a', 'new b']
  )
  assert.equal(scope.usage().replayEvents, 0)
})

test('eviction, reset and deletion fence late reads without restoring released rows', async () => {
  for (const action of ['evict', 'reset', 'delete']) {
    const { scope, state, pending, invalidations } = setup()
    const read = state.request({ kind: 'latest' })
    await setImmediate()
    if (action === 'evict') state.retain([])
    if (action === 'reset') scope.invalidate()
    if (action === 'delete') scope.event(12, { kind: 'sessionRemoved', sessionId: 'session' })
    pending.shift().resolve(page([item('a', 1)]))
    assert.equal(await read, false)
    assert.deepEqual(state.entries(), [])
    assert.equal(invalidations(), action === 'delete' ? 1 : 0)
  }
})

test('new work beyond the displayed page marks its edge without accumulating offscreen rows', async () => {
  const { scope, state, pending } = setup()
  const read = state.request({ kind: 'latest' })
  await setImmediate()
  event(scope, item('new', 4), 12)
  pending.shift().resolve(page([item('a', 1), item('b', 2), item('c', 3)]))
  await read
  assert.deepEqual(
    state.entries().map((row) => row.id),
    ['a', 'b', 'c']
  )
  assert.equal(state.windows()[0].hasNewer, true)
  state.retain(['b', 'c'])
  assert.equal(state.windows().length, 0, 'a partially evicted page cannot supply a cursor that skips missing rows')
})

test('replaced collections discard old rows and invalidate pending reads from the previous revision', async () => {
  const { state, pending } = setup()
  const initial = state.request({ kind: 'first' })
  await setImmediate()
  pending.shift().resolve(page([item('old', 0)], 10, { collectionRevision: 'r1' }))
  await initial
  const delayed = state.request({ kind: 'after', cursor: 'old' })
  const replacement = state.request({ kind: 'first' })
  await setImmediate()
  const old = pending.shift()
  pending.shift().resolve(page([item('new', 0)], 12, { collectionRevision: 'r2' }))
  assert.equal(await replacement, true)
  old.resolve(page([item('stale', 1)], 11, { collectionRevision: 'r1' }))
  assert.equal(await delayed, false)
  assert.deepEqual(
    state.entries().map((row) => row.id),
    ['new']
  )
})

test('replay overflow invalidates all pending pages with a bounded journal', async () => {
  const { scope, state, pending, invalidations } = setup()
  const read = state.request({ kind: 'latest' })
  await setImmediate()
  for (let index = 0; index < 513; index++) event(scope, item(String(index), index), index + 20)
  assert.equal(invalidations(), 1)
  assert.ok(scope.usage().replayEvents <= 512)
  assert.ok(scope.usage().replayBytes <= 2 * 1024 * 1024)
  pending.shift().resolve(page([item('a', 1)]))
  assert.equal(await read, false)
  assert.deepEqual(state.entries(), [])
  assert.equal(scope.reads.usage(), 0)
})

test('failure and wrong identities preserve valid data; pending reads coalesce', async () => {
  const { state, pending } = setup()
  const initial = state.request({ kind: 'latest' })
  assert.equal(state.request({ kind: 'latest' }), initial)
  await setImmediate()
  pending.shift().resolve(page([item('a', 1)]))
  await initial
  const wrong = state.request({ kind: 'before', cursor: 'before' })
  await setImmediate()
  pending.shift().resolve(page([item('bad', 0)], 12, { sessionId: 'other' }))
  await assert.rejects(wrong, /different identity/)
  assert.deepEqual(
    state.entries().map((row) => row.id),
    ['a']
  )
  const failed = state.request({ kind: 'before', cursor: 'before' })
  await setImmediate()
  pending.shift().reject(new Error('read failed'))
  await assert.rejects(failed, /read failed/)
  assert.deepEqual(
    state.entries().map((row) => row.id),
    ['a']
  )
  state.close()
})

test('retired selections keep their read slots until settlement and invalidated scopes stop merging', async () => {
  const budget = new HistoryCacheBudget()
  const reads = new HistoryReadPool()
  const old = new HistoryReadScope('epoch', 'session', () => {}, budget, reads)
  const tickets = Array.from({ length: 4 }, () => old.begin())
  old.invalidate()
  const fresh = new HistoryReadScope('epoch', 'next-session', () => {}, budget, reads)
  assert.throws(() => fresh.begin(), /Too many pending/)
  assert.throws(() => old.begin(), /requires resynchronization/)
  let applied = 0
  old.subscribe(() => applied++)
  event(old, item('late', 2), 100)
  assert.equal(applied, 0)
  tickets.forEach((ticket) => ticket.release())
  const next = fresh.begin()
  assert.equal(reads.usage(), 1)
  next.release()
  assert.equal(reads.usage(), 0)
})

test('full actionable questions do not enter the historical replay journal', () => {
  const { scope } = setup()
  const ticket = scope.begin()
  scope.event(
    20,
    partialWire({
      kind: 'requestChanged',
      sessionId: 'session',
      request: { subject: 'x'.repeat(3 * 1024 * 1024) },
      history: { id: 'request', position: 0, turnId: 'turn' }
    })
  )
  assert.equal(scope.usage().replayEvents, 1)
  assert.ok(scope.usage().replayBytes < 1024)
  assert.equal(/** @type {{ request: unknown }} */ (scope.later(ticket, 10)[0].update).request, null)
  ticket.release()
})

test('retaining the same viewport does not starve a pending older page', async () => {
  const { state, pending } = setup()
  const initial = state.request({ kind: 'latest' })
  await setImmediate()
  pending.shift().resolve(page([item('anchor', 2)]))
  await initial
  const older = state.request({ kind: 'before', cursor: 'before' })
  await setImmediate()
  state.retain(['anchor'])
  pending.shift().resolve(page([item('older', 1)], 12))
  assert.equal(await older, true)
  assert.deepEqual(
    state.entries().map((entry) => entry.id),
    ['older', 'anchor']
  )
})

test('an empty read uses no cache budget, even when a newer row arrives during the read', async () => {
  const { scope, state, pending } = setup()
  const initial = state.request({ kind: 'first' })
  await setImmediate()
  event(scope, item('new', 0), 12)
  pending.shift().resolve(page([], 10))
  assert.equal(await initial, true)
  assert.deepEqual(scope.budget.usage(), { bytes: 0, entries: 0 })
  assert.deepEqual(state.windows(), [])
  assert.equal(state.loaded(), true)
  assert.equal(state.hasNewerThanEmpty(), true)
  assert.deepEqual(state.entries(), [])
})

test('a few large live fragments overflow the byte replay bound before its event bound', async () => {
  const { scope, state, pending, invalidations } = setup()
  const read = state.request({ kind: 'latest' })
  await setImmediate()
  let sent = 0
  while (!invalidations() && sent < 40) {
    scope.event(101 + sent, {
      kind: 'contentAppended',
      sessionId: 'session',
      itemId: 'offscreen',
      field: 'text',
      previousRevision: String(sent),
      trimStartBytes: 0,
      outputDroppedBytes: null,
      fragment: '😺'.repeat(16 * 1024),
      value: {
        preview: '😺'.repeat(128),
        complete: false,
        byteLength: String((sent + 1) * 65536),
        textRef: { id: 'body', revision: String(sent + 1) }
      }
    })
    sent++
  }
  assert.equal(invalidations(), 1)
  assert.ok(sent < 40)
  assert.ok(scope.usage().replayBytes <= 2 * 1024 * 1024)
  pending.shift().resolve(page([item('a', 1)]))
  assert.equal(await read, false)
  assert.deepEqual(state.entries(), [])
  assert.equal(scope.reads.usage(), 0)
})

test('oversized Turn and nested responses preserve the valid window and release read slots', async () => {
  for (const [parentId, window, entries] of /** @type {[string | null, HistoryWindow, unknown[]][]} */ ([
    [null, { kind: 'latest' }, Array.from({ length: 4 }, (_, i) => item(String(i), i))],
    [null, { kind: 'before', cursor: 'before' }, [item('a', 1), item('b', 2)]],
    [null, { kind: 'after', cursor: 'after' }, [item('a', 1), item('b', 2)]],
    ['turn', { kind: 'first' }, Array.from({ length: 101 }, (_, i) => item(String(i), i))],
    ['turn', { kind: 'first' }, [item('large', 1, '😺'.repeat(65536))]]
  ])) {
    const pending = []
    const scope = new HistoryReadScope('epoch', 'session', () => {}, new HistoryCacheBudget(), new HistoryReadPool())
    const state = new HistoryPageState(scope, parentId, () => new Promise((resolve) => pending.push(resolve)), project)
    const first = state.request({ kind: 'latest' })
    await setImmediate()
    pending.shift()(page([item('valid', 10)], 100, { parentId }))
    await first
    const over = state.request(window)
    await setImmediate()
    pending.shift()(page(entries, 101, { parentId }))
    await assert.rejects(over, /wire budget/)
    assert.deepEqual(
      state.entries().map((entry) => entry.id),
      ['valid']
    )
    assert.equal(scope.reads.usage(), 0)
    state.close()
  }
})

test('resident snapshots are stable, subscribable and expose per-row sequence fences', async () => {
  const { state, pending, scope } = setup()
  const before = state.entries()
  assert.equal(state.entries(), before)
  let notifications = 0
  const unsubscribe = state.subscribe(() => notifications++)
  const read = state.request({ kind: 'first' })
  await setImmediate()
  pending.shift().resolve(page([item('one', 1)], 10))
  await read
  const loaded = state.entries()
  assert.notEqual(loaded, before)
  assert.equal(state.entries(), loaded)
  assert.equal(state.entry('one'), loaded[0])
  assert.equal(state.sequenceFor('one'), 10)
  event(scope, item('one', 1, 'updated'), 11)
  assert.equal(state.entry('one').text, 'updated')
  assert.equal(state.sequenceFor('one'), 11)
  assert.notEqual(state.entries(), loaded)
  assert.equal(notifications, 2)
  unsubscribe()
  state.close()
})

test('queued page reads cancel on eviction and scope retirement without starting transport', async () => {
  const reads = new HistoryReadPool(),
    budget = new HistoryCacheBudget()
  const releases = Array.from({ length: 4 }, () => reads.acquire())
  const scope = new HistoryReadScope('epoch', 'session', () => {}, budget, reads)
  let starts = 0
  const state = new HistoryPageState(
    scope,
    'turn',
    async () => {
      starts++
      return page([])
    },
    () => undefined
  )
  const evicted = state.request({ kind: 'first' })
  state.retain([])
  assert.equal(await evicted, false)
  const retired = state.request({ kind: 'latest' })
  scope.invalidate()
  assert.equal(await retired, false)
  releases.forEach((release) => release())
  await setImmediate()
  assert.equal(starts, 0)
  assert.equal(reads.usage(), 0)
  state.close()
})

test('pool bounds and promptly removes cancelled queued work', async () => {
  const pool = new HistoryReadPool()
  const releases = Array.from({ length: 4 }, () => pool.acquire())
  const controllers = Array.from({ length: 64 }, () => new AbortController())
  const waiting = controllers.map((controller) => pool.wait(controller.signal))
  await assert.rejects(pool.wait(new AbortController().signal), /Too many queued/)
  controllers.forEach((controller) => controller.abort())
  assert.ok((await Promise.all(waiting)).every((ticket) => ticket === undefined))
  const fresh = pool.wait(new AbortController().signal)
  releases[0]()
  const ticket = await fresh
  assert.ok(ticket)
  ticket()
  releases.slice(1).forEach((release) => release())
  assert.equal(pool.usage(), 0)
})

test('refresh keeps rows, fences superseded reads and removes missing rows from the same revision', async () => {
  const { scope, state, pending } = setup()
  const initial = state.request({ kind: 'first' })
  await setImmediate()
  pending.shift().resolve(page([item('a', 0), item('b', 1)], 10))
  await initial
  const older = state.refresh({ kind: 'first' }, 11)
  await setImmediate()
  const oldResponse = pending.shift()
  const latest = state.refresh({ kind: 'first' }, 12)
  await setImmediate()
  assert.equal(scope.reads.usage(), 2)
  assert.deepEqual(
    state.entries().map((entry) => entry.id),
    ['a', 'b']
  )
  pending.shift().resolve(page([item('a', 0, 'new')], 12))
  assert.equal(await latest, true)
  assert.deepEqual(
    state.entries().map((entry) => entry.text),
    ['new']
  )
  assert.equal(scope.reads.usage(), 1)
  oldResponse.resolve(page([item('a', 0, 'old'), item('b', 1)], 11))
  assert.equal(await older, false)
  assert.equal(scope.reads.usage(), 0)
  assert.deepEqual(
    state.entries().map((entry) => entry.text),
    ['new']
  )
  state.close()
})

test('refresh rejects a response older than the triggering update and can retry', async () => {
  const { state, pending } = setup()
  const initial = state.request({ kind: 'first' })
  await setImmediate()
  pending.shift().resolve(page([item('a', 0, 'old')], 10))
  await initial
  const stale = state.refresh({ kind: 'first' }, 12)
  await setImmediate()
  pending.shift().resolve(page([item('a', 0, 'stale')], 11))
  assert.equal(await stale, false)
  assert.match(state.refreshing().error, /not up to date/)
  assert.equal(state.entries()[0].text, 'old')
  const retry = state.retryRefresh()
  await setImmediate()
  pending.shift().resolve(page([item('a', 0, 'new')], 12))
  assert.equal(await retry, true)
  assert.equal(state.entries()[0].text, 'new')
  state.close()
})

test('refresh anchors on the visible third window and fences delayed older revisions', async () => {
  const { state, pending } = setup()
  for (const [window, rows] of /** @type {[HistoryWindow, unknown[]][]} */ ([
    [{ kind: 'first' }, [item('a', 0), item('b', 1)]],
    [{ kind: 'after', cursor: 'one' }, [item('c', 2), item('d', 3)]],
    [{ kind: 'after', cursor: 'two' }, [item('e', 4), item('f', 5)]]
  ])) {
    const read = state.request(window)
    await setImmediate()
    pending.shift().resolve(page(rows, 10, { collectionRevision: 'r0' }))
    await read
  }
  state.setVisibleAnchor('f')
  const older = state.refreshVisible(11)
  await setImmediate()
  const delayed = pending.shift()
  assert.deepEqual(delayed.window, { kind: 'around', anchorId: 'f' })
  const newer = state.refreshVisible(12)
  await setImmediate()
  const newest = pending.shift()
  assert.deepEqual(newest.window, { kind: 'around', anchorId: 'f' })
  newest.resolve(page([item('f', 5, 'new'), item('g', 6)], 12, { collectionRevision: 'r2' }))
  assert.equal(await newer, true)
  assert.equal(state.entry('f').text, 'new')
  assert.equal(state.entry('a'), undefined)
  delayed.resolve(page([item('f', 5, 'stale')], 11, { collectionRevision: 'r1' }))
  assert.equal(await older, false)
  assert.equal(state.entry('f').text, 'new')
  state.close()
})

test('a removed visible anchor falls back only on a matching typed not-found', async () => {
  const { state, pending } = setup()
  const initial = state.request({ kind: 'first' })
  await setImmediate()
  pending.shift().resolve(page([item('a', 0), item('b', 1)], 10, { collectionRevision: 'r0' }))
  await initial
  state.setVisibleAnchor('b')
  const refresh = state.refreshVisible(11)
  await setImmediate()
  const around = pending.shift()
  assert.deepEqual(around.window, { kind: 'around', anchorId: 'b' })
  around.reject({ code: 'entityNotFound', sessionId: 'session', entityId: 'b', message: 'removed' })
  await setImmediate()
  const fallback = pending.shift()
  assert.deepEqual(fallback.window, { kind: 'first' })
  assert.ok(state.entry('b'), 'previous rows remain until the replacement is available')
  fallback.resolve(page([item('a', 0, 'new')], 11, { collectionRevision: 'r1' }))
  assert.equal(await refresh, true)
  assert.equal(state.entry('b'), undefined)
  assert.equal(state.entry('a').text, 'new')
  state.setVisibleAnchor('a')
  const unrelated = state.refreshVisible(12)
  await setImmediate()
  pending.shift().reject({ code: 'entityNotFound', sessionId: 'session', entityId: 'other', message: 'item missing' })
  assert.equal(await unrelated, false)
  assert.match(state.refreshing().error, /item missing/)
  assert.equal(pending.length, 0, 'unrelated failures must not fall back')
  assert.equal(state.entry('a').text, 'new')
  state.close()
})

test('moving the visible anchor during a refresh fences the prior read', async () => {
  const { state, pending } = setup()
  const initial = state.request({ kind: 'first' })
  await setImmediate()
  pending.shift().resolve(page([item('a', 0), item('b', 1)], 10, { collectionRevision: 'r0' }))
  await initial
  state.setVisibleAnchor('a')
  const previous = state.refreshVisible(11)
  await setImmediate()
  const old = pending.shift()
  state.setVisibleAnchor('b')
  await setImmediate()
  const current = pending.shift()
  assert.deepEqual(current.window, { kind: 'around', anchorId: 'b' })
  current.resolve(page([item('b', 1, 'new')], 11, { collectionRevision: 'r1' }))
  await setImmediate()
  old.resolve(page([item('a', 0, 'stale')], 11, { collectionRevision: 'r1' }))
  assert.equal(await previous, false)
  assert.equal(state.entry('b').text, 'new')
  state.close()
})

test('transient empty viewport while a revision is pending cannot discard the last visible file anchor', async () => {
  const { state, pending } = setup()
  const initial = state.request({ kind: 'after', cursor: 'page-two' })
  await setImmediate()
  pending.shift().resolve(page([item('file-180', 180), item('file-181', 181)], 10, { collectionRevision: 'r0' }))
  await initial
  state.setVisibleAnchor('file-180')
  state.setVisibleAnchor(undefined)
  const first = state.refreshVisible(11)
  await setImmediate()
  const delayed = pending.shift()
  assert.deepEqual(delayed.window, { kind: 'around', anchorId: 'file-180' })
  state.setVisibleAnchor(undefined)
  const second = state.refreshVisible(12)
  await setImmediate()
  const newer = pending.shift()
  assert.deepEqual(newer.window, { kind: 'around', anchorId: 'file-180' })
  newer.resolve(page([item('file-180', 180, 'revision 2')], 12, { collectionRevision: 'r2' }))
  assert.equal(await second, true)
  delayed.resolve(page([item('file-180', 180, 'revision 1')], 11, { collectionRevision: 'r1' }))
  assert.equal(await first, false)
  assert.equal(state.entry('file-180').text, 'revision 2')
  state.close()
})

test('passive layout observations cannot move an active reader anchor, but actual movement can', async () => {
  const { state, pending } = setup()
  const initial = state.request({ kind: 'first' })
  await setImmediate()
  pending.shift().resolve(page([item('file-180', 180), item('file-181', 181)], 10, { collectionRevision: 'r0' }))
  await initial
  state.setVisibleAnchor('file-180')
  const first = state.refreshVisible(11)
  await setImmediate()
  const delayed = pending.shift()
  state.setVisibleAnchor('file-181', true)
  await setImmediate()
  assert.equal(pending.length, 0, 'layout settling cannot supersede the reader')
  state.setVisibleAnchor('file-181')
  await setImmediate()
  const moved = pending.shift()
  assert.deepEqual(moved.window, { kind: 'around', anchorId: 'file-181' })
  moved.resolve(page([item('file-181', 181, 'new')], 11, { collectionRevision: 'r1' }))
  await setImmediate()
  delayed.resolve(page([item('file-180', 180, 'old')], 11, { collectionRevision: 'r1' }))
  assert.equal(await first, false)
  assert.equal(state.entry('file-181').text, 'new')
  state.close()
})
