import assert from 'node:assert/strict'
import { test } from 'node:test'
import { setImmediate } from 'node:timers/promises'
import { connectTransport, disconnectTransport, importRealSource } from './scripted-engine-connection.ts'
import { partialWire } from './wire-fixture.ts'

// Keep the real controller, source and connection; replace only Tauri transport.
const { createRealSessionSource, SessionController } = await importRealSource(async () => ({
  ...(await import('../../apps/desktop/src/real-source/session-source.ts')),
  ...(await import('../../apps/desktop/src/app/session-controller.ts'))
}))
/** @import { ApprovalRequest, CommandReceipt, EngineUpdate, HistoryPage, HistoryRequest, HistoryTextValue, Question, QuestionAnswer, SessionControl, SessionSummary, Snapshot, TurnOverview } from '../../apps/desktop/src/generated/contracts.ts' */

const epoch = 'epoch-1'
/** @type {Question[]} */
const questions = [
  {
    id: 'question',
    prompt: 'Pick one',
    options: [{ id: 'option', label: 'One' }],
    multiSelect: false,
    allowFreeText: true,
    optional: false
  }
]
/** @type {QuestionAnswer[]} */
const answers = [{ questionId: 'question', optionIds: ['option'], text: '' }]
const savedDraft = { step: 0, answers: [{ questionId: 'question', optionIds: [], text: 'Other answer' }] }
/** @type {(id: string, patch?: Partial<ApprovalRequest>) => ApprovalRequest} */
const questionRequest = (id, patch = {}) => ({
  id,
  turnId: `turn-${id}`,
  providerReference: `native-${id}`,
  itemId: null,
  title: 'Question',
  subject: '',
  isCommand: false,
  reason: '',
  scope: '',
  details: '',
  options: [],
  status: 'pending',
  selectedOption: null,
  responseSubmitted: false,
  uncertain: false,
  question: { questions, answers: null },
  ...patch
})
/** @type {(preview: string, id: string) => HistoryTextValue} */
const text = (preview, id) => ({
  preview,
  complete: true,
  byteLength: String(preview.length),
  textRef: { id, revision: 'r1' }
})
// The bounded historical receipt that accompanies every Request transition.
/** @type {(id: string, patch?: Partial<HistoryRequest>) => HistoryRequest} */
const historyRequest = (id, patch = {}) => ({
  id,
  turnId: `turn-${id}`,
  itemId: null,
  position: 1,
  status: 'pending',
  isQuestion: true,
  hasSelectedOption: false,
  responseSubmitted: false,
  uncertain: false,
  title: text('Question', `${id}-title`),
  subject: text('', `${id}-subject`),
  selectedOptionLabel: null,
  questionCount: 1,
  hasAnswers: false,
  ...patch
})
/** @type {(sessionId: string, id: string, request: ApprovalRequest | null, history?: Partial<HistoryRequest>) => EngineUpdate} */
const requestChanged = (sessionId, id, request, history = {}) => ({
  kind: 'requestChanged',
  sessionId,
  request,
  history: historyRequest(id, { status: request?.status ?? 'expired', ...history })
})
/** @type {(id: string, pendingQuestions?: number) => SessionSummary} */
const summary = (id, pendingQuestions = 0) =>
  partialWire({
    id,
    title: id,
    provider: 'Codex',
    providerInstance: 'default',
    pendingRequests: pendingQuestions,
    pendingQuestions,
    continuationUnavailableReason: null,
    latestModelSelection: { provider: 'Codex', model: 'model', effort: null },
    queue: { entries: [], paused: false, pauseReason: null }
  })
