import assert from 'node:assert/strict'
import { test } from 'node:test'
import { setImmediate } from 'node:timers/promises'
import { SessionHistoryState } from '../../../apps/desktop/src/app/session-history-state.ts'
import { HistoryCacheBudget, HistoryReadPool } from '../../../apps/desktop/src/app/history-cache-budget.ts'
import { partialWire } from '../wire-fixture.ts'
/** @import { HistoryReader } from '../../../apps/desktop/src/app-source/history-reader.ts' */
/** @import { HistoryItem, HistoryPage, ItemKind, HistoryRequest, HistoryTextChunk, HistoryTextValue, TurnOverview } from '../../../apps/desktop/src/generated/contracts.ts' */

// The reader is private to the class; these tests replace its reads directly.
const readerOf = (state) => /** @type {HistoryReader} */ (state.reader)

/** @type {(id: string, preview?: string) => HistoryTextValue} */
const value = (id, preview = '') => ({
  preview,
  complete: true,
  byteLength: String(preview.length),
  textRef: { id, revision: 'r1' }
})
/** @type {(position: number) => TurnOverview} */
const turn = (position) =>
  partialWire({
    id: `turn-${position}`,
    sessionId: 'session',
    position,
    status: 'working',
    modelProvider: value('provider'),
    modelId: value('model'),
    modelEffort: null,
    runtimeMode: value('mode'),
    error: null,
    userMessage: { id: `user-${position}`, text: value(`text-${position}`), work: null },
    finalAssistantMessage: null
  })
function setup() {
  const pending = []
  const errors = []
  const budget = new HistoryCacheBudget(),
    reads = new HistoryReadPool()
  const state = new SessionHistoryState(
    partialWire({
      control: async () =>
        partialWire({
          epoch: 'epoch',
          sessionId: 'session',
          sequence: 100,
          summary: { id: 'session' },
          latestTurn: turn(20),
          pendingRequests: [],
          runtimePresent: true
        }),
      turns: async () => ({
        epoch: 'epoch',
        sessionId: 'session',
        sequence: 100,
        parentId: null,
        collectionRevision: null,
        entries: [turn(2)],
        beforeCursor: 'before',
        afterCursor: 'after',
        hasOlder: true,
        hasNewer: true
      }),
      text: () => new Promise((resolve) => pending.push(resolve))
    }),
    'epoch',
    'session',
    budget,
    reads,
    () => {},
    () => {},
    (error) => errors.push(error)
  )
  return { state, pending, errors, budget, reads }
}
const ref = { id: 'body', revision: 'r1' }
const descriptor = { preview: 'anchor', complete: false, byteLength: '2000', textRef: ref }
/** @type {() => HistoryTextChunk} */
const delayed = () => ({
  epoch: 'epoch',
  sessionId: 'session',
  sequence: 100,
  textRef: ref,
  startByte: '10',
  endByte: '15',
  totalBytes: '2000',
  text: 'later',
  beforeCursor: null,
  afterCursor: null,
  hasEarlier: true,
  hasLater: true
})

test('old history and history resync never demote current work or block independent control updates', async () => {
  const { state, pending } = setup()
  await state.open()
  assert.equal(state.control.read().latestTurn.position, 20)
  assert.equal(state.turns.entries()[0].position, 2)
  state.text.descriptor(descriptor, 100)
  const read = state.text.request(ref, { kind: 'around', byteOffset: '10' })
  await setImmediate()
  state.suspend('history replay overflow')
  state.event(110, { kind: 'sessionControlChanged', sessionId: 'session', runtimePresent: false })
  state.event(111, { kind: 'turnChanged', sessionId: 'session', turn: turn(21) })
  assert.equal(state.control.read().latestTurn.position, 21)
  assert.equal(state.control.read().runtimePresent, false)
  assert.equal(state.turns.entries()[0].position, 2)
  assert.equal(state.text.text(ref, '0', '6'), 'anchor')
  pending.shift()(delayed())
  assert.equal(await read, false)
  assert.equal(state.text.text(ref, '10', '15'), undefined)
  state.disconnect()
  assert.equal(state.control.read(), undefined, 'a global gap retires actionable controls too')
  assert.equal(state.text.text(ref, '0', '6'), 'anchor')
  state.close()
})

