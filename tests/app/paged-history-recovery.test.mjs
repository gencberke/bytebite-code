import assert from 'node:assert/strict'
import { test } from 'node:test'
import {
  ScriptedEngine,
  openRealController,
  readError,
  settle,
  turnOverview,
  workItem
} from './scripted-engine-connection.ts'
/** @import { ApprovalRequest, HistoryRequest, TurnStatus } from '../../apps/desktop/src/generated/contracts.ts' */

// Selected history recovering from stream gaps and failed reads, through the real
// controller and source over a scripted engine.

/** A selected Session `s1` whose latest Turn `s1-t3` holds work Items i1 and i2. */
/** @param {{ turns?: number; status?: TurnStatus }} [options] */
async function selected({ turns = 3, status = 'completed' } = {}) {
  const engine = new ScriptedEngine()
  engine.addSession('s1', { turns, status })
  const turnId = `s1-t${turns}`
  engine.items.set(turnId, [workItem('s1', turnId, 'i1', 1), workItem('s1', turnId, 'i2', 2)])
  const f = await openRealController(engine)
  await f.controller.select('s1')
  await settle()
  assert.ok(f.controller.read().timeline, 'the Session history opened')
  return { ...f, engine, turnId }
}

test('a nested reading anchor loads before the frozen history is replaced', async () => {
  const f = await selected()
  let pending
  try {
    const previous = f.controller.read().timeline
    await previous.items(f.turnId, 'all').request({ kind: 'around', anchorId: 'i2' })
    let emptiedWhileDisplayed = false
    const oldItems = previous.items(f.turnId, 'all')
    const unsubscribe = oldItems.subscribe(() => {
      if (f.controller.read().timeline === previous && oldItems.entries().length === 0) emptiedWhileDisplayed = true
    })
    f.controller.setHistoryAnchor(f.turnId, 'i2')
    pending = f.engine.hold('read_turn_items')
    f.controller.reloadHistory()
    await settle()
    assert.equal(
      f.controller.read().timeline,
      previous,
      'validated old window remains until the nested anchor is loaded'
    )
    assert.deepEqual(f.engine.callsOf('read_turn_items').at(-1).args.window, { kind: 'around', anchorId: 'i2' })
    pending.release()
    await settle()
    assert.notEqual(f.controller.read().timeline, previous)
    unsubscribe()
    assert.equal(emptiedWhileDisplayed, false, 'retiring a frozen view never publishes an empty displayed collection')
    assert.ok(f.controller.read().timeline.items(f.turnId, 'all').entry('i2'))
    assert.equal(f.controller.historyReads.usage(), 0)
  } finally {
    pending?.release()
    f.close()
  }
})

test('history-only recovery keeps current controls advancing while its page is delayed', async () => {
  const f = await selected({ turns: 2, status: 'working' })
  const delayed = f.engine.hold((call) => call.name === 'read_session_control' || call.name === 'read_session_history')
  try {
    const previous = f.controller.read().timeline
    const controlReads = f.engine.callsOf('read_session_control').length
    previous.suspend('Forced historical replay overflow')
    await settle()
    assert.equal(f.controller.read().control?.latestTurn.status, 'working')
    /** @type {ApprovalRequest} */
    const request = {
      id: 'r1',
      turnId: f.turnId,
      providerReference: 'native-r1',
      itemId: null,
      title: 'Run command',
      subject: 'pnpm check',
      isCommand: true,
      reason: '',
      scope: '',
      details: '',
      options: [{ id: 'allow', label: 'Allow', detail: '' }],
      status: 'pending',
      selectedOption: null,
      responseSubmitted: false,
      uncertain: false,
      question: null
    }
    /** @type {HistoryRequest} */
    const history = {
      id: 'r1',
      turnId: f.turnId,
      itemId: null,
      position: 1,
      status: 'pending',
      isQuestion: false,
      hasSelectedOption: false,
      responseSubmitted: false,
      uncertain: false,
      title: { preview: 'Run command', complete: true, byteLength: '11', textRef: { id: 'r1-title', revision: 'r1' } },
      subject: {
        preview: 'pnpm check',
        complete: true,
        byteLength: '10',
        textRef: { id: 'r1-subject', revision: 'r1' }
      },
      selectedOptionLabel: null,
      questionCount: 0,
      hasAnswers: false
    }
    f.engine.emit({ kind: 'requestChanged', sessionId: 's1', request, history })
    assert.equal(f.controller.read().control.pendingRequests.length, 1)
    assert.equal(f.controller.read().timeline, previous)
    await f.controller.stop()
    assert.equal(f.controller.read().control.latestTurn.status, 'stopping')
    assert.equal(
      f.engine.callsOf('read_session_control').length,
      controlReads,
      'history-only recovery does not re-read coherent control'
    )
    delayed.release()
    await settle()
    assert.notEqual(f.controller.read().timeline, previous)
    assert.equal(f.controller.read().control.latestTurn.status, 'stopping')
  } finally {
    delayed.release()
    f.close()
  }
})