/** @type {(id: string, sequence: number, pendingRequests: ApprovalRequest[]) => SessionControl} */
const sessionControl = (id, sequence, pendingRequests) => ({
  epoch,
  sequence,
  sessionId: id,
  summary: summary(id, pendingRequests.length),
  latestTurn: null,
  runtimePresent: false,
  pendingRequests
})
/** @type {(sequence: number, sessions: SessionSummary[]) => Snapshot} */
const snapshot = (sequence, sessions) => ({
  epoch,
  sequence,
  commandCatalogs: [],
  sessions,
  projects: [],
  providerChecks: [],
  usageLimits: [],
  storage: null,
  runtimeRecoveryError: null,
  runtimeCleaning: false,
  providerUpdates: { checksEnabled: true, entries: [], manualCommands: [] },
  providerProfiles: [],
  removedProviders: [],
  restartContinuations: [],
  draft: null
})
/** @type {(sessionId: string, sequence: number) => HistoryPage<TurnOverview>} */
const emptyTurns = (sessionId, sequence) => ({
  epoch,
  sequence,
  sessionId,
  parentId: null,
  collectionRevision: null,
  entries: [],
  beforeCursor: null,
  afterCursor: null,
  hasOlder: false,
  hasNewer: false
})
/** @type {(command: { commandId: string; sessionId?: string }, accepted?: boolean, error?: string | null) => CommandReceipt} */
const receipt = (command, accepted = true, error = null) => ({
  commandId: command.commandId,
  accepted,
  sessionId: command.sessionId ?? null,
  turnId: null,
  projectId: null,
  error
})
const platform = { chooseWorkspace: async () => null }
const tick = () => setImmediate()
const question = (f, id) => f.controller.read().conversation.questions.find((entry) => entry.id === id)

function fixture(initial, controls) {
  const commands = []
  // Every bounded history read, in order; the sidebar must not cause any.
  const reads = []
  const transport = {
    snapshot: initial,
    controls,
    read: undefined,
    connecting: undefined,
    answer: undefined,
    channel: undefined,
    async invoke(name, args) {
      if (name === 'connect') return this.connecting ? this.connecting() : this.snapshot
      if (name === 'read_session_control') {
        reads.push(args.sessionId)
        return this.read ? this.read(args.sessionId) : structuredClone(this.controls[args.sessionId])
      }
      if (name === 'read_session_history') return emptyTurns(args.sessionId, this.snapshot.sequence)
      if (name === 'dispatch') {
        commands.push(args.command)
        if (args.command.kind === 'answerQuestion' && this.answer) return this.answer(args.command)
        return receipt(args.command)
      }
      throw new Error(`Unexpected ${name}`)
    },
    emit(sequence, update) {
      this.channel({ kind: 'update', event: { sequence, update } })
    },
    resync(next) {
      this.snapshot = next
      this.channel({ kind: 'resyncRequired' })
    }
  }
  connectTransport(transport)
  const source = createRealSessionSource()
  const controller = new SessionController(source, platform)
  return {
    source,
    controller,
    transport,
    commands,
    reads,
    close() {
      controller.close()
      disconnectTransport()
    }
  }
}

test('panes share one event stream and one answer while keeping their own controls', async () => {
  const q1 = questionRequest('q1')
  const q2 = questionRequest('q2')
  const sessions = [summary('s1', 1), summary('s2', 1)]
  const f = fixture(snapshot(10, sessions), {
    s1: sessionControl('s1', 10, [q1]),
    s2: sessionControl('s2', 10, [q2])
  })
  try {
    await tick()
    await f.controller.select('s1')
    await tick()
    const channel = f.transport.channel
    f.transport.emit(11, requestChanged('s2', 'q2', q2))
    const pane = f.source.createPane()
    const seen = []
    const connection = pane.connect({
      snapshot: (value) => seen.push(['snapshot', value.sequence]),
      event: (value) => seen.push(['event', value.sequence]),
      resync: () => seen.push(['resync']),
      error: (message) => seen.push(['error', message])
    })
    assert.equal(f.transport.channel, channel)
    assert.deepEqual(seen, [['snapshot', 11]], 'even a non-summary event advances the initial snapshot')
    connection.control(sessionControl('s2', 11, [q2]))
    assert.equal(pane.conversation.read().questions[0].id, 'q2')
    assert.equal(question(f, 'q1').sessionId, 's1')
    connection.childControls([sessionControl('s1', 11, [q1])], 's2')
    const first = pane.conversation.answer('q1', answers, 'original')
    assert.equal(question(f, 'q1').submitting, true)
    assert.equal((await f.source.conversation.answer('q1', answers, 'duplicate')).accepted, false)
    assert.equal((await first).accepted, true)
    assert.deepEqual(
      f.commands.filter((c) => c.kind === 'answerQuestion').map((c) => c.commandId),
      ['original']
    )
    f.transport.emit(12, { kind: 'sessionChanged', session: sessions[1] })
    f.transport.resync(snapshot(15, sessions))
    await tick()
    assert.deepEqual(seen, [['snapshot', 11], ['snapshot', 12], ['event', 12], ['resync'], ['snapshot', 15]])
    connection.close()
    f.transport.emit(16, { kind: 'sessionRemoved', sessionId: 's2' })
    assert.equal(seen.length, 5)
    assert.deepEqual(
      f.controller.read().snapshot.sessions.map((row) => row.id),
      ['s1']
    )
  } finally {
    f.close()
  }
})