test('selection retirement releases all retained history while delayed reads keep their shared slot', async () => {
  const { state, pending, budget, reads } = setup()
  await state.open()
  state.text.descriptor(descriptor, 100)
  const read = state.text.request(ref, { kind: 'around', byteOffset: '10' })
  await setImmediate()
  assert.ok(budget.usage().entries > 0)
  state.close()
  assert.deepEqual(budget.usage(), { bytes: 0, entries: 0 })
  assert.equal(reads.usage(), 1)
  pending.shift()(delayed())
  assert.equal(await read, false)
  assert.equal(reads.usage(), 0)
  assert.deepEqual(state.turns.entries(), [])
  assert.equal(state.text.text(ref, '0', '6'), undefined)
})

test('the shared selected-view consumer reads real mock pages while current controls stay at the live end', async () => {
  const { MockWorld } = await import('../../../apps/desktop/src/mock/mock-world.ts')
  const { createMockHistoryReader } = await import('../../../apps/desktop/src/mock/history-reader.ts')
  const world = new MockWorld(81, 'ready', 'm1')
  const session = [...world.sessions.values()][0]
  const reader = createMockHistoryReader(world)
  const errors = []
  const budget = new HistoryCacheBudget()
  const state = new SessionHistoryState(
    reader,
    world.snapshot().epoch,
    session.id,
    budget,
    new HistoryReadPool(),
    () => {},
    () => {},
    (error) => errors.push(error)
  )
  await state.open()
  assert.equal(state.turns.entries().length, 3)
  const current = state.control.read().latestTurn.id
  const olderCursor = state.turns.windows()[0].beforeCursor
  await state.turns.request({ kind: 'before', cursor: olderCursor })
  assert.equal(state.turns.entries().length, 4)
  assert.equal(state.control.read().latestTurn.id, current)
  const older = state.turns.entries()[0]
  state.turns.retain([older.id])
  assert.equal(state.turns.entries().length, 1)
  assert.equal(state.control.read().latestTurn.id, current)
  // The world's sequence is private; the test reads it to stamp the descriptor.
  state.text.descriptor(older.userMessage.text, /** @type {any} */ (world).sequence)
  if (!older.userMessage.text.complete) await state.text.request(older.userMessage.text.textRef, { kind: 'head' })
  const original = session.items.find((item) => item.id === older.userMessage.id).text
  assert.equal(state.text.text(older.userMessage.text.textRef, '0', String(Buffer.byteLength(original))), original)
  assert.deepEqual(errors, [])
  state.close()
  assert.deepEqual(budget.usage(), { bytes: 0, entries: 0 })
  world.close()
})

test('R6 reports either failed read immediately while the independent read remains pending', async () => {
  for (const failing of ['control', 'turns']) {
    const errors = []
    const failure = new Error(`${failing} unavailable`)
    let release
    const wait = () =>
      new Promise((resolve) => {
        release = resolve
      })
    const fail = () => Promise.reject(failure)
    const state = new SessionHistoryState(
      partialWire({
        control: failing === 'control' ? fail : wait,
        turns: failing === 'turns' ? fail : wait,
        text: fail
      }),
      'epoch',
      'session',
      new HistoryCacheBudget(),
      new HistoryReadPool(),
      () => {},
      () => {},
      (error) => errors.push(error)
    )
    const opening = state.open()
    await setImmediate()
    try {
      assert.deepEqual(errors, [failure])
    } finally {
      state.close()
      release()
      await opening
    }
  }
})

/**
 * @param {string} id
 * @param {string} turnId
 * @param {ItemKind} [kind]
 * @returns {HistoryItem}
 */