test('fresh resync snapshot reconciles a missed selected Session removal', async () => {
  const f = await selected({ turns: 5 })
  const older = f.engine.hold((call) => call.name === 'read_session_history' && call.args.window.kind === 'before')
  try {
    f.controller.setDraft('This Session is about to be removed')
    const timeline = f.controller.read().timeline
    const edge = timeline.turns.windows().find((window) => window.hasOlder)
    const late = timeline.turns.request({ kind: 'before', cursor: edge.beforeCursor })
    await settle()
    // The Session is deleted while the stream is broken, so its removal event is never seen.
    f.engine.snapshot = {
      ...f.engine.snapshot,
      sequence: f.engine.snapshot.sequence + 3,
      sessions: f.engine.snapshot.sessions.filter((session) => session.id !== 's1')
    }
    f.engine.turns.delete('s1')
    f.engine.resync()
    assert.equal(f.controller.read().error, undefined, 'an expected reconnect does not become a permanent action error')
    await settle()
    assert.equal(f.controller.read().selected, undefined)
    assert.equal(f.controller.read().control, undefined)
    assert.equal(f.controller.read().timeline, undefined)
    assert.equal(f.controller.composer.readDraft({ kind: 'session', id: 's1' }), undefined)
    assert.equal(f.controller.historyBudget.usage().bytes, 0)
    older.release()
    assert.equal(await late, false)
    assert.equal(f.controller.read().timeline, undefined)
    assert.equal(f.controller.historyBudget.usage().bytes, 0)
  } finally {
    older.release()
    f.close()
  }
})

test('a removed reading anchor falls back to latest surviving history with an explanation', async () => {
  const f = await selected({ turns: 2 })
  try {
    assert.deepEqual(
      f.controller
        .read()
        .timeline.turns.entries()
        .map((turn) => turn.id),
      ['s1-t1', 's1-t2']
    )
    f.controller.setHistoryAnchor('s1-t2')
    // The anchored Turn is gone by the time the connection reads history again.
    f.engine.turns.set('s1', [turnOverview('s1', 's1-t1', 1)])
    f.engine.snapshot = { ...f.engine.snapshot, sequence: f.engine.snapshot.sequence + 1 }
    f.engine.resync()
    await settle()
    assert.equal(f.controller.read().control.latestTurn.id, 's1-t1')
    assert.deepEqual(
      f.controller
        .read()
        .timeline.turns.entries()
        .map((turn) => turn.id),
      ['s1-t1']
    )
    assert.match(f.controller.read().error, /no longer available.*latest/i)
  } finally {
    f.close()
  }
})

test('initial history failure is retryable without leaving the Session', async () => {
  const engine = new ScriptedEngine()
  engine.addSession('s1', { turns: 2 })
  const recover = engine.fail('read_session_history', readError('readUnavailable', 'History is temporarily busy', 's1'))
  const f = await openRealController(engine)
  try {
    await f.controller.select('s1')
    await settle()
    assert.ok(f.controller.read().control, 'controls load independently')
    assert.equal(f.controller.read().timeline, undefined)
    assert.deepEqual(f.controller.read().historyRead, { pending: false, error: 'History is temporarily busy' })
    assert.equal(engine.callsOf('read_session_history').length, 1, 'failure waits for explicit Retry')
    recover()
    f.controller.reloadHistory()
    await settle()
    assert.equal(f.controller.read().selected, 's1')
    assert.ok(f.controller.read().timeline.turns.entries().length)
    assert.equal(f.controller.read().historyRead, undefined)
    assert.deepEqual(
      engine.callsOf('read_session_history').map((call) => call.args.window),
      [{ kind: 'latest' }, { kind: 'latest' }]
    )
  } finally {
    f.close()
  }
})

test('failed nested resync preserves the displayed anchor until Retry succeeds', async () => {
  const f = await selected()
  try {
    const previous = f.controller.read().timeline
    const page = previous.items(f.turnId, 'all')
    await page.request({ kind: 'around', anchorId: 'i2' })
    const entries = page.entries()
    f.controller.setHistoryAnchor(f.turnId, 'i2')
    const recover = f.engine.fail(
      'read_turn_items',
      readError('readUnavailable', 'Nested history is temporarily busy', 's1')
    )
    previous.suspend('History stream needs resynchronization')
    await settle()
    assert.equal(f.controller.read().timeline, previous, 'a failed replacement must not retire the validated display')
    assert.deepEqual(page.entries(), entries)
    assert.deepEqual(f.controller.read().historyRead, { pending: false, error: 'Nested history is temporarily busy' })
    recover()
    f.controller.reloadHistory()
    await settle()
    assert.notEqual(f.controller.read().timeline, previous)
    assert.ok(f.controller.read().timeline.items(f.turnId, 'all').entry('i2'))
    assert.deepEqual(
      f.engine
        .callsOf('read_turn_items')
        .slice(-2)
        .map((call) => call.args.window),
      [
        { kind: 'around', anchorId: 'i2' },
        { kind: 'around', anchorId: 'i2' }
      ]
    )
    assert.equal(f.controller.read().historyRead, undefined)
  } finally {
    f.close()
  }
})