test('off-screen updates and Session deletion preserve the right drafts and target actual identities', async () => {
  const q1 = questionRequest('q1')
  const q2 = questionRequest('q2')
  const f = fixture(snapshot(10, [summary('s1', 1), summary('s2', 1), summary('s3')]), {
    s1: sessionControl('s1', 10, [q1]),
    s2: sessionControl('s2', 10, [q2]),
    s3: sessionControl('s3', 10, [])
  })
  try {
    await tick()
    assert.deepEqual(f.reads, [], 'pending counts come from summaries, without background Session reads')
    assert.equal(f.controller.read().conversation.questions.length, 0)
    await f.controller.select('s1')
    await tick()
    assert.deepEqual(f.reads, ['s1'])
    assert.equal(question(f, 'q1').sessionId, 's1')
    f.controller.setQuestionDraft('q1', savedDraft)
    await f.controller.select('s2')
    await tick()
    assert.deepEqual(
      f.controller.read().conversation.questions.map((entry) => entry.id),
      ['q2'],
      'only the selected Session owns live questions'
    )
    f.transport.emit(11, requestChanged('s1', 'q1', q1))
    assert.deepEqual(f.controller.read().questionDrafts.q1, savedDraft, 'an off-screen update keeps its draft')
    assert.equal(question(f, 'q1'), undefined)
    assert.equal(f.controller.read().selected, 's2')

    await f.controller.select('s1')
    await tick()
    assert.deepEqual(f.controller.questionDraft(question(f, 'q1')), savedDraft)
    f.transport.answer = (command) => receipt(command, false, 'Provider refused answer')
    await f.controller.answerQuestion(question(f, 'q1'))
    assert.match(f.controller.actionError, /provider refused/i)
    assert.deepEqual(f.controller.read().questionDrafts.q1, savedDraft)
    assert.equal(f.commands.at(-1).sessionId, 's1')
    assert.equal(f.commands.at(-1).requestId, 'q1')
    assert.deepEqual(f.commands.at(-1).answers, savedDraft.answers)

    f.transport.answer = async () => {
      throw new Error('Receipt lost')
    }
    await f.controller.answerQuestion(question(f, 'q1'))
    assert.match(f.controller.actionError, /receipt lost/i)
    assert.deepEqual(f.controller.read().questionDrafts.q1, savedDraft)
    const unconfirmed = f.commands.at(-1)
    assert.equal(question(f, 'q1').answerReceiptLost, true)
    await f.controller.select('s2')
    await tick()
    await f.controller.select('s1')
    await tick()
    assert.equal(question(f, 'q1').answerReceiptLost, true)
    f.controller.setQuestionDraft('q1', { step: 0, answers })
    assert.deepEqual(f.controller.questionDraft(question(f, 'q1')), savedDraft, 'the original answer stays locked')
    const before = f.commands.length
    await f.controller.answerQuestion(question(f, 'q1'))
    assert.equal(f.commands.length, before, 'ordinary Submit cannot take the place of Retry')
    f.transport.answer = (command) => receipt(command, true)
    await f.controller.retryQuestionAnswer('q1')
    assert.equal(f.commands.length, before + 1)
    assert.deepEqual(f.commands.at(-1), unconfirmed, 'a retry repeats the unconfirmed answer under its id')
    assert.equal(f.controller.actionError, undefined, 'the accepted retry clears the earlier error')
    await f.controller.cancelQuestion('q1')
    assert.equal(f.commands.length, before + 1, 'unsupported cancellation is not dispatched')

    // Expiry removes the Request from the actionable set; history keeps its receipt.
    f.transport.emit(12, requestChanged('s1', 'q1', null, { status: 'expired', uncertain: true, hasAnswers: true }))
    assert.equal(question(f, 'q1'), undefined)
    assert.equal(f.controller.read().control.pendingRequests.length, 0)
    assert.deepEqual(f.controller.read().questionDrafts.q1, savedDraft, 'an uncertain outcome keeps its draft')
    // The saved draft answers it, so the controller never reads the questions this partial view leaves out.
    await f.controller.answerQuestion(
      partialWire({ ...q1, sessionId: 's1', answers: [], submitting: false, canCancel: false })
    )
    assert.equal(f.commands.length, before + 1, 'an expired question is never answered again')

    f.transport.emit(13, { kind: 'sessionRemoved', sessionId: 's1' })
    assert.equal(f.controller.read().selected, undefined)
    assert.equal(f.controller.read().questionDrafts.q1, undefined, 'deleting the Session discards its draft')

    const count = f.commands.length
    f.close()
    await f.controller.answerQuestion(question(f, 'q2') ?? { ...q2, sessionId: 's2', answers: [] })
    assert.equal((await f.source.conversation.answer('q2', answers, 'closed')).accepted, false)
    f.transport.emit(14, requestChanged('s2', 'q2', q2))
    assert.equal(f.commands.length, count)
  } finally {
    f.close()
  }
})