function row(id, turnId, kind = 'tool') {
  return {
    id,
    sessionId: 'session',
    turnId,
    position: 0,
    kind,
    completed: false,
    createdAtMs: 0,
    text: value(`${id}-text`, 'old'),
    work: {
      title: value(`${id}-title`),
      status: 'running',
      output: value(`${id}-output`, 'old'),
      outputDroppedBytes: 0,
      changeCount: 0
    }
  }
}
/**
 * @template T
 * @param {string} parentId
 * @param {T[]} entries
 * @returns {HistoryPage<T>}
 */
function collection(parentId, entries, sequence = 100, collectionRevision = null) {
  return {
    epoch: 'epoch',
    sessionId: 'session',
    sequence,
    parentId,
    entries,
    collectionRevision,
    beforeCursor: entries.length ? 'before' : null,
    afterCursor: entries.length ? 'after' : null,
    hasOlder: false,
    hasNewer: false
  }
}

test('nested pages are lazy, isolated by parent and collection, and retained by Turn', async () => {
  const { state, budget } = setup()
  let calls = 0
  readerOf(state).items = async (_session, turnId, kind) => {
    calls++
    return collection(turnId, [row(`item-${turnId}-${kind}`, turnId, kind === 'notices' ? 'notice' : 'tool')])
  }
  readerOf(state).requests = async (_session, turnId) => collection(turnId, [])
  readerOf(state).questions = async (_session, requestId) => collection(requestId, [])
  readerOf(state).selections = async (_session, _requestId, questionId) => collection(questionId, [])
  readerOf(state).changes = async (_session, itemId) => collection(itemId, [])
  await state.open()
  const a = state.items('turn-2', 'all'),
    notices = state.items('turn-2', 'notices')
  const b = state.items('turn-3', 'all')
  assert.equal(state.items('turn-2', 'all'), a)
  assert.equal(state.requests('turn-2'), state.requests('turn-2'))
  assert.equal(state.questions('turn-2', 'request'), state.questions('turn-2', 'request'))
  assert.equal(state.selections('turn-2', 'request', 'question'), state.selections('turn-2', 'request', 'question'))
  assert.equal(state.changes('turn-2', 'item'), state.changes('turn-2', 'item'))
  assert.equal(calls, 0)
  await a.request({ kind: 'first' })
  await notices.request({ kind: 'first' })
  await b.request({ kind: 'first' })
  const originalNotice = notices.entry('item-turn-2-notices')
  state.event(101, { kind: 'itemChanged', sessionId: 'session', item: { ...a.entries()[0], completed: true } })
  assert.equal(a.entries()[0].completed, true)
  state.event(102, {
    kind: 'itemChanged',
    sessionId: 'session',
    item: { ...a.entries()[0], turnId: 'turn-3', completed: false }
  })
  assert.equal(a.entries()[0].completed, true)
  assert.equal(notices.entry(originalNotice.id), originalNotice)
  assert.equal(b.entries()[0].completed, false)
  const usage = budget.usage().entries
  state.retainTurns(['turn-2'])
  assert.deepEqual(b.entries(), [])
  assert.equal(await b.request({ kind: 'first' }), false)
  assert.ok(budget.usage().entries < usage)
  assert.equal(state.control.read().latestTurn.position, 20)
  assert.equal(state.items('turn-2', 'all'), a)
  state.close()
  assert.deepEqual(budget.usage(), { bytes: 0, entries: 0 })
})

