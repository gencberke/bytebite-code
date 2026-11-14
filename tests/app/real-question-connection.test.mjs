import assert from 'node:assert/strict'
import { registerHooks } from 'node:module'
import { test } from 'node:test'
import { setImmediate } from 'node:timers/promises'

// Keep the real controller, source and connection; replace only Tauri transport.
const sourceRoot = new URL('../../apps/desktop/src/', import.meta.url)
const core = `
export class Channel {
  constructor(callback) { globalThis.questionConnectionTransport.channel = callback }
}
export function invoke(name, args) { return globalThis.questionConnectionTransport.invoke(name, args) }
`
const coreUrl = `data:text/javascript,${encodeURIComponent(core)}`
const hooks = registerHooks({
  resolve(specifier, context, nextResolve) {
    if (specifier === '@tauri-apps/api/core') return { url: coreUrl, shortCircuit: true }
    if (specifier.startsWith('@/')) return nextResolve(new URL(`${specifier.slice(2)}.ts`, sourceRoot).href, context)
    if (
      context.parentURL?.startsWith(sourceRoot.href) &&
      /^\.\.?\//.test(specifier) &&
      !/\.[cm]?[jt]sx?$/.test(specifier)
    )
      return nextResolve(`${specifier}.ts`, context)
    return nextResolve(specifier, context)
  }
})
const { createRealSessionSource } = await import('../../apps/desktop/src/real-source/session-source.ts')
const { SessionController } = await import('../../apps/desktop/src/app/session-controller.ts')
hooks.deregister()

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
const answers = [{ questionId: 'question', optionIds: ['option'], text: '' }]
const savedDraft = { step: 0, answers: [{ questionId: 'question', optionIds: [], text: 'Other answer' }] }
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
const summary = (id, pendingRequests = 0) => ({
  id,
  title: id,
  provider: 'Codex',
  providerInstance: 'default',
  pendingRequests,
  latestModelSelection: { provider: 'Codex', model: 'model', effort: null },
  queue: { entries: [], paused: false, pauseReason: null }
})
const sessionDetail = (id, sequence, requests) => ({
  sequence,
  session: { id, provider: 'Codex', providerInstance: 'default', turns: [], items: [], requests }
})
const snapshot = (sequence, sessions) => ({
  sequence,
  sessions,
  projects: [],
  providerChecks: [],
  storage: null,
  runtimeRecoveryError: null,
  setup: null
})
const receipt = (command, accepted = true, error = null) => ({
  commandId: command.commandId,
  accepted,
  sessionId: command.sessionId ?? null,
  turnId: null,
  projectId: null,
  error
})
const platform = { chooseWorkspace: async () => null, quit: async () => {} }
const tick = () => setImmediate()

function fixture(initial, details) {
  const commands = []
  const reads = []
  const transport = {
    snapshot: initial,
    details,
    read: undefined,
    answer: undefined,
    channel: undefined,
    async invoke(name, args) {
      if (name === 'connect') return this.snapshot
      if (name === 'read_session') {
        reads.push(args.sessionId)
        return this.read ? this.read(args.sessionId) : structuredClone(this.details[args.sessionId])
      }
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
  globalThis.questionConnectionTransport = transport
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
      delete globalThis.questionConnectionTransport
    }
  }
}