test('a Request expired at startup is not resurrected as an actionable question', async () => {
  // Control state carries only pending Requests; the expired answer is a historical receipt.
  const f = fixture(snapshot(20, [summary('s1')]), { s1: sessionControl('s1', 20, []) })
  try {
    await tick()
    assert.deepEqual(f.reads, [])
    await f.controller.select('s1')
    await tick()
    assert.deepEqual(f.reads, ['s1'])
    assert.ok(f.controller.read().control)
    assert.deepEqual(f.controller.read().conversation.questions, [])
    assert.equal((await f.source.conversation.answer('q1', answers, 'late')).accepted, false)
    assert.equal(
      f.commands.some((command) => command.kind === 'answerQuestion'),
      false
    )
  } finally {
    f.close()
  }
})

test('a reloaded submitting answer restores question order and omitted optional fields', async () => {
  const savedQuestions = [{ ...questions[0], id: 'optional', optional: true }, questions[0]]
  const admitted = questionRequest('q1', { question: { questions: savedQuestions, answers } })
  const f = fixture(snapshot(25, [summary('s1', 1)]), { s1: sessionControl('s1', 25, [admitted]) })
  try {
    await tick()
    await f.controller.select('s1')
    await tick()
    const restored = f.controller.read().conversation.questions[0]
    assert.equal(restored.submitting, true)
    assert.deepEqual(f.controller.questionDraft(restored).answers, [
      { questionId: 'optional', optionIds: [], text: '' },
      ...answers
    ])
    f.controller.setQuestionDraft('q1', savedDraft)
    assert.deepEqual(
      f.controller.questionDraft(restored).answers,
      [{ questionId: 'optional', optionIds: [], text: '' }, ...answers],
      'admitted answers take precedence over a local draft edited while the command was in flight'
    )
    await f.controller.answerQuestion(restored)
    assert.equal(
      f.commands.some((command) => command.kind === 'answerQuestion'),
      false
    )
  } finally {
    f.close()
  }
})

test('resync refreshes the selected pending Request and fences stale reads and late deletion', async () => {
  const q1 = questionRequest('q1')
  const f = fixture(snapshot(30, [summary('s1', 1), summary('s2')]), {
    s1: sessionControl('s1', 30, [q1]),
    s2: sessionControl('s2', 30, [])
  })
  try {
    await tick()
    await f.controller.select('s1')
    await tick()
    f.controller.setQuestionDraft('q1', savedDraft)
    let release
    f.transport.read = (id) =>
      id === 's1' ? new Promise((resolve) => (release = resolve)) : structuredClone(f.transport.controls[id])
    f.transport.resync(snapshot(40, [summary('s1'), summary('s2')]))
    await tick()
    assert.equal(
      f.reads.filter((id) => id === 's1').length,
      2,
      'tracked pending Request must be reconciled after a gap'
    )
    assert.equal(f.reads.includes('s2'), false, 'an unselected Session is not read after a gap')
    assert.equal(f.controller.read().control, undefined)
    const whileSyncing = await f.source.conversation.answer('q1', answers, 'while-syncing')
    assert.equal(whileSyncing.accepted, false)
    assert.equal(
      f.commands.some((command) => command.kind === 'answerQuestion'),
      false
    )
    // The Request settles while the post-gap control read is in flight; the older read cannot revive it.
    f.transport.emit(41, requestChanged('s1', 'q1', null, { status: 'expired', uncertain: true, hasAnswers: true }))
    release(sessionControl('s1', 40, [q1]))
    await tick()
    assert.ok(f.controller.read().control)
    assert.deepEqual(f.controller.read().control.pendingRequests, [])
    assert.deepEqual(f.controller.read().conversation.questions, [])
    assert.deepEqual(f.controller.read().questionDrafts.q1, savedDraft)

    // Another pending Request is read while a removal overtakes its response.
    f.transport.emit(42, requestChanged('s1', 'q2', questionRequest('q2')))
    assert.deepEqual(
      f.controller.read().conversation.questions.map((entry) => entry.id),
      ['q2']
    )
    f.transport.resync(snapshot(50, [summary('s1', 1), summary('s2')]))
    await tick()
    f.transport.emit(51, { kind: 'sessionRemoved', sessionId: 's1' })
    release(sessionControl('s1', 50, [q1, questionRequest('q2')]))
    await tick()
    assert.equal(f.controller.read().selected, undefined)
    assert.equal(f.controller.read().control, undefined)
    assert.equal(f.controller.read().conversation.questions.length, 0)
    assert.equal(f.controller.read().questionDrafts.q1, undefined)
  } finally {
    f.close()
  }
})

