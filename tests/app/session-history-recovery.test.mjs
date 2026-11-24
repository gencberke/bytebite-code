import assert from 'node:assert/strict'
import { test } from 'node:test'
import { setImmediate } from 'node:timers/promises'
import { SessionController } from '../../apps/desktop/src/app/session-controller.ts'
import { partialWire } from './wire-fixture.ts'
/** @import { HistoryReader } from '../../apps/desktop/src/app-source/history-reader.ts' */
/** @import { HistoryItem, HistoryTextValue, HistoryWindow, Snapshot, TurnOverview } from '../../apps/desktop/src/generated/contracts.ts' */

const epoch = 'epoch-1'
const sessionId = 's1'
const platform = { chooseWorkspace: async () => null }
/** @type {(id: string, preview?: string) => HistoryTextValue} */
const text = (id, preview = id) => ({
  preview,
  complete: true,
  byteLength: String(preview.length),
  textRef: { id, revision: 'r1' }
})
/** @type {(id: string, turnId: string, position: number, changeCount: number) => HistoryItem} */
const item = (id, turnId, position, changeCount) => ({
  id,
  sessionId,
  turnId,
  position,
  kind: 'fileChange',
  completed: true,
  createdAtMs: position,
  text: text(`${id}:text`),
  work: {
    title: text(`${id}:title`),
    status: 'succeeded',
    output: text(`${id}:output`),
    outputDroppedBytes: 0,
    changeCount
  }
})
/** @type {(id: string, position: number) => TurnOverview} */
const turn = (id, position) => ({
  id,
  sessionId,
  position,
  status: 'completed',
  startedAtMs: position,
  settledAtMs: position,
  modelProvider: text(`${id}:provider`),
  modelId: text(`${id}:model`),
  modelEffort: null,
  runtimeMode: text(`${id}:mode`),
  error: null,
  origin: 'user',
  userMessage: { ...item(`${id}-user`, id, 0, 0), kind: 'userMessage', work: null },
  finalAssistantMessage: null,
  itemCount: 2,
  requestCount: 0,
  noticeCount: 0,
  planCount: 0,
  hasUnfinishedContent: false,
  hasUnfinishedMessageContent: false
})
const missing = (entityId, message, session = sessionId) => ({
  code: 'entityNotFound',
  message,
  sessionId: session,
  entityId
})
const gate = () => {
  /** @type {(value?: unknown) => void} */
  let release = () => {}
  const promise = new Promise((resolve) => (release = resolve))
  return { promise, release }
}
const CHUNK = 64 * 1024
const settle = async () => {
  for (let i = 0; i < 20; i++) await setImmediate()
}