test('off-screen updates and Session deletion preserve the right drafts and target actual identities', async () => {
  const q1 = questionRequest('q1')
  const q2 = questionRequest('q2')
  const f = fixture(snapshot(10, [summary('s1', 1), summary('s2', 1), summary('s3')]), {
    s1: sessionDetail('s1', 10, [q1]),
    s2: sessionDetail('s2', 10, [q2]),
    s3: sessionDetail('s3', 10, [])
  })
  try {
    await tick()
    assert.deepEqual(f.reads.toSorted(), ['s1', 's2'], 'do not eagerly read completed Session history')
    assert.equal(f.controller.read().conversation.questions.length, 2)
    await f.controller.select('s1')
    await tick()
    f.controller.setQuestionDraft('q1', savedDraft)
    await f.controller.select('s2')
    await tick()
    f.transport.emit(11, { kind: 'requestChanged', sessionId: 's1', request: q1 })
    assert.deepEqual(
      f.controller.questionDraft(f.controller.read().conversation.questions.find((q) => q.id === 'q1')),
      savedDraft
    )
    assert.equal(f.controller.read().selected, 's2')

    f.transport.answer = (command) => receipt(command, false, 'Provider refused answer')
    await f.controller.answerQuestion(f.controller.read().conversation.questions.find((q) => q.id === 'q1'))
    assert.match(f.controller.read().error, /provider refused/i)
    assert.deepEqual(f.controller.read().questionDrafts.q1, savedDraft)
    assert.equal(f.commands.at(-1).sessionId, 's1')
    assert.equal(f.commands.at(-1).requestId, 'q1')
    assert.deepEqual(f.commands.at(-1).answers, savedDraft.answers)

    f.transport.answer = async () => {
      throw new Error('Receipt lost')
    }
    await f.controller.answerQuestion(f.controller.read().conversation.questions.find((q) => q.id === 'q1'))
    assert.match(f.controller.read().error, /receipt lost/i)
    assert.deepEqual(f.controller.read().questionDrafts.q1, savedDraft)
    const before = f.commands.length
    await f.controller.answerQuestion(f.controller.read().conversation.questions.find((q) => q.id === 'q1'))
    await f.controller.cancelQuestion('q1')
    assert.equal(f.commands.length, before, 'neither a competing answer nor unsupported cancellation is dispatched')

    f.transport.emit(12, {
      kind: 'requestChanged',
      sessionId: 's1',
      request: questionRequest('q1', {
        status: 'expired',
        uncertain: true,
        question: { questions, answers: savedDraft.answers }
      })
    })
    const expired = f.controller.read().conversation.questions.find((q) => q.id === 'q1')
    assert.equal(expired.status, 'expired')
    assert.equal(expired.uncertain, true)
    assert.deepEqual(f.controller.read().questionDrafts.q1, savedDraft)
    f.transport.emit(13, { kind: 'sessionRemoved', sessionId: 's1' })
    assert.equal(
      f.controller.read().conversation.questions.some((q) => q.id === 'q1'),
      false
    )
    assert.equal(f.controller.read().questionDrafts.q1, undefined)

    const count = f.commands.length
    f.close()
    await f.controller.answerQuestion(expired)
    assert.equal((await f.source.conversation.answer('q2', answers, 'closed')).accepted, false)
    f.transport.emit(14, { kind: 'requestChanged', sessionId: 's2', request: q2 })
    assert.equal(f.commands.length, count)
  } finally {
    f.close()
  }
})