test('events buffered during startup and during a control read take precedence over older reads', async () => {
  const q1 = questionRequest('q1')
  const f = fixture(snapshot(60, [summary('s1')]), { s1: sessionControl('s1', 60, [q1]) })
  try {
    // The connect invocation is already in flight, so its snapshot can be older
    // than the update delivered by the same channel.
    f.transport.emit(61, { kind: 'sessionChanged', session: summary('s1', 1) })
    await tick()
    assert.equal(f.controller.read().snapshot.sequence, 61)
    assert.equal(f.controller.read().snapshot.sessions[0].pendingQuestions, 1)

    let release
    f.transport.read = () => new Promise((resolve) => (release = resolve))
    await f.controller.select('s1')
    await tick()
    f.transport.emit(62, requestChanged('s1', 'q1', questionRequest('q1', { question: { questions, answers } })))
    release(sessionControl('s1', 60, [q1]))
    await tick()
    const restored = f.controller.read().conversation.questions[0]
    assert.equal(restored.submitting, true)
    assert.deepEqual(restored.answers, answers)
    assert.equal((await f.source.conversation.answer('q1', answers, 'again')).accepted, false)
    assert.equal(
      f.commands.some((command) => command.kind === 'answerQuestion'),
      false
    )
  } finally {
    f.close()
  }
})

test('a selected read from before resync cannot clear the synchronization fence', async () => {
  const q1 = questionRequest('q1')
  const f = fixture(snapshot(70, [summary('s1', 1)]), { s1: sessionControl('s1', 70, [q1]) })
  try {
    await tick()
    const releases = []
    f.transport.read = () => new Promise((resolve) => releases.push(resolve))
    await f.controller.select('s1')
    await tick()
    assert.equal(releases.length, 1)
    f.transport.resync(snapshot(80, [summary('s1')]))
    await tick()
    assert.equal(releases.length, 2)
    releases[0](sessionControl('s1', 70, [q1]))
    await tick()
    assert.equal(f.controller.read().control, undefined, 'a pre-gap read is not adopted')
    assert.deepEqual(f.controller.read().conversation.questions, [])
    assert.equal((await f.source.conversation.answer('q1', answers, 'stale')).accepted, false)
    releases[1](sessionControl('s1', 80, []))
    await tick()
    assert.equal(f.controller.read().control.sequence, 80)
    assert.deepEqual(f.controller.read().conversation.questions, [])
    assert.equal(
      f.commands.some((command) => command.kind === 'answerQuestion'),
      false
    )
  } finally {
    f.close()
  }
})

test('a Session selected while the connection renews shows a question that arrived meanwhile', async () => {
  const f = fixture(snapshot(10, [summary('a'), summary('b')]), {
    a: sessionControl('a', 10, []),
    b: sessionControl('b', 10, [])
  })
  try {
    await tick()
    await f.controller.select('a')
    await tick()
    let renewed
    f.transport.connecting = () => new Promise((resolve) => (renewed = resolve))
    f.transport.channel({ kind: 'resyncRequired' })
    await tick()
    await f.controller.select('b')
    await tick()
    assert.equal(f.controller.read().control.sequence, 10)

    // A question reaches B before the replacement snapshot; only that snapshot reports it.
    const q1 = questionRequest('q1')
    f.transport.controls.b = sessionControl('b', 20, [q1])
    f.transport.connecting = undefined
    const readsBefore = f.reads.length
    renewed(snapshot(20, [summary('a'), summary('b', 1)]))
    await tick()
    await tick()
    assert.equal(f.controller.read().selected, 'b')
    assert.equal(f.controller.read().control.sequence, 20)
    assert.deepEqual(
      f.controller.read().conversation.questions.map((entry) => entry.id),
      ['q1']
    )
    assert.deepEqual(f.reads.slice(readsBefore), ['b'], 'only the selected Session is reread')
    assert.equal(f.controller.actionError, undefined)
  } finally {
    f.close()
  }
})