/** A selected Session over a scripted engine: Turns t1-t3, t1 holds Items i1 (files f1, f2) and i2. */
async function fixture() {
  let sequence = 1
  const turns = [turn('t1', 1), turn('t2', 2), turn('t3', 3)]
  const world = {
    items: [item('i1', 't1', 1, 2), item('i2', 't1', 2, 0)],
    files: ['f1', 'f2'].map((id, index) => ({
      id,
      position: index + 1,
      path: text(`${id}:path`, `src/${id}.ts`),
      change: text(`${id}:change`, 'modified'),
      diff: text(`${id}:diff`, '@@ -1 +1 @@')
    })),
    /** Fails the next nested reads with this error instead of answering. */
    failure: undefined,
    /** Holds reads of these windows until released. */
    holds: new Map(),
    /** Full ASCII bodies of incomplete text values, by text id. */
    bodies: new Map(),
    reads: []
  }
  const page = (parentId, entries) => ({
    epoch,
    sequence,
    sessionId,
    parentId,
    collectionRevision: null,
    entries,
    beforeCursor: null,
    afterCursor: null,
    hasOlder: false,
    hasNewer: false
  })
  /** @type {(kind: string, window: HistoryWindow) => Promise<void>} */
  const hold = async (kind, window) => {
    world.reads.push({ kind, window })
    await world.holds.get(`${kind}:${window.kind}`)?.promise
  }
  const around = (entries, window, name) => {
    if (window.kind === 'around' && !entries.some((entry) => entry.id === window.anchorId))
      throw missing(window.anchorId, `${name} not found`)
    return entries
  }
  /** @type {HistoryReader} */
  const historyReader = partialWire({
    control: async (id) =>
      partialWire({
        epoch,
        sequence,
        sessionId: id,
        summary: snapshot.sessions[0],
        latestTurn: turns[2],
        runtimePresent: false,
        pendingRequests: []
      }),
    turns: async (_id, window) => {
      await hold('turns', window)
      return page(null, window.kind === 'before' ? [] : turns)
    },
    items: async (_id, turnId, _collection, window) => {
      await hold('items', window)
      if (world.failure) throw world.failure
      return page(
        turnId,
        around(
          world.items.filter((entry) => entry.turnId === turnId),
          window,
          'Item'
        )
      )
    },
    changes: async (_id, itemId, window) => {
      await hold('changes', window)
      if (world.failure) throw world.failure
      return page(itemId, around(world.files, window, 'Change'))
    },
    text: async (_id, textRef, window) => {
      world.reads.push({ kind: 'text', window, id: textRef.id })
      const body = world.bodies.get(textRef.id) ?? ''
      const start = window.kind === 'around' ? Number(window.byteOffset) : 0
      const end = Math.min(body.length, start + CHUNK)
      return {
        epoch,
        sequence,
        sessionId,
        textRef,
        startByte: String(start),
        endByte: String(end),
        totalBytes: String(body.length),
        text: body.slice(start, end),
        beforeCursor: null,
        afterCursor: null,
        hasEarlier: start > 0,
        hasLater: end < body.length
      }
    }
  })
  /** @type {Snapshot} */
  const snapshot = partialWire({
    epoch,
    sequence: 1,
    projects: [],
    sessions: [partialWire({ id: sessionId, queue: { entries: [], paused: false, pauseReason: null } })],
    storage: null,
    runtimeRecoveryError: null,
    providerProfiles: [],
    restartContinuations: [],
    draft: { workspace: '/workspace' },
    providerChecks: []
  })
  let observer
  const source = {
    historyReader,
    commandId: () => 'command',
    submit: async (command) => ({
      commandId: command.commandId,
      sessionId: command.sessionId ?? null,
      projectId: null,
      turnId: null,
      accepted: true,
      error: null
    }),
    connect(next) {
      observer = next
      return { select: async () => {}, close: () => {} }
    }
  }
  const controller = new SessionController(partialWire(source), platform)
  observer.snapshot(snapshot)
  await settle()
  await controller.select(sessionId)
  await settle()
  return {
    controller,
    world,
    turns,
    /** A stream gap followed by its fresh snapshot, as the real connection delivers it. */
    gap: async () => {
      observer.resync()
      observer.snapshot(snapshot)
      await settle()
    },
    /** Enough journaled updates while a read is pending to overflow the bounded replay. */
    overflow: () => {
      for (let i = 0; i < 513; i++)
        observer.event({ sequence: ++sequence, update: { kind: 'turnChanged', sessionId, turn: turns[2] } })
    },
    close: () => controller.close()
  }
}

/** Reads an anchor window on the displayed view, as the reader's scrolling would. */
async function readAnchor(f, itemId, entryId) {
  const view = f.controller.read().timeline
  await view.items('t1', 'all').request({ kind: 'around', anchorId: itemId })
  if (entryId) await view.changes('t1', itemId).request({ kind: 'around', anchorId: entryId })
  f.controller.setHistoryAnchor('t1', itemId, entryId)
  return view
}

test('a removed file anchor resyncs to its surviving Item file list and keeps the old view until ready', async () => {
  const f = await fixture()
  try {
    const previous = await readAnchor(f, 'i1', 'f2')
    f.world.files = f.world.files.filter((file) => file.id !== 'f2')
    f.world.items = f.world.items.map((entry) =>
      entry.id === 'i1' ? { ...entry, work: { ...entry.work, changeCount: 1 } } : entry
    )
    const fallback = gate()
    f.world.holds.set('changes:first', fallback)
    await f.gap()
    assert.equal(f.controller.read().timeline, previous, 'the validated view stays until the file list is read')
    assert.deepEqual(
      f.world.reads.filter((read) => read.kind === 'changes').map((read) => read.window),
      [{ kind: 'around', anchorId: 'f2' }, { kind: 'around', anchorId: 'f2' }, { kind: 'first' }]
    )
    fallback.release()
    await settle()
    const replacement = f.controller.read().timeline
    assert.notEqual(replacement, previous, 'the surviving Item file list replaces the frozen view')
    assert.equal(f.controller.read().historyRead, undefined)
    assert.deepEqual(
      replacement
        .changes('t1', 'i1')
        .entries()
        .map((file) => file.id),
      ['f1']
    )
    assert.deepEqual(f.controller.historyDiagnostics().readingAnchor, {
      turnId: 't1',
      itemId: 'i1',
      entryId: undefined
    })
  } finally {
    f.close()
  }
})