test('delayed item page replays ordered text and output descriptors without inventing unloaded rows', async () => {
  const { state } = setup()
  let resolve
  readerOf(state).items = () =>
    new Promise((done) => {
      resolve = done
    })
  const page = state.items('turn-2', 'all')
  const read = page.request({ kind: 'first' })
  await setImmediate()
  const item = row('item', 'turn-2')
  const text = { ...value('item-text', 'new'), textRef: { id: 'item-text', revision: 'r2' } }
  const output = { ...value('item-output', 'tail'), textRef: { id: 'item-output', revision: 'r2' } }
  state.event(101, {
    kind: 'contentAppended',
    sessionId: 'session',
    itemId: 'item',
    field: 'text',
    previousRevision: 'r1',
    value: text,
    fragment: 'new',
    trimStartBytes: 0,
    outputDroppedBytes: null
  })
  state.event(102, {
    kind: 'contentAppended',
    sessionId: 'session',
    itemId: 'item',
    field: 'output',
    previousRevision: 'r1',
    value: output,
    fragment: 'tail',
    trimStartBytes: 0,
    outputDroppedBytes: 5
  })
  assert.equal(page.entry('item'), undefined)
  resolve(collection('turn-2', [item], 100))
  assert.equal(await read, true)
  assert.deepEqual(page.entry('item').text, text)
  assert.deepEqual(page.entry('item').work.output, output)
  assert.equal(page.entry('item').work.outputDroppedBytes, 5)
  assert.equal(page.sequenceFor('item'), 102)
  state.close()
})

test('each nested collection delegates its exact parent and request updates stay in their Turn', async () => {
  const { state } = setup()
  const calls = []
  readerOf(state).requests = async (session, turnId, window) => {
    calls.push(['requests', session, turnId, window.kind])
    return collection(turnId, [partialWire({ id: 'request', turnId, position: 0 })])
  }
  readerOf(state).questions = async (session, requestId, window) => {
    calls.push(['questions', session, requestId, window.kind])
    return collection(requestId, [])
  }
  readerOf(state).selections = async (session, requestId, questionId, window) => {
    calls.push(['selections', session, requestId, questionId, window.kind])
    return collection(questionId, [])
  }
  readerOf(state).changes = async (session, itemId, window) => {
    calls.push(['changes', session, itemId, window.kind])
    return collection(itemId, [], 100, 'file-revision')
  }
  const requestPage = state.requests('turn-2')
  await requestPage.request({ kind: 'first' })
  await state.questions('turn-2', 'request').request({ kind: 'first' })
  await state.selections('turn-2', 'request', 'question').request({ kind: 'first' })
  await state.changes('turn-2', 'item').request({ kind: 'first' })
  assert.deepEqual(calls, [
    ['requests', 'session', 'turn-2', 'first'],
    ['questions', 'session', 'request', 'first'],
    ['selections', 'session', 'request', 'question', 'first'],
    ['changes', 'session', 'item', 'first']
  ])
  /** @type {HistoryRequest} */
  const history = partialWire({
    id: 'request',
    turnId: 'turn-3',
    position: 0,
    title: value('title'),
    subject: value('subject'),
    selectedOptionLabel: null
  })
  state.event(101, { kind: 'requestChanged', sessionId: 'session', request: null, history })
  assert.equal(requestPage.entry('request').turnId, 'turn-2')
  state.event(102, {
    kind: 'requestChanged',
    sessionId: 'session',
    request: null,
    history: { ...history, turnId: 'turn-2' }
  })
  assert.equal(requestPage.sequenceFor('request'), 102)
  state.close()
})