test('selected detail restores saved answer and does not resurrect a request expired at startup', async () => {
  const expired = questionRequest('q1', {
    status: 'expired',
    uncertain: true,
    question: { questions, answers }
  })
  const f = fixture(snapshot(20, [summary('s1')]), { s1: sessionDetail('s1', 20, [expired]) })
  try {
    await tick()
    assert.deepEqual(f.reads, [])
    await f.controller.select('s1')
    await tick()
    const restored = f.controller.read().conversation.questions[0]
    assert.equal(restored.status, 'expired')
    assert.equal(restored.uncertain, true)
    assert.deepEqual(f.controller.questionDraft(restored).answers, answers)
    assert.equal((await f.source.conversation.answer(restored.id, answers, 'late')).accepted, false)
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
  const f = fixture(snapshot(25, [summary('s1', 1)]), { s1: sessionDetail('s1', 25, [admitted]) })
  try {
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

test('resync refreshes tracked pending Sessions and fences stale reads and late deletion', async () => {
  const q1 = questionRequest('q1')
  const f = fixture(snapshot(30, [summary('s1', 1), summary('s2')]), {
    s1: sessionDetail('s1', 30, [q1]),
    s2: sessionDetail('s2', 30, [])
  })
  try {
    await tick()
    f.controller.setQuestionDraft('q1', savedDraft)
    let release
    f.transport.read = (id) =>
      id === 's1' ? new Promise((resolve) => (release = resolve)) : structuredClone(f.transport.details[id])
    f.transport.resync(snapshot(40, [summary('s1'), summary('s2')]))
    await tick()
    assert.equal(
      f.reads.filter((id) => id === 's1').length,
      2,
      'tracked pending Request must be reconciled after a gap'
    )
    assert.equal(f.reads.includes('s2'), false)
    const whileSyncing = await f.source.conversation.answer('q1', answers, 'while-syncing')
    assert.equal(whileSyncing.accepted, false)
    assert.match(whileSyncing.error, /synchronizing/i)
    assert.equal(
      f.commands.some((command) => command.kind === 'answerQuestion'),
      false
    )
    f.transport.emit(41, {
      kind: 'requestChanged',
      sessionId: 's1',
      request: questionRequest('q1', { status: 'expired', uncertain: true, question: { questions, answers } })
    })
    release(sessionDetail('s1', 40, [q1]))
    await tick()
    assert.equal(f.controller.read().conversation.questions[0].status, 'expired')
    assert.deepEqual(f.controller.read().questionDrafts.q1, savedDraft)

    // Another pending Request is read while a removal overtakes its response.
    f.transport.emit(42, { kind: 'requestChanged', sessionId: 's1', request: questionRequest('q2') })
    f.transport.resync(snapshot(50, [summary('s1', 1), summary('s2')]))
    await tick()
    f.transport.emit(51, { kind: 'sessionRemoved', sessionId: 's1' })
    release(sessionDetail('s1', 50, [q1, questionRequest('q2')]))
    await tick()
    assert.equal(f.controller.read().conversation.questions.length, 0)
    assert.equal(f.controller.read().questionDrafts.q1, undefined)
  } finally {
    f.close()
  }
})

test('events buffered during startup take precedence over older detail reads', async () => {
  const q1 = questionRequest('q1')
  const f = fixture(snapshot(60, [summary('s1', 1)]), { s1: sessionDetail('s1', 60, [q1]) })
  try {
    // The connect invocation is already in flight, so its snapshot and the first
    // detail can both be older than the update delivered by the same channel.
    f.transport.emit(61, {
      kind: 'requestChanged',
      sessionId: 's1',
      request: questionRequest('q1', { question: { questions, answers } })
    })
    await tick()
    const question = f.controller.read().conversation.questions[0]
    assert.equal(question.submitting, true)
    assert.deepEqual(question.answers, answers)
    assert.equal((await f.source.conversation.answer('q1', answers, 'again')).accepted, false)
  } finally {
    f.close()
  }
})

test('a selected read from before resync cannot clear the synchronization fence', async () => {
  const q1 = questionRequest('q1')
  const f = fixture(snapshot(70, [summary('s1', 1)]), { s1: sessionDetail('s1', 70, [q1]) })
  try {
    await tick()
    const releases = []
    f.transport.read = () => new Promise((resolve) => releases.push(resolve))
    await f.controller.select('s1')
    await tick()
    assert.equal(releases.length, 1)
    f.transport.resync(snapshot(80, [summary('s1', 1)]))
    await tick()
    assert.equal(releases.length, 2)
    releases[0](sessionDetail('s1', 70, [q1]))
    await tick()
    assert.match((await f.source.conversation.answer('q1', answers, 'stale')).error, /synchronizing/i)
    releases[1](sessionDetail('s1', 80, [questionRequest('q1', { status: 'expired' })]))
    await tick()
    assert.equal(f.controller.read().conversation.questions[0].status, 'expired')
    assert.equal(f.controller.read().detail.session.requests[0].status, 'expired')
  } finally {
    f.close()
  }
})

test('selected Request updates publish the matching detail and question projection together', async () => {
  const q1 = questionRequest('q1')
  const f = fixture(snapshot(90, [summary('s1', 1)]), { s1: sessionDetail('s1', 90, [q1]) })
  try {
    await tick()
    await f.controller.select('s1')
    await tick()
    const observed = []
    f.controller.subscribe(() => {
      const state = f.controller.read()
      const projected = state.conversation.questions.find((question) => question.id === 'q1')
      const request = state.detail?.session.requests.find((item) => item.id === 'q1')
      if (projected && request) observed.push([projected.status, request.status])
    })
    f.transport.emit(91, {
      kind: 'requestChanged',
      sessionId: 's1',
      request: questionRequest('q1', { status: 'resolved', question: { questions, answers } })
    })
    assert.ok(observed.some(([status]) => status === 'resolved'))
    assert.ok(observed.every(([projected, detail]) => projected === detail))
  } finally {
    f.close()
  }
})

test('closing fences a pending command receipt and later Request events', async () => {
  const q1 = questionRequest('q1')
  const f = fixture(snapshot(100, [summary('s1', 1)]), { s1: sessionDetail('s1', 100, [q1]) })
  try {
    await tick()
    const request = f.controller.read().conversation.questions[0]
    f.controller.setQuestionDraft('q1', savedDraft)
    let release
    f.transport.answer = (command) => new Promise((resolve) => (release = () => resolve(receipt(command, false))))
    const pending = f.controller.answerQuestion(request)
    let notifications = 0
    f.controller.subscribe(() => notifications++)
    f.close()
    release()
    await pending
    f.transport.emit(101, {
      kind: 'requestChanged',
      sessionId: 's1',
      request: questionRequest('q1', { status: 'resolved' })
    })
    assert.equal(notifications, 0)
    assert.equal(f.controller.read().error, undefined)
    assert.equal(f.source.conversation.read().questions[0].status, 'pending')
  } finally {
    f.close()
  }
})