test('a removed Item anchor resyncs to its surviving Turn', async () => {
  const f = await fixture()
  try {
    const previous = await readAnchor(f, 'i2')
    f.world.items = f.world.items.filter((entry) => entry.id !== 'i2')
    await f.gap()
    const replacement = f.controller.read().timeline
    assert.notEqual(replacement, previous, 'the surviving Turn Items replace the frozen view')
    assert.equal(f.controller.read().historyRead, undefined)
    assert.deepEqual(
      replacement
        .items('t1', 'all')
        .entries()
        .map((entry) => entry.id),
      ['i1']
    )
    assert.deepEqual(f.controller.historyDiagnostics().readingAnchor, {
      turnId: 't1',
      itemId: undefined,
      entryId: undefined
    })
  } finally {
    f.close()
  }
})

for (const { name, failure } of [
  {
    name: 'a transient read failure',
    failure: { code: 'readUnavailable', message: 'History is busy', sessionId, entityId: null }
  },
  { name: 'a missing entity of another Session', failure: missing('f2', 'Change not found', 's2') }
])
  test(`${name} keeps the old view with history Retry for the same anchor`, async () => {
    const f = await fixture()
    try {
      const previous = await readAnchor(f, 'i1', 'f2')
      f.world.failure = failure
      await f.gap()
      assert.equal(f.controller.read().timeline, previous)
      assert.deepEqual(f.controller.read().historyRead, { pending: false, error: failure.message })
      f.world.failure = undefined
      f.controller.reloadHistory()
      await settle()
      assert.notEqual(f.controller.read().timeline, previous)
      assert.equal(f.controller.read().historyRead, undefined)
      assert.deepEqual(f.controller.historyDiagnostics().readingAnchor, { turnId: 't1', itemId: 'i1', entryId: 'f2' })
    } finally {
      f.close()
    }
  })

test('each successful replay-overflow recovery restores the allowance', async () => {
  const f = await fixture()
  try {
    for (let round = 1; round <= 3; round++) {
      const current = f.controller.read().timeline
      const older = gate()
      f.world.holds.set('turns:before', older)
      const pending = current.turns.request({ kind: 'before', cursor: 'older' })
      await settle()
      f.overflow()
      older.release()
      await pending
      await settle()
      const replacement = f.controller.read().timeline
      assert.notEqual(replacement, current, `recovery ${round} replaces the overflowed view`)
      assert.equal(replacement.refreshing(), false, `recovery ${round} publishes a live view`)
      assert.equal(f.controller.read().historyRead, undefined)
    }
  } finally {
    f.close()
  }
})

test('consecutive failed recoveries keep the old view and offer history Retry for the same Session', async () => {
  const f = await fixture()
  try {
    const previous = f.controller.read().timeline
    const older = gate()
    const latest = gate()
    f.world.holds.set('turns:before', older)
    f.world.holds.set('turns:latest', latest)
    void previous.turns.request({ kind: 'before', cursor: 'older' })
    await settle()
    // The first overflow starts recovery; each replacement then overflows while it reads.
    for (let i = 0; i < 3; i++) {
      f.overflow()
      await settle()
    }
    assert.equal(f.controller.read().timeline, previous, 'the frozen view stays when the allowance is exhausted')
    assert.equal(f.controller.read().historyRead?.pending, false)
    assert.ok(f.controller.read().historyRead?.error, 'history Retry is offered')
    const reads = f.world.reads.filter((read) => read.kind === 'turns' && read.window.kind === 'latest').length
    f.world.holds.clear()
    older.release()
    latest.release()
    await settle()
    assert.equal(
      f.world.reads.filter((read) => read.kind === 'turns' && read.window.kind === 'latest').length,
      reads,
      'no further automatic recovery'
    )
    f.controller.reloadHistory()
    await settle()
    const replacement = f.controller.read().timeline
    assert.notEqual(replacement, previous)
    assert.equal(replacement.scope.sessionId, sessionId)
    assert.equal(f.controller.read().historyRead, undefined)
  } finally {
    f.close()
  }
})

/** A body that cannot share the 16 MiB history budget with another one of its size. */
const LARGE = 9 * 1024 * 1024
/**
 * A running command in t1 whose output is a large incomplete body.
 * @returns {{ entry: HistoryItem, output: HistoryTextValue, body: string }}
 */