test('explicit child releases retire only the matching page and cancel late reads', async () => {
  const { MockWorld } = await import('../../../apps/desktop/src/mock/mock-world.ts')
  const { createMockHistoryReader } = await import('../../../apps/desktop/src/mock/history-reader.ts')
  const world = new MockWorld(161, 'ready', 'm1')
  const session = [...world.sessions.values()][0]
  const turnId = session.turns.at(-1).id
  const base = createMockHistoryReader(world)
  let release
  const gate = new Promise((resolve) => {
    release = resolve
  })
  /** @type {HistoryReader} */
  const reader = {
    ...base,
    async items(...args) {
      const result = await base.items(...args)
      await gate
      return result
    }
  }
  const view = new SessionHistoryState(
    reader,
    world.snapshot().epoch,
    session.id,
    new HistoryCacheBudget(),
    new HistoryReadPool(),
    () => {},
    () => {},
    () => {}
  )
  const old = view.items(turnId, 'all')
  const other = view.items(turnId, 'notices')
  const requests = view.requests(turnId)
  const questions = view.questions(turnId, 'request')
  const selections = view.selections(turnId, 'request', 'question')
  const changes = view.changes(turnId, 'item')
  const delayed = old.request({ kind: 'first' })
  await setImmediate()
  view.releaseItems(turnId, 'all')
  view.releaseItems(turnId, 'all')
  assert.notEqual(view.items(turnId, 'all'), old)
  assert.equal(view.items(turnId, 'notices'), other)
  assert.equal(view.requests(turnId), requests)
  release()
  assert.equal(await delayed, false)
  assert.deepEqual(old.entries(), [])
  view.releaseRequests(turnId)
  view.releaseRequests(turnId)
  view.releaseQuestions(turnId, 'request')
  view.releaseQuestions(turnId, 'request')
  view.releaseSelections(turnId, 'request', 'question')
  view.releaseSelections(turnId, 'request', 'question')
  view.releaseChanges(turnId, 'item')
  view.releaseChanges(turnId, 'item')
  assert.notEqual(view.requests(turnId), requests)
  assert.notEqual(view.questions(turnId, 'request'), questions)
  assert.notEqual(view.selections(turnId, 'request', 'question'), selections)
  assert.notEqual(view.changes(turnId, 'item'), changes)
  assert.equal(view.childRevision(), 0, 'explicit unmount release does not cause a remount broadcast')
  view.close()
  world.close()
})

test('file refresh retains its page, fences a delayed revision and removes deleted files', async () => {
  const { MockWorld } = await import('../../../apps/desktop/src/mock/mock-world.ts')
  const { createMockHistoryReader } = await import('../../../apps/desktop/src/mock/history-reader.ts')
  const world = new MockWorld(162, 'ready', 'm1')
  const session = [...world.sessions.values()][0],
    turnId = session.turns.at(-1).id
  const item = session.items.find((entry) => entry.turnId === turnId)
  item.work = {
    title: 'edit',
    status: 'succeeded',
    output: '',
    outputDroppedBytes: 0,
    changes: [
      { path: 'kept', change: 'modify', diff: '+zero' },
      { path: 'removed', change: 'modify', diff: '+old' }
    ]
  }
  const base = createMockHistoryReader(world)
  let release,
    sequence = world.snapshot().sequence,
    calls = 0,
    fail = false
  const gate = new Promise((resolve) => {
    release = resolve
  })
  /** @type {HistoryReader} */
  const reader = {
    ...base,
    async changes(...args) {
      const result = await base.changes(...args)
      const capturedSequence = sequence
      const call = ++calls
      // The real store preserves file IDs across a descriptor revision.
      result.entries = result.entries.map((entry) => ({ ...entry, id: `file-${entry.position}` }))
      result.sequence = capturedSequence
      if (call === 2) await gate
      if (fail) throw new Error('file refresh failed')
      return result
    }
  }
  const view = new SessionHistoryState(
    reader,
    world.snapshot().epoch,
    session.id,
    new HistoryCacheBudget(),
    new HistoryReadPool(),
    () => {},
    () => {},
    () => {}
  )
  const page = view.changes(turnId, item.id)
  await page.request({ kind: 'first' })
  assert.deepEqual(
    page.entries().map((row) => row.diff.preview),
    ['+zero', '+old']
  )
  item.work.changes[0].diff = '+one'
  view.event(++sequence, { kind: 'itemChanged', sessionId: session.id, item: base.project.item(session.id, item.id) })
  await setImmediate()
  assert.equal(view.changes(turnId, item.id), page)
  assert.equal(page.refreshing().pending, true)
  assert.equal(page.entries()[0].diff.preview, '+zero')
  item.work.changes = [{ path: 'kept', change: 'modify', diff: '+two' }]
  view.event(++sequence, { kind: 'itemChanged', sessionId: session.id, item: base.project.item(session.id, item.id) })
  for (let i = 0; i < 30 && page.refreshing().pending; i++) await setImmediate()
  assert.equal(page.refreshing().error, undefined)
  assert.deepEqual(
    page.entries().map((row) => row.diff.preview),
    ['+two']
  )
  assert.equal(page.entries()[0].id, 'file-0')
  release()
  await setImmediate()
  assert.deepEqual(
    page.entries().map((row) => row.diff.preview),
    ['+two']
  )
  item.work.changes[0].diff = '+three'
  fail = true
  view.event(++sequence, { kind: 'itemChanged', sessionId: session.id, item: base.project.item(session.id, item.id) })
  for (let i = 0; i < 30 && page.refreshing().pending; i++) await setImmediate()
  assert.match(page.refreshing().error, /file refresh failed/)
  assert.equal(page.entries()[0].diff.preview, '+two')
  fail = false
  assert.equal(await page.retryRefresh(), true)
  assert.equal(page.entries()[0].diff.preview, '+three')
  view.close()
  world.close()
})