test('selected Request updates publish the matching control and question projection together', async () => {
  const q1 = questionRequest('q1')
  const f = fixture(snapshot(90, [summary('s1', 1)]), { s1: sessionControl('s1', 90, [q1]) })
  try {
    await tick()
    await f.controller.select('s1')
    await tick()
    const observed = []
    f.controller.subscribe(() => {
      const state = f.controller.read()
      const projected = state.conversation.questions.find((entry) => entry.id === 'q1')
      const request = state.control?.pendingRequests.find((item) => item.id === 'q1')
      observed.push([projected?.submitting, request ? request.question.answers !== null : undefined])
    })
    f.transport.emit(91, requestChanged('s1', 'q1', questionRequest('q1', { question: { questions, answers } })))
    f.transport.emit(92, requestChanged('s1', 'q1', null, { status: 'resolved', hasAnswers: true }))
    assert.ok(observed.some(([submitting]) => submitting === true))
    assert.deepEqual(observed.at(-1), [undefined, undefined])
    assert.ok(
      observed.every(([projected, control]) => projected === control),
      `every notification shows one Request state: ${JSON.stringify(observed)}`
    )
  } finally {
    f.close()
  }
})

test('closing fences a pending command receipt and later Request events', async () => {
  const q1 = questionRequest('q1')
  const f = fixture(snapshot(100, [summary('s1', 1)]), { s1: sessionControl('s1', 100, [q1]) })
  try {
    await tick()
    await f.controller.select('s1')
    await tick()
    const request = f.controller.read().conversation.questions[0]
    f.controller.setQuestionDraft('q1', savedDraft)
    let release
    f.transport.answer = (command) => new Promise((resolve) => (release = () => resolve(receipt(command, false))))
    const pending = f.controller.answerQuestion(request)
    await tick()
    assert.equal(f.commands.at(-1).kind, 'answerQuestion', 'the answer is in flight when closing')
    let notifications = 0
    f.controller.subscribe(() => notifications++)
    f.close()
    release()
    await pending
    f.transport.emit(101, requestChanged('s1', 'q1', null, { status: 'resolved' }))
    assert.equal(notifications, 0)
    assert.equal(f.controller.actionError, undefined)
    assert.equal(f.controller.read().conversation.questions[0].status, 'pending', 'the last state stays frozen')
    assert.deepEqual(f.source.conversation.read().questions, [])
  } finally {
    f.close()
  }
})

test('a search target removed during selection keeps the current question answerable', async () => {
  const parent = sessionControl('s1', 10, [questionRequest('q1')])
  parent.summary.childRequests = [{ sessionId: 'child', itemId: 'task', requests: 1, questions: 1 }]
  const f = fixture(snapshot(10, [parent.summary, summary('s2'), summary('child', 1)]), {
    s1: parent,
    child: sessionControl('child', 10, [questionRequest('child-q')]),
    s2: sessionControl('s2', 10, [])
  })
  try {
    await tick()
    await f.controller.select('s1')
    await tick()
    assert.equal(question(f, 'child-q')?.parentSessionId, 's1')
    f.controller.setQuestionDraft('q1', savedDraft)
    const select = f.controller.connection.select
    f.controller.connection.select = async (id) => {
      await select(id)
      if (id === 's2') f.transport.emit(11, { kind: 'sessionRemoved', sessionId: 's2' })
    }
    assert.equal(await f.controller.selectSearchResult('s2'), false)
    await tick()
    assert.equal(f.controller.read().selected, 's1')
    assert.equal(f.source.conversation.read().questions[0]?.id, 'q1')
    assert.equal(question(f, 'child-q')?.parentSessionId, 's1')
    assert.deepEqual(f.controller.read().questionDrafts.q1, savedDraft)
    assert.equal(f.commands.filter((command) => command.kind === 'selectSession').at(-1)?.sessionId, 's1')
  } finally {
    f.close()
  }
})