function largeCommand(f, id, position) {
  const body = String.fromCharCode(96 + position).repeat(LARGE)
  const output = {
    preview: body.slice(0, 16),
    complete: false,
    byteLength: String(LARGE),
    textRef: { id: `${id}:output`, revision: 'r1' }
  }
  f.world.bodies.set(output.textRef.id, body)
  return {
    entry: {
      ...item(id, 't1', position, 0),
      kind: 'commandExecution',
      completed: false,
      work: { ...item(id, 't1', position, 0).work, status: 'running', output }
    },
    output,
    body
  }
}
/** Opens a body on a view as a mounted output does, and waits for its first settled snapshot. */
async function open(view, value, itemId) {
  const lease = view.ordinaryText.acquire(value, view.items('t1', 'all').sequenceFor(itemId) ?? 0)
  for (let i = 0; i < 200 && lease.read().pending; i++) await setImmediate()
  return lease
}
/** t1 settles during a stream gap; its Items complete with unchanged output revisions. */
async function settleAcrossGap(f) {
  f.turns[0] = { ...f.turns[0], status: 'completed' }
  f.world.items = f.world.items.map((entry) => ({
    ...entry,
    completed: true,
    work: entry.work && { ...entry.work, status: 'succeeded' }
  }))
  await f.gap()
}

test('an open output whose Turn folds across a gap releases its budget for another large output', async () => {
  const f = await fixture()
  try {
    f.turns[0] = { ...f.turns[0], status: 'working' }
    const folded = largeCommand(f, 'i1', 1)
    const next = largeCommand(f, 'i2', 2)
    f.world.items = [folded.entry, next.entry]
    const previous = await readAnchor(f, 'i1')
    const before = await open(previous, folded.output, 'i1')
    assert.equal(before.read().text, folded.body)
    await settleAcrossGap(f)
    const replacement = f.controller.read().timeline
    assert.notEqual(replacement, previous, 'the settled Turn replaces the frozen view')
    // The frozen view's output unmounts; the folded Turn mounts no output in its place.
    before.close()
    await settle()
    // The controller releases unclaimed bodies on a timer set when it published the
    // replacement; a timer set now runs after it (setImmediate turns can all finish
    // before that timer is due, which made this test pass or fail by chance).
    await new Promise((resolve) => setTimeout(resolve))
    const lease = await open(replacement, next.output, 'i2')
    assert.equal(lease.read().error, undefined)
    assert.equal(lease.read().text, next.body, 'another large output opens within the same budget')
    assert.deepEqual(f.controller.historyDiagnostics().readingAnchor, {
      turnId: 't1',
      itemId: 'i1',
      entryId: undefined
    })
    lease.close()
  } finally {
    f.close()
  }
})

test('an output still open across a gap keeps its transferred body without a reread', async () => {
  const f = await fixture()
  try {
    const kept = largeCommand(f, 'i1', 1)
    f.world.items = [kept.entry]
    const previous = await readAnchor(f, 'i1')
    const before = await open(previous, kept.output, 'i1')
    const charged = f.controller.historyDiagnostics().bytes
    /** @type {any} */
    let mounted
    // The output stays mounted: its effect claims the body on the published replacement.
    const stop = f.controller.subscribe(() => {
      const view = f.controller.read().timeline
      if (mounted || view === previous) return
      queueMicrotask(() => {
        mounted = view.ordinaryText.acquire(kept.output, view.items('t1', 'all').sequenceFor('i1') ?? 0)
        before.close()
      })
    })
    const reads = f.world.reads.filter((read) => read.kind === 'text').length
    await settleAcrossGap(f)
    await settle()
    stop()
    assert.ok(mounted, 'the replacement is published')
    assert.equal(mounted.read().pending, false)
    assert.equal(mounted.read().text, kept.body)
    assert.equal(f.world.reads.filter((read) => read.kind === 'text').length, reads, 'the body is not read again')
    assert.ok(f.controller.historyDiagnostics().bytes >= LARGE, 'the open output keeps its charge')
    assert.ok(f.controller.historyDiagnostics().bytes <= charged + 64 * 1024)
    assert.deepEqual(f.controller.historyDiagnostics().readingAnchor, {
      turnId: 't1',
      itemId: 'i1',
      entryId: undefined
    })
    mounted.close()
  } finally {
    f.close()
  }
})