test('question replacement invalidates its nested pages, leaving other request pages intact', async () => {
  const { MockWorld } = await import('../../../apps/desktop/src/mock/mock-world.ts')
  const { createMockHistoryReader } = await import('../../../apps/desktop/src/mock/history-reader.ts')
  const world = new MockWorld(163, 'ready', 'm1')
  const started = await world.submit({
    kind: 'startSession',
    commandId: 'start',
    text: 'test',
    expectedDraftRevision: null
  })
  world.conversation.ask(started.sessionId, started.turnId)
  const question = world.conversation.read().questions.at(-1)
  const base = createMockHistoryReader(world)
  let release
  const gate = new Promise((resolve) => {
    release = resolve
  })
  /** @type {HistoryReader} */
  const reader = {
    ...base,
    async questions(...args) {
      const result = await base.questions(...args)
      await gate
      return result
    }
  }
  const view = new SessionHistoryState(
    reader,
    world.snapshot().epoch,
    started.sessionId,
    new HistoryCacheBudget(),
    new HistoryReadPool(),
    () => {},
    () => {},
    () => {}
  )
  const page = view.questions(started.turnId, question.id)
  const selections = view.selections(started.turnId, question.id, question.questions[0].id)
  const other = view.questions(started.turnId, 'other')
  const pending = page.request({ kind: 'first' })
  await setImmediate()
  const off = world.listen((batch) => {
    for (const event of batch) view.event(event.sequence, event.update)
  })
  const answers = question.questions.map((q) => ({
    questionId: q.id,
    optionIds: q.optional ? [] : [q.options[0].id],
    text: ''
  }))
  assert.equal((await world.conversation.answer(question.id, answers, 'answer')).accepted, true)
  assert.ok(view.childRevision() > 0)
  const currentQuestions = view.questions(started.turnId, question.id)
  const currentSelections = view.selections(started.turnId, question.id, question.questions[0].id)
  assert.notEqual(currentQuestions, page)
  assert.notEqual(currentSelections, selections)
  view.releaseQuestions(started.turnId, question.id, page)
  view.releaseSelections(started.turnId, question.id, question.questions[0].id, selections)
  assert.equal(view.questions(started.turnId, question.id), currentQuestions)
  assert.equal(view.selections(started.turnId, question.id, question.questions[0].id), currentSelections)
  assert.equal(view.questions(started.turnId, 'other'), other)
  release()
  assert.equal(await pending, false)
  assert.deepEqual(page.entries(), [])
  assert.equal(await view.questions(started.turnId, question.id).request({ kind: 'first' }), true)
  assert.equal(view.questions(started.turnId, question.id).entries().length, question.questions.length)
  off()
  view.close()
  world.close()
})
