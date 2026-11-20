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
    setup: { workspace: '/workspace' },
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
