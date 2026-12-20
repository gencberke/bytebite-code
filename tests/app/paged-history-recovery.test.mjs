import assert from 'node:assert/strict'
import { test } from 'node:test'
import { HISTORY_CACHE_ENTRIES } from '../../apps/desktop/src/app/history-cache-budget.ts'
import {
  ScriptedEngine,
  openRealController,
  readError,
  settle,
  textValue,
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

/** @param {ScriptedEngine} engine @param {string} id */
function missArchive(engine, id) {
  const row = engine.snapshot.sessions.find((session) => session.id === id)
  assert.ok(row)
  engine.archived.set(id, { ...row, archive: { archivedAtMs: 123, reason: 'manual' } })
  engine.snapshot = {
    ...engine.snapshot,
    sequence: engine.snapshot.sequence + 3,
    sessions: engine.snapshot.sessions.filter((session) => session !== row)
  }
}

for (const unreadable of [false, true]) {
  test(`a missed archive keeps the unsent draft through restore${unreadable ? ' when control is unavailable' : ''}`, async () => {
    const f = await selected()
    try {
      const draft = 'Keep this message for later'
      f.controller.setDraft(draft)
      missArchive(f.engine, 's1')
      const recover = unreadable
        ? f.engine.fail('read_session_control', readError('readUnavailable', 'Busy', 's1'))
        : undefined
      f.engine.resync()
      await settle()
      assert.equal(f.controller.read().selected, undefined)
      assert.equal(f.controller.read().timeline, undefined)
      assert.notEqual(f.controller.composer.readDraft(), draft, 'the new session has its own draft')
      recover?.()
      assert.equal((await f.source.sessionArchive.restore('s1')).accepted, true)
      await f.controller.select('s1')
      await settle()
      assert.equal(f.controller.read().selected, 's1')
      assert.equal(f.controller.composer.readDraft(), draft)
    } finally {
      f.close()
    }
  })
}

for (const gap of [false, true]) {
  test(`an archived middle selection cannot win when the last is refused${gap ? ' across a gap' : ''}`, async () => {
    const f = await selected()
    const held = f.engine.hold(
      ({ name, args }) =>
        name === 'dispatch' && args.command.kind === 'selectSession' && args.command.sessionId === 's2'
    )
    try {
      for (const id of ['s2', 's3', 's4']) f.engine.emit({ kind: 'sessionChanged', session: f.engine.addSession(id) })
      f.engine.decide = (command) =>
        command.kind === 'selectSession' && command.sessionId === 's4' ? 'Refused last choice' : undefined
      const first = f.controller.select('s2')
      await settle()
      const middle = f.controller.select('s3')
      const last = f.controller.select('s4')
      if (gap) {
        missArchive(f.engine, 's3')
        f.engine.resync()
        await settle()
      } else assert.equal((await f.source.sessionArchive.archive('s3')).accepted, true)
      held.release()
      await Promise.all([first, middle, last])
      await settle()
      assert.equal(f.controller.read().error, 'Refused last choice')
      assert.equal(f.controller.read().selected, 's2')
      assert.equal(f.controller.read().timeline.scope.sessionId, 's2')
    } finally {
      held.release()
      f.close()
    }
  })
}

for (const reconnectBeforeRefusal of [false, true]) {
  test(`a refused selection keeps an explicitly opened archive when reconnect finishes ${reconnectBeforeRefusal ? 'before' : 'after'} the refusal`, async () => {
    const f = await selected()
    const held = f.engine.hold(
      ({ name, args }) =>
        name === 'dispatch' && args.command.kind === 'selectSession' && args.command.sessionId === 's2'
    )
    try {
      f.engine.emit({ kind: 'sessionChanged', session: f.engine.addSession('s2') })
      const draft = 'Keep the archived Session draft'
      f.controller.setDraft(draft)
      assert.equal((await f.source.sessionArchive.archive('s1')).accepted, true)
      await f.controller.openArchived('s1')
      await settle()
      const previous = f.controller.read().timeline
      assert.equal(previous.scope.sessionId, 's1')
      assert.ok(f.controller.read().control.summary.archive)

      const refusal = 'Selection temporarily unavailable'
      f.engine.decide = (command) =>
        command.kind === 'selectSession' && command.sessionId === 's2' ? refusal : undefined
      const selecting = f.controller.select('s2')
      await settle()
      assert.equal(f.controller.read().selectionPending, true)

      if (reconnectBeforeRefusal) {
        f.engine.resync()
        await settle()
        assert.equal(f.controller.read().selected, 's1', 'the still-open archive survives a gap during selection')
      }
      held.release()
      await selecting
      assert.equal(f.controller.read().error, refusal)
      if (!reconnectBeforeRefusal) f.engine.resync()
      await settle()

      const state = f.controller.read()
      assert.equal(state.selected, 's1')
      assert.ok(state.control.summary.archive)
      assert.equal(state.timeline.scope.sessionId, 's1')
      assert.notEqual(state.timeline, previous, 'the archive history was read again after reconnect')
      assert.equal(f.controller.composer.readDraft(), draft)
    } finally {
      held.release()
      f.close()
    }
  })
}

test('an archive membership update while its Open receipt is pending does not abandon the open', async () => {
  const f = await selected()
  try {
    assert.equal((await f.source.sessionArchive.archive('s1')).accepted, true)
    const held = f.engine.hold(({ name, args }) => name === 'dispatch' && args.command.kind === 'selectSession')
    try {
      const opening = f.controller.openArchived('s1')
      await settle()
      assert.equal(f.controller.read().selectionPending, true)
      // A read-state update for an archived Session is still published as archive membership.
      f.engine.emit({ kind: 'sessionArchived', sessionId: 's1' })
      held.release()
      await opening
      await settle()
      assert.equal(f.controller.read().selected, 's1')
      assert.ok(f.controller.read().control.summary.archive)
    } finally {
      held.release()
    }
  } finally {
    f.close()
  }
})

for (const deleted of [true, false]) {
  test(
    deleted
      ? 'a missed deletion closes the explicitly opened archive and forgets its draft'
      : 'an unavailable archive read keeps the open Session and its draft',
    async () => {
      const f = await selected()
      try {
        const draft = 'Keep until deletion is confirmed'
        f.controller.setDraft(draft)
        assert.equal((await f.source.sessionArchive.archive('s1')).accepted, true)
        await f.controller.openArchived('s1')
        await settle()

        if (deleted) {
          // The delete landed while disconnected, so there is no removal event.
          f.engine.archived.delete('s1')
          f.engine.turns.delete('s1')
          f.engine.snapshot = { ...f.engine.snapshot, sequence: f.engine.snapshot.sequence + 1 }
        }
        const unavailable = readError('readUnavailable', 'History temporarily unavailable', 's1')
        const recover = deleted ? undefined : f.engine.fail('read_session_control', unavailable)
        try {
          f.engine.resync()
          await settle()
          assert.equal(f.controller.read().selected, deleted ? undefined : 's1')
          assert.equal(f.controller.composer.readDraft({ kind: 'session', id: 's1' }), deleted ? undefined : draft)
          if (deleted) assert.equal(f.controller.read().timeline, undefined)
        } finally {
          recover?.()
        }
      } finally {
        f.close()
      }
    }
  )
}

test('a delayed missing-session answer cannot clear a draft after a new epoch', async () => {
  const f = await selected()
  const held = f.engine.hold('read_session_control')
  try {
    f.controller.setDraft('Kept for later')
    const initial = f.engine.snapshot
    f.engine.snapshot = { ...initial, sequence: initial.sequence + 2, sessions: [] }
    f.engine.resync()
    await settle()
    assert.equal(f.controller.read().selected, undefined)
    assert.equal(f.controller.historyReads.usage(), 1)
    f.engine.snapshot = { ...initial, epoch: 'another-engine', sequence: 1 }
    f.engine.resync()
    await settle()
    held.release()
    await settle()
    assert.equal(f.controller.historyReads.usage(), 0)
    assert.equal(f.controller.composer.readDraft({ kind: 'session', id: 's1' }), 'Kept for later')
  } finally {
    held.release()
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

test('Retry opens an empty Session without retaining a history window', async () => {
  const engine = new ScriptedEngine()
  engine.addSession('s1', { turns: 0 })
  const recover = engine.fail('read_session_history', readError('readUnavailable', 'History is temporarily busy', 's1'))
  const f = await openRealController(engine)
  try {
    await f.controller.select('s1')
    await settle()
    assert.equal(f.controller.read().historyRead?.error, 'History is temporarily busy')
    recover()
    f.controller.reloadHistory()
    await settle()
    const state = f.controller.read()
    assert.equal(state.selected, 's1')
    assert.equal(state.historyRead, undefined)
    assert.deepEqual(state.timeline.turns.entries(), [])
    assert.deepEqual(state.timeline.turns.windows(), [])
    assert.equal(engine.callsOf('read_session_history').length, 2)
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

test('a question receipt reading anchor loads before the frozen history is replaced', async () => {
  const f = await selected()
  const requestId = 'question-receipt'
  const answerId = 'answer-150'
  try {
    const previous = f.controller.read().timeline
    const label = textValue('receipt-title', 'Answers to the setup questions')
    f.engine.changeTurn({ ...f.engine.latestTurn('s1'), requestCount: 1 })
    f.engine.requests.set(f.turnId, [
      {
        id: requestId,
        turnId: f.turnId,
        itemId: null,
        position: 1,
        status: 'resolved',
        isQuestion: true,
        hasSelectedOption: false,
        responseSubmitted: true,
        uncertain: false,
        title: label,
        subject: label,
        selectedOptionLabel: null,
        questionCount: 200,
        hasAnswers: true
      }
    ])
    f.engine.questions.set(
      requestId,
      Array.from({ length: 200 }, (_, index) => ({
        id: `answer-${index}`,
        position: index,
        header: null,
        prompt: textValue(`prompt-${index}`, `Setup question ${index}`),
        freeText: textValue(`text-${index}`, `Answer ${index}`),
        skipped: false,
        selectionCount: 0
      }))
    )
    await previous.requests(f.turnId).request({ kind: 'first' })
    await previous.questions(f.turnId, requestId).request({ kind: 'around', anchorId: answerId })
    assert.ok(previous.questions(f.turnId, requestId).entry(answerId))
    // A kept receipt is a history entry outside the Item collection.
    f.controller.setHistoryAnchor(f.turnId, undefined, answerId)
    f.engine.resync()
    await settle()
    const replacement = f.controller.read().timeline
    assert.ok(replacement !== previous, 'the replacement is published')
    assert.ok(
      replacement.questions(f.turnId, requestId).entry(answerId),
      'the published timeline contains the answer the reader was viewing'
    )
  } finally {
    f.close()
  }
})

test('resync can replace a frozen history window near the entry limit', async () => {
  const f = await selected()
  try {
    const previous = f.controller.read().timeline
    const items = previous.items(f.turnId, 'all')
    // Load real bounded pages so the frozen display owns the budget being contested.
    f.engine.items.set(
      f.turnId,
      Array.from({ length: 985 }, (_, index) => workItem('s1', f.turnId, `work-${index}`, index + 1))
    )
    assert.equal(await items.request({ kind: 'first' }), true)
    for (let position = 100; position < 985; position += 100) {
      assert.equal(await items.request({ kind: 'after', cursor: String(position) }), true)
    }
    const retained = f.controller.historyBudget.usage().entries
    assert.ok(
      retained >= HISTORY_CACHE_ENTRIES - 2 && retained <= HISTORY_CACHE_ENTRIES,
      `${retained} entries retained`
    )
    f.controller.setHistoryAnchor(f.turnId, 'work-984')
    f.engine.resync()
    await settle()
    if (f.controller.read().timeline === previous && f.controller.read().historyRead?.error) {
      f.controller.reloadHistory()
      await settle()
    }
    const state = f.controller.read()
    assert.equal(state.historyRead?.error, undefined, 'resync or Retry can admit the replacement window')
    assert.ok(state.timeline !== previous, 'the frozen window is retired')
    assert.ok(state.timeline.items(f.turnId, 'all').entry('work-984'), 'the replacement preserves the reading anchor')
    assert.ok(f.controller.historyBudget.usage().entries <= HISTORY_CACHE_ENTRIES)
  } finally {
    f.close()
  }
})

test('resync removes only confirmed missing off-screen drafts, preserving archived drafts', async () => {
  const engine = new ScriptedEngine()
  for (const id of ['gone', 'archived', 'current']) engine.addSession(id)
  const f = await openRealController(engine)
  try {
    for (const id of ['gone', 'archived', 'current']) {
      await f.controller.select(id)
      await settle()
      f.controller.setDraft(id)
    }
    await f.source.sessionArchive.archive('archived')
    await settle()
    engine.snapshot = {
      ...engine.snapshot,
      sequence: engine.snapshot.sequence + 3,
      sessions: engine.snapshot.sessions.filter((session) => session.id !== 'gone')
    }
    engine.turns.delete('gone')
    engine.resync()
    await settle()
    const draft = (id) => f.controller.composer.readDraft({ kind: 'session', id })
    assert.equal(draft('gone'), undefined)
    assert.equal(draft('archived'), 'archived')
    assert.equal(draft('current'), 'current')
  } finally {
    f.close()
  }
})
